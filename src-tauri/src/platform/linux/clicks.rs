//! Tells whether the mouse was clicked, which may have moved the cursor.

use anyhow::{Result, ensure};
use x11rb::connection::Connection as _;
use x11rb::protocol::Event;
use x11rb::protocol::xinput::{ConnectionExt as _, Device, EventMask, XIEventMask};
use x11rb::rust_connection::RustConnection;

use super::on_wayland;
use super::screen::x11;

/// X11 tells every program about each click, whatever it was on.
pub struct Clicks(Option<RustConnection>);

impl Clicks {
    pub fn new() -> Self {
        Self(listen().ok())
    }

    /// Whether there was one since the last call. When nobody can tell, there may have been.
    pub fn any(&self) -> bool {
        // Wayland tells nothing, but there no word is typed again.
        if on_wayland() {
            return false;
        }
        let Some(x11) = &self.0 else { return true };
        let mut clicked = false;
        loop {
            match x11.poll_for_event() {
                Ok(Some(event)) => clicked |= is_click(&event),
                Ok(None) => return clicked,
                Err(_) => return true,
            }
        }
    }
}

fn listen() -> Result<RustConnection> {
    ensure!(!on_wayland(), "Wayland does not tell");
    let (connection, root) = x11::connect()?;
    // From 2.2 on it tells about touches as well.
    connection.xinput_xi_query_version(2, 2)?.reply()?;
    let mask = EventMask {
        deviceid: Device::ALL_MASTER.into(),
        mask: vec![XIEventMask::RAW_BUTTON_PRESS | XIEventMask::RAW_TOUCH_BEGIN],
    };
    connection.xinput_xi_select_events(root, &[mask])?.check()?;
    Ok(connection)
}

fn is_click(event: &Event) -> bool {
    match event {
        // The wheel is four buttons.
        Event::XinputRawButtonPress(button) => !(4..=7).contains(&button.detail),
        Event::XinputRawTouchBegin(_) => true,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use std::thread;
    use std::time::Duration;

    use x11rb::protocol::xinput::RawButtonPressEvent;
    use x11rb::protocol::xproto::BUTTON_PRESS_EVENT;
    use x11rb::protocol::xtest::ConnectionExt as _;

    use super::*;

    #[test]
    fn scrolling_is_no_click() {
        let is_click = |detail| {
            is_click(&Event::XinputRawButtonPress(RawButtonPressEvent {
                detail,
                ..RawButtonPressEvent::default()
            }))
        };
        assert_eq!([1, 2, 3, 8].map(is_click), [true; 4]);
        assert_eq!([4, 5, 6, 7].map(is_click), [false; 4]);
    }

    #[test]
    fn counts_as_clicked_when_nobody_can_tell() {
        assert_eq!(Clicks(None).any(), !on_wayland());
    }

    #[test]
    #[ignore = "needs X11, and clicks in it; run it by hand with --ignored"]
    fn hears_of_clicks() {
        let clicks = Clicks::new();
        assert!(!clicks.any());
        let (x11, root) = x11::connect().unwrap();
        for (button, is_click) in [(1, true), (4, false), (3, true)] {
            for what in [BUTTON_PRESS_EVENT, BUTTON_PRESS_EVENT + 1] {
                x11.xtest_fake_input(what, button, 0, root, 0, 0, 0)
                    .unwrap()
                    .check()
                    .unwrap();
            }
            thread::sleep(Duration::from_millis(100));
            assert_eq!(clicks.any(), is_click, "button {button}");
            assert!(!clicks.any(), "only once");
        }
    }
}
