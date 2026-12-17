#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod aimp;
mod smtc;
mod spotify;

use std::sync::{mpsc, Mutex};
use std::time::Duration;

pub enum Msg {
    Refresh,
    SetSource(Option<String>),
    SetRunning(bool),
    ListSessions(mpsc::Sender<Vec<smtc::SessionInfo>>),
}

struct Bridge {
    tx: Mutex<mpsc::Sender<Msg>>,
}

impl Bridge {
    fn send(&self, msg: Msg) {
        let _ = self.tx.lock().unwrap().send(msg);
    }
}

#[tauri::command]
fn request_refresh(state: tauri::State<Bridge>) {
    state.send(Msg::Refresh);
}

#[tauri::command]
fn set_source(aumid: Option<String>, state: tauri::State<Bridge>) {
    state.send(Msg::SetSource(aumid));
}

#[tauri::command]
fn set_running(running: bool, state: tauri::State<Bridge>) {
    state.send(Msg::SetRunning(running));
}

#[tauri::command]
fn list_sessions(state: tauri::State<Bridge>) -> Vec<smtc::SessionInfo> {
    let (tx, rx) = mpsc::channel();
    state.send(Msg::ListSessions(tx));
    rx.recv_timeout(Duration::from_secs(3)).unwrap_or_default()
}

#[tauri::command]
fn copy_text(text: String) -> Result<(), String> {
    clipboard_win::set_clipboard_string(&text).map_err(|e| e.to_string())
}

fn main() {
    let (tx, rx) = mpsc::channel::<Msg>();
    let worker_tx = tx.clone();

    tauri::Builder::default()
        .manage(Bridge { tx: Mutex::new(tx) })
        .invoke_handler(tauri::generate_handler![
            request_refresh,
            set_source,
            set_running,
            list_sessions,
            copy_text
        ])
        .setup(move |app| {
            let handle = tauri::AppHandle::clone(app.handle());
            std::thread::spawn(move || smtc::worker(handle, rx, worker_tx));
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
