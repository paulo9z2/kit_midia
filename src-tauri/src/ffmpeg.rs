//! FFmpeg/FFprobe: localização, leitura do arquivo (FFprobe) e montagem dos
//! argumentos de cada operação (áudio, vídeo e cortes).

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use base64::Engine;
use serde::Serialize;

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct MediaInfo {
    pub path: String,
    pub name: String,
    /// "audio" ou "video"
    pub kind: String,
    /// Duração em segundos (0 quando o FFprobe não informa).
    pub duration: f64,
    pub size: u64,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub video_codec: Option<String>,
    pub audio_codec: Option<String>,
    /// Miniatura em data URL (só para vídeo).
    pub preview: Option<String>,
}

#[derive(serde::Deserialize, Clone, Debug)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Action {
    Audio { target: String },
    Extract,
    Mute,
    Video { target: String },
    Cut { start: f64, end: f64 },
    Frame { time: f64 },
    Transcribe,
}

/// Operação pronta para rodar: argumentos completos, saída e duração total.
pub struct Plan {
    pub action: &'static str,
    pub label: String,
    pub args: Vec<String>,
    pub output: PathBuf,
    /// Segundos para calcular o progresso (0 = desconhecido).
    pub total: f64,
}

/// Marca um comando para rodar sem janela de console (Windows).
pub fn hidden(command: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    let _ = command;
}

fn command(program: &Path) -> Command {
    let mut c = Command::new(program);
    hidden(&mut c);
    c
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("arquivo")
        .to_string()
}

/// Procura a ferramenta em `bin/` ao lado do exe, ao lado do exe e no PATH.
pub fn locate(tool: &str) -> Option<PathBuf> {
    let exe = format!("{tool}.exe");
    if let Ok(current) = std::env::current_exe() {
        if let Some(dir) = current.parent() {
            for candidate in [dir.join("bin").join(&exe), dir.join(&exe)] {
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
    }
    if let Some(dir) = data_bin_dir() {
        let candidate = dir.join(&exe);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    std::env::var_os("PATH").and_then(|paths| {
        std::env::split_paths(&paths)
            .map(|p| p.join(&exe))
            .find(|p| p.is_file())
    })
}

/// Pasta onde o FFmpeg baixado no primeiro uso fica guardado.
pub fn data_bin_dir() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|p| PathBuf::from(p).join("KitMidia").join("bin"))
}

const FFMPEG_URL: &str = "https://www.gyan.dev/ffmpeg/builds/ffmpeg-release-essentials.zip";

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct DownloadProgress {
    received: u64,
    total: u64,
}

static DOWNLOADING: AtomicBool = AtomicBool::new(false);

/// Baixa o pacote do FFmpeg e extrai `ffmpeg.exe` + `ffprobe.exe` para a pasta
/// de dados do app. Só roda uma vez; depois `locate` acha os dois ali.
pub fn ensure_download(app: &tauri::AppHandle) -> Result<(), String> {
    if locate("ffmpeg").is_some() && locate("ffprobe").is_some() {
        return Ok(());
    }
    if DOWNLOADING.swap(true, Ordering::SeqCst) {
        return Err("O FFmpeg já está sendo baixado.".to_string());
    }
    let result = download_and_extract(app);
    DOWNLOADING.store(false, Ordering::SeqCst);
    result
}

fn download_and_extract(app: &tauri::AppHandle) -> Result<(), String> {
    use tauri::Emitter;
    let dir = data_bin_dir().ok_or("Não foi possível encontrar a pasta LOCALAPPDATA.")?;
    std::fs::create_dir_all(&dir)
        .map_err(|e| format!("Não foi possível criar {}: {e}", dir.display()))?;

    let agent = ureq::AgentBuilder::new()
        .user_agent("KitMidia")
        .timeout_connect(Duration::from_secs(15))
        .build();
    let resp = agent
        .get(FFMPEG_URL)
        .timeout(Duration::from_secs(900))
        .call()
        .map_err(|e| format!("Não foi possível baixar o FFmpeg: {e}"))?;
    let total = resp
        .header("Content-Length")
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(0);
    let tmp = std::env::temp_dir().join("kitmidia-ffmpeg.zip");
    {
        let mut reader = resp.into_reader();
        let mut file = std::fs::File::create(&tmp)
            .map_err(|e| format!("Não foi possível criar o arquivo temporário: {e}"))?;
        let mut buf = [0u8; 64 * 1024];
        let mut received = 0u64;
        let mut last_emit = 0u64;
        loop {
            let n = reader
                .read(&mut buf)
                .map_err(|e| format!("Falha ao receber o FFmpeg: {e}"))?;
            if n == 0 {
                break;
            }
            file.write_all(&buf[..n])
                .map_err(|e| format!("Falha ao gravar o FFmpeg: {e}"))?;
            received += n as u64;
            if received - last_emit >= 512 * 1024 {
                last_emit = received;
                let _ = app.emit("ffmpeg-download", DownloadProgress { received, total });
            }
        }
    }

    let mut found = 0;
    let extract_result: Result<(), String> = (|| {
        let file = std::fs::File::open(&tmp)
            .map_err(|e| format!("Não foi possível abrir o download do FFmpeg: {e}"))?;
        let mut archive = zip::ZipArchive::new(file)
            .map_err(|e| format!("O pacote baixado do FFmpeg veio inválido: {e}"))?;
        for i in 0..archive.len() {
            let mut entry = archive.by_index(i).map_err(|e| e.to_string())?;
            let name = entry.name().to_ascii_lowercase();
            let target = if name.ends_with("/bin/ffmpeg.exe") {
                "ffmpeg.exe"
            } else if name.ends_with("/bin/ffprobe.exe") {
                "ffprobe.exe"
            } else {
                continue;
            };
            let dest = dir.join(target);
            let mut out = std::fs::File::create(&dest)
                .map_err(|e| format!("Não foi possível gravar {}: {e}", dest.display()))?;
            std::io::copy(&mut entry, &mut out)
                .map_err(|e| format!("Não foi possível extrair {target}: {e}"))?;
            found += 1;
        }
        Ok(())
    })();
    let _ = std::fs::remove_file(&tmp);
    extract_result?;
    if found < 2 || locate("ffmpeg").is_none() || locate("ffprobe").is_none() {
        return Err("O pacote baixado não tinha ffmpeg.exe e ffprobe.exe.".to_string());
    }
    let _ = app.emit(
        "ffmpeg-download",
        DownloadProgress {
            received: total,
            total,
        },
    );
    Ok(())
}

fn tail_text(text: &str) -> String {
    let line = text
        .lines()
        .rev()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("erro desconhecido");
    line.chars().take(180).collect()
}

/// Um quadro do vídeo (JPEG em data URL) para a prévia.
fn thumbnail(path: &Path) -> Result<String, String> {
    let ffmpeg = locate("ffmpeg").ok_or("FFmpeg não encontrado.")?;
    for ss in ["1", "0"] {
        let out = command(&ffmpeg)
            .args(["-hide_banner", "-loglevel", "error", "-ss", ss, "-i"])
            .arg(path)
            .args([
                "-frames:v",
                "1",
                "-vf",
                "scale=640:-2",
                "-f",
                "image2pipe",
                "-vcodec",
                "mjpeg",
                "-",
            ])
            .output()
            .map_err(|e| e.to_string())?;
        if out.status.success() && !out.stdout.is_empty() {
            let b64 = base64::engine::general_purpose::STANDARD.encode(&out.stdout);
            return Ok(format!("data:image/jpeg;base64,{b64}"));
        }
    }
    Err("Sem prévia".to_string())
}

/// Lê o arquivo com o FFprobe: tipo, duração, codecs, dimensões e prévia.
pub fn probe(path: &Path) -> Result<MediaInfo, String> {
    let ffprobe = locate("ffprobe")
        .ok_or("FFprobe não encontrado. Coloque ffprobe.exe em src-tauri/bin ou no PATH.")?;
    let out = command(&ffprobe)
        .args([
            "-v",
            "error",
            "-print_format",
            "json",
            "-show_format",
            "-show_streams",
        ])
        .arg(path)
        .output()
        .map_err(|e| format!("Não foi possível rodar o FFprobe: {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(format!("O FFprobe não leu o arquivo: {}", tail_text(&err)));
    }
    let json: serde_json::Value = serde_json::from_slice(&out.stdout)
        .map_err(|e| format!("Resposta inválida do FFprobe: {e}"))?;
    let streams = json["streams"].as_array().cloned().unwrap_or_default();
    let mut video: Option<&serde_json::Value> = None;
    let mut audio: Option<&serde_json::Value> = None;
    for s in &streams {
        match s["codec_type"].as_str() {
            Some("video") => {
                // Capa de MP3 aparece como stream de vídeo; ignora.
                let cover = s["disposition"]["attached_pic"].as_i64().unwrap_or(0) == 1;
                if !cover && video.is_none() {
                    video = Some(s);
                }
            }
            Some("audio") if audio.is_none() => audio = Some(s),
            _ => {}
        }
    }
    if video.is_none() && audio.is_none() {
        return Err("O arquivo não tem áudio nem vídeo.".to_string());
    }
    let duration = json["format"]["duration"]
        .as_str()
        .and_then(|d| d.parse::<f64>().ok())
        .or_else(|| {
            video
                .and_then(|s| s["duration"].as_str())
                .and_then(|d| d.parse::<f64>().ok())
        })
        .or_else(|| {
            audio
                .and_then(|s| s["duration"].as_str())
                .and_then(|d| d.parse::<f64>().ok())
        })
        .unwrap_or(0.0);
    let size = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    let pick = |s: Option<&serde_json::Value>, key: &str| -> Option<String> {
        s.and_then(|v| v[key].as_str()).map(|v| v.to_string())
    };
    let kind = if video.is_some() { "video" } else { "audio" };
    let preview = if video.is_some() {
        thumbnail(path).ok()
    } else {
        None
    };
    Ok(MediaInfo {
        path: path.to_string_lossy().to_string(),
        name: file_name(path),
        kind: kind.to_string(),
        duration,
        size,
        width: video
            .and_then(|s| s["width"].as_u64())
            .map(|v| v as u32),
        height: video
            .and_then(|s| s["height"].as_u64())
            .map(|v| v as u32),
        video_codec: pick(video, "codec_name"),
        audio_codec: pick(audio, "codec_name"),
        preview,
    })
}

fn fmt_num(secs: f64) -> String {
    format!("{secs:.3}")
}

fn fmt_time(secs: f64) -> String {
    let s = secs.max(0.0).round() as u64;
    let (h, m, sec) = (s / 3600, (s % 3600) / 60, s % 60);
    if h > 0 {
        format!("{h}:{m:02}:{sec:02}")
    } else {
        format!("{m:02}:{sec:02}")
    }
}

fn require_video(info: &MediaInfo) -> Result<(), String> {
    if info.kind == "video" {
        Ok(())
    } else {
        Err("Esta ação precisa de um vídeo.".to_string())
    }
}

fn list(args: &[&str]) -> Vec<String> {
    args.iter().map(|s| s.to_string()).collect()
}

fn audio_codecs(target: &str) -> Result<Vec<String>, String> {
    let codec = match target {
        "mp3" => ["-vn", "-c:a", "libmp3lame", "-b:a", "192k"].as_slice(),
        "wav" => ["-vn", "-c:a", "pcm_s16le"].as_slice(),
        "flac" => ["-vn", "-c:a", "flac"].as_slice(),
        "ogg" => ["-vn", "-c:a", "libvorbis", "-q:a", "5"].as_slice(),
        "m4a" => ["-vn", "-c:a", "aac", "-b:a", "192k"].as_slice(),
        "opus" => ["-vn", "-c:a", "libopus", "-b:a", "128k"].as_slice(),
        _ => return Err("Formato de áudio não suportado.".to_string()),
    };
    Ok(list(codec))
}

fn video_codecs(target: &str) -> Result<Vec<String>, String> {
    let codec = match target {
        "mp4" | "mkv" | "mov" | "avi" => [
            "-c:v",
            "libx264",
            "-crf",
            "20",
            "-preset",
            "medium",
            "-pix_fmt",
            "yuv420p",
            "-c:a",
            "aac",
            "-b:a",
            "128k",
        ]
        .as_slice(),
        "webm" => [
            "-c:v", "libvpx-vp9", "-crf", "32", "-b:v", "0", "-c:a", "libopus", "-b:a", "128k",
        ]
        .as_slice(),
        _ => return Err("Formato de vídeo não suportado.".to_string()),
    };
    Ok(list(codec))
}

/// Próximo nome livre ao lado do original: `nome_sufixo.ext`, `nome_sufixo-2.ext`, ...
fn unique_output_path(src: &Path, suffix: &str, ext: &str) -> PathBuf {
    let parent = src.parent().unwrap_or_else(|| Path::new("."));
    let stem = src.file_stem().and_then(|s| s.to_str()).unwrap_or("arquivo");
    let mut candidate = parent.join(format!("{stem}{suffix}.{ext}"));
    let mut n = 2;
    while candidate.exists() {
        candidate = parent.join(format!("{stem}{suffix}-{n}.{ext}"));
        n += 1;
    }
    candidate
}

/// Monta os argumentos do FFmpeg para a ação pedida. Valida antes de rodar.
pub fn plan(info: &MediaInfo, action: &Action, output_override: Option<PathBuf>) -> Result<Plan, String> {
    let input = PathBuf::from(&info.path);
    let input_ext = input
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let mut args = list(&[
        "-hide_banner",
        "-loglevel",
        "error",
        "-nostats",
        "-nostdin",
        "-progress",
        "pipe:1",
        "-y",
    ]);

    let (ext, suffix, label, action_name, total, seek, codecs) = match action {
        Action::Audio { target } => {
            let codecs = audio_codecs(target)?;
            (
                target.clone(),
                String::new(),
                format!("Convertendo para {}", target.to_uppercase()),
                "audio",
                info.duration,
                Vec::new(),
                codecs,
            )
        }
        Action::Extract => {
            require_video(info)?;
            (
                "mp3".to_string(),
                String::new(),
                "Extraindo áudio".to_string(),
                "extract",
                info.duration,
                Vec::new(),
                audio_codecs("mp3")?,
            )
        }
        Action::Mute => {
            require_video(info)?;
            let ext = if input_ext.is_empty() {
                "mp4".to_string()
            } else {
                input_ext.clone()
            };
            (
                ext,
                "_mudo".to_string(),
                "Removendo áudio".to_string(),
                "mute",
                info.duration,
                Vec::new(),
                list(&["-an", "-c:v", "copy"]),
            )
        }
        Action::Video { target } => {
            require_video(info)?;
            let codecs = video_codecs(target)?;
            (
                target.clone(),
                String::new(),
                format!("Convertendo para {}", target.to_uppercase()),
                "video",
                info.duration,
                Vec::new(),
                codecs,
            )
        }
        Action::Cut { start, end } => {
            let (start, mut end) = (*start, *end);
            if start < 0.0 || !end.is_finite() || end <= start {
                return Err("O fim do corte precisa ser maior que o início.".to_string());
            }
            if info.duration > 0.0 {
                if end > info.duration + 0.05 {
                    return Err(format!(
                        "O fim passa da duração do arquivo ({}).",
                        fmt_time(info.duration)
                    ));
                }
                end = end.min(info.duration);
            }
            if input_ext.is_empty() {
                return Err("Arquivo sem extensão; não sei o formato de saída.".to_string());
            }
            (
                input_ext.clone(),
                "_corte".to_string(),
                format!("Cortando {} a {}", fmt_time(start), fmt_time(end)),
                "cut",
                end - start,
                vec![
                    "-ss".to_string(),
                    fmt_num(start),
                    "-t".to_string(),
                    fmt_num(end - start),
                ],
                list(&["-c", "copy"]),
            )
        }
        Action::Transcribe => {
            return Err("A transcrição é montada pelo módulo whisper.".to_string())
        }
        Action::Frame { time } => {
            require_video(info)?;
            let time = *time;
            if !time.is_finite() || time < 0.0 {
                return Err("Tempo inválido para o frame.".to_string());
            }
            if info.duration > 0.0 && time > info.duration {
                return Err(format!(
                    "O tempo passa da duração do vídeo ({}).",
                    fmt_time(info.duration)
                ));
            }
            (
                "jpg".to_string(),
                "_frame".to_string(),
                format!("Extraindo frame em {}", fmt_time(time)),
                "frame",
                info.duration,
                vec!["-ss".to_string(), fmt_num(time)],
                list(&["-frames:v", "1", "-q:v", "2"]),
            )
        }
    };

    // Busca (-ss/-t) vem antes do -i; codecs veem depois.
    args.extend(seek);
    args.push("-i".to_string());
    args.push(info.path.clone());
    args.extend(codecs);
    let output = match output_override {
        Some(p) => p,
        None => unique_output_path(&input, &suffix, &ext),
    };
    args.push(output.to_string_lossy().to_string());

    Ok(Plan {
        action: action_name,
        label,
        args,
        output,
        total: if total.is_finite() && total > 0.0 {
            total
        } else {
            0.0
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fake(name: &str, kind: &str, duration: f64) -> MediaInfo {
        MediaInfo {
            path: format!("C:\\nonexist\\{name}"),
            name: name.to_string(),
            kind: kind.to_string(),
            duration,
            size: 1000,
            width: None,
            height: None,
            video_codec: None,
            audio_codec: None,
            preview: None,
        }
    }

    #[test]
    fn plano_de_audio_mp3() {
        let p = plan(
            &fake("musica.wav", "audio", 30.0),
            &Action::Audio {
                target: "mp3".into(),
            },
            None,
        )
        .unwrap();
        assert_eq!(p.action, "audio");
        assert_eq!(p.output.extension().unwrap(), "mp3");
        let s = p.args.join(" ");
        assert!(s.contains("-c:a libmp3lame -b:a 192k"));
        assert!(s.ends_with("musica.mp3"));
    }

    #[test]
    fn plano_webm_e_corte() {
        let v = fake("clipe.mp4", "video", 20.0);
        let p = plan(
            &v,
            &Action::Video {
                target: "webm".into(),
            },
            None,
        )
        .unwrap();
        assert!(p.args.join(" ").contains("-c:v libvpx-vp9"));
        assert_eq!(p.output.extension().unwrap(), "webm");

        let c = plan(&v, &Action::Cut { start: 2.0, end: 7.0 }, None).unwrap();
        let s = c.args.join(" ");
        assert!(s.contains("-ss 2.000 -t 5.000 -i"));
        assert!(s.contains("-c copy"));
        assert_eq!(c.total, 5.0);
        assert!(c.output.to_string_lossy().contains("clipe_corte"));
    }

    #[test]
    fn plano_de_frame() {
        let v = fake("clipe.mp4", "video", 20.0);
        let p = plan(&v, &Action::Frame { time: 3.5 }, None).unwrap();
        let s = p.args.join(" ");
        assert!(s.contains("-ss 3.500 -i"));
        assert!(s.contains("-frames:v 1"));
        assert_eq!(p.output.extension().unwrap(), "jpg");
        assert!(p.output.to_string_lossy().contains("clipe_frame"));
        assert!(plan(&v, &Action::Frame { time: 25.0 }, None).is_err());
        let a = fake("musica.wav", "audio", 30.0);
        assert!(plan(&a, &Action::Frame { time: 1.0 }, None).is_err());
    }

    #[test]
    fn validacoes() {
        let a = fake("musica.wav", "audio", 30.0);
        assert!(plan(&a, &Action::Extract, None).is_err());
        assert!(plan(&a, &Action::Mute, None).is_err());
        assert!(plan(&a, &Action::Cut { start: 5.0, end: 2.0 }, None).is_err());
        assert!(plan(&a, &Action::Cut { start: 0.0, end: 31.0 }, None).is_err());
    }

    fn run_plan(p: &Plan) -> bool {
        let Some(ffmpeg) = locate("ffmpeg") else {
            return false;
        };
        command(&ffmpeg)
            .args(&p.args)
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    }

    fn ffmpeg_ok(args: &[&str]) -> bool {
        let Some(ffmpeg) = locate("ffmpeg") else {
            return false;
        };
        command(&ffmpeg)
            .args(args)
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    }

    /// Teste real: gera arquivos com o FFmpeg e passa por probe, plano e saída.
    /// Sai sem erro quando a máquina não tem FFmpeg/FFprobe.
    #[test]
    fn integracao_com_ffmpeg_real() {
        if locate("ffmpeg").is_none() || locate("ffprobe").is_none() {
            return;
        }
        let dir = std::env::temp_dir().join("kitmidia-f2-test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let wav = dir.join("tom.wav");
        let wav_s = wav.to_string_lossy().to_string();
        assert!(ffmpeg_ok(&[
            "-hide_banner",
            "-loglevel",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440:duration=3",
            "-c:a",
            "pcm_s16le",
            &wav_s
        ]));
        let info = probe(&wav).unwrap();
        assert_eq!(info.kind, "audio");
        assert!((info.duration - 3.0).abs() < 0.3);

        let p = plan(
            &info,
            &Action::Audio {
                target: "flac".into(),
            },
            None,
        )
        .unwrap();
        assert!(run_plan(&p), "conversão para FLAC falhou");
        let flac = probe(&p.output).unwrap();
        assert_eq!(flac.audio_codec.as_deref(), Some("flac"));
        assert!((flac.duration - 3.0).abs() < 0.3);

        let c = plan(&info, &Action::Cut { start: 1.0, end: 2.0 }, None).unwrap();
        assert!(run_plan(&c), "corte falhou");
        let corte = probe(&c.output).unwrap();
        assert!((corte.duration - 1.0).abs() < 0.3);

        let mp4 = dir.join("clipe.mp4");
        let mp4_s = mp4.to_string_lossy().to_string();
        assert!(ffmpeg_ok(&[
            "-hide_banner",
            "-loglevel",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "testsrc=duration=2:size=160x120:rate=10",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440:duration=2",
            "-c:v",
            "libx264",
            "-pix_fmt",
            "yuv420p",
            "-c:a",
            "aac",
            "-shortest",
            &mp4_s
        ]));
        let vinfo = probe(&mp4).unwrap();
        assert_eq!(vinfo.kind, "video");
        assert!(vinfo.preview.is_some());
        assert_eq!(vinfo.width, Some(160));

        let ex = plan(&vinfo, &Action::Extract, None).unwrap();
        assert!(run_plan(&ex), "extração de áudio falhou");
        assert_eq!(probe(&ex.output).unwrap().kind, "audio");

        let mu = plan(&vinfo, &Action::Mute, None).unwrap();
        assert!(run_plan(&mu), "remover áudio falhou");
        let m = probe(&mu.output).unwrap();
        assert!(m.audio_codec.is_none());
        assert_eq!(m.kind, "video");

        let fr = plan(&vinfo, &Action::Frame { time: 1.0 }, None).unwrap();
        assert!(run_plan(&fr), "extração de frame falhou");
        assert!(fr.output.is_file());
        assert!(std::fs::metadata(&fr.output).unwrap().len() > 0);
    }
}
