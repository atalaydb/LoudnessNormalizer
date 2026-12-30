//! Arayüzden çağrılan komutlar.
use crate::audio::encode::Format;
use crate::queue::{NewTrack, Queue, Settings};
use std::path::PathBuf;
use tauri::State;

/// Klasörleri tarar ve daha önce eklenmemiş ses dosyalarını döndürür.
#[tauri::command(async)]
pub fn add_paths(queue: State<'_, Queue>, paths: Vec<PathBuf>) -> Vec<NewTrack> {
    queue.add(&paths)
}

#[tauri::command]
pub fn analyze(queue: State<'_, Queue>, ids: Vec<u32>) {
    queue.analyze(&ids);
}

#[tauri::command]
pub fn remove(queue: State<'_, Queue>, ids: Vec<u32>) {
    queue.remove(&ids);
}

#[tauri::command]
pub fn process(
    queue: State<'_, Queue>,
    ids: Vec<u32>,
    target: f64,
    format: String,
    output: Option<PathBuf>,
) -> Result<(), String> {
    let format = Format::parse(&format).ok_or("format")?;
    queue.process(&ids, Settings { target: target.clamp(-20.0, -5.0), format, output })
}

#[tauri::command]
pub fn cancel(queue: State<'_, Queue>) {
    queue.cancel();
}

#[tauri::command]
pub fn open_folder(path: PathBuf) -> Result<(), String> {
    if !path.is_dir() {
        return Err("missing".into());
    }
    tauri_plugin_opener::open_path(path, None::<&str>).map_err(|e| e.to_string())
}
