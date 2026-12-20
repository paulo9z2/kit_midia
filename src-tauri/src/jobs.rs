//! Fila de trabalhos do FFmpeg: até 2 rodando ao mesmo tempo, o resto espera
//! como Pendente. Progresso, cancelamento e eventos (`job-update`,
//! `job-progress`) para a interface.

use std::collections::{HashMap, VecDeque};
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::ffmpeg::{self, Action, Plan};

/// Quantos trabalhos podem rodar ao mesmo tempo (igual ao FileConverter).
const MAX_CONCURRENT: usize = 2;

#[derive(Default)]
pub struct Jobs {
    inner: Mutex<JobsState>,
}

#[derive(Default)]
struct JobsState {
    pending: VecDeque<Queued>,
    controls: HashMap<String, Arc<AtomicBool>>,
    /// Histórico da sessão, em ordem de chegada (a aba Fila lê daqui).
    jobs: Vec<Job>,
    running: usize,
}

struct Queued {
    job: Job,
    ffmpeg: PathBuf,
    plan: Plan,
    cancel: Arc<AtomicBool>,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaRequest {
    pub path: String,
    pub action: Action,
    #[serde(default)]
    pub output: Option<String>,
}

#[derive(Serialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum JobStatus {
    Pending,
    Running,
    Done,
    Failed,
    Cancelled,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Job {
    pub id: String,
    pub action: String,
    pub label: String,
    pub input: String,
    pub status: JobStatus,
    pub progress: f64,
    pub output: Option<String>,
    pub name: Option<String>,
    pub size: Option<u64>,
    pub error: Option<String>,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct ProgressEvent {
    id: String,
    progress: f64,
}

static COUNTER: AtomicU64 = AtomicU64::new(0);

fn next_id() -> String {
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    format!("j{ms}-{n}")
}

fn fraction(us: i64, total: f64) -> Option<f64> {
    if total <= 0.0 || us < 0 {
        return None;
    }
    Some(((us as f64 / 1_000_000.0) / total).clamp(0.0, 1.0))
}

fn last_line(text: &str) -> Option<String> {
    text.lines()
        .rev()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .map(|l| l.chars().take(240).collect())
}

fn put(state: &mut JobsState, job: &Job) {
    if let Some(existing) = state.jobs.iter_mut().find(|j| j.id == job.id) {
        *existing = job.clone();
    }
}

/// Valida e monta um trabalho pronto para entrar na fila.
fn prepare(req: &MediaRequest) -> Result<(Job, PathBuf, Plan), String> {
    let ffmpeg = ffmpeg::locate("ffmpeg")
        .ok_or("FFmpeg não encontrado. Coloque ffmpeg.exe em src-tauri/bin ou no PATH.")?;
    let info = ffmpeg::probe(Path::new(&req.path))?;
    let output_override = req.output.as_deref().map(PathBuf::from);
    let plan = ffmpeg::plan(&info, &req.action, output_override)?;
    let job = Job {
        id: next_id(),
        action: plan.action.to_string(),
        label: plan.label.clone(),
        input: info.path.clone(),
        status: JobStatus::Pending,
        progress: 0.0,
        output: None,
        name: None,
        size: None,
        error: None,
    };
    Ok((job, ffmpeg, plan))
}

/// Coloca um ou vários arquivos na fila; até 2 começam na hora.
pub fn enqueue(app: &AppHandle, jobs: &Jobs, requests: Vec<MediaRequest>) -> Result<Vec<Job>, String> {
    let mut prepared = Vec::new();
    for req in &requests {
        prepared.push(prepare(req)?);
    }
    let mut created = Vec::new();
    {
        let mut st = jobs
            .inner
            .lock()
            .map_err(|_| "Fila ocupada.".to_string())?;
        for (job, ffmpeg, plan) in prepared {
            let cancel = Arc::new(AtomicBool::new(false));
            st.jobs.push(job.clone());
            created.push(job.clone());
            st.pending.push_back(Queued {
                job,
                ffmpeg,
                plan,
                cancel,
            });
        }
    }
    for job in &created {
        let _ = app.emit("job-update", job);
    }
    pump(app);
    Ok(created)
}

/// Lista o histórico da fila nesta sessão.
pub fn list(jobs: &Jobs) -> Vec<Job> {
    jobs.inner.lock().map(|st| st.jobs.clone()).unwrap_or_default()
}

/// Pede o cancelamento: pendente sai da fila na hora; em execução é morto.
pub fn cancel(app: &AppHandle, jobs: &Jobs, id: &str) -> bool {
    let mut done: Option<Job> = None;
    {
        let Ok(mut st) = jobs.inner.lock() else {
            return false;
        };
        if let Some(flag) = st.controls.get(id) {
            flag.store(true, Ordering::SeqCst);
            return true;
        }
        if let Some(pos) = st.pending.iter().position(|q| q.job.id == id) {
            if let Some(mut q) = st.pending.remove(pos) {
                q.job.status = JobStatus::Cancelled;
                q.job.error = Some("Cancelado.".to_string());
                put(&mut st, &q.job);
                done = Some(q.job);
            }
        }
    }
    match done {
        Some(job) => {
            let _ = app.emit("job-update", &job);
            true
        }
        None => false,
    }
}

/// Começa o próximo da fila enquanto houver vaga.
fn pump(app: &AppHandle) {
    let started: Vec<Queued> = {
        let jobs = app.state::<Jobs>();
        let Ok(mut st) = jobs.inner.lock() else {
            return;
        };
        let mut started = Vec::new();
        while st.running < MAX_CONCURRENT {
            let Some(mut q) = st.pending.pop_front() else {
                break;
            };
            q.job.status = JobStatus::Running;
            q.job.progress = 0.0;
            put(&mut st, &q.job);
            st.controls.insert(q.job.id.clone(), q.cancel.clone());
            st.running += 1;
            started.push(q);
        }
        started
    };
    for q in started {
        let _ = app.emit("job-update", &q.job);
        let handle = app.clone();
        let job = q.job.clone();
        let cancel = q.cancel;
        std::thread::spawn(move || run(handle, job, q.ffmpeg, q.plan, cancel));
    }
}

/// Grava o estado final no histórico, solta a vaga e chama o próximo.
fn complete(app: &AppHandle, job: &Job) {
    {
        let jobs = app.state::<Jobs>();
        if let Ok(mut st) = jobs.inner.lock() {
            put(&mut st, job);
            st.controls.remove(&job.id);
            st.running = st.running.saturating_sub(1);
        };
    }
    let _ = app.emit("job-update", job);
    pump(app);
}

fn run(app: AppHandle, mut job: Job, ffmpeg: PathBuf, plan: Plan, cancel: Arc<AtomicBool>) {
    let mut command = Command::new(&ffmpeg);
    ffmpeg::hidden(&mut command);
    command
        .args(&plan.args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = match command.spawn() {
        Ok(c) => c,
        Err(e) => {
            job.status = JobStatus::Failed;
            job.error = Some(format!("Não foi possível iniciar o FFmpeg: {e}"));
            complete(&app, &job);
            return;
        }
    };

    // Erros do FFmpeg (stderr) ficam guardados para a mensagem final.
    let mut stderr = child.stderr.take();
    let err_thread = std::thread::spawn(move || {
        let mut buf = String::new();
        if let Some(s) = stderr.as_mut() {
            let _ = s.read_to_string(&mut buf);
        }
        buf
    });

    // Progresso pelo stdout (`-progress pipe:1` → `out_time_us=`).
    let progress_thread = child.stdout.take().map(|out| {
        let app = app.clone();
        let id = job.id.clone();
        let total = plan.total;
        std::thread::spawn(move || {
            let mut last = -1i32;
            for line in BufReader::new(out).lines().map_while(Result::ok) {
                let line = line.trim();
                let Some(us) = line
                    .strip_prefix("out_time_us=")
                    .or_else(|| line.strip_prefix("out_time_ms="))
                    .and_then(|v| v.trim().parse::<i64>().ok())
                else {
                    continue;
                };
                let Some(frac) = fraction(us, total) else {
                    continue;
                };
                let pct = (frac * 100.0).round() as i32;
                if pct != last {
                    last = pct;
                    {
                        let jobs = app.state::<Jobs>();
                        if let Ok(mut st) = jobs.inner.lock() {
                            if let Some(j) = st.jobs.iter_mut().find(|j| j.id == id) {
                                j.progress = frac;
                            }
                        };
                    }
                    let _ = app.emit(
                        "job-progress",
                        ProgressEvent {
                            id: id.clone(),
                            progress: frac,
                        },
                    );
                }
            }
        })
    });

    // Espera o processo, matando quando o cancelamento é pedido.
    let mut exit_ok = false;
    let mut wait_error: Option<String> = None;
    loop {
        if cancel.load(Ordering::SeqCst) {
            let _ = child.kill();
        }
        match child.try_wait() {
            Ok(Some(status)) => {
                exit_ok = status.success();
                break;
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(60)),
            Err(e) => {
                wait_error = Some(e.to_string());
                break;
            }
        }
    }
    if let Some(t) = progress_thread {
        let _ = t.join();
    }
    let stderr_text = err_thread.join().unwrap_or_default();

    if cancel.load(Ordering::SeqCst) {
        let _ = std::fs::remove_file(&plan.output);
        job.status = JobStatus::Cancelled;
        job.error = Some("Cancelado.".to_string());
    } else if exit_ok && plan.output.is_file() {
        job.status = JobStatus::Done;
        job.progress = 1.0;
        job.output = Some(plan.output.to_string_lossy().to_string());
        job.name = plan
            .output
            .file_name()
            .map(|n| n.to_string_lossy().to_string());
        job.size = std::fs::metadata(&plan.output).map(|m| m.len()).ok();
    } else {
        let _ = std::fs::remove_file(&plan.output);
        job.status = JobStatus::Failed;
        job.error = Some(
            wait_error
                .or_else(|| last_line(&stderr_text))
                .unwrap_or_else(|| "O FFmpeg não conseguiu processar o arquivo.".to_string()),
        );
    }
    complete(&app, &job);
}
