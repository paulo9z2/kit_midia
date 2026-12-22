//! Bandeja do KitMidia: abrir janela, verificar atualização e sair.
//! Fechar a janela esconde para a bandeja; o app só sai pelo menu "Sair".
//! Bandeja do KitMidia: duplo clique abre o app; botão direito mostra menu.

use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager};

pub fn show_main(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.show();
        let _ = win.unminimize();
        let _ = win.set_focus();
    }
}

pub fn setup(app: &tauri::App) -> tauri::Result<()> {
    let settings = MenuItem::with_id(app, "settings", "Configurações", true, None::<&str>)?;
    let update = MenuItem::with_id(app, "update", "Verificar atualização", true, None::<&str>)?;
    let sep = PredefinedMenuItem::separator(app)?;
    let quit = MenuItem::with_id(app, "quit", "Fechar o app por completo", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&settings, &update, &sep, &quit])?;

    let mut builder = TrayIconBuilder::new()
        .menu(&menu)
        .tooltip("KitMidia")
        .on_menu_event(|app, event| match event.id.as_ref() {
            "settings" => show_main(app),
            "update" => crate::update::run(app),
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::DoubleClick {
                button: MouseButton::Left,
                ..
            } = event
            {
                show_main(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    builder.build(app)?;
    Ok(())
}