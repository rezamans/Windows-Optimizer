#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod collector;
mod storage;
mod drivers;
use std::sync::Mutex;
use tauri::State;

#[tauri::command]
fn sample(state: State<'_, Mutex<collector::Collector>>) -> Result<collector::Sample,String> {
    Ok(state.lock().map_err(|_| "Collector unavailable")?.sample())
}
#[tauri::command]
fn processes(state: State<'_, Mutex<collector::Collector>>) -> Result<Vec<collector::ProcessRow>,String> {
    Ok(state.lock().map_err(|_| "Collector unavailable")?.processes())
}
#[tauri::command]
async fn storage_scan() -> Result<storage::Scan,String> {
    let root = std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or("Local AppData unavailable")?).join("Temp");
    tauri::async_runtime::spawn_blocking(move || storage::scan(&root)).await.map_err(|e| e.to_string())
}
#[tauri::command]
async fn driver_inventory() -> Result<Vec<drivers::Driver>,String> {
    tauri::async_runtime::spawn_blocking(drivers::inventory).await.map_err(|e| e.to_string())?
}
fn main() {
    tauri::Builder::default()
        .manage(Mutex::new(collector::Collector::new()))
        .invoke_handler(tauri::generate_handler![sample,processes,storage_scan,driver_inventory])
        .run(tauri::generate_context!())
        .expect("Windows Optimizer failed to start");
}
