//! Goes through the windows of a program, one for each press of its key.

/// The windows of a program that a user would switch between.
#[derive(Debug, Default, PartialEq)]
pub struct Windows {
    /// The last used first, where the desktop tells.
    pub all: Vec<u64>,
    /// The one in front, if it is one of them.
    pub front: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Go {
    Show(u64),
    Minimize(u64),
}

impl Windows {
    /// The one to bring to the front, for whoever does not look: it stays the same.
    pub fn last_used(&self) -> Option<Go> {
        self.front.or(self.all.first().copied()).map(Go::Show)
    }
}

/// The order in which windows come round. Each press changes which was used last, so
/// without it the same two would take turns for ever.
#[derive(Debug, Default)]
pub struct Round {
    order: Vec<u64>,
    /// Shown by the last press. When another one is in front, the user went elsewhere
    /// meanwhile, and what they used last counts again.
    shown: Option<u64>,
}

impl Round {
    pub const fn new() -> Self {
        Self {
            order: Vec::new(),
            shown: None,
        }
    }

    /// What a press does: brings the program to the front, goes on from there to its
    /// next window, or minimises the only one.
    pub fn press(&mut self, windows: &Windows) -> Option<Go> {
        let all = &windows.all;
        let Some(front) = windows.front else {
            let shown = windows.last_used();
            if shown.is_some() {
                *self = Self::new();
            }
            return shown;
        };
        if all.len() < 2 {
            return Some(Go::Minimize(front));
        }
        if self.shown != Some(front) {
            self.order.clear();
        }
        self.order.retain(|window| all.contains(window));
        let is_new = |window: &&u64| !self.order.contains(window);
        let new: Vec<u64> = all.iter().filter(is_new).copied().collect();
        self.order.extend(new);
        let at = self.order.iter().position(|&window| window == front)?;
        self.shown = Some(self.order[(at + 1) % self.order.len()]);
        self.shown.map(Go::Show)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Windows as most desktops list them: whatever is shown becomes the last used.
    struct Desktop {
        all: Vec<u64>,
        in_front: bool,
        round: Round,
    }

    impl Desktop {
        fn new(all: &[u64]) -> Self {
            Self {
                all: all.to_vec(),
                in_front: true,
                round: Round::new(),
            }
        }

        fn show(&mut self, window: u64) -> u64 {
            self.all.retain(|&other| other != window);
            self.all.insert(0, window);
            self.in_front = true;
            window
        }

        /// The window that a press shows; 0 when it minimises one.
        fn press(&mut self) -> u64 {
            let front = self.in_front.then(|| self.all[0]);
            let all = self.all.clone();
            match self.round.press(&Windows { all, front }).unwrap() {
                Go::Show(window) => self.show(window),
                Go::Minimize(window) => {
                    assert_eq!(Some(window), front);
                    self.in_front = false;
                    0
                }
            }
        }
    }

    #[test]
    fn every_window_comes_round() {
        let mut desktop = Desktop::new(&[1, 2, 3]);
        assert_eq!([(); 6].map(|()| desktop.press()), [2, 3, 1, 2, 3, 1]);
        // A new one comes last, and one that is gone is left out.
        desktop.all.push(4);
        desktop.all.retain(|&window| window != 2);
        assert_eq!([(); 4].map(|()| desktop.press()), [3, 4, 1, 3]);
    }

    #[test]
    fn begins_anew_after_the_user_went_elsewhere() {
        let mut desktop = Desktop::new(&[1, 2, 3, 4]);
        assert_eq!([(); 2].map(|()| desktop.press()), [2, 3]);
        // With the mouse, to another of its windows.
        desktop.show(1);
        assert_eq!([(); 4].map(|()| desktop.press()), [3, 2, 4, 1]);
        // To another program: first comes the window used last.
        desktop.in_front = false;
        assert_eq!([(); 3].map(|()| desktop.press()), [1, 4, 2]);
    }

    #[test]
    fn minimises_the_only_window_and_brings_it_back() {
        let mut desktop = Desktop::new(&[7]);
        assert_eq!([(); 4].map(|()| desktop.press()), [0, 7, 0, 7]);
    }

    #[test]
    fn a_look_for_a_program_without_windows_changes_nothing() {
        let mut desktop = Desktop::new(&[1, 2, 3]);
        let shown = [(); 4].map(|()| {
            assert_eq!(desktop.round.press(&Windows::default()), None);
            desktop.press()
        });
        assert_eq!(shown, [2, 3, 1, 2]);
    }

    #[test]
    fn comes_round_where_the_desktop_lists_windows_by_age() {
        let mut round = Round::new();
        let mut front = 2;
        let shown = [(); 4].map(|()| {
            let windows = Windows {
                all: vec![1, 2, 3],
                front: Some(front),
            };
            if let Some(Go::Show(window)) = round.press(&windows) {
                front = window;
            }
            front
        });
        assert_eq!(shown, [3, 1, 2, 3]);
    }

    #[test]
    fn stays_where_it_is_for_whoever_does_not_look() {
        let windows = |front| Windows {
            all: vec![1, 2],
            front,
        };
        assert_eq!(windows(None).last_used(), Some(Go::Show(1)));
        assert_eq!(windows(Some(2)).last_used(), Some(Go::Show(2)));
        assert_eq!(Windows::default().last_used(), None);
    }
}
