//! The tray icon that keeps the app reachable while its window is closed.

use std::sync::Arc;

use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, Wry};
use tauri_plugin_autostart::ManagerExt;

use crate::background::Background;

/// The "Pause profiles" menu item, kept to show changes made elsewhere.
struct PauseItem(CheckMenuItem<Wry>);

pub fn create(app: &AppHandle) -> tauri::Result<()> {
    let paused = app.state::<Arc<Background>>().config().paused;
    let pause = CheckMenuItem::with_id(app, "pause", "Pause profiles", true, paused, None::<&str>)?;
    let autostart = CheckMenuItem::with_id(
        app,
        "autostart",
        "Start at login",
        true,
        app.autolaunch().is_enabled().unwrap_or(false),
        None::<&str>,
    )?;
    let menu = Menu::with_items(
        app,
        &[
            &MenuItem::with_id(app, "open", "Open rust-via", true, None::<&str>)?,
            &pause,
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
                if crate::set_paused(app, paused).is_err() {
                    show_paused(app, !paused);
                }
            }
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
    app.manage(PauseItem(pause));
    Ok(())
}

pub fn show_paused(app: &AppHandle, paused: bool) {
    if let Some(item) = app.try_state::<PauseItem>() {
        let _ = item.0.set_checked(paused);
    }
}
