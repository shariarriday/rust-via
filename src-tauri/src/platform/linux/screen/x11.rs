//! X11 shows the whole screen to any program.

use anyhow::{Result, bail};
use x11rb::connection::Connection as _;
use x11rb::protocol::randr::ConnectionExt as _;
use x11rb::protocol::xproto::{ConnectionExt, ImageFormat, ImageOrder, Window};
use x11rb::rust_connection::RustConnection;

use crate::color::Rgb;
use crate::platform::{Area, Display, grid};

/// Pixels across each sampled patch of the screen.
const PATCH: i32 = 8;

pub fn connect() -> Result<(RustConnection, Window)> {
    let (connection, screen) = x11rb::connect(None)?;
    let root = connection.setup().roots[screen].root;
    Ok((connection, root))
}

/// The displays, as X11 (RandR) knows them.
pub fn monitors(connection: &RustConnection, root: Window) -> Result<Vec<(Display, Area)>> {
    let monitors = connection.randr_get_monitors(root, true)?.reply()?.monitors;
    monitors
        .iter()
        .map(|m| {
            let name = connection.get_atom_name(m.name)?.reply()?.name;
            let display = Display {
                name: String::from_utf8_lossy(&name).into_owned(),
                width: m.width.into(),
                height: m.height.into(),
                primary: m.primary,
            };
            let area = Area {
                x: m.x.into(),
                y: m.y.into(),
                width: m.width.into(),
                height: m.height.into(),
            };
            Ok((display, area))
        })
        .collect()
}

/// Samples a display: the average colour of small patches spread over it.
pub struct Capture {
    connection: RustConnection,
    root: Window,
    area: Area,
    grid: (i32, i32),
}

impl Capture {
    /// Samples `grid` places across and down `area`.
    pub fn new(area: Area, grid: (i32, i32)) -> Result<Self> {
        let (connection, root) = connect()?;
        if connection.setup().image_byte_order != ImageOrder::LSB_FIRST {
            bail!("this screen's pixel format is not supported");
        }
        Ok(Self {
            connection,
            root,
            area,
            grid,
        })
    }

    /// One colour per grid cell, row by row. Only the patches are read, all
    /// requests are sent before any answer is awaited, so it stays cheap.
    pub fn sample(&mut self) -> Result<Vec<Rgb>> {
        let size = PATCH as u16;
        let requests = grid(self.area, self.grid, PATCH)
            .map(|(x, y)| {
                let image = self.connection.get_image(
                    ImageFormat::Z_PIXMAP,
                    self.root,
                    x as i16,
                    y as i16,
                    size,
                    size,
                    !0,
                );
                Ok(image?)
            })
            .collect::<Result<Vec<_>>>()?;
        requests
            .into_iter()
            .map(|request| {
                let image = request.reply()?;
                // 24-bit colour comes as 32-bit pixels: blue, green, red, unused.
                if image.data.len() != (PATCH * PATCH * 4) as usize {
                    bail!("this screen's pixel format is not supported");
                }
                Ok(average_bgrx(&image.data))
            })
            .collect()
    }
}

fn average_bgrx(pixels: &[u8]) -> Rgb {
    let mut sum = [0u32; 3];
    for &[blue, green, red, _] in pixels.as_chunks::<4>().0 {
        [red, green, blue]
            .iter()
            .zip(&mut sum)
            .for_each(|(&c, total)| *total += u32::from(c));
    }
    let count = (pixels.len() / 4).max(1) as u32;
    sum.map(|c| (c / count) as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn averages_x11_pixels() {
        // Blue, green, red, unused: one red pixel and one blue one.
        assert_eq!(average_bgrx(&[0, 0, 200, 0, 100, 0, 0, 0]), [100, 0, 50]);
    }
}
