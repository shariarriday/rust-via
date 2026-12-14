// Hide the console window of release builds on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod background;
mod device;
mod engine;
mod keys;
mod lighting;
mod macros;
mod platform;
mod profiles;
mod tray;

use std::sync::{Arc, Mutex, MutexGuard};

use tauri::{AppHandle, Emitter, Manager, RunEvent, State, WindowEvent};

use background::{Background, Status};
use device::{Connection, DeviceInfo, Via};
use profiles::Config;

/// Launched at login: start in the tray instead of opening the window.
const HIDDEN_ARG: &str = "--hidden";

type Answer<T> = Result<T, String>;

/// The keyboard the app is connected to, if any.
#[tauri::command]
fn keyboard(connection: State<Arc<Connection>>) -> Option<DeviceInfo> {
    connection.info()
}

/// Sends one VIA command for the UI and returns the keyboard's reply.
#[tauri::command(async)]
fn via_request(connection: State<Arc<Connection>>, command: Vec<u8>) -> Answer<Vec<u8>> {
    connection
        .request(&command)
        .map(Vec::from)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn get_profiles(background: State<Arc<Background>>) -> Config {
    background.config()
}

#[tauri::command]
fn save_profiles(background: State<Arc<Background>>, config: Config) -> Answer<()> {
    background.save(config).map_err(|e| format!("{e:#}"))
}

#[tauri::command]
fn profiles_status(background: State<Arc<Background>>) -> Status {
    background.status()
}

#[tauri::command]
fn pause_profiles(app: AppHandle, paused: bool) -> Answer<()> {
    set_paused(&app, paused).map_err(|e| format!("{e:#}"))
}

/// Pauses or resumes profiles, keeping the tray menu in step.
pub fn set_paused(app: &AppHandle, paused: bool) -> anyhow::Result<()> {
    app.state::<Arc<Background>>().set_paused(paused)?;
    tray::show_paused(app, paused);
    Ok(())
}

pub fn show_main_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

/// Locks a mutex, carrying on after a panic elsewhere: no state here can be left half-changed.
pub fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn main() {
    let connection = Arc::new(Connection::default());
    let for_exit = connection.clone();

    let app = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            show_main_window(app)
        }))
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec![HIDDEN_ARG]),
        ))
        .manage(connection.clone())
        .invoke_handler(tauri::generate_handler![
            keyboard,
            via_request,
            get_profiles,
            save_profiles,
            profiles_status,
            pause_profiles
        ])
        .on_window_event(|window, event| {
            // Closing the window keeps the app running in the tray; Quit there exits.
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .setup(move |app| {
            let handle = app.handle().clone();
            device::watch(connection.clone(), move |info| {
                let _ = handle.emit("keyboard-changed", info);
            });
            app.manage(Background::start(app.handle(), connection)?);
            tray::create(app.handle())?;
            if !std::env::args().any(|arg| arg == HIDDEN_ARG) {
                show_main_window(app.handle());
            }
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("failed to start the app");

    app.run(move |app, event| {
        if let RunEvent::Exit = event {
            app.state::<Arc<Background>>().restore_lighting(&for_exit);
        }
    });
}
