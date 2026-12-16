pub mod backup;
mod commands;
mod crypto;
mod db;
mod logging;
mod phone;
mod preview;
mod scheduled_task;
mod session_watcher;
mod storage;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    commands::tauri_api::run()
}
