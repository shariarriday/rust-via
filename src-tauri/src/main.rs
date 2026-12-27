// Hide the console window of release builds on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod background;
mod color;
mod commands;
mod device;
mod engine;
mod keys;
mod lighting;
mod macros;
mod platform;
mod plugins;
mod profiles;
mod screen;
mod store;
mod tray;

use std::sync::{Arc, Mutex, MutexGuard};

use tauri::{AppHandle, Emitter, Manager, RunEvent, WindowEvent};

use background::Background;
use device::{Connection, Model};
use lighting::Lights;
use plugins::{Context, Host};

/// Launched at login: start in the tray instead of opening the window.
const HIDDEN_ARG: &str = "--hidden";
/// Run by Claude Code's status line and by task hooks, to report usage.
const USAGE_ARG: &str = "--usage";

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

/// Builds the core's parts and connects them. Each part knows only the ones it is given.
fn start(app: &AppHandle, connection: Arc<Connection>) -> anyhow::Result<()> {
    let path = |name| commands::settings_path(app, name);
    let (preferred, _) = store::load_or_default::<Option<Model>>(&path(commands::KEYBOARD_FILE)?);
    connection.prefer(preferred);
    let window = app.clone();
    device::watch(connection.clone(), move |active, present| {
        let _ = window.emit("keyboards-changed", present);
        let _ = window.emit("keyboard-changed", active);
    });

    let plugins = plugins::all(&path(commands::PLUGINS_FOLDER)?);
    let ids: Vec<String> = plugins.iter().map(|p| p.manifest().id).collect();
    let lights = Lights::start(path("lights.json")?, connection.clone(), ids);

    let presser = app.clone();
    let background = Background::start(
        app,
        path("profiles.json")?,
        connection,
        lights.clone(),
        move |switch| commands::toggle(&presser, switch),
    )?;
    let front = background.clone();
    let host = Host::start(plugins, path("plugins.json")?, lights.clone(), move || {
        let status = front.status();
        Context {
            app: status.app,
            paused: status.paused,
        }
    });

    app.manage(lights);
    app.manage(background);
    app.manage(host);
    tray::create(app)?;
    Ok(())
}

fn main() {
    // Status lines and hooks run without a window or single-instance activation.
    let mut args = std::env::args().skip(1);
    if args.next().as_deref() == Some(USAGE_ARG) {
        let mut next = || args.next().unwrap_or_default();
        if let Err(error) = plugins::usage::bridge(&next(), &next()) {
            eprintln!("{error}");
            std::process::exit(1);
        }
        return;
    }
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
            commands::keyboard,
            commands::keyboards,
            commands::choose_keyboard,
            commands::via_request,
            commands::get_profiles,
            commands::save_profiles,
            commands::profiles_status,
            commands::pause_profiles,
            commands::screen_displays,
            commands::lights_status,
            commands::turn_lights_off,
            commands::plugins,
            commands::configure_plugin,
            commands::enable_plugin,
            commands::order_plugins,
            commands::plugins_folder,
        ])
        .on_window_event(|window, event| {
            // Closing the window keeps the app running in the tray; Quit there exits.
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .setup(move |app| {
            start(app.handle(), connection)?;
            if !std::env::args().any(|arg| arg == HIDDEN_ARG) {
                show_main_window(app.handle());
            }
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("failed to start the app");

    app.run(move |app, event| {
        if let RunEvent::Exit = event {
            app.state::<Arc<Lights>>().stop(&for_exit);
        }
    });
}
