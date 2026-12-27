//! The tray icon that keeps the app reachable while its window is closed.

use std::sync::Arc;

use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, Wry};
use tauri_plugin_autostart::ManagerExt;

use crate::actions::Turn;
use crate::background::Background;
use crate::commands::{set_lights_off, set_paused, turn_awake};
use crate::lighting::Lights;

/// Menu items kept to show changes made elsewhere.
struct Items {
    pause: CheckMenuItem<Wry>,
    lights_off: CheckMenuItem<Wry>,
    awake: CheckMenuItem<Wry>,
}

pub fn create(app: &AppHandle) -> tauri::Result<()> {
    let paused = app.state::<Arc<Background>>().config().paused;
    let off = app.state::<Arc<Lights>>().is_off();
    let login = app.autolaunch().is_enabled().unwrap_or(false);
    let check =
        |id, text, checked| CheckMenuItem::with_id(app, id, text, true, checked, None::<&str>);
    let lights_off = check("lights-off", "Turn off RGB", off)?;
    let pause = check("pause", "Pause profiles and plugins", paused)?;
    let awake = check("awake", "Keep the computer awake", false)?;
    let autostart = check("autostart", "Start at login", login)?;
    let menu = Menu::with_items(
        app,
        &[
            &MenuItem::with_id(app, "open", "Open rust-via", true, None::<&str>)?,
            &lights_off,
            &pause,
            &awake,
            &autostart,
            &PredefinedMenuItem::separator(app)?,
            &MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?,
        ],
    )?;

    let mut tray = TrayIconBuilder::with_id("main")
        .tooltip("rust-via")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(move |app, event| match event.id.as_ref() {
            "open" => crate::show_main_window(app),
            "pause" => {
                let paused = !app.state::<Arc<Background>>().config().paused;
                // The Profiles tab says what is wrong, if anything is.
                let _ = set_paused(app, paused);
            }
            "lights-off" => {
                let off = !app.state::<Arc<Lights>>().is_off();
                if set_lights_off(app, off).is_err() {
                    show_lights_off(app, !off);
                }
            }
            // The item has changed by itself: put it back when that was wrong.
            "awake" if turn_awake(app, Turn::Flip).is_err() => show_awake(app, false),
            "autostart" => {
                let login = app.autolaunch();
                let enabled = login.is_enabled().unwrap_or(false);
                let _ = if enabled {
                    login.disable()
                } else {
                    login.enable()
                };
                // Show what actually happened, also when the change failed.
                let _ = autostart.set_checked(login.is_enabled().unwrap_or(enabled));
            }
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                crate::show_main_window(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    app.manage(Items {
        pause,
        lights_off,
        awake,
    });
    Ok(())
}

pub fn show_paused(app: &AppHandle, paused: bool) {
    if let Some(items) = app.try_state::<Items>() {
        let _ = items.pause.set_checked(paused);
    }
}

pub fn show_awake(app: &AppHandle, awake: bool) {
    if let Some(items) = app.try_state::<Items>() {
        let _ = items.awake.set_checked(awake);
    }
}

pub fn show_lights_off(app: &AppHandle, off: bool) {
    if let Some(items) = app.try_state::<Items>() {
        let _ = items.lights_off.set_checked(off);
    }
}
