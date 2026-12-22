//! Transcrição local com `whisper-cli` (whisper.cpp): baixa o programa e o
//! modelo GGML no primeiro uso e guarda em `%LOCALAPPDATA%\KitMidia`.
//! O FFmpeg converte o arquivo para WAV 16 kHz mono antes de transcrever.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// Binário pronto do whisper.cpp para Windows x64 (inclui as DLLs).
pub const CLI_URL: &str =
    "https://github.com/ggml-org/whisper.cpp/releases/download/b5907/whisper-bin-x64.zip";
/// Modelo multilíngue base (~148 MB), bom para português e leve para qualquer PC.
pub const MODEL_URL: &str =
    "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-base.bin";
pub const MODEL_FILE: &str = "ggml-base.bin";

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Stage {
    Cli,
    Model,
}

fn data_dir() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|p| PathBuf::from(p).join("KitMidia"))
}

pub fn bin_dir() -> Option<PathBuf> {
    data_dir().map(|d| d.join("bin"))
}

pub fn model_dir() -> Option<PathBuf> {
    data_dir().map(|d| d.join("models"))
}

pub fn locate_cli() -> Option<PathBuf> {
    let p = bin_dir()?.join("whisper-cli.exe");
    p.is_file().then_some(p)
}

pub fn model_path() -> Option<PathBuf> {
    let p = model_dir()?.join(MODEL_FILE);
    p.is_file().then_some(p)
}

/// Lê `whisper_print_progress_callback: progress =  42%` e devolve 42.
pub fn parse_progress(line: &str) -> Option<u32> {
    let (_, rest) = line.split_once("progress =")?;
    let num: String = rest
        .trim_start()
        .chars()
        .take_while(|c| c.is_ascii_digit())
        .collect();
    num.parse().ok()
}

static BUSY: AtomicBool = AtomicBool::new(false);

fn cancelled(cancel: &AtomicBool) -> Result<(), String> {
    if cancel.load(Ordering::SeqCst) {
        Err("Cancelado.".to_string())
    } else {
        Ok(())
    }
}

/// Garante o programa e o modelo; baixa o que faltar no primeiro uso.
/// `cancel` interrompe o download na hora e apaga o arquivo parcial.
pub fn ensure(cancel: &AtomicBool, mut progress: impl FnMut(Stage, f64)) -> Result<(), String> {
    if locate_cli().is_some() && model_path().is_some() {
        return cancelled(cancel);
    }
    if BUSY.swap(true, Ordering::SeqCst) {
        return Err("O Whisper já está sendo baixado.".to_string());
    }
    let res = ensure_inner(cancel, &mut progress);
    BUSY.store(false, Ordering::SeqCst);
    res
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .user_agent("KitMidia")
        .timeout_connect(Duration::from_secs(15))
        .build()
}

fn ensure_inner(cancel: &AtomicBool, progress: &mut impl FnMut(Stage, f64)) -> Result<(), String> {
    let bin = bin_dir().ok_or("Não foi possível encontrar a pasta LOCALAPPDATA.")?;
    let models = model_dir().ok_or("Não foi possível encontrar a pasta LOCALAPPDATA.")?;
    std::fs::create_dir_all(&bin)
        .map_err(|e| format!("Não foi possível criar {}: {e}", bin.display()))?;
    std::fs::create_dir_all(&models)
        .map_err(|e| format!("Não foi possível criar {}: {e}", models.display()))?;

    if locate_cli().is_none() {
        cancelled(cancel)?;
        progress(Stage::Cli, 0.0);
        let tmp = std::env::temp_dir().join("kitmidia-whisper.zip");
        if let Err(e) = download(CLI_URL, &tmp, cancel, |r, t| {
            progress(
                Stage::Cli,
                if t > 0 { r as f64 / t as f64 } else { 0.0 },
            )
        }) {
            let _ = std::fs::remove_file(&tmp);
            return Err(e);
        }
        let result: Result<(), String> = (|| {
            cancelled(cancel)?;
            let file = std::fs::File::open(&tmp)
                .map_err(|e| format!("Não foi possível abrir o Whisper baixado: {e}"))?;
            let mut archive = zip::ZipArchive::new(file)
                .map_err(|e| format!("O pacote baixado do Whisper veio inválido: {e}"))?;
            let mut got_cli = false;
            for i in 0..archive.len() {
                let mut entry = archive.by_index(i).map_err(|e| e.to_string())?;
                if entry.is_dir() {
                    continue;
                }
                let name = entry.name().to_string();
                let base = name
                    .rsplit(['/', '\\'])
                    .next()
                    .unwrap_or("")
                    .to_ascii_lowercase();
                // Só o executável e as DLLs (o zip traz testes e outros programas).
                if base != "whisper-cli.exe" && !base.ends_with(".dll") {
                    continue;
                }
                let dest = bin.join(&base);
                let mut out = std::fs::File::create(&dest)
                    .map_err(|e| format!("Não foi possível gravar {}: {e}", dest.display()))?;
                std::io::copy(&mut entry, &mut out)
                    .map_err(|e| format!("Não foi possível extrair {base}: {e}"))?;
                if base == "whisper-cli.exe" {
                    got_cli = true;
                }
            }
            if !got_cli {
                return Err("O pacote baixado não tinha whisper-cli.exe.".to_string());
            }
            Ok(())
        })();
        let _ = std::fs::remove_file(&tmp);
        cancelled(cancel)?;
        result?;
    }

    cancelled(cancel)?;
    if model_path().is_none() {
        progress(Stage::Model, 0.0);
        let dest = models.join(MODEL_FILE);
        let part = models.join("ggml-base.bin.part");
        let result = download(MODEL_URL, &part, cancel, |r, t| {
            progress(
                Stage::Model,
                if t > 0 { r as f64 / t as f64 } else { 0.0 },
            )
        })
        .and_then(|_| {
            std::fs::rename(&part, &dest)
                .map_err(|e| format!("Não foi possível salvar o modelo do Whisper: {e}"))
        });
        if result.is_err() {
            let _ = std::fs::remove_file(&part);
        }
        result?;
    }
    Ok(())
}

fn download(
    url: &str,
    dest: &Path,
    cancel: &AtomicBool,
    mut progress: impl FnMut(u64, u64),
) -> Result<(), String> {
    cancelled(cancel)?;
    let resp = agent()
        .get(url)
        .timeout(Duration::from_secs(1800))
        .call()
        .map_err(|e| format!("Não foi possível baixar o Whisper: {e}"))?;
    cancelled(cancel)?;
    let total = resp
        .header("Content-Length")
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(0);
    let mut reader = resp.into_reader();
    let mut file = std::fs::File::create(dest)
        .map_err(|e| format!("Não foi possível criar {}: {e}", dest.display()))?;
    let mut buf = [0u8; 64 * 1024];
    let mut received = 0u64;
    let mut last = 0u64;
    loop {
        cancelled(cancel)?;
        let n = reader
            .read(&mut buf)
            .map_err(|e| format!("Falha ao receber o Whisper: {e}"))?;
        if n == 0 {
            break;
        }
        file.write_all(&buf[..n])
            .map_err(|e| format!("Falha ao gravar o Whisper: {e}"))?;
        received += n as u64;
        if received - last >= 1024 * 1024 {
            last = received;
            progress(received, total);
        }
    }
    let done = total.max(received);
    progress(done, done);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_progresso_do_whisper() {
        assert_eq!(parse_progress("whisper_print_progress_callback: progress =  42%"), Some(42));
        assert_eq!(parse_progress("whisper_print_progress_callback: progress = 100%"), Some(100));
        assert_eq!(parse_progress("whisper_print_progress_callback: progress =   7%"), Some(7));
        assert_eq!(parse_progress("sem progresso"), None);
    }
}
