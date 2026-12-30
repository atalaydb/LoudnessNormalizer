pub mod audio;
mod commands;
pub mod naming;
mod queue;

use tauri::{Manager, RunEvent};

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            app.manage(queue::Queue::new(app.handle().clone()));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::add_paths,
            commands::analyze,
            commands::remove,
            commands::process,
            commands::cancel,
            commands::open_folder,
        ])
        .build(tauri::generate_context!())
        .expect("Tauri başlatılamadı")
        .run(|app, event| {
            if let RunEvent::Exit = event {
                app.state::<queue::Queue>().shutdown();
            }
        });
}
