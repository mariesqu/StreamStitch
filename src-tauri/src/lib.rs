use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

mod cache_scanner;
mod commands;
mod error;
mod m4s;
mod process;

pub struct AppState {
    pub cancel_flag: Mutex<Arc<AtomicBool>>,
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_shell::init())
        .manage(AppState {
            cancel_flag: Mutex::new(Arc::new(AtomicBool::new(false))),
        })
        .invoke_handler(tauri::generate_handler![
            commands::dependencies::check_dependencies,
            commands::download::start_download,
            commands::download::cancel_operation,
            commands::merge::merge_files,
            commands::batch::scan_cache,
            commands::batch::batch_merge,
        ])
        .run(tauri::generate_context!())
        .expect("error while running StreamStitch");
}
