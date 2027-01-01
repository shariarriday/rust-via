//! The hotkeys of the app in front, or a layer of the keyboard, on a picture of the
//! keyboard while a key is held; or for a moment, a word about what a hotkey did. A
//! window of its own that never takes part: it lets clicks through and does not become
//! the window in front, which would change the profile.

use std::sync::Mutex;

use anyhow::Result;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, WebviewUrl, WebviewWindow};
use tauri::{LogicalSize, WebviewWindowBuilder};

use crate::label::Label;
use crate::{lock, platform};

pub const LABEL: &str = "overlay";
const PAGE: &str = "overlay.html";
const SIZE: LogicalSize<f64> = LogicalSize::new(1080.0, 560.0);
/// How much of the display is left below it.
const BELOW: f64 = 0.08;

/// A layer to show, and those that show through where it has nothing, the topmost first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Layer {
    pub layer: u8,
    pub below: Vec<u8>,
}

/// What the window shows, as its page hears it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "show", rename_all = "lowercase")]
pub enum View {
    Hotkeys,
    Layer(Layer),
    Label(Label),
}

/// What is on the screen, and what should be.
#[derive(Debug, Default)]
struct State {
    /// The key that shows the hotkeys is held.
    hotkeys: bool,
    /// The key of a layer is held.
    layer: Option<Layer>,
    label: Option<Label>,
    shown: Option<View>,
}

impl State {
    /// The hotkeys go first: their key is pressed for nothing else, and it may well
    /// be on a layer itself. Whoever holds a key wants to see that, and no label.
    fn wanted(&self) -> Option<View> {
        if self.hotkeys {
            return Some(View::Hotkeys);
        }
        let layer = self.layer.clone().map(View::Layer);
        layer.or_else(|| self.label.clone().map(View::Label))
    }
}

#[derive(Default)]
pub struct Overlay(Mutex<State>);

/// Shows the hotkeys, or hides them again. Call it from a thread of its own:
/// the first time it waits for the window.
pub fn show_hotkeys(app: &AppHandle, shown: bool) -> Result<()> {
    update(app, |state| state.hotkeys = shown)
}

/// Shows a layer, or hides it again. Call it from a thread of its own, too.
pub fn show_layer(app: &AppHandle, layer: Option<Layer>) -> Result<()> {
    update(app, |state| state.layer = layer)
}

/// Shows a label, or takes it off again. Call it from a thread of its own, too.
pub fn show_label(app: &AppHandle, label: Option<Label>) -> Result<()> {
    update(app, |state| state.label = label)
}

/// What is on the screen, for the page, which may load only after the window was
/// told to show. This waits for the window, so never call it from the main thread.
pub fn shown(app: &AppHandle) -> Option<View> {
    lock(&app.state::<Overlay>().0).shown.clone()
}

fn update(app: &AppHandle, change: impl FnOnce(&mut State)) -> Result<()> {
    let overlay = app.state::<Overlay>();
    let mut state = lock(&overlay.0);
    change(&mut state);
    let wanted = state.wanted();
    if wanted == state.shown {
        return Ok(());
    }
    // Even if it fails halfway, so that it is hidden again later.
    state.shown = wanted.clone();
    show(app, wanted.as_ref())
}

fn show(app: &AppHandle, view: Option<&View>) -> Result<()> {
    let window = app.get_webview_window(LABEL);
    // Also when it goes away, so that it does not come back with what was there before.
    app.emit_to(LABEL, "overlay-shown", view)?;
    if view.is_none() {
        return Ok(window.map_or(Ok(()), |window| window.hide())?);
    }
    let window = window.map_or_else(|| build(app), Ok)?;
    place(app, &window)?;
    window.show()?;
    // A window that the user keeps on top may have come above it since, and showing it again
    // does not change that.
    platform::bring_up(&window)?;
    // Not sooner: on Linux there is no window to set this for before it shows.
    window.set_ignore_cursor_events(true)?;
    Ok(())
}

fn build(app: &AppHandle) -> Result<WebviewWindow> {
    let window = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App(PAGE.into()))
        .title("rust-via hotkeys")
        .inner_size(SIZE.width, SIZE.height)
        .visible(false)
        .focused(false)
        .focusable(false)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .resizable(false)
        .skip_taskbar(true)
        .always_on_top(true)
        .build()?;
    Ok(window)
}

/// Near the bottom of the display the mouse is on.
fn place(app: &AppHandle, window: &WebviewWindow) -> Result<()> {
    let mouse = app.cursor_position()?;
    let Some(display) = app.monitor_from_point(mouse.x, mouse.y)? else {
        return Ok(());
    };
    let size = SIZE.to_physical::<f64>(display.scale_factor());
    let (corner, whole) = (display.position(), display.size());
    let (width, height) = (f64::from(whole.width), f64::from(whole.height));
    let place = PhysicalPosition::new(
        f64::from(corner.x) + (width - size.width) / 2.0,
        f64::from(corner.y) + height * (1.0 - BELOW) - size.height,
    )
    .cast::<i32>();
    // Moving it draws it anew, which could flicker while a label counts.
    if window.outer_position().ok() != Some(place) {
        window.set_position(place)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn shows_the_hotkeys_over_a_layer_over_a_label() {
        let layer = Layer {
            layer: 1,
            below: vec![0],
        };
        let label = Label {
            text: "Volume 40%".into(),
            failed: false,
        };
        let mut state = State::default();
        assert_eq!(state.wanted(), None);
        state.label = Some(label.clone());
        assert_eq!(state.wanted(), Some(View::Label(label.clone())));
        state.layer = Some(layer.clone());
        assert_eq!(state.wanted(), Some(View::Layer(layer.clone())));
        // Their key is on that layer.
        state.hotkeys = true;
        assert_eq!(state.wanted(), Some(View::Hotkeys));
        state.hotkeys = false;
        assert_eq!(state.wanted(), Some(View::Layer(layer)), "still held");
        state.layer = None;
        assert_eq!(state.wanted(), Some(View::Label(label)), "not over yet");
    }

    #[test]
    fn tells_the_page_what_to_show() {
        let json = |view: View| serde_json::to_value(view).unwrap();
        assert_eq!(json(View::Hotkeys), json!({ "show": "hotkeys" }));
        let below = vec![0];
        assert_eq!(
            json(View::Layer(Layer { layer: 1, below })),
            json!({ "show": "layer", "layer": 1, "below": [0] })
        );
        let text = "Volume 40%".into();
        assert_eq!(
            json(View::Label(Label {
                text,
                failed: false
            })),
            json!({ "show": "label", "text": "Volume 40%", "failed": false })
        );
    }
}
