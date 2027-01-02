// Hide the console window of release builds on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod actions;
mod background;
mod check;
mod color;
mod commands;
mod device;
mod engine;
mod history;
mod keys;
mod label;
mod last_word;
mod layers;
mod lighting;
mod listening;
mod macros;
mod overlay;
mod paste;
mod platform;
mod plugins;
mod profiles;
mod profiles_file;
mod report;
mod retype;
mod rules;
mod screen;
mod snippets;
mod store;
mod talk;
mod text;
mod titles;
mod tray;
mod trial;
mod typing;
mod worker;

use std::sync::{Arc, Mutex, MutexGuard};

use tauri::{AppHandle, Emitter, Manager, RunEvent, WindowEvent};

use background::{Background, Shared};
use check::Checks;
use device::{Connection, Model};
use history::History;
use label::Labels;
use layers::Layers;
use lighting::Lights;
use listening::Listening;
use plugins::{Context, Host};
use screen::Displays;
use typing::TypingStats;

const MAIN_WINDOW: &str = "main";
/// Launched at login: start in the tray instead of opening the window.
const HIDDEN_ARG: &str = "--hidden";
/// Run by Claude Code's status line and by task hooks, to report usage.
const USAGE_ARG: &str = "--usage";
/// Run by any script, to flash the lights.
const SIGNAL_ARG: &str = "--signal";
/// Run by any script, to have the running app do what a hotkey can.
const DO_ARG: &str = "--do";

pub fn show_main_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(MAIN_WINDOW) {
        // First, so that the page is at it while the window appears.
        commands::tell_shown(app, true);
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

fn main_window_in_front(app: &AppHandle) -> bool {
    let window = app.get_webview_window(MAIN_WINDOW);
    window.is_some_and(|window| window.is_focused().unwrap_or(false))
}

/// Locks a mutex, carrying on after a panic elsewhere: no state here can be left half-changed.
pub fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Builds the core's parts and connects them. Each part knows only the ones it is given.
fn start(app: &AppHandle, connection: Arc<Connection>) -> anyhow::Result<()> {
    // First of all, as a hotkey may ask for it at once.
    app.manage(overlay::Overlay::default());
    let path = |name| commands::settings_path(app, name);
    let (preferred, _) = store::load_or_default::<Option<Model>>(&path(commands::KEYBOARD_FILE)?);
    connection.prefer(preferred);
    // Before any keyboard is found: whatever changes its lighting goes through them.
    let lights = Lights::start(path("lights.json")?, connection.clone());
    app.manage(lights.clone());
    let window = app.clone();
    device::watch(connection.clone(), move |seen| {
        let _ = window.emit("keyboards-changed", seen.present);
        let _ = window.emit("keyboard-refused", seen.refusal);
        let _ = window.emit("keyboard-changed", seen.active);
    });

    let (looker, screen) = (app.clone(), app.clone());
    let labels = Labels::start(
        path("label.json")?,
        platform::on_wayland(),
        move |act| commands::came_of(&looker, act).ok().flatten(),
        move |label| overlay::show_label(&screen, label),
    );
    app.manage(labels.clone());

    let (listening, displays) = (Listening::default(), Displays::default());
    let for_layers = connection.clone();
    let presser = app.clone();
    let background = Background::start(
        app,
        path("profiles.json")?,
        connection,
        lights.clone(),
        Shared {
            listening: listening.clone(),
            displays: displays.clone(),
        },
        move |act| commands::act(&presser, act),
        move |told| labels.tell(told),
    );
    let (front, seen) = (background.clone(), lights.clone());
    let host = Host::start(
        plugins::all(),
        path("plugins")?,
        path("plugins.json")?,
        lights,
        move || {
            let status = front.status();
            Context {
                app: status.app,
                paused: status.paused,
                dark: !seen.visible(),
                listening: listening.clone(),
                displays: displays.clone(),
            }
        },
    );
    let light = host.clone();
    background.follow_screen_as(move || commands::screen_light(&light).how);
    // Where it cannot be saved, each keeps following the screen in its own way.
    let _ = commands::unite_screen_light(&background, &host, false);

    let (front, window, screen) = (background.clone(), app.clone(), app.clone());
    app.manage(Layers::start(
        path("layers.json")?,
        for_layers,
        // Wayland does not always tell which app is in front, but the window knows.
        move || front.status_now().resting || main_window_in_front(&window),
        move |layer| overlay::show_layer(&screen, layer),
    ));
    app.manage(TypingStats::start(
        path("typing.json")?,
        background.engine(),
    ));
    app.manage(commands::KeepAwake::default());
    app.manage(History::new(path("history")?));
    app.manage(background);
    app.manage(host);
    app.manage(Checks::new(check::all(app)));
    tray::create(app)?;
    Ok(())
}

/// Leaves word for the running app, when started for that by a script. This needs
/// neither a window nor the app to run.
fn leave_word() -> Option<anyhow::Result<()>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let word = |i: usize| args.get(i).map_or("", String::as_str);
    match word(0) {
        USAGE_ARG => Some(plugins::usage::bridge(word(1), word(2))),
        SIGNAL_ARG => Some(plugins::signals::send(&args[1..])),
        // Starting the app again hands the words to the one that runs: see `main`.
        DO_ARG => background::parse_action(&args[1..]).err().map(Err),
        _ => None,
    }
}

fn main() {
    if let Some(result) = leave_word() {
        if let Err(error) = result {
            eprintln!("{error:#}");
            std::process::exit(1);
        }
        return;
    }
    let connection = Arc::new(Connection::default());
    let for_exit = connection.clone();

    let app = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(
            |app, args, _cwd| match args.iter().position(|arg| arg == DO_ARG) {
                Some(at) => {
                    // Not there yet while the app starts.
                    if let Some(background) = app.try_state::<Arc<Background>>() {
                        background.act_for_script(&args[at + 1..]);
                    }
                }
                None => show_main_window(app),
            },
        ))
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec![HIDDEN_ARG]),
        ))
        // Otherwise tao asks Windows for the keys as raw input, and a program that does so hears
        // nothing from its own keyboard hook while its window has the keys.
        .device_event_filter(tauri::DeviceEventFilter::Always)
        .manage(connection.clone())
        .manage(commands::Unsaved::default())
        .manage(commands::Shown::default())
        .invoke_handler(tauri::generate_handler![
            commands::keyboard,
            commands::keyboards,
            commands::refused_keyboard,
            commands::choose_keyboard,
            commands::via_request,
            commands::get_profiles,
            commands::save_profiles,
            commands::check_profiles,
            commands::profiles_status,
            commands::pause_profiles,
            commands::try_hotkeys,
            commands::dismiss_profiles_notice,
            commands::stay_with_profile,
            commands::end_scene,
            commands::screen_displays,
            commands::lights_status,
            commands::key_legends,
            commands::typing_stats,
            commands::enable_typing_stats,
            commands::clear_typing_stats,
            commands::fix_double_presses,
            commands::sound_outputs,
            commands::keyboard_layouts,
            commands::installed_apps,
            commands::layer_overlay,
            commands::configure_layer_overlay,
            commands::overlay_view,
            commands::labels,
            commands::turn_labels,
            commands::quiet_lights,
            commands::configure_quiet_lights,
            commands::turn_lights_off,
            commands::plugins,
            commands::configure_plugin,
            commands::enable_plugin,
            commands::turn_on_plugin,
            commands::share_screen_light,
            commands::order_plugins,
            commands::plugins_folder,
            commands::send_signal,
            commands::show_plugin,
            commands::keep_restore_point,
            commands::restore_points,
            commands::read_restore_point,
            commands::about,
            commands::start_at_login,
            commands::check_everything,
            commands::problem_report,
            commands::open_page,
            commands::window_shown,
            commands::zoom,
            commands::note_unsaved,
            commands::quit_heard,
            commands::quit,
        ])
        .on_window_event(|window, event| {
            let leaves = matches!(
                event,
                WindowEvent::CloseRequested { .. } | WindowEvent::Focused(false)
            );
            // Not there yet while the app starts.
            if leaves && let Some(background) = window.try_state::<Arc<Background>>() {
                background.stop_trying();
            }
            // Closing the window keeps the app running in the tray; Quit there exits.
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
                if window.label() == MAIN_WINDOW {
                    commands::tell_shown(window.app_handle(), false);
                }
            }
        })
        .setup(move |app| {
            if std::env::args().any(|arg| arg == DO_ARG) {
                eprintln!("rust-via is not running");
                std::process::exit(1);
            }
            start(app.handle(), connection)?;
            #[cfg(target_os = "linux")]
            {
                // As with Quit in the tray, so the keyboard's own lighting is put back.
                let app = app.handle().clone();
                if let Err(error) = platform::on_ending(move || commands::quit_soon(&app)) {
                    eprintln!("{error:#}");
                }
            }
            if !std::env::args().any(|arg| arg == HIDDEN_ARG) {
                show_main_window(app.handle());
            }
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("failed to start the app");

    app.run(move |app, event| {
        if let RunEvent::Exit = event {
            app.state::<Arc<Background>>().let_go_of_microphone();
            app.state::<Arc<Lights>>().stop(&for_exit);
            app.state::<Arc<Background>>().give_back_clipboard();
            let _ = app.state::<Arc<TypingStats>>().save();
        }
    });
}

#[cfg(test)]
mod tests {
    #[test]
    fn no_key_loads_the_page_anew() {
        // That would lose keyboard macros that are not saved, and the steps to undo.
        let config = include_str!("../tauri.conf.json");
        let config: tauri::Config = serde_json::from_str(config).unwrap();
        let mut windows = config.app.windows.iter();
        assert!(windows.all(|window| !window.browser_accelerator_keys));
    }
}
