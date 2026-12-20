//! Presets de conversão salvos em `%APPDATA%\com.kitmidia.app\presets.json`.
//! Cada preset guarda tipo (image/audio/video), nome e formato de saída.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Preset {
    pub id: String,
    pub kind: String,
    pub name: String,
    pub target: String,
}

#[derive(Default)]
pub struct Presets {
    inner: Mutex<Vec<Preset>>,
}

fn file_path() -> Option<PathBuf> {
    std::env::var_os("APPDATA")
        .map(|p| PathBuf::from(p).join("com.kitmidia.app").join("presets.json"))
}

fn read(path: &Path) -> Vec<Preset> {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn write(path: &Path, list: &[Preset]) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)
            .map_err(|e| format!("Não foi possível criar a pasta de presets: {e}"))?;
    }
    let text = serde_json::to_string_pretty(list).map_err(|e| e.to_string())?;
    std::fs::write(path, text).map_err(|e| format!("Não foi possível salvar os presets: {e}"))
}

static COUNTER: AtomicU64 = AtomicU64::new(0);

pub fn new_id() -> String {
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    format!("p{ms}-{n}")
}

impl Presets {
    /// Carrega do disco uma vez, na inicialização do app.
    pub fn load() -> Self {
        Self {
            inner: Mutex::new(file_path().map(|p| read(&p)).unwrap_or_default()),
        }
    }
}

pub fn list(state: &Presets) -> Vec<Preset> {
    state.inner.lock().map(|l| l.clone()).unwrap_or_default()
}

/// Cria ou atualiza (mesmo tipo + nome) um preset e grava no disco.
pub fn save(state: &Presets, name: &str, kind: &str, target: &str) -> Result<Preset, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Dê um nome ao preset.".to_string());
    }
    if !matches!(kind, "image" | "audio" | "video") {
        return Err("Tipo de preset inválido.".to_string());
    }
    let target = target.trim().to_ascii_lowercase();
    if target.is_empty() {
        return Err("Formato inválido.".to_string());
    }
    let mut guard = state
        .inner
        .lock()
        .map_err(|_| "Presets ocupados.".to_string())?;
    let preset = if let Some(existing) = guard
        .iter_mut()
        .find(|p| p.kind == kind && p.name.eq_ignore_ascii_case(name))
    {
        existing.target = target;
        existing.clone()
    } else {
        let p = Preset {
            id: new_id(),
            kind: kind.to_string(),
            name: name.to_string(),
            target,
        };
        guard.push(p.clone());
        p
    };
    if let Some(path) = file_path() {
        write(&path, &guard)?;
    }
    Ok(preset)
}

pub fn remove(state: &Presets, id: &str) -> Result<(), String> {
    let mut guard = state
        .inner
        .lock()
        .map_err(|_| "Presets ocupados.".to_string())?;
    guard.retain(|p| p.id != id);
    if let Some(path) = file_path() {
        write(&path, &guard)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grava_le_e_remove_no_disco() {
        let dir = std::env::temp_dir().join("kitmidia-f3-presets");
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("presets.json");
        let state = Presets::default();
        {
            let mut g = state.inner.lock().unwrap();
            g.push(Preset {
                id: new_id(),
                kind: "audio".into(),
                name: "Podcast".into(),
                target: "mp3".into(),
            });
        }
        write(&path, &list(&state)).unwrap();
        let loaded = read(&path);
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].name, "Podcast");
        assert_eq!(loaded[0].target, "mp3");

        state.inner.lock().unwrap().clear();
        write(&path, &list(&state)).unwrap();
        assert!(read(&path).is_empty());
    }
}
