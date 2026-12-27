//! What the UI can ask the core to do. Each command hands over to the part of the
//! core that does it, and errors reach the user as text.

use std::path::PathBuf;
use std::sync::Arc;

use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::background::{Background, Status};
use crate::device::{Connection, DeviceInfo, Model, Via};
use crate::lighting::{self, Lights};
use crate::platform::{self, Display};
use crate::plugins::{self, Host};
use crate::profiles::{Config, Switch};
use crate::{store, tray};

type Answer<T> = Result<T, String>;

fn answer<T>(result: anyhow::Result<T>) -> Answer<T> {
    result.map_err(|error| format!("{error:#}"))
}

/// A file or folder in the app's settings folder.
pub fn settings_path(app: &AppHandle, name: &str) -> anyhow::Result<PathBuf> {
    Ok(app.path().app_config_dir()?.join(name))
}

// Keyboards

/// The keyboard the app is connected to, if any.
#[tauri::command]
pub fn keyboard(connection: State<Arc<Connection>>) -> Option<DeviceInfo> {
    connection.info()
}

/// Every VIA keyboard that is plugged in.
#[tauri::command]
pub fn keyboards(connection: State<Arc<Connection>>) -> Vec<DeviceInfo> {
    connection.present()
}

/// Chooses the keyboard to use, now and whenever several are plugged in.
#[tauri::command(async)]
pub fn choose_keyboard(app: AppHandle, model: Model) -> Answer<()> {
    answer(settings_path(&app, KEYBOARD_FILE).and_then(|path| store::save(&path, &Some(model))))?;
    app.state::<Arc<Connection>>().prefer(Some(model));
    Ok(())
}

pub const KEYBOARD_FILE: &str = "keyboard.json";

/// Sends one VIA command for the UI and returns the keyboard's reply.
#[tauri::command(async)]
pub fn via_request(connection: State<Arc<Connection>>, command: Vec<u8>) -> Answer<Vec<u8>> {
    connection
        .request(&command)
        .map(Vec::from)
        .map_err(|error| error.to_string())
}

// Profiles

#[tauri::command]
pub fn get_profiles(background: State<Arc<Background>>) -> Config {
    background.config()
}

#[tauri::command]
pub fn save_profiles(background: State<Arc<Background>>, config: Config) -> Answer<()> {
    answer(background.save(config))
}

#[tauri::command]
pub fn profiles_status(background: State<Arc<Background>>) -> Status {
    background.status()
}

#[tauri::command]
pub fn pause_profiles(app: AppHandle, paused: bool) -> Answer<()> {
    answer(set_paused(&app, paused))
}

/// The displays the lights can follow, the primary one first.
#[tauri::command(async)]
pub fn screen_displays() -> Answer<Vec<Display>> {
    answer(platform::displays())
}

// Lights and plugins

#[tauri::command]
pub fn lights_status(lights: State<Arc<Lights>>) -> lighting::Status {
    lights.status()
}

#[tauri::command(async)]
pub fn turn_lights_off(app: AppHandle, off: bool) -> Answer<()> {
    answer(set_lights_off(&app, off))
}

#[tauri::command(async)]
pub fn plugins(host: State<Arc<Host>>) -> Vec<plugins::Status> {
    host.status()
}

#[tauri::command(async)]
pub fn configure_plugin(host: State<Arc<Host>>, id: String, settings: Value) -> Answer<()> {
    answer(host.configure(&id, settings))
}

#[tauri::command(async)]
pub fn enable_plugin(host: State<Arc<Host>>, id: String, enabled: bool) -> Answer<()> {
    answer(host.enable(&id, enabled))
}

/// Puts the plugins in this order: the first with something to show gets the lights.
#[tauri::command(async)]
pub fn order_plugins(host: State<Arc<Host>>, ids: Vec<String>) -> Answer<()> {
    answer(host.reorder(&ids))
}

/// Where the user puts plugins of their own.
#[tauri::command]
pub fn plugins_folder(app: AppHandle) -> Answer<PathBuf> {
    answer(settings_path(&app, PLUGINS_FOLDER))
}

pub const PLUGINS_FOLDER: &str = "plugins";

// Things that can also be done from the tray or with a key

/// Pauses or resumes everything done in the background, keeping the tray in step.
pub fn set_paused(app: &AppHandle, paused: bool) -> anyhow::Result<()> {
    app.state::<Arc<Background>>().set_paused(paused)?;
    tray::show_paused(app, paused);
    Ok(())
}

/// Turns every light off or back on, keeping the tray and the window in step.
pub fn set_lights_off(app: &AppHandle, off: bool) -> anyhow::Result<()> {
    app.state::<Arc<Lights>>().set_off(off)?;
    tray::show_lights_off(app, off);
    app.emit("lights-off", off)?;
    Ok(())
}

/// Carries out a key bound to a feature of the app.
pub fn toggle(app: &AppHandle, switch: Switch) {
    let result = match &switch {
        Switch::Rgb => set_lights_off(app, !app.state::<Arc<Lights>>().is_off()),
        Switch::Plugin(id) => app.state::<Arc<Host>>().toggle(id),
    };
    if let Err(error) = result {
        eprintln!("could not switch {switch:?}: {error:#}");
    }
}
