//! Iniciar com o Windows e argumentos do instalador NSIS.
//!
//! Igual ao Rayclip: o instalador chama o próprio exe com
//! `--iniciar-com-windows` (POSTINSTALL) e `--remover-do-inicio`
//! (PREUNINSTALL). Esses modos gravam o ajuste e saem sem abrir janela.
//! A tarefa agendada é criada por `schtasks` com `/RL HIGHEST`, porque o exe
//! roda elevado.

use std::path::PathBuf;
use std::process::Command;

const TASK_NAME: &str = "KitMidia";

#[derive(Debug, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub launch_at_login: bool,
}

impl Settings {
    fn dir() -> Option<PathBuf> {
        std::env::var_os("APPDATA").map(|p| PathBuf::from(p).join("com.kitmidia.app"))
    }

    fn path() -> Option<PathBuf> {
        Self::dir().map(|d| d.join("settings.json"))
    }

    /// Lê o settings.json sem precisar de um AppHandle (roda antes do Tauri).
    pub fn load() -> Self {
        Self::path()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) -> bool {
        let Some(dir) = Self::dir() else {
            return false;
        };
        if std::fs::create_dir_all(&dir).is_err() {
            return false;
        }
        let Some(path) = Self::path() else {
            return false;
        };
        serde_json::to_string_pretty(self)
            .ok()
            .and_then(|s| std::fs::write(path, s).ok())
            .is_some()
    }
}

/// Executa um comando sem abrir janela de console.
fn hidden(cmd: &mut Command) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd.status().map(|s| s.success()).unwrap_or(false)
}

/// Cria a tarefa agendada elevada que inicia o app no logon.
fn create_task() -> bool {
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let exe = exe.display().to_string();
    hidden(
        Command::new("schtasks")
            .args([
                "/Create",
                "/TN",
                TASK_NAME,
                "/TR",
                &format!("\"{exe}\""),
                "/SC",
                "ONLOGON",
                "/RL",
                "HIGHEST",
                "/F",
            ]),
    )
}

fn delete_task() -> bool {
    hidden(
        Command::new("schtasks")
            .args(["/Delete", "/TN", TASK_NAME, "/F"]),
    )
}

/// Trata os argumentos do instalador. `true` = o processo deve sair agora.
pub fn handle_args() -> bool {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--iniciar-com-windows") {
        let mut settings = Settings::load();
        settings.launch_at_login = true;
        settings.save();
        create_task();
        return true;
    }
    if args.iter().any(|a| a == "--remover-do-inicio") {
        let mut settings = Settings::load();
        settings.launch_at_login = false;
        settings.save();
        delete_task();
        return true;
    }
    false
}
