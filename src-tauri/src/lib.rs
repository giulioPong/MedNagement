pub mod backup;
mod clipboard;
mod commands;
#[doc(hidden)] // pubblico solo per `main`
pub mod crash;
mod crypto;
mod db;
mod logging;
mod phone;
#[doc(hidden)] // pubblico solo per `main` e per tests/anteprima.rs
pub mod preview;
mod scheduled_task;
mod session_watcher;
mod storage;
mod webview;

/// Programma di Windows dal percorso di sistema (`%SystemRoot%\\System32\\…`): mai cercato per
/// nome, che lo farebbe trovare prima nella cartella dell'app.
pub(crate) fn system32(relative: &str) -> std::path::PathBuf {
    let root = std::env::var_os("SystemRoot").map(std::path::PathBuf::from).unwrap_or_else(|| r"C:\Windows".into());
    root.join("System32").join(relative)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    commands::tauri_api::run()
}
