//! What the UI can ask the core to do. Each command hands over to the part of the
//! core that does it, and errors reach the user as text.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use anyhow::anyhow;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow};
use tauri_plugin_autostart::ManagerExt;

use crate::actions::{Act, Move, Power, Switch, Turn};
use crate::background::{Background, Status};
use crate::check::{Checks, Line};
use crate::device::{Connection, DeviceInfo, Model, Refusal, keymap};
use crate::history::{Cause, History, Point};
use crate::label::{self, Labels, Now};
use crate::layers::{self, Layers};
use crate::lighting::{self, Lights, Quiet};
use crate::platform::{self, App, Awake, Display, Legends, SoundOutput};
use crate::plugins::{self, Beginning, Host, SCREEN_LIGHT};
use crate::profiles::{Config, Matter, Place, Whole};
use crate::screen::{self, ScreenLight};
use crate::text::Change;
use crate::typing::{Counts, TypingStats};
use crate::{lock, overlay, report, store, tray};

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

/// Sends one VIA command for the UI to the keyboard at `path` and returns its reply.
#[tauri::command(async)]
pub fn via_request(
    app: AppHandle,
    connection: State<Arc<Connection>>,
    path: String,
    model: Model,
    command: Vec<u8>,
) -> Answer<Vec<u8>> {
    let reply = match app.try_state::<Arc<Lights>>() {
        Some(lights) => lights.request(&connection, (&path, model), &command),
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
pub fn get_profiles(background: State<Arc<Background>>) -> Whole {
    background.whole()
}

/// With `finished`, it refuses to add anything that would not work. The UI waits for each one
/// before the next, and keeps what it hears is not active with the steps to undo.
#[tauri::command(async)]
pub fn save_profiles(
    background: State<Arc<Background>>,
    config: Whole,
    finished: bool,
) -> Answer<Vec<Place>> {
    answer(match finished {
        true => background.save_finished(config),
        false => background.save(config),
    })
}

/// What is unfinished or wrong in profiles that are being edited. Nothing is saved.
#[tauri::command(async)]
pub fn check_profiles(background: State<Arc<Background>>, config: Whole) -> Vec<Matter> {
    background.matters(&config)
}

#[tauri::command]
pub fn profiles_status(background: State<Arc<Background>>) -> Status {
    background.status_now()
}

#[tauri::command]
pub fn pause_profiles(app: AppHandle, paused: bool) -> Answer<()> {
    answer(set_paused(&app, paused))
}

/// Lets hotkeys work in this window for a moment longer, as in the app of a profile;
/// without one they rest at once. Tells whether they work.
#[tauri::command(async)]
pub fn try_hotkeys(
    background: State<Arc<Background>>,
    connection: State<Arc<Connection>>,
    profile: Option<String>,
) -> Answer<bool> {
    match profile {
        Some(name) => answer(background.try_hotkeys(&name, connection.info().is_some())),
        None => {
            background.stop_trying();
            Ok(false)
        }
    }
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

/// What the user's keyboard layouts are called.
#[tauri::command(async)]
pub fn keyboard_layouts() -> Answer<Vec<String>> {
    let names = |layouts: platform::Layouts| layouts.all.into_iter().map(|layout| layout.name);
    answer(platform::layouts().map(|layouts| names(layouts).collect()))
}

/// The apps there are to open. Reads them anew, which takes a moment.
#[tauri::command(async)]
pub fn installed_apps() -> Answer<Vec<App>> {
    answer(platform::installed_apps())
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

/// What the overlay's window shows. Not on the main thread, which the window may still
/// be waiting for.
#[tauri::command(async)]
pub fn overlay_view(app: AppHandle) -> Option<overlay::View> {
    overlay::shown(&app)
}

/// Whether a label says what a hotkey did.
#[tauri::command]
pub fn labels(labels: State<Arc<Labels>>) -> label::Status {
    labels.status()
}

#[tauri::command(async)]
pub fn turn_labels(labels: State<Arc<Labels>>, on: bool) -> Answer<()> {
    answer(labels.turn(on))
}

/// What the keys write with the computer's layout, unless the system does not tell.
#[tauri::command(async)]
pub fn key_legends() -> Option<Legends> {
    platform::legends()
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

/// Puts a plugin back as it was, or turns it off. See `Host::enable`.
#[tauri::command(async)]
pub fn enable_plugin(
    host: State<Arc<Host>>,
    id: String,
    enabled: bool,
    begun: Option<bool>,
) -> Answer<()> {
    answer(host.enable(&id, enabled, begun))
}

/// Turns a plugin on for the user. See `Host::turn`.
#[tauri::command(async)]
pub fn turn_on_plugin(host: State<Arc<Host>>, id: String) -> Answer<Beginning> {
    answer(host.turn(&id, Turn::On))
}

/// Has profiles follow the screen as the screen light does: only where nobody sees a difference,
/// unless `anyway`.
#[tauri::command(async)]
pub fn share_screen_light(
    background: State<Arc<Background>>,
    host: State<Arc<Host>>,
    anyway: bool,
) -> Answer<()> {
    answer(unite_screen_light(&background, &host, anyway))
}

/// The settings of the screen light.
pub fn screen_light(host: &Host) -> ScreenLight {
    let settings = host.settings(SCREEN_LIGHT).unwrap_or_default();
    serde_json::from_value(settings).unwrap_or_default()
}

pub fn unite_screen_light(
    background: &Background,
    host: &Host,
    anyway: bool,
) -> anyhow::Result<()> {
    let Config {
        screen, profiles, ..
    } = background.config();
    let Some(own) = screen.own_way() else {
        return Ok(());
    };
    if !anyway {
        let light = screen_light(host);
        let used = profiles.iter().any(|profile| profile.match_screen);
        let untouched = host.begun(SCREEN_LIGHT) == Some(false);
        let Some(both) = screen::unite(own, used, &light, untouched) else {
            return Ok(());
        };
        if both != light {
            host.configure(SCREEN_LIGHT, serde_json::to_value(both)?)?;
        }
    }
    background.share_screen_light()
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
    spare: Vec<u64>,
) -> Answer<()> {
    answer(history.keep(cause, &setup, &spare))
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

// The app itself

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct About {
    version: String,
    starts_at_login: bool,
}

#[tauri::command]
pub fn about(app: AppHandle) -> About {
    About {
        version: app.package_info().version.to_string(),
        starts_at_login: app.autolaunch().is_enabled().unwrap_or(false),
    }
}

#[tauri::command(async)]
pub fn start_at_login(app: AppHandle, on: bool) -> Answer<()> {
    answer(set_start_at_login(&app, on))
}

/// How each part of the app does, as far as that is known by now. `again` has all of them
/// looked at anew.
#[tauri::command(async)]
pub fn check_everything(checks: State<Arc<Checks>>, again: bool) -> Vec<Line> {
    if again {
        checks.start();
    }
    checks.lines()
}

/// What to pass on when something is wrong. It holds nothing private.
#[tauri::command(async)]
pub fn problem_report(app: AppHandle) -> String {
    report::write(&app)
}

/// Pages the app can open in the browser. The UI cannot name any others.
#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Page {
    /// Where VIA keeps the definitions of the keyboards it knows.
    Definitions,
}

#[tauri::command(async)]
pub fn open_page(page: Page) -> Answer<()> {
    let page = match page {
        Page::Definitions => "https://github.com/the-via/keyboards/tree/master/v3",
    };
    // Asked for in the window in front, which may start what it likes there.
    answer(platform::start(page, false))
}

/// How long the computer may have to wait for what the UI is still to save.
#[cfg(target_os = "linux")]
const LAST_MOMENT: Duration = Duration::from_secs(1);

/// What the UI holds that is not saved yet.
#[derive(Default)]
pub struct Unsaved {
    edits: AtomicBool,
    /// The UI was told to see to them, and has not heard it.
    asked: AtomicBool,
}

impl Unsaved {
    /// Whether to quit without asking: when nothing would be lost, or when the page
    /// hangs, so that it did not hear the question the last time.
    fn may_quit(&self) -> bool {
        !self.edits.load(Ordering::Relaxed) || self.asked.swap(true, Ordering::Relaxed)
    }

    /// Has the page save what it can, and waits for that, but not for an answer of the user.
    #[cfg(target_os = "linux")]
    fn save_soon(&self, ask: impl FnOnce()) {
        if self.may_quit() {
            return;
        }
        ask();
        let begun = std::time::Instant::now();
        while self.edits.load(Ordering::Relaxed) && begun.elapsed() < LAST_MOMENT {
            thread::sleep(Duration::from_millis(10));
        }
    }
}

#[tauri::command]
pub fn note_unsaved(state: State<Unsaved>, unsaved: bool) {
    state.edits.store(unsaved, Ordering::Relaxed);
}

/// The UI saves what it can now, and asks the user about the rest.
#[tauri::command]
pub fn quit_heard(state: State<Unsaved>) {
    state.asked.store(false, Ordering::Relaxed);
}

/// Quits, whatever is not saved.
#[tauri::command]
pub fn quit(app: AppHandle) {
    app.exit(0);
}

/// Quits, but has the UI see to edits first that would be lost.
pub fn ask_to_quit(app: &AppHandle) {
    if app.state::<Unsaved>().may_quit() {
        app.exit(0);
    } else {
        crate::show_main_window(app);
        let _ = app.emit("quit-asked", ());
    }
}

/// Quits because the system wants it, as at logout: nobody is there to be asked.
#[cfg(target_os = "linux")]
pub fn quit_soon(app: &AppHandle) {
    app.state::<Unsaved>()
        .save_soon(|| _ = app.emit("quit-asked", ()));
    app.exit(0);
}

/// Whether the window is open. It is not at first: see `show_main_window`.
#[derive(Default)]
pub struct Shown(AtomicBool);

#[tauri::command]
pub fn window_shown(state: State<Shown>) -> bool {
    state.0.load(Ordering::Relaxed)
}

/// Tells the page that its window opens or has closed, which it does not see by itself on
/// Windows. What is only there to be looked at rests meanwhile.
pub fn tell_shown(app: &AppHandle, shown: bool) {
    // First, for a page that begins to listen just after the event.
    app.state::<Shown>().0.store(shown, Ordering::Relaxed);
    let _ = app.emit("window-shown", shown);
}

/// Draws everything in the window larger or smaller: with 2, twice as large.
#[tauri::command]
pub fn zoom(window: WebviewWindow, factor: f64) -> Answer<()> {
    answer(window.set_zoom(factor).map_err(Into::into))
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

/// Has the app start at login or no longer, keeping the tray and the window in step.
pub fn set_start_at_login(app: &AppHandle, on: bool) -> anyhow::Result<()> {
    let login = app.autolaunch();
    let changed = if on { login.enable() } else { login.disable() };
    // Show what actually happened, also when the change failed.
    let now = login.is_enabled().unwrap_or(!on);
    tray::show_start_at_login(app, now);
    app.emit("start-at-login", now)?;
    Ok(changed?)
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
        Act::Toggle(Switch::Plugin(id), turn) => app.state::<Arc<Host>>().turn(&id, turn).map(drop),
        Act::Toggle(Switch::Microphone, turn) => platform::turn_microphone(turn),
        Act::Toggle(Switch::Awake, turn) => turn_awake(app, turn),
        Act::AppVolume(volume) => {
            let front = app.state::<Arc<Background>>().app_in_front()?;
            platform::set_app_volume(&front, volume)
        }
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

/// Consoles do not always tell.
fn layout_in_use() -> anyhow::Result<Option<Now>> {
    let layouts = platform::layouts()?;
    Ok(layouts.current().map(|name| Now::Layout(name.to_owned())))
}

/// PipeWire takes a moment to use another output.
const OUTPUT_SETTLES: Duration = Duration::from_millis(150);

/// How things are after an act, where nothing else shows it.
pub fn came_of(app: &AppHandle, act: &Act) -> anyhow::Result<Option<Now>> {
    let engine = || app.state::<Arc<Background>>().engine();
    Ok(match act {
        Act::Volume(_) => Some(Now::Volume(platform::loudness()?)),
        Act::AppVolume(_) => {
            let front = app.state::<Arc<Background>>().app_in_front()?;
            let now = platform::app_loudness(&front)?;
            Some(Now::App(front, now))
        }
        Act::Brightness(_) => platform::brightness_now().map(Now::Brightness),
        Act::Output(_) => {
            thread::sleep(OUTPUT_SETTLES);
            let mut outputs = platform::sound_outputs()?.into_iter();
            let used = outputs.find(|output| output.current);
            used.map(|output| Now::Output(output.name))
        }
        Act::Toggle(Switch::Microphone, _) => Some(Now::Microphone {
            muted: platform::microphone()?.muted,
        }),
        Act::Toggle(Switch::Rgb, _) => Some(Now::Lights(!app.state::<Arc<Lights>>().is_off())),
        Act::Toggle(Switch::Awake, _) => {
            Some(Now::Awake(lock(&app.state::<KeepAwake>().0).is_some()))
        }
        Act::Toggle(Switch::Plugin(id), _) => {
            let mut plugins = app.state::<Arc<Host>>().status().into_iter();
            let plugin = plugins.find(|plugin| plugin.manifest.id == *id);
            plugin.map(|plugin| Now::Plugin(plugin.manifest.name, plugin.enabled))
        }
        Act::System(Power::Sleep) => platform::sleep_is_screen_off().then_some(Now::ScreenOff),
        Act::OnTop(_) => platform::kept_on_top().map(Now::OnTop),
        // Which one is next nobody can tell beforehand.
        Act::Window(Move::Cycle(_)) => platform::placed().map(Now::Placed),
        Act::Scene(_) => Some(Now::Scene(lock(&engine()).scene().map(str::to_owned))),
        Act::Profile(_) => Some(Now::Profile(lock(&engine()).pinned().map(str::to_owned))),
        Act::Language(_) => layout_in_use()?,
        // What changed shows itself, but not the layout.
        Act::Text(change) => {
            let found_none = app.state::<Arc<Background>>().found_no_text();
            match (change, found_none) {
                (Change::Retype, true) => Some(Now::NoWord),
                (Change::Retype, false) => layout_in_use()?,
                (_, true) => Some(Now::NoText),
                (_, false) => None,
            }
        }
        // Whoever moves a window or opens an app sees that.
        _ => None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quit_works_even_when_the_page_hangs() {
        let unsaved = Unsaved::default();
        assert!(unsaved.may_quit(), "nothing to lose");
        unsaved.edits.store(true, Ordering::Relaxed);
        // The page asks each time, and the user cancels.
        for _ in 0..2 {
            assert!(!unsaved.may_quit());
            unsaved.asked.store(false, Ordering::Relaxed);
        }
        assert!(!unsaved.may_quit());
        assert!(unsaved.may_quit(), "nobody heard the question");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn has_the_page_save_before_the_computer_ends_the_app() {
        use std::time::Instant;
        let unsaved = Arc::new(Unsaved::default());
        unsaved.save_soon(|| panic!("there is nothing to save"));
        unsaved.edits.store(true, Ordering::Relaxed);
        let page = unsaved.clone();
        let begun = Instant::now();
        let mut saving = None;
        unsaved.save_soon(|| {
            saving = Some(thread::spawn(move || {
                thread::sleep(Duration::from_millis(50));
                page.edits.store(false, Ordering::Relaxed);
            }));
        });
        saving.expect("the page is asked").join().unwrap();
        let took = begun.elapsed();
        assert!(took >= Duration::from_millis(50) && took < LAST_MOMENT);

        // One that hangs, or asks the user, does not hold it up for long.
        let begun = Instant::now();
        let hangs = Unsaved::default();
        hangs.edits.store(true, Ordering::Relaxed);
        hangs.save_soon(|| ());
        assert!(begun.elapsed() >= LAST_MOMENT);
    }
}
