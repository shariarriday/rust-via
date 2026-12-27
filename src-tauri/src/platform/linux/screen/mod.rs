//! The displays and their colours. X11 lets any program read the screen; on
//! Wayland the user allows it, in a window the desktop shows.

mod portal;
pub mod x11;

use anyhow::Result;

use super::on_wayland;
use crate::color::Rgb;
use crate::platform::{Area, Display};

pub fn monitors() -> Result<Vec<(Display, Area)>> {
    if on_wayland() {
        return Ok(vec![portal::display()]);
    }
    let (connection, root) = x11::connect()?;
    x11::monitors(&connection, root)
}

/// Samples a display: the average colour of parts of it.
pub enum Capture {
    X11(Box<x11::Capture>),
    Portal(portal::Capture),
}

impl Capture {
    /// Samples `grid` places across and down `area`.
    pub fn new(area: Area, grid: (i32, i32)) -> Result<Self> {
        Ok(match on_wayland() {
            true => Self::Portal(portal::Capture::new(area, grid)),
            false => Self::X11(Box::new(x11::Capture::new(area, grid)?)),
        })
    }

    /// One colour per grid cell, row by row.
    pub fn sample(&mut self) -> Result<Vec<Rgb>> {
        match self {
            Self::X11(capture) => capture.sample(),
            Self::Portal(capture) => capture.sample(),
        }
    }
}
