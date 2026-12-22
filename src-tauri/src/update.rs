//! Auto-update pelo GitHub Releases: lê a última release, baixa o KitMidia.exe,
//! confere o SHA-256, troca o exe por rename (nunca sobrescreve o que está
//! rodando), reabre o app e sai.

use std::io::Read;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use sha2::{Digest, Sha256};
use tauri::AppHandle;
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons};

/// Repositório das releases (o mesmo do kit_midia).
const REPO: &str = "paulo9z2/kit_midia";
pub const CURRENT: &str = env!("CARGO_PKG_VERSION");

#[derive(serde::Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub current: String,
    pub latest: String,
    pub available: bool,
    pub url: Option<String>,
    pub sha_url: Option<String>,
}

fn parse_ver(v: &str) -> Vec<u32> {
    v.trim()
        .trim_start_matches(['v', 'V'])
        .split('.')
        .map(|p| {
            p.chars()
                .take_while(|c| c.is_ascii_digit())
                .collect::<String>()
                .parse()
                .unwrap_or(0)
        })
        .collect()
}

/// `latest` é mais novo que `current`? Compara parte por parte.
fn newer(latest: &str, current: &str) -> bool {
    let (l, c) = (parse_ver(latest), parse_ver(current));
    for i in 0..l.len().max(c.len()) {
        let a = l.get(i).copied().unwrap_or(0);
        let b = c.get(i).copied().unwrap_or(0);
        if a != b {
            return a > b;
        }
    }
    false
}

fn hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        use std::fmt::Write;
        let _ = write!(out, "{b:02x}");
    }
    out
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .user_agent("KitMidia")
        .timeout_connect(Duration::from_secs(10))
        .build()
}

/// Consulta a última release do GitHub e diz se há versão nova com exe + hash.
pub fn check() -> Result<UpdateInfo, String> {
    let url = format!("https://api.github.com/repos/{REPO}/releases/latest");
    let body = agent()
        .get(&url)
        .set("Accept", "application/vnd.github+json")
        .timeout(Duration::from_secs(20))
        .call()
        .map_err(|e| format!("Não foi possível consultar as releases: {e}"))?
        .into_string()
        .map_err(|e| format!("Resposta inválida do GitHub: {e}"))?;
    let json: serde_json::Value =
        serde_json::from_str(&body).map_err(|e| format!("Resposta inválida do GitHub: {e}"))?;
    let tag = json["tag_name"].as_str().unwrap_or("").to_string();
    if tag.is_empty() {
        return Err("A última release não tem versão.".to_string());
    }
    let mut url = None;
    let mut sha_url = None;
    if let Some(assets) = json["assets"].as_array() {
        for a in assets {
            match a["name"].as_str() {
                Some("KitMidia.exe") => {
                    url = a["browser_download_url"].as_str().map(str::to_string)
                }
                Some("KitMidia.exe.sha256") => {
                    sha_url = a["browser_download_url"].as_str().map(str::to_string)
                }
                _ => {}
            }
        }
    }
    let available = newer(&tag, CURRENT) && url.is_some() && sha_url.is_some();
    Ok(UpdateInfo {
        current: CURRENT.to_string(),
        latest: tag,
        available,
        url,
        sha_url,
    })
}

/// Baixa, confere o SHA-256, troca o exe por rename e reabre o app.
pub fn install(app: &AppHandle, info: &UpdateInfo) -> Result<(), String> {
    let exe_url = info
        .url
        .as_deref()
        .ok_or("A release não tem o KitMidia.exe.")?;
    let sha_url = info
        .sha_url
        .as_deref()
        .ok_or("A release não tem o KitMidia.exe.sha256.")?;
    let client = agent();

    let expected = client
        .get(sha_url)
        .timeout(Duration::from_secs(20))
        .call()
        .map_err(|e| format!("Não foi possível baixar o hash da release: {e}"))?
        .into_string()
        .map_err(|e| e.to_string())?
        .split_whitespace()
        .next()
        .unwrap_or("")
        .to_lowercase();
    if expected.len() != 64 {
        return Err("Hash da release inválido.".to_string());
    }

    let mut bytes: Vec<u8> = Vec::new();
    client
        .get(exe_url)
        .timeout(Duration::from_secs(600))
        .call()
        .map_err(|e| format!("Não foi possível baixar a atualização: {e}"))?
        .into_reader()
        .read_to_end(&mut bytes)
        .map_err(|e| format!("Falha ao receber a atualização: {e}"))?;

    let mut hasher = Sha256::new();
    hasher.update(&bytes);
    let got = hex(&hasher.finalize());
    if got != expected {
        return Err("O SHA-256 do download não confere; a atualização foi descartada.".to_string());
    }

    let current_exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let old = current_exe.with_extension("old.exe");
    let _ = std::fs::remove_file(&old);
    std::fs::rename(&current_exe, &old)
        .map_err(|e| format!("Não foi possível preparar a troca do exe: {e}"))?;
    if let Err(e) = std::fs::write(&current_exe, &bytes) {
        let _ = std::fs::rename(&old, &current_exe);
        return Err(format!("Não foi possível gravar o novo exe: {e}"));
    }
    let _ = Command::new(&current_exe).spawn();
    app.exit(0);
    Ok(())
}

/// Um diálogo de atualização por vez.
static BUSY: AtomicBool = AtomicBool::new(false);

/// Mostra o resultado da consulta e, se o usuário aceitar, instala a versão nova.
fn prompt(app: &AppHandle, info: UpdateInfo) {
    if !info.available {
        let _ = app
            .dialog()
            .message(format!(
                "Você está na versão mais recente ({}).",
                info.current
            ))
            .title("Atualizações")
            .blocking_show();
        return;
    }
    let ok = app
        .dialog()
        .message(format!(
            "A versão {} está disponível (você tem a {}).\n\nBaixar, trocar o exe e reiniciar o KitMidia?",
            info.latest, info.current
        ))
        .title("Atualização disponível")
        .buttons(MessageDialogButtons::OkCancel)
        .blocking_show();
    if !ok {
        return;
    }
    if let Err(e) = install(app, &info) {
        let _ = app
            .dialog()
            .message(e)
            .title("Atualizações")
            .blocking_show();
    }
}

/// Fluxo com caixas de diálogo (usado pelo menu da bandeja e pela barra de status).
pub fn run(app: &AppHandle) {
    if BUSY.swap(true, Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        let info = match check() {
            Ok(i) => i,
            Err(e) => {
                let _ = app.dialog().message(e).title("Atualizações").blocking_show();
                BUSY.store(false, Ordering::SeqCst);
                return;
            }
        };
        prompt(&app, info);
        BUSY.store(false, Ordering::SeqCst);
    });
}

/// consulta em segundo plano ao abrir o app: só mostra algo se houver versão nova.
pub fn startup_check(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(4));
        let Ok(info) = check() else {
            return;
        };
        if !info.available || BUSY.swap(true, Ordering::SeqCst) {
            return;
        }
        prompt(&app, info);
        BUSY.store(false, Ordering::SeqCst);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compara_versoes() {
        assert!(newer("v0.2.0", "0.1.0"));
        assert!(newer("1.0.0", "0.9.9"));
        assert!(!newer("v0.1.0", "0.1.0"));
        assert!(!newer("0.1.0", "0.2.0"));
        assert!(newer("v0.1.10", "0.1.9"));
    }
}
