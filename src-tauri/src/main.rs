#![windows_subsystem = "windows"]

fn main() {
    // Argumentos usados pelos ganchos do instalador NSIS. Rodam antes do Tauri
    // existir e saem sem abrir janela: o setup.exe nao pode esperar uma UI.
    if kitmidia_lib::run_startup_helper() {
        return;
    }

    kitmidia_lib::run()
}
