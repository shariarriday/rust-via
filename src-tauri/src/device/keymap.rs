//! What the keys do and which of them are down, asked over VIA.

use anyhow::{Context, Result, ensure};

use super::{UNHANDLED, Via};

pub const GET_PROTOCOL_VERSION: u8 = 0x01;
pub const GET_KEYBOARD_VALUE: u8 = 0x02;
pub const SWITCHES: u8 = 0x03;
pub const GET_LAYER_COUNT: u8 = 0x11;
pub const GET_KEYMAP: u8 = 0x12;
/// Commands that change the keymap: one key, a reset, a factory reset, many keys.
const CHANGES: [u8; 4] = [0x05, 0x06, 0x0A, 0x13];
/// As many bytes as fit in one report after its header.
const PART: usize = 28;
/// Since this version the firmware is told which row to start from.
pub const ROW_OFFSET: u16 = 12;

/// The size of a keyboard's switch matrix.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Matrix {
    pub rows: usize,
    pub cols: usize,
}

/// Whether a command may change what the keys do.
pub fn changes(command: &[u8]) -> bool {
    command.first().is_some_and(|id| CHANGES.contains(id))
}

pub fn protocol_version(via: &dyn Via) -> Result<u16> {
    let reply = via.request(&[GET_PROTOCOL_VERSION])?;
    Ok(u16::from_be_bytes([reply[1], reply[2]]))
}

pub fn layer_count(via: &dyn Via) -> Result<usize> {
    let reply = via.request(&[GET_LAYER_COUNT])?;
    ensure!(
        reply[0] != UNHANDLED,
        "the keyboard did not tell how many layers it has"
    );
    Ok(reply[1].into())
}

/// The first `count` keycodes, layer after layer and row after row.
pub fn keycodes(via: &dyn Via, count: usize) -> Result<Vec<u16>> {
    let mut codes = Vec::with_capacity(count * 2);
    while codes.len() < count * 2 {
        let offset = u16::try_from(codes.len()).context("the keymap is too large")?;
        let [high, low] = offset.to_be_bytes();
        let size = PART.min(count * 2 - codes.len());
        let reply = via.request(&[GET_KEYMAP, high, low, size as u8])?;
        ensure!(
            reply[0] != UNHANDLED,
            "the keyboard did not tell its keymap"
        );
        codes.extend_from_slice(&reply[4..4 + size]);
    }
    let codes = codes.as_chunks::<2>().0.iter();
    Ok(codes.map(|&code| u16::from_be_bytes(code)).collect())
}

/// The places of the keys that are down, counted row after row; `None` when the
/// firmware does not tell.
pub fn keys_down(via: &dyn Via, version: u16, matrix: Matrix) -> Result<Option<Vec<usize>>> {
    let Matrix { rows, cols } = matrix;
    let width = cols.div_ceil(8);
    let fit = PART / width;
    let by_offset = version >= ROW_OFFSET;
    if rows > fit && !by_offset {
        return Ok(None);
    }
    let mut down = Vec::new();
    for first in (0..rows).step_by(fit) {
        let mut command = vec![GET_KEYBOARD_VALUE, SWITCHES];
        command.extend(by_offset.then_some(first as u8));
        let reply = via.request(&command)?;
        if reply[0] == UNHANDLED {
            return Ok(None);
        }
        let told = reply[command.len()..].chunks_exact(width);
        for (row, bytes) in (first..rows.min(first + fit)).zip(told) {
            // The last byte has the first eight columns, lowest bit first.
            let is_down = |col: &usize| bytes[width - 1 - col / 8] >> (col % 8) & 1 == 1;
            down.extend((0..cols).filter(is_down).map(|col| row * cols + col));
        }
    }
    Ok(Some(down))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device::fake::{FakeKeyboard, FakeKeys};

    fn keyboard(version: u16, cols: usize, down: &[usize]) -> FakeKeyboard {
        FakeKeyboard::with_keys(FakeKeys {
            version,
            cols,
            keymap: vec![(0..100).collect(), (100..200).collect()],
            down: down.to_vec(),
            ..FakeKeys::default()
        })
    }

    #[test]
    fn reads_the_keymap_in_parts() {
        let keyboard = keyboard(12, 10, &[]);
        assert_eq!(protocol_version(&keyboard).unwrap(), 12);
        assert_eq!(layer_count(&keyboard).unwrap(), 2);
        let codes = keycodes(&keyboard, 200).unwrap();
        assert_eq!(codes, (0..200).collect::<Vec<u16>>());
        assert_eq!(keyboard.asked(GET_KEYMAP), 15);
        assert!(keycodes(&FakeKeyboard::default(), 1).is_err());
    }

    #[test]
    fn finds_the_keys_that_are_down() {
        // In the first and last column, across the edge of a byte and of a report.
        let down = [0, 7, 8, 14, 15 * 13 + 14, 15 * 14, 15 * 15 + 3];
        let matrix = Matrix { rows: 16, cols: 15 };
        let found = keys_down(&keyboard(12, 15, &down), 12, matrix).unwrap();
        assert_eq!(found, Some(down.to_vec()));
    }

    #[test]
    fn asks_older_firmware_without_a_row() {
        let matrix = |rows| Matrix { rows, cols: 15 };
        let old = keyboard(11, 15, &[16, 20]);
        assert_eq!(keys_down(&old, 11, matrix(6)).unwrap(), Some(vec![16, 20]));
        assert_eq!(keys_down(&old, 11, matrix(16)).unwrap(), None, "too large");
        assert_eq!(old.asked(GET_KEYBOARD_VALUE), 1);
        old.keys.borrow_mut().secret = true;
        assert_eq!(keys_down(&old, 11, matrix(6)).unwrap(), None, "refused");
    }

    #[test]
    fn knows_what_changes_the_keymap() {
        assert!(changes(&[0x05, 0, 0, 0, 0, 4]) && changes(&[0x13]));
        assert!(!changes(&[GET_KEYMAP, 0, 0, 28]) && !changes(&[]));
    }
}
