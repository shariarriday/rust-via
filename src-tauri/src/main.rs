// Hide the console window of release builds on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod device;
mod engine;
mod keys;
mod lighting;
mod macros;
mod profiles;
mod tray;

use std::sync::Arc;

use tauri::{Emitter, Manager, State, WindowEvent};

use device::{Connection, DeviceInfo, Via};

/// Launched at login: start in the tray instead of opening the window.
const HIDDEN_ARG: &str = "--hidden";

/// The keyboard the app is connected to, if any.
#[tauri::command]
fn keyboard(connection: State<Arc<Connection>>) -> Option<DeviceInfo> {
    connection.info()
}

/// Sends one VIA command for the UI and returns the keyboard's reply.
#[tauri::command(async)]
fn via_request(connection: State<Arc<Connection>>, command: Vec<u8>) -> Result<Vec<u8>, String> {
    connection
        .request(&command)
        .map(Vec::from)
        .map_err(|error| error.to_string())
}

pub fn show_main_window(app: &tauri::AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

fn main() {
    let connection = Arc::new(Connection::default());

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            show_main_window(app)
        }))
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec![HIDDEN_ARG]),
        ))
        .manage(connection.clone())
        .invoke_handler(tauri::generate_handler![keyboard, via_request])
        .on_window_event(|window, event| {
            // Closing the window keeps the app running in the tray; Quit there exits.
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .setup(move |app| {
            tray::create(app.handle())?;
            let handle = app.handle().clone();
            device::watch(connection, move |info| {
                let _ = handle.emit("keyboard-changed", info);
            });
            if !std::env::args().any(|arg| arg == HIDDEN_ARG) {
                show_main_window(app.handle());
            }
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("failed to start the app");
}
