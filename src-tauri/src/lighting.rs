//! Applies a profile's lighting to the keyboard and puts back what was there before.
//!
//! Values are set without saving, so nothing is written to the keyboard's
//! memory: unplugging it also brings back the saved lighting.

use std::collections::BTreeMap;

use anyhow::{Result, bail};

use crate::device::{UNHANDLED, Via};
use crate::profiles::Setting;

const SET_VALUE: u8 = 0x07;
const GET_VALUE: u8 = 0x08;

#[derive(Debug, Default)]
pub struct Lighting {
    /// The keyboard's own value of each setting that is overridden now.
    original: BTreeMap<Vec<u8>, Vec<u8>>,
    /// The value last set for each of them, so unchanged values are not sent again.
    current: BTreeMap<Vec<u8>, Vec<u8>>,
}

impl Lighting {
    /// Makes `wanted` the overrides in effect, restoring settings no longer overridden.
    pub fn apply(&mut self, via: &dyn Via, wanted: &[Setting]) -> Result<()> {
        let stale: Vec<Vec<u8>> = self
            .original
            .keys()
            .filter(|command| !wanted.iter().any(|s| &&s.command == command))
            .cloned()
            .collect();
        for command in stale {
            if let Some(value) = self.original.remove(&command) {
                self.current.remove(&command);
                set(via, &command, &value)?;
            }
        }
        for setting in wanted {
            if self.current.get(&setting.command) == Some(&setting.value) {
                continue;
            }
            if !self.original.contains_key(&setting.command) {
                let own = get(via, &setting.command, setting.value.len())?;
                self.original.insert(setting.command.clone(), own);
            }
            set(via, &setting.command, &setting.value)?;
            self.current
                .insert(setting.command.clone(), setting.value.clone());
        }
        Ok(())
    }

    /// Forgets the originals, such as when another keyboard is plugged in.
    pub fn forget(&mut self) {
        self.original.clear();
        self.current.clear();
    }
}

fn get(via: &dyn Via, command: &[u8], len: usize) -> Result<Vec<u8>> {
    let reply = via.request(&[&[GET_VALUE], command].concat())?;
    check(&reply, command)?;
    let start = 1 + command.len();
    Ok(reply[start..start + len].to_vec())
}

fn set(via: &dyn Via, command: &[u8], value: &[u8]) -> Result<()> {
    let reply = via.request(&[&[SET_VALUE], command, value].concat())?;
    check(&reply, command)
}

fn check(reply: &[u8], command: &[u8]) -> Result<()> {
    if reply[0] == UNHANDLED {
        bail!("the keyboard does not support setting {command:?}");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device::{REPORT_SIZE, Report};
    use std::cell::RefCell;
    use std::collections::HashMap;

    /// A keyboard that stores custom values, and logs every set.
    #[derive(Default)]
    struct FakeKeyboard {
        values: RefCell<HashMap<Vec<u8>, Vec<u8>>>,
        sets: RefCell<Vec<Vec<u8>>>,
    }

    impl Via for FakeKeyboard {
        fn request(&self, command: &[u8]) -> Result<Report> {
            let mut reply = [0u8; REPORT_SIZE];
            reply[..command.len()].copy_from_slice(command);
            let id = command[1..3].to_vec();
            match command[0] {
                SET_VALUE if id[0] == 9 => reply[0] = UNHANDLED,
                SET_VALUE => {
                    self.values.borrow_mut().insert(id, command[3..].to_vec());
                    self.sets.borrow_mut().push(command.to_vec());
                }
                _ => {
                    let values = self.values.borrow();
                    let value = values.get(&id).cloned().unwrap_or_default();
                    reply[3..3 + value.len()].copy_from_slice(&value);
                }
            }
            Ok(reply)
        }
    }

    fn setting(id: u8, value: u8) -> Setting {
        Setting {
            command: vec![3, id],
            value: vec![value],
        }
    }

    #[test]
    fn overrides_and_restores_settings() {
        let keyboard = FakeKeyboard::default();
        keyboard.values.borrow_mut().insert(vec![3, 1], vec![100]);
        keyboard.values.borrow_mut().insert(vec![3, 2], vec![7]);
        let value = |id: u8| keyboard.values.borrow()[&vec![3, id]][0];
        let mut lighting = Lighting::default();

        lighting
            .apply(&keyboard, &[setting(1, 255), setting(2, 1)])
            .unwrap();
        assert_eq!((value(1), value(2)), (255, 1));

        // Switching to a profile that overrides less puts the rest back.
        lighting.apply(&keyboard, &[setting(2, 3)]).unwrap();
        assert_eq!((value(1), value(2)), (100, 3));

        lighting.apply(&keyboard, &[]).unwrap();
        assert_eq!((value(1), value(2)), (100, 7));

        keyboard.sets.borrow_mut().clear();
        lighting.apply(&keyboard, &[]).unwrap();
        assert!(keyboard.sets.borrow().is_empty());
    }

    #[test]
    fn sends_only_changed_values() {
        let keyboard = FakeKeyboard::default();
        let mut lighting = Lighting::default();
        lighting
            .apply(&keyboard, &[setting(1, 9), setting(2, 1)])
            .unwrap();
        keyboard.sets.borrow_mut().clear();

        lighting
            .apply(&keyboard, &[setting(1, 10), setting(2, 1)])
            .unwrap();
        assert_eq!(*keyboard.sets.borrow(), [vec![SET_VALUE, 3, 1, 10]]);
    }

    #[test]
    fn forgets_originals_for_a_new_keyboard() {
        let keyboard = FakeKeyboard::default();
        let mut lighting = Lighting::default();
        lighting.apply(&keyboard, &[setting(1, 9)]).unwrap();
        lighting.forget();
        keyboard.sets.borrow_mut().clear();
        lighting.apply(&keyboard, &[]).unwrap();
        assert!(keyboard.sets.borrow().is_empty());
    }

    #[test]
    fn reports_unsupported_settings() {
        let error = Lighting::default().apply(
            &FakeKeyboard::default(),
            &[Setting {
                command: vec![9, 1],
                value: vec![1],
            }],
        );
        assert_eq!(
            error.unwrap_err().to_string(),
            "the keyboard does not support setting [9, 1]"
        );
    }
}
