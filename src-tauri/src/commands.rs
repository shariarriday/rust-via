//! What the UI can ask the core to do. Each command hands over to the part of the
//! core that does it, and errors reach the user as text.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use anyhow::anyhow;
use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::actions::{Act, Switch, Turn};
use crate::background::{Background, Status};
use crate::device::{Connection, DeviceInfo, Model, Refusal, keymap};
use crate::history::{Cause, History, Point};
use crate::layers::{self, Layers};
use crate::lighting::{self, Lights, Quiet};
use crate::platform::{self, Awake, Display, SoundOutput};
use crate::plugins::{self, Host};
use crate::profiles::Config;
use crate::typing::{Counts, TypingStats};
use crate::{lock, overlay, store, tray};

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

/// Why no keyboard is in use, although one may be plugged in.
#[tauri::command]
pub fn refused_keyboard(connection: State<Arc<Connection>>) -> Option<Refusal> {
    connection.refusal()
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
pub fn via_request(
    app: AppHandle,
    connection: State<Arc<Connection>>,
    command: Vec<u8>,
) -> Answer<Vec<u8>> {
    let reply = match app.try_state::<Arc<Lights>>() {
        Some(lights) => lights.request(&connection, &command),
        None => Err(anyhow!("the app is still starting")),
    };
    // Not there yet while the app starts.
    if keymap::changes(&command)
        && let Some(layers) = app.try_state::<Arc<Layers>>()
    {
        layers.keymap_changed();
    }
    reply.map(Vec::from).map_err(|error| error.to_string())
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

/// The user has read that their profiles were set aside.
#[tauri::command]
pub fn dismiss_profiles_notice(background: State<Arc<Background>>) {
    background.dismiss_notice();
}

/// Stays with a profile, whatever app is in front; without one, follows apps again.
#[tauri::command]
pub fn stay_with_profile(background: State<Arc<Background>>, name: Option<String>) {
    background.stay_with(name);
}

/// The displays the lights can follow, the primary one first.
#[tauri::command(async)]
pub fn screen_displays() -> Answer<Vec<Display>> {
    answer(platform::displays())
}

/// Goes back to the profile's lighting.
#[tauri::command(async)]
pub fn end_scene(background: State<Arc<Background>>) {
    lock(&background.engine()).show_scene(None);
}

/// The devices that can play sound.
#[tauri::command(async)]
pub fn sound_outputs() -> Answer<Vec<SoundOutput>> {
    answer(platform::sound_outputs())
}

// Layers on the screen

/// Whether the layers of the connected keyboard show while their key is held.
#[tauri::command]
pub fn layer_overlay(
    layers: State<Arc<Layers>>,
    connection: State<Arc<Connection>>,
) -> layers::Status {
    layers.status(connection.info().map(|info| info.model()))
}

#[tauri::command(async)]
pub fn configure_layer_overlay(
    layers: State<Arc<Layers>>,
    settings: layers::Settings,
) -> Answer<()> {
    answer(layers.configure(settings))
}

/// The layer in the overlay's window, or nothing while it shows hotkeys. Not on the
/// main thread, which the window may still be waiting for.
#[tauri::command(async)]
pub fn shown_layer(app: AppHandle) -> Option<overlay::Layer> {
    overlay::shown_layer(&app)
}

// Typing statistics

#[tauri::command]
pub fn typing_stats(stats: State<Arc<TypingStats>>) -> Counts {
    stats.counts()
}

#[tauri::command(async)]
pub fn enable_typing_stats(stats: State<Arc<TypingStats>>, enabled: bool) -> Answer<()> {
    answer(stats.enable(enabled))
}

/// Keeps second presses of keys that fire twice from the apps.
#[tauri::command(async)]
pub fn fix_double_presses(stats: State<Arc<TypingStats>>, fix: bool) -> Answer<()> {
    answer(stats.fix(fix))
}

#[tauri::command(async)]
pub fn clear_typing_stats(stats: State<Arc<TypingStats>>) -> Answer<()> {
    answer(stats.clear())
}

// Lights and plugins

#[tauri::command]
pub fn lights_status(lights: State<Arc<Lights>>) -> lighting::Status {
    lights.status()
}

/// When the lights go out or dim by themselves.
#[tauri::command]
pub fn quiet_lights(lights: State<Arc<Lights>>) -> Quiet {
    lights.quiet()
}

#[tauri::command(async)]
pub fn configure_quiet_lights(lights: State<Arc<Lights>>, quiet: Quiet) -> Answer<()> {
    answer(lights.configure_quiet(quiet))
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
pub fn plugins_folder(host: State<Arc<Host>>) -> plugins::Folder {
    host.folder()
}

/// Flashes the lights, as `rust-via --signal` does.
#[tauri::command(async)]
pub fn send_signal(words: Vec<String>) -> Answer<()> {
    answer(plugins::signals::send(&words))
}

/// Lets a plugin show for a few seconds although this app's window is in front. Tells
/// whether it has anything to show now.
#[tauri::command(async)]
pub fn show_plugin(lights: State<Arc<Lights>>, id: String) -> bool {
    lights.try_out(&id)
}

// Restore points

/// Keeps a dated copy of the whole setup, unless nothing changed since the last one.
#[tauri::command(async)]
pub fn keep_restore_point(
    history: State<History>,
    cause: Cause,
    setup: Value,
    spare: Option<u64>,
) -> Answer<()> {
    answer(history.keep(cause, &setup, spare))
}

/// The copies, the latest first.
#[tauri::command(async)]
pub fn restore_points(history: State<History>) -> Answer<Vec<Point>> {
    answer(history.list())
}

/// What a copy holds.
#[tauri::command(async)]
pub fn read_restore_point(history: State<History>, id: u64) -> Answer<Value> {
    answer(history.read(id))
}

// Things that can also be done from the tray or with a key

/// Pauses or resumes everything done in the background, keeping the tray in step.
pub fn set_paused(app: &AppHandle, paused: bool) -> anyhow::Result<()> {
    let background = app.state::<Arc<Background>>();
    let saved = background.set_paused(paused);
    // It counts even when it cannot be saved.
    tray::show_paused(app, background.config().paused);
    saved
}

/// Turns every light off or back on, keeping the tray and the window in step.
pub fn set_lights_off(app: &AppHandle, off: bool) -> anyhow::Result<()> {
    app.state::<Arc<Lights>>().set_off(off)?;
    tray::show_lights_off(app, off);
    app.emit("lights-off", off)?;
    Ok(())
}

/// Keeps the computer awake for as long as it holds something.
#[derive(Default)]
pub struct KeepAwake(Mutex<Option<Awake>>);

/// Keeps the computer awake or lets it sleep again, keeping the tray in step.
pub fn turn_awake(app: &AppHandle, turn: Turn) -> anyhow::Result<()> {
    let state = app.state::<KeepAwake>();
    let mut awake = lock(&state.0);
    *awake = match (turn.after(awake.is_some()), awake.take()) {
        (false, _) => None,
        (true, None) => Some(Awake::start()?),
        (true, held) => held,
    };
    tray::show_awake(app, awake.is_some());
    Ok(())
}

/// Does what a hotkey asks of this app.
pub fn act(app: &AppHandle, act: Act) -> anyhow::Result<()> {
    match act {
        Act::Toggle(Switch::Rgb, turn) => {
            let on = !app.state::<Arc<Lights>>().is_off();
            set_lights_off(app, !turn.after(on))
        }
        Act::Toggle(Switch::Plugin(id), turn) => app.state::<Arc<Host>>().turn(&id, turn),
        Act::Toggle(Switch::Microphone, turn) => platform::turn_microphone(turn),
        Act::Toggle(Switch::Awake, turn) => turn_awake(app, turn),
        Act::Scene(wish) => {
            app.state::<Arc<Background>>().show_scene(&wish);
            Ok(())
        }
        Act::Profile(wish) => {
            app.state::<Arc<Background>>().switch_to(&wish);
            Ok(())
        }
        Act::Overlay(shown) => overlay::show_hotkeys(app, shown),
        _ => Ok(()),
    }
}
