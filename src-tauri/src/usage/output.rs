use std::time::{Duration, Instant};

use crate::device::{Connection, Via};
use anyhow::{Result, ensure};
use serde::Serialize;

const CLEAR: &[u8] = &[7, 0x4c, 0x50, b'R', b'V', 1, 0];

#[derive(Default, Clone, Copy, Serialize, PartialEq, Debug)]
#[serde(rename_all = "camelCase")]
pub enum State {
    #[default]
    Idle,
    Unsupported,
    Ready,
    Showing,
    Error,
}

#[derive(Default)]
pub struct Output {
    connection: Option<Instant>,
    state: State,
    last: Option<(Vec<u8>, Instant)>,
    retry: Option<Instant>,
}

impl Output {
    pub fn update(
        &mut self,
        keyboard: &Connection,
        enabled: bool,
        wanted: Option<Vec<u8>>,
    ) -> State {
        if !enabled && self.last.is_none() {
            return State::Idle;
        }
        let result =
            keyboard.on_nut65(|via, opened| self.apply(via, opened, wanted, Instant::now()));
        match result {
            Ok(Some(state)) => state,
            Ok(None) => {
                *self = Self::default();
                State::Idle
            }
            Err(_) => {
                self.retry = Some(Instant::now());
                State::Error
            }
        }
    }

    fn apply(
        &mut self,
        via: &dyn Via,
        opened: Instant,
        wanted: Option<Vec<u8>>,
        now: Instant,
    ) -> Result<State> {
        if self.connection != Some(opened) {
            *self = Self {
                connection: Some(opened),
                ..Self::default()
            };
        }
        if self
            .retry
            .is_some_and(|at| now.duration_since(at) < Duration::from_secs(5))
        {
            return Ok(State::Error);
        }
        self.retry = None;
        if self.state == State::Idle {
            let reply = via.request(&[8, 0x4c, 0x50])?;
            self.state = if reply[..7] == [8, 0x4c, 0x50, b'R', b'V', 1, 80] {
                State::Ready
            } else {
                State::Unsupported
            };
        }
        if self.state == State::Unsupported {
            return Ok(self.state);
        }
        let send = match (&self.last, &wanted) {
            (None, None) => false,
            (Some((prev, at)), Some(frame)) if prev == frame => {
                now.duration_since(*at) >= Duration::from_secs(2)
            }
            _ => true,
        };
        if send {
            let command = wanted.as_deref().unwrap_or(CLEAR);
            let reply = via.request(command)?;
            ensure!(
                &reply[..command.len()] == command,
                "Light bar rejected the usage overlay"
            );
            self.last = wanted.map(|frame| (frame, now));
        }
        Ok(if self.last.is_some() {
            State::Showing
        } else {
            State::Ready
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device::{Report, pad};
    use std::cell::RefCell;

    #[derive(Default)]
    struct Fake(bool, RefCell<Vec<Vec<u8>>>);
    impl Via for Fake {
        fn request(&self, command: &[u8]) -> Result<Report> {
            self.1.borrow_mut().push(command.to_vec());
            if self.0 && command[0] == 8 {
                pad(&[8, 76, 80, 82, 86, 1, 80])
            } else {
                pad(command)
            }
        }
    }

    #[test]
    fn verifies_support_per_connection_and_never_saves() {
        let mut out = Output::default();
        let mut via = Fake::default();
        let t = Instant::now();
        let frame = Some(vec![7, 76, 80, 82, 86, 1, 1, 60, 10, 20, 30]);
        assert_eq!(
            out.apply(&via, t, frame.clone(), t).unwrap(),
            State::Unsupported
        );
        via.0 = true;
        let opened = t + Duration::from_secs(1);
        for seconds in [1, 2, 3] {
            assert_eq!(
                out.apply(
                    &via,
                    opened,
                    frame.clone(),
                    t + Duration::from_secs(seconds)
                )
                .unwrap(),
                State::Showing
            );
        }
        out.apply(&via, opened, None, t + Duration::from_secs(4))
            .unwrap();
        out.apply(&via, opened, None, t + Duration::from_secs(5))
            .unwrap();
        let requests = via.1.borrow();
        assert_eq!(
            requests.iter().map(|r| r[0]).collect::<Vec<_>>(),
            [8, 8, 7, 7, 7]
        );
        assert_eq!(requests.last().unwrap(), CLEAR);
    }
}
