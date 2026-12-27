//! Sets lighting values on the keyboard and puts back what was there before.
//!
//! Values are set without saving, so nothing is written to the keyboard's
//! memory: unplugging it also brings back the saved lighting.

use std::collections::BTreeMap;

use anyhow::{Result, bail};

use crate::device::{GET_VALUE, SET_VALUE, UNHANDLED, Via};
use crate::profiles::Setting;

#[derive(Debug, Default)]
pub struct Overrides {
    /// The keyboard's own value of each setting that is overridden now.
    original: BTreeMap<Vec<u8>, Vec<u8>>,
    /// The value last set for each of them, so unchanged values are not sent again.
    current: BTreeMap<Vec<u8>, Vec<u8>>,
}

impl Overrides {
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

    /// The keyboard's own value of a setting, whether it is overridden or not.
    pub fn own(&self, via: &dyn Via, command: &[u8], len: usize) -> Result<Vec<u8>> {
        match self.original.get(command) {
            Some(own) => Ok(own.clone()),
            None => get(via, command, len),
        }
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
    use crate::device::fake::FakeKeyboard;

    fn keyboard() -> FakeKeyboard {
        FakeKeyboard::with(&[(&[3, 1], &[100]), (&[3, 2], &[7])])
    }

    fn setting(id: u8, value: u8) -> Setting {
        Setting::new([3, id], [value])
    }

    #[test]
    fn overrides_and_restores_settings() {
        let keyboard = keyboard();
        let value = |id: u8| keyboard.value([3, id])[0];
        let mut overrides = Overrides::default();

        overrides
            .apply(&keyboard, &[setting(1, 255), setting(2, 1)])
            .unwrap();
        assert_eq!((value(1), value(2)), (255, 1));

        // Switching to a profile that overrides less puts the rest back.
        overrides.apply(&keyboard, &[setting(2, 3)]).unwrap();
        assert_eq!((value(1), value(2)), (100, 3));

        overrides.apply(&keyboard, &[]).unwrap();
        assert_eq!((value(1), value(2)), (100, 7));

        keyboard.sets.borrow_mut().clear();
        overrides.apply(&keyboard, &[]).unwrap();
        assert!(keyboard.sets.borrow().is_empty());
    }

    #[test]
    fn sends_only_changed_values() {
        let keyboard = keyboard();
        let mut overrides = Overrides::default();
        overrides
            .apply(&keyboard, &[setting(1, 9), setting(2, 1)])
            .unwrap();
        keyboard.sets.borrow_mut().clear();

        overrides
            .apply(&keyboard, &[setting(1, 10), setting(2, 1)])
            .unwrap();
        assert_eq!(*keyboard.sets.borrow(), [[SET_VALUE, 3, 1, 10]]);
    }

    #[test]
    fn reports_unsupported_settings() {
        let error = Overrides::default().apply(&keyboard(), &[Setting::new([9, 1], [1])]);
        assert_eq!(
            error.unwrap_err().to_string(),
            "the keyboard does not support setting [9, 1]"
        );
    }
}
