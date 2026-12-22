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
use crate::whisper;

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

/// Próximo `.txt` livre ao lado do arquivo de entrada.
fn unique_text_output(src: &Path) -> PathBuf {
    let parent = src.parent().unwrap_or_else(|| Path::new("."));
    let stem = src.file_stem().and_then(|s| s.to_str()).unwrap_or("arquivo");
    let mut candidate = parent.join(format!("{stem}.txt"));
    let mut n = 2;
    while candidate.exists() {
        candidate = parent.join(format!("{stem}-{n}.txt"));
        n += 1;
    }
    candidate
}

/// Valida e monta um trabalho pronto para entrar na fila.
fn prepare(req: &MediaRequest) -> Result<(Job, PathBuf, Plan), String> {
    let ffmpeg = ffmpeg::locate("ffmpeg")
        .ok_or("FFmpeg não encontrado. Coloque ffmpeg.exe em src-tauri/bin ou no PATH.")?;
    let info = ffmpeg::probe(Path::new(&req.path))?;
    let output_override = req.output.as_deref().map(PathBuf::from);
    let plan = if matches!(&req.action, Action::Transcribe) {
        let output = match output_override {
            Some(p) => p,
            None => unique_text_output(Path::new(&info.path)),
        };
        Plan {
            action: "transcribe",
            label: "Transcrevendo".to_string(),
            args: Vec::new(),
            output,
            total: info.duration,
        }
    } else {
        ffmpeg::plan(&info, &req.action, output_override)?
    };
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
    if plan.action == "transcribe" {
        return run_transcribe(app, job, ffmpeg, plan, cancel);
    }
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

/// Atualiza rótulo/progresso do trabalho na fila e avisa a interface.
fn report(app: &AppHandle, job: &Job) {
    {
        let jobs = app.state::<Jobs>();
        if let Ok(mut st) = jobs.inner.lock() {
            if let Some(j) = st.jobs.iter_mut().find(|j| j.id == job.id) {
                j.label = job.label.clone();
                j.progress = job.progress;
            }
        };
    }
    let _ = app.emit("job-update", job);
}

fn fail(app: &AppHandle, mut job: Job, error: String) {
    job.status = JobStatus::Failed;
    job.error = Some(error);
    complete(app, &job);
}

/// Transcrição: garante whisper-cli + modelo (baixa no 1º uso), extrai WAV
/// 16 kHz mono com o FFmpeg, roda o whisper-cli e grava `.txt` + `.srt`.
fn run_transcribe(
    app: AppHandle,
    mut job: Job,
    ffmpeg: PathBuf,
    plan: Plan,
    cancel: Arc<AtomicBool>,
) {
    if whisper::locate_cli().is_none() || whisper::model_path().is_none() {
        job.label = "Baixando Whisper (primeiro uso)".to_string();
        job.progress = 0.0;
        report(&app, &job);
        let res = whisper::ensure(cancel.as_ref(), |stage, frac| {
            let (base, span, label) = match stage {
                whisper::Stage::Cli => (0.0, 0.08, "Baixando Whisper (programa)"),
                whisper::Stage::Model => (0.08, 0.32, "Baixando Whisper (modelo)"),
            };
            job.label = label.to_string();
            job.progress = base + span * frac.clamp(0.0, 1.0);
            report(&app, &job);
        });
        if cancel.load(Ordering::SeqCst) {
            job.status = JobStatus::Cancelled;
            job.error = Some("Cancelado.".to_string());
            complete(&app, &job);
            return;
        }
        if let Err(e) = res {
            fail(&app, job, e);
            return;
        }
    }
    if cancel.load(Ordering::SeqCst) {
        job.status = JobStatus::Cancelled;
        job.error = Some("Cancelado.".to_string());
        complete(&app, &job);
        return;
    }
    let (Some(cli), Some(model)) = (whisper::locate_cli(), whisper::model_path()) else {
        fail(&app, job, "O Whisper não está disponível.".to_string());
        return;
    };

    // 1. Extrai o áudio em WAV 16 kHz mono (formato que o whisper-cli espera).
    let tmp_wav = std::env::temp_dir().join(format!("kitmidia-whisper-{}.wav", job.id));
    job.label = "Transcrevendo".to_string();
    job.progress = 0.42;
    report(&app, &job);
    let mut extract = Command::new(&ffmpeg);
    ffmpeg::hidden(&mut extract);
    extract
        .args(["-hide_banner", "-loglevel", "error", "-y", "-i"])
        .arg(&job.input)
        .args(["-ar", "16000", "-ac", "1", "-c:a", "pcm_s16le"])
        .arg(&tmp_wav)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    let out = match extract.output() {
        Ok(o) => o,
        Err(e) => {
            fail(&app, job, format!("Não foi possível iniciar o FFmpeg: {e}"));
            return;
        }
    };
    if !out.status.success() || !tmp_wav.is_file() {
        let err = String::from_utf8_lossy(&out.stderr);
        let _ = std::fs::remove_file(&tmp_wav);
        fail(
            &app,
            job,
            last_line(&err)
                .unwrap_or_else(|| "O FFmpeg não conseguiu extrair o áudio.".to_string()),
        );
        return;
    }
    if cancel.load(Ordering::SeqCst) {
        let _ = std::fs::remove_file(&tmp_wav);
        job.status = JobStatus::Cancelled;
        job.error = Some("Cancelado.".to_string());
        complete(&app, &job);
        return;
    }

    // 2. O whisper-cli grava prefixo.txt e prefixo.srt.
    let prefix = plan.output.with_extension("");
    let txt_path = prefix.with_extension("txt");
    let srt_path = prefix.with_extension("srt");
    let _ = std::fs::remove_file(&txt_path);
    let _ = std::fs::remove_file(&srt_path);
    let mut command = Command::new(&cli);
    ffmpeg::hidden(&mut command);
    command
        .arg("-m")
        .arg(&model)
        .arg("-f")
        .arg(&tmp_wav)
        .args(["-l", "auto", "-otxt", "-osrt", "-pp"])
        .arg("-of")
        .arg(&prefix)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    let mut child = match command.spawn() {
        Ok(c) => c,
        Err(e) => {
            let _ = std::fs::remove_file(&tmp_wav);
            fail(&app, job, format!("Não foi possível iniciar o Whisper: {e}"));
            return;
        }
    };

    let stderr = child.stderr.take();
    let app2 = app.clone();
    let id = job.id.clone();
    let err_thread = std::thread::spawn(move || {
        let mut last = String::new();
        if let Some(se) = stderr {
            for line in BufReader::new(se).lines().map_while(Result::ok) {
                let t = line.trim();
                if !t.is_empty() {
                    last = t.chars().take(240).collect();
                }
                if let Some(pct) = whisper::parse_progress(t) {
                    let frac = (0.45 + 0.55 * (pct.min(100) as f64 / 100.0)).min(0.99);
                    {
                        let jobs = app2.state::<Jobs>();
                        if let Ok(mut st) = jobs.inner.lock() {
                            if let Some(j) = st.jobs.iter_mut().find(|j| j.id == id) {
                                j.progress = frac;
                            }
                        };
                    }
                    let _ = app2.emit(
                        "job-progress",
                        ProgressEvent {
                            id: id.clone(),
                            progress: frac,
                        },
                    );
                }
            }
        }
        last
    });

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
            Ok(None) => std::thread::sleep(Duration::from_millis(80)),
            Err(e) => {
                wait_error = Some(e.to_string());
                break;
            }
        }
    }
    let tail_text = err_thread.join().unwrap_or_default();
    let _ = std::fs::remove_file(&tmp_wav);

    if cancel.load(Ordering::SeqCst) {
        let _ = std::fs::remove_file(&txt_path);
        let _ = std::fs::remove_file(&srt_path);
        job.status = JobStatus::Cancelled;
        job.error = Some("Cancelado.".to_string());
    } else if exit_ok && txt_path.is_file() {
        job.status = JobStatus::Done;
        job.progress = 1.0;
        job.label = "Transcrevendo".to_string();
        job.output = Some(txt_path.to_string_lossy().to_string());
        job.name = txt_path
            .file_name()
            .map(|n| n.to_string_lossy().to_string());
        job.size = std::fs::metadata(&txt_path).map(|m| m.len()).ok();
    } else {
        let _ = std::fs::remove_file(&txt_path);
        let _ = std::fs::remove_file(&srt_path);
        job.status = JobStatus::Failed;
        job.error = Some(
            wait_error
                .or_else(|| if tail_text.is_empty() { None } else { Some(tail_text) })
                .unwrap_or_else(|| "O Whisper não conseguiu transcrever o arquivo.".to_string()),
        );
    }
    complete(&app, &job);
}
