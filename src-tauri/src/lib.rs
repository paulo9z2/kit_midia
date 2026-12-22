mod ffmpeg;
mod image_ops;
mod jobs;
mod presets;
mod startup;
mod tray;
mod update;
mod whisper;

use image_ops::{ConvertResult, ImageInfo};
use jobs::{Jobs, MediaRequest};
use presets::Presets;
use std::path::Path;
use tauri_plugin_dialog::DialogExt;

#[derive(serde::Serialize)]
struct AppInfo {
    version: &'static str,
    ffmpeg: bool,
    ffprobe: bool,
}

#[tauri::command]
fn app_info() -> AppInfo {
    AppInfo {
        version: env!("CARGO_PKG_VERSION"),
        ffmpeg: ffmpeg::locate("ffmpeg").is_some(),
        ffprobe: ffmpeg::locate("ffprobe").is_some(),
    }
}

/// Abre o explorador de arquivos e devolve a imagem escolhida.
/// `None` quando o usuário cancelou.
#[tauri::command]
async fn pick_image(app: tauri::AppHandle) -> Result<Option<ImageInfo>, String> {
    let file = app
        .dialog()
        .file()
        .set_title("Escolher imagem")
        .add_filter("Imagens", &["jpg", "jpeg", "png", "webp"])
        .blocking_pick_file();
    let Some(file) = file else {
        return Ok(None);
    };
    let path = file.into_path().map_err(|e| e.to_string())?;
    image_ops::inspect(&path).map(Some)
}

#[tauri::command]
fn inspect_image(path: String) -> Result<ImageInfo, String> {
    image_ops::inspect(Path::new(&path))
}

#[tauri::command]
fn convert_image(path: String, format: String, output: Option<String>) -> Result<ConvertResult, String> {
    image_ops::convert(Path::new(&path), &format, output.as_deref().map(Path::new))
}

/// Abre o diálogo "Salvar como" e devolve o caminho escolhido.
/// `None` quando o usuário cancelou.
#[tauri::command]
async fn pick_save_path(
    app: tauri::AppHandle,
    default_name: String,
    kind: String,
) -> Result<Option<String>, String> {
    let mut dialog = app.dialog().file().set_title("Salvar como");
    dialog = match kind.as_str() {
        "image" => dialog.add_filter("Imagens", &IMAGE_EXTS),
        "audio" => dialog.add_filter("Áudio", &AUDIO_EXTS),
        "video" => dialog.add_filter("Vídeo", &VIDEO_EXTS),
        "text" => dialog.add_filter("Texto", &["txt"]),
        _ => dialog,
    };
    let file = dialog.set_file_name(&default_name).blocking_save_file();
    let Some(file) = file else {
        return Ok(None);
    };
    let path = file.into_path().map_err(|e| e.to_string())?;
    Ok(Some(path.to_string_lossy().to_string()))
}

const IMAGE_EXTS: [&str; 4] = ["jpg", "jpeg", "png", "webp"];
const AUDIO_EXTS: [&str; 8] = ["mp3", "wav", "flac", "ogg", "m4a", "opus", "aac", "wma"];
const VIDEO_EXTS: [&str; 7] = ["mp4", "mkv", "avi", "mov", "webm", "flv", "m4v"];

fn filter_by_kind<R: tauri::Runtime>(
    dialog: tauri_plugin_dialog::FileDialogBuilder<R>,
    kind: &str,
) -> tauri_plugin_dialog::FileDialogBuilder<R> {
    match kind {
        "image" => dialog.add_filter("Imagens", &IMAGE_EXTS),
        "audio" => dialog.add_filter("Áudio", &AUDIO_EXTS),
        "video" => dialog.add_filter("Vídeo", &VIDEO_EXTS),
        _ => {
            let mut all: Vec<&str> = AUDIO_EXTS.to_vec();
            all.extend(VIDEO_EXTS);
            dialog.add_filter("Áudio e vídeo", &all)
        }
    }
}

/// Abre o explorador de arquivos filtrado pelo tipo: "audio", "video" ou "cut".
#[tauri::command]
async fn pick_media(app: tauri::AppHandle, kind: String) -> Result<Option<ffmpeg::MediaInfo>, String> {
    let dialog = filter_by_kind(app.dialog().file().set_title("Escolher arquivo"), &kind);
    let Some(file) = dialog.blocking_pick_file() else {
        return Ok(None);
    };
    let path = file.into_path().map_err(|e| e.to_string())?;
    ffmpeg::probe(&path).map(Some)
}

/// Abre o explorador com seleção múltipla ("image", "audio", "video" ou "cut").
#[tauri::command]
async fn pick_files(app: tauri::AppHandle, kind: String) -> Result<Vec<String>, String> {
    let dialog = filter_by_kind(app.dialog().file().set_title("Escolher arquivos"), &kind);
    let Some(files) = dialog.blocking_pick_files() else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    for file in files {
        out.push(
            file.into_path()
                .map_err(|e| e.to_string())?
                .to_string_lossy()
                .to_string(),
        );
    }
    Ok(out)
}

#[tauri::command]
fn media_probe(path: String) -> Result<ffmpeg::MediaInfo, String> {
    ffmpeg::probe(Path::new(&path))
}

/// Entra na fila com um arquivo.
#[tauri::command]
fn enqueue_job(
    app: tauri::AppHandle,
    jobs: tauri::State<'_, Jobs>,
    request: MediaRequest,
) -> Result<jobs::Job, String> {
    jobs::enqueue(&app, &jobs, vec![request]).map(|mut list| list.remove(0))
}

/// Entra na fila com vários arquivos de uma vez.
#[tauri::command]
fn enqueue_batch(
    app: tauri::AppHandle,
    jobs: tauri::State<'_, Jobs>,
    requests: Vec<MediaRequest>,
) -> Result<Vec<jobs::Job>, String> {
    jobs::enqueue(&app, &jobs, requests)
}

#[tauri::command]
fn job_list(jobs: tauri::State<'_, Jobs>) -> Vec<jobs::Job> {
    jobs::list(&jobs)
}

#[tauri::command]
fn cancel_job(app: tauri::AppHandle, jobs: tauri::State<'_, Jobs>, id: String) -> bool {
    jobs::cancel(&app, &jobs, &id)
}

#[tauri::command]
fn presets_list(state: tauri::State<'_, Presets>) -> Vec<presets::Preset> {
    presets::list(&state)
}

#[tauri::command]
fn preset_save(
    state: tauri::State<'_, Presets>,
    name: String,
    kind: String,
    target: String,
) -> Result<presets::Preset, String> {
    presets::save(&state, &name, &kind, &target)
}

#[tauri::command]
fn preset_delete(state: tauri::State<'_, Presets>, id: String) -> Result<(), String> {
    presets::remove(&state, &id)
}

/// Arquivo aberto por argumento (menu de contexto do Explorer): `kitmidia.exe "C:\\x\\video.mp4"`.
#[tauri::command]
fn initial_file() -> Option<String> {
    std::env::args()
        .skip(1)
        .find(|a| !a.starts_with('-') && Path::new(a).is_file())
}

#[tauri::command]
fn update_check() -> Result<update::UpdateInfo, String> {
    update::check()
}

/// Abre o fluxo de atualização com caixas de diálogo (consulta, baixa, troca e reinicia).
#[tauri::command]
fn update_run(app: tauri::AppHandle) {
    update::run(&app);
}

/// Mostra o arquivo de saída no Explorador (selecionado na pasta).
#[tauri::command]
fn reveal_output(path: String) -> Result<(), String> {
    let path = Path::new(&path);
    if !path.exists() {
        return Err("O arquivo não existe mais.".to_string());
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let mut cmd = std::process::Command::new("explorer.exe");
        cmd.raw_arg(format!("/select,\"{}\"", path.display()));
        cmd.spawn().map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Baixa o FFmpeg/FFprobe no primeiro uso quando eles não estão no PATH.
#[tauri::command]
async fn ensure_ffmpeg(app: tauri::AppHandle) -> Result<bool, String> {
    if ffmpeg::locate("ffmpeg").is_some() && ffmpeg::locate("ffprobe").is_some() {
        return Ok(true);
    }
    tauri::async_runtime::spawn_blocking(move || ffmpeg::ensure_download(&app))
        .await
        .map_err(|e| e.to_string())??;
    Ok(true)
}

/// Trata `--iniciar-com-windows` e `--remover-do-inicio` (ganchos do NSIS).
/// Devolve `true` quando o processo deve sair sem iniciar o Tauri.
pub fn run_startup_helper() -> bool {
    startup::handle_args()
}

pub fn run() {
    tauri::Builder::default()
        // Uma instância só: abrir o app de novo mostra a janela que já está na bandeja.
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            tray::show_main(app);
            if let Some(path) = args
                .iter()
                .skip(1)
                .find(|a| !a.starts_with('-') && Path::new(a).is_file())
            {
                use tauri::Emitter;
                let _ = app.emit("open-file", path.clone());
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .manage(Jobs::default())
        .manage(Presets::load())
        .setup(|app| {
            tray::setup(app)?;
            update::startup_check(app.handle());
            Ok(())
        })
        // Fechar a janela esconde para a bandeja; sair só pelo menu "Sair".
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                if window.label() == "main" {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            app_info,
            pick_image,
            inspect_image,
            convert_image,
            pick_save_path,
            pick_media,
            pick_files,
            media_probe,
            enqueue_job,
            enqueue_batch,
            job_list,
            cancel_job,
            presets_list,
            preset_save,
            preset_delete,
            initial_file,
            update_check,
            update_run,
            reveal_output,
            ensure_ffmpeg
        ])
        .run(tauri::generate_context!())
        .expect("erro ao iniciar o KitMidia");
}
