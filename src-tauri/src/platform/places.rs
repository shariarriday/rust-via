//! Where a window goes, and seeing to it that it gets there. What each desktop does for that
//! is behind `Movable`.

use std::sync::Mutex;
use std::time::{Duration, Instant};
use std::{fmt, iter, thread};

use anyhow::{Result, bail, ensure};

use super::Area;
use crate::actions::{Move, Part, Share, Side};
use crate::lock;

/// How long to wait between two looks.
const LOOK: Duration = Duration::from_millis(10);

/// A window to move. Where it is and how large is as the user sees it, without the borders
/// that nobody sees.
pub trait Movable {
    /// How long it may take to begin with what it was asked for.
    const PATIENCE: Duration;
    /// How long all of it may take.
    const LONGEST: Duration = Duration::from_secs(3);
    /// Whether it changes its own size on a display with another scale.
    const RESCALES: bool;

    /// Tells it from other windows.
    fn id(&self) -> u64;
    /// Whether its app deals with what it is sent. `false` while it is busy, and it fails for
    /// one that hangs.
    fn answers(&mut self) -> Result<bool> {
        Ok(true)
    }
    /// Where it is.
    fn area(&mut self) -> Result<Area>;
    /// Whether it is, given where it is.
    fn is_maximized(&self, at: Area) -> bool;
    /// Asks for that, and does not wait for it.
    fn maximize(&mut self, on: bool) -> Result<()>;
    /// Asks it to go there, and does not wait for it.
    fn ask(&mut self, to: Area) -> Result<()>;
}

/// Which of the places that take turns a window has now.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placed {
    pub side: Side,
    pub share: Share,
    /// Some do not get as small as that.
    pub fits: bool,
}

impl fmt::Display for Placed {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let side = match self.side {
            Side::Left => "Left",
            Side::Right => "Right",
        };
        let share = match self.share {
            Share::Half => "half",
            Share::Third => "third",
            Share::TwoThirds => "two thirds",
        };
        write!(f, "{side} {share}")?;
        if !self.fits {
            write!(f, ", as far as this window allows")?;
        }
        Ok(())
    }
}

/// What the last press of a key left behind whose places take turns.
#[derive(Debug, Clone, Copy)]
struct Stand {
    window: u64,
    placed: Placed,
    at: Area,
    /// The window is known to get no narrower; 0 for one that took every width.
    narrowest: i32,
}

static LAST: Mutex<Option<Stand>> = Mutex::new(None);

/// Where the last window went whose places take turns.
pub fn placed() -> Option<Placed> {
    lock(&LAST).map(|last| last.placed)
}

/// Moves a window, given the usable part of each display.
pub fn place<W: Movable>(window: &mut W, displays: &[Area], to: Move) -> Result<()> {
    ensure!(!displays.is_empty(), "there is no display to move it to");
    let mut trip = Trip::new(window);
    trip.ready()?;
    let seen = trip.window.area()?;
    let maximized = trip.window.is_maximized(seen);
    let mut at = seen;
    if maximized {
        trip.window.maximize(false)?;
        match trip.rest(seen, None, false) {
            Ok(restored) => at = restored,
            // It would become an ordinary one later, where nobody wanted it.
            Err(error) => {
                trip.window.maximize(true)?;
                return Err(error);
            }
        }
    }
    let moved = if let Move::Cycle(side) = to {
        let display = displays[display_of(at, displays)];
        let last = *lock(&LAST);
        let stand = trip.go_on((seen, at), display, side, last);
        stand.map(|stand| *lock(&LAST) = Some(stand))
    } else if let Some((goal, display)) = destination(at, displays, to) {
        trip.send(at, goal, display).map(|_| ())
    } else {
        Ok(())
    };
    if maximized && to == Move::NextDisplay {
        trip.window.maximize(true)?;
    }
    moved
}

/// The one that most of a window is on. There has to be one.
fn display_of(window: Area, displays: &[Area]) -> usize {
    let all = 0..displays.len();
    all.max_by_key(|&i| displays[i].overlap(window))
        .unwrap_or(0)
}

/// Where a window goes, and the display it is on then.
fn destination(window: Area, displays: &[Area], to: Move) -> Option<(Area, Area)> {
    let on = display_of(window, displays);
    let display = displays[on];
    match to {
        Move::To(part) => Some((display.part(part), display)),
        Move::Middle => Some((window.in_the_middle(display), display)),
        Move::NextDisplay => {
            let next = displays[(on + 1) % displays.len()];
            Some((window.carried(display, next), next))
        }
        Move::Cycle(_) | Move::Maximize(_) | Move::Minimize => None,
    }
}

/// A window on its way.
struct Trip<'a, W> {
    window: &'a mut W,
    /// Nothing waits for longer than that, as other hotkeys wait meanwhile.
    until: Instant,
}

impl<'a, W: Movable> Trip<'a, W> {
    fn new(window: &'a mut W) -> Self {
        let until = Instant::now() + W::LONGEST;
        Self { window, until }
    }

    /// Takes it to the next place at one side that changes anything. `seen` is where the user
    /// saw it, and `at` where it is now that it is not maximised.
    fn go_on(
        &mut self,
        (seen, mut at): (Area, Area),
        display: Area,
        side: Side,
        last: Option<Stand>,
    ) -> Result<Stand> {
        let window = self.window.id();
        // Once the user has moved it, or used another window, it begins anew.
        let last = last.filter(|last| {
            last.window == window && last.placed.side == side && last.at.is_near(seen, display)
        });
        let mut narrowest = last.map_or(0, |last| last.narrowest);
        let first = last.map_or(Share::Half, |last| last.placed.share.next());
        for share in iter::successors(Some(first), |share| Some(share.next())).take(Share::COUNT) {
            let part = display.part(side.part(share));
            let width = part.width.max(narrowest);
            let goal = part.resized((width, part.height), display);
            if goal.is_near(seen, display) {
                continue;
            }
            at = self.send(at, goal, display)?;
            // Many round up by a pixel or a letter, and can still get narrower.
            if at.width > goal.width && !at.is_near(goal, display) {
                narrowest = at.width;
            }
            // It is where it belongs, and does not get as narrow: this press would seem to do
            // nothing, so the next place is due.
            let as_it_is = (at.width, at.height.max(goal.height));
            let refuses =
                at.width > goal.width && at.is_near(goal.resized(as_it_is, display), display);
            let moved = !at.is_near(seen, display);
            if moved || !refuses {
                let fits = at.is_near(part, display);
                return Ok(Stand {
                    window,
                    placed: Placed { side, share, fits },
                    // One that has not moved at all may still be about to.
                    at: if moved { at } else { goal },
                    narrowest,
                });
            }
        }
        bail!("this window takes no other size")
    }

    /// Takes it from where it is to a place on a display. Returns where it ends up.
    fn send(&mut self, from: Area, goal: Area, display: Area) -> Result<Area> {
        /// It may cross another display on its way, and change its size for that one.
        const TRIES: usize = 3;
        if from == goal {
            return Ok(from);
        }
        let rescales = W::RESCALES && !from.is_within(display);
        // It changes its size once it is there, and only then it can be told the right one. Asked
        // again right away, it is hardly seen with the wrong one.
        if rescales {
            self.window.ask(goal)?;
        }
        let mut at = self.go(from, goal, rescales)?;
        for _ in 1..TRIES {
            if !rescales || at == goal {
                break;
            }
            let next = self.go(at, goal, rescales)?;
            if next == at {
                break;
            }
            at = next;
        }
        // One that does not get as small is not to hang over the edge. But one that has not
        // moved yet may only be slow, and would be told to keep its old size.
        let inside = goal.resized((at.width, at.height), display);
        if at != inside && at != from {
            at = self.go(at, inside, rescales)?;
        }
        Ok(at)
    }

    /// Asks it to go there, and waits until it has done so as far as it will.
    fn go(&mut self, from: Area, goal: Area, rescales: bool) -> Result<Area> {
        self.window.ask(goal)?;
        self.rest(from, Some(goal), rescales)
    }

    /// Waits until it has come to rest, and tells where. One that `rescales` may change its size
    /// after it has come to the goal.
    fn rest(&mut self, from: Area, goal: Option<Area>, rescales: bool) -> Result<Area> {
        /// What a window does in several steps, it does one right after the other.
        const PAUSE: Duration = Duration::from_millis(40);
        let (mut at, mut since) = (from, Instant::now());
        loop {
            let was_busy = self.ready()?;
            let now = self.window.area()?;
            if was_busy || now != at {
                (at, since) = (now, Instant::now());
            }
            let enough = match Some(at) == goal {
                true if !rescales => Duration::ZERO,
                false if at != from => PAUSE,
                _ => W::PATIENCE,
            };
            if since.elapsed() >= enough || Instant::now() >= self.until {
                return Ok(at);
            }
            thread::sleep(LOOK);
        }
    }

    /// Waits until its app deals with what it is sent, and tells whether it was busy before.
    fn ready(&mut self) -> Result<bool> {
        let begun = Instant::now();
        while !self.window.answers()? {
            ensure!(Instant::now() < self.until, "the app does not answer");
            thread::sleep(LOOK);
        }
        Ok(begun.elapsed() > LOOK)
    }
}

impl Area {
    fn part(self, [left, top, width, height]: Part) -> Self {
        let x = |sixths| self.x + self.width * sixths / 6;
        let y = |sixths| self.y + self.height * sixths / 6;
        Self {
            x: x(left),
            y: y(top),
            width: x(left + width) - x(left),
            height: y(top + height) - y(top),
        }
    }

    /// The same place on another display, and the same share of it.
    fn carried(self, from: Self, to: Self) -> Self {
        Self {
            x: to.x + (self.x - from.x) * to.width / from.width,
            y: to.y + (self.y - from.y) * to.height / from.height,
            width: self.width * to.width / from.width,
            height: self.height * to.height / from.height,
        }
    }

    /// The same size. The title bar of a window that is too large stays in reach.
    fn in_the_middle(self, display: Self) -> Self {
        Self {
            x: display.x + ((display.width - self.width) / 2).max(0),
            y: display.y + ((display.height - self.height) / 2).max(0),
            ..self
        }
    }

    /// The same place for another size: at the same edge of the display, or as far from both.
    fn resized(self, (width, height): (i32, i32), display: Self) -> Self {
        Self {
            x: slid((self.x, self.width), width, (display.x, display.width)),
            y: slid((self.y, self.height), height, (display.y, display.height)),
            width,
            height,
        }
    }

    fn is_within(self, other: Self) -> bool {
        self.x >= other.x
            && self.y >= other.y
            && self.x + self.width <= other.x + other.width
            && self.y + self.height <= other.y + other.height
    }

    /// Whether the two look like the same place. Terminals only take whole letters, and some
    /// desktops round.
    fn is_near(self, other: Self, display: Self) -> bool {
        // Half of a display and a third of it are four times as far apart.
        let (across, down) = (display.width / 24, display.height / 24);
        (self.x - other.x).abs() <= across
            && (self.width - other.width).abs() <= across
            && (self.y - other.y).abs() <= down
            && (self.height - other.height).abs() <= down
    }

    /// This place with the borders that nobody sees, given a window with them and without.
    #[cfg(any(windows, test))]
    pub fn with_borders_of(self, outer: Self, seen: Self) -> Self {
        Self {
            x: self.x + outer.x - seen.x,
            y: self.y + outer.y - seen.y,
            width: self.width + outer.width - seen.width,
            height: self.height + outer.height - seen.height,
        }
    }
}

/// Where something begins once it has another length, with the room around it shared as before.
fn slid((start, length): (i32, i32), now: i32, (edge, whole): (i32, i32)) -> i32 {
    if now == length {
        return start;
    }
    let (before, after) = (whole - length, (whole - now).max(0));
    match before > 0 {
        true => edge + ((start - edge) * after / before).clamp(0, after),
        false => edge,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn area(x: i32, y: i32, width: i32, height: i32) -> Area {
        Area {
            x,
            y,
            width,
            height,
        }
    }

    /// The usable part of each display, and its scale in percent. One is left of the main
    /// one, one above it, and one further down.
    const DISPLAYS: [(Area, i32); 4] = [
        (area(0, 0, 1920, 1040), 100),
        (area(-3840, -300, 3840, 2080), 200),
        (area(301, -1440, 2561, 1393), 125),
        (area(1920, 500, 1366, 728), 150),
    ];

    fn usable() -> [Area; 4] {
        DISPLAYS.map(|(area, _)| area)
    }

    /// A window as on Windows: it has borders that nobody sees, it changes its size when it
    /// comes to a display with another scale, and it does everything a little later.
    struct Pane {
        outer: Area,
        scale: i32,
        /// In pixels of a display at 100%.
        smallest: (i32, i32),
        /// Where it goes back to.
        maximized: Option<Area>,
        /// What it has yet to do, and its scale then.
        steps: Vec<(Area, i32)>,
        asked: usize,
        /// How often it is looked at before it begins with what it was asked for.
        slow: usize,
        late: usize,
        /// The same for how often it does not answer meanwhile.
        works: usize,
        busy: usize,
    }

    impl Pane {
        fn on(display: usize, smallest: (i32, i32)) -> Self {
            let (on, scale) = DISPLAYS[display];
            let size = [700, 440].map(|size| size * scale / 100);
            let seen = area(on.x + 50, on.y + 30, size[0], size[1]);
            let mut pane = Self {
                outer: seen,
                scale,
                smallest,
                maximized: None,
                steps: vec![],
                asked: 0,
                slow: 0,
                late: 0,
                works: 0,
                busy: 0,
            };
            pane.outer = pane.around(seen);
            pane
        }

        fn border(&self) -> i32 {
            7 * self.scale / 100
        }

        fn around(&self, seen: Area) -> Area {
            let border = self.border();
            area(
                seen.x - border,
                seen.y,
                seen.width + 2 * border,
                seen.height + border,
            )
        }

        fn seen(&self) -> Area {
            let (Area { x, y, .. }, border) = (self.outer, self.border());
            let (width, height) = (self.outer.width, self.outer.height);
            area(x + border, y, width - 2 * border, height - border)
        }

        /// Where it ends up, with everything it does by itself.
        fn take(&mut self, mut outer: Area) {
            let mut scale = self.steps.last().map_or(self.scale, |step| step.1);
            for _ in 0..4 {
                let [width, height] = [self.smallest.0, self.smallest.1].map(|n| n * scale / 100);
                outer.width = outer.width.max(width);
                outer.height = outer.height.max(height);
                self.steps.push((outer, scale));
                let (_, there) = DISPLAYS[display_of(outer, &usable())];
                if there == scale {
                    return;
                }
                outer.width = outer.width * there / scale;
                outer.height = outer.height * there / scale;
                scale = there;
            }
        }
    }

    impl Movable for Pane {
        const PATIENCE: Duration = Duration::from_millis(15);
        const RESCALES: bool = true;

        fn id(&self) -> u64 {
            7
        }

        fn answers(&mut self) -> Result<bool> {
            self.busy = self.busy.saturating_sub(1);
            Ok(self.busy == 0)
        }

        fn area(&mut self) -> Result<Area> {
            if self.late > 0 {
                self.late -= 1;
            } else if !self.steps.is_empty() {
                (self.outer, self.scale) = self.steps.remove(0);
            }
            Ok(self.seen())
        }

        fn is_maximized(&self, _: Area) -> bool {
            self.maximized.is_some()
        }

        fn maximize(&mut self, on: bool) -> Result<()> {
            (self.late, self.busy) = (self.slow, self.works);
            if on {
                let on = usable()[display_of(self.outer, &usable())];
                self.maximized = Some(self.outer);
                self.steps.push((self.around(on), self.scale));
            } else {
                let normal = self.maximized.take();
                self.steps.extend(normal.map(|normal| (normal, self.scale)));
            }
            Ok(())
        }

        fn ask(&mut self, to: Area) -> Result<()> {
            assert!(self.maximized.is_none(), "it would stay maximised");
            self.asked += 1;
            (self.late, self.busy) = (self.slow, self.works);
            self.take(to.with_borders_of(self.outer, self.seen()));
            Ok(())
        }
    }

    /// Lets it do what it has yet to do.
    fn at_last(pane: &mut Pane) -> Area {
        while !pane.steps.is_empty() {
            pane.area().unwrap();
        }
        pane.seen()
    }

    #[test]
    fn knows_every_place_on_every_display() {
        let displays = usable();
        for (i, display) in displays.into_iter().enumerate() {
            let window = area(display.x + 100, display.y + 90, 600, 400);
            let to = |to| destination(window, &displays, to).unwrap().0;
            let part = |part| to(Move::To(part));
            let (right, bottom) = (display.x + display.width, display.y + display.height);

            let thirds = [0, 2, 4].map(|left| part([left, 0, 2, 6]));
            let halves = [Side::Left, Side::Right].map(|side| part(side.part(Share::Half)));
            let most = [Side::Left, Side::Right].map(|side| part(side.part(Share::TwoThirds)));
            for row in [
                &thirds[..],
                &halves,
                &[thirds[0], most[1]],
                &[most[0], thirds[2]],
            ] {
                assert_eq!(row[0].x, display.x);
                let last = row[row.len() - 1];
                assert_eq!(last.x + last.width, right, "up to the edge");
                for pair in row.windows(2) {
                    assert_eq!(pair[0].x + pair[0].width, pair[1].x, "no gap between them");
                }
                assert!(
                    row.iter()
                        .all(|it| (it.y, it.height) == (display.y, display.height))
                );
            }
            let widths = thirds.map(|third| third.width);
            assert!(widths.iter().max().unwrap() - widths.iter().min().unwrap() <= 1);
            let corner = part([3, 3, 3, 3]);
            assert_eq!((corner.x, corner.x + corner.width), (halves[1].x, right));
            assert_eq!(corner.y + corner.height, bottom);

            let middle = to(Move::Middle);
            assert_eq!((middle.width, middle.height), (600, 400));
            let sides = (middle.x - display.x, right - middle.x - 600);
            assert!((sides.0 - sides.1).abs() <= 1, "{sides:?}");
            let huge = area(display.x, display.y, 9000, 9000).in_the_middle(display);
            assert_eq!((huge.x, huge.y), (display.x, display.y));

            let (next, on) = destination(window, &displays, Move::NextDisplay).unwrap();
            assert_eq!(on, displays[(i + 1) % 4]);
            assert!(next.is_within(on));
            let share = |part: i32, whole: i32| f64::from(part) / f64::from(whole);
            let grown = share(next.width, on.width) - share(600, display.width);
            assert!(grown.abs() < 0.01, "as large a part of it");
        }
        assert_eq!(destination(displays[0], &displays, Move::Minimize), None);
    }

    #[test]
    fn keeps_a_window_that_takes_another_size_at_its_edge() {
        let display = area(-1920, 40, 1920, 1000);
        let resized = |part, size| display.part(part).resized(size, display);
        assert_eq!(resized([0, 0, 2, 6], (900, 1000)).x, -1920);
        assert_eq!(resized([4, 0, 2, 6], (900, 1000)).x, -900);
        assert_eq!(resized([2, 0, 2, 6], (900, 1000)).x, -1410, "the middle");
        assert_eq!(resized([0, 3, 6, 3], (1920, 700)).y, 340);
        let larger = resized([3, 3, 3, 3], (2000, 1200));
        assert_eq!((larger.x, larger.y), (-1920, 40), "its beginning shows");
        let part = display.part([3, 0, 3, 6]);
        assert_eq!(part.resized((960, 1000), display), part);
    }

    #[test]
    fn lands_right_on_a_display_with_another_scale() {
        for from in 0..DISPLAYS.len() {
            for maximized in [false, true] {
                let (mut pane, displays) = (Pane::on(from, (100, 100)), usable());
                let goal = destination(pane.seen(), &displays, Move::NextDisplay);
                let (goal, display) = goal.unwrap();
                if maximized {
                    pane.maximize(true).unwrap();
                    at_last(&mut pane);
                }
                place(&mut pane, &displays, Move::NextDisplay).unwrap();
                let at = at_last(&mut pane);
                if maximized {
                    assert_eq!(at, display, "fills it");
                    pane.maximize(false).unwrap();
                }
                assert_eq!(at_last(&mut pane), goal, "from {from}");
                assert!(pane.asked > 1, "it changed its size by itself");
            }
        }
    }

    #[test]
    fn moves_once_on_the_same_display() {
        for on in 0..DISPLAYS.len() {
            for to in [Move::To([3, 0, 3, 6]), Move::To([2, 0, 2, 6]), Move::Middle] {
                let (mut pane, displays) = (Pane::on(on, (100, 100)), usable());
                let goal = destination(pane.seen(), &displays, to).unwrap().0;
                place(&mut pane, &displays, to).unwrap();
                assert_eq!((pane.seen(), pane.asked), (goal, 1), "{to:?} on {on}");
            }
        }
    }

    #[test]
    fn keeps_one_with_a_smallest_size_on_its_display() {
        for on in 0..DISPLAYS.len() {
            for to in [[4, 0, 2, 6], [3, 3, 3, 3], [2, 0, 2, 6]].map(Move::To) {
                let (mut pane, displays) = (Pane::on(on, (720, 400)), usable());
                place(&mut pane, &displays, to).unwrap();
                let at = at_last(&mut pane);
                let border = pane.border();
                assert!(at.is_within(displays[on]), "{to:?} on {on}: {at:?}");
                let least = 720 * DISPLAYS[on].1 / 100 - 2 * border;
                assert!(at.width >= least);
            }
            // Also where it comes from another display.
            let (mut pane, displays) = (Pane::on(on, (720, 400)), usable());
            place(&mut pane, &displays, Move::NextDisplay).unwrap();
            assert!(at_last(&mut pane).is_within(displays[(on + 1) % 4]));
        }
    }

    /// Presses a key whose places take turns, and tells what the label says.
    fn press(pane: &mut Pane, side: Side, last: &mut Option<Stand>) -> String {
        let at = at_last(pane);
        let display = usable()[display_of(at, &usable())];
        let stand = Trip::new(pane).go_on((at, at), display, side, *last);
        let stand = stand.unwrap();
        assert_eq!(at_last(pane), stand.at);
        assert!(stand.at.is_within(display));
        assert!(
            !stand.at.is_near(at, display),
            "each press changes something"
        );
        *last = Some(stand);
        stand.placed.to_string()
    }

    #[test]
    fn goes_on_with_each_press() {
        for on in 0..DISPLAYS.len() {
            let (mut pane, mut last) = (Pane::on(on, (100, 100)), None);
            let shares = ["half", "third", "two thirds", "half"];
            for (side, name) in [(Side::Left, "Left"), (Side::Right, "Right")] {
                for share in shares {
                    let label = press(&mut pane, side, &mut last);
                    assert_eq!(label, format!("{name} {share}"));
                }
            }
            // The user moves it: that begins anew.
            pane.ask(usable()[on].part([1, 1, 3, 3])).unwrap();
            assert_eq!(press(&mut pane, Side::Right, &mut last), "Right half");
            // So does another window, which is there already, so that the half is no news.
            let other = last.map(|last| Stand { window: 8, ..last });
            assert_eq!(press(&mut pane, Side::Right, &mut { other }), "Right third");
        }
    }

    #[test]
    fn goes_on_where_a_window_does_not_get_as_small() {
        // On the first display, a half has 960 pixels and a third 640.
        let presses = |smallest: i32, side| {
            let (mut pane, mut last) = (Pane::on(0, (smallest, 100)), None);
            [(); 5].map(|()| press(&mut pane, side, &mut last))
        };
        const TWO: &str = "two thirds";
        for (side, name) in [(Side::Left, "Left"), (Side::Right, "Right")] {
            let third = format!("{name} third, as far as this window allows");
            let (half, two) = (format!("{name} half"), format!("{name} {TWO}"));
            let expected = [&half, &third, &two, &half, &third].map(String::clone);
            assert_eq!(presses(800, side), expected);
            // The third looks like the half then, so it is passed over.
            let expected = [&half, &two, &half, &two, &half].map(String::clone);
            assert_eq!(presses(1000, side), expected);
        }

        let (mut pane, display) = (Pane::on(0, (1800, 100)), usable()[0]);
        let first = press(&mut pane, Side::Left, &mut None);
        assert!(first.ends_with("as far as this window allows"));
        let at = pane.seen();
        let stuck = Trip::new(&mut pane).go_on((at, at), display, Side::Left, None);
        let error = stuck.unwrap_err().to_string();
        assert_eq!(error, "this window takes no other size");
    }

    #[test]
    fn begins_with_the_half_when_it_was_maximized() {
        let (mut pane, displays) = (Pane::on(3, (100, 100)), usable());
        for _ in 0..2 {
            pane.maximize(true).unwrap();
            at_last(&mut pane);
            place(&mut pane, &displays, Move::Cycle(Side::Left)).unwrap();
            assert_eq!(placed().unwrap().to_string(), "Left half");
            assert_eq!(at_last(&mut pane), displays[3].part([0, 0, 3, 6]));
        }
    }

    /// A program that Windows enlarges: it knows only some of the pixels, and rounds up.
    struct Coarse {
        at: Area,
        scale: i32,
    }

    impl Movable for Coarse {
        const PATIENCE: Duration = Duration::from_millis(15);
        const RESCALES: bool = true;

        fn id(&self) -> u64 {
            9
        }

        fn area(&mut self) -> Result<Area> {
            Ok(self.at)
        }

        fn is_maximized(&self, _: Area) -> bool {
            false
        }

        fn maximize(&mut self, _: bool) -> Result<()> {
            unreachable!("it is not maximised")
        }

        fn ask(&mut self, to: Area) -> Result<()> {
            let own = |pixels: i32| (pixels * 100).div_euclid(self.scale);
            let pixels = |own: i32| (own * self.scale + 99).div_euclid(100);
            self.at = area(
                pixels(own(to.x)),
                pixels(own(to.y)),
                pixels(own(to.width) + 1),
                pixels(own(to.height) + 1),
            );
            Ok(())
        }
    }

    fn takes_every_turn_rounded(width: i32, scale: i32, side: Side) {
        let display = area(-width, 20, width, width / 2);
        let at = area(50 - width, 60, width / 3, width / 4);
        let (mut window, mut last) = (Coarse { at, scale }, None);
        let mut share = Share::Half;
        for _ in 0..6 {
            let at = window.at;
            let stand = Trip::new(&mut window).go_on((at, at), display, side, last);
            let stand = stand.unwrap();
            let fits = true;
            let expected = Placed { side, share, fits };
            assert_eq!(stand.placed, expected, "{width} at {scale}%");
            (share, last) = (share.next(), Some(stand));
        }
    }

    #[test]
    fn goes_on_where_a_window_rounds_up() {
        // Side by side, as each waits for its window.
        thread::scope(|all| {
            for width in [1366, 1920, 1921, 2560, 3840] {
                for scale in [125, 150, 175, 200] {
                    for side in [Side::Left, Side::Right] {
                        all.spawn(move || takes_every_turn_rounded(width, scale, side));
                    }
                }
            }
        });
    }

    #[test]
    fn does_not_call_a_slow_window_back() {
        let cycles = [Side::Left, Side::Right].map(Move::Cycle);
        for to in [Move::To([4, 0, 2, 6]), cycles[0], cycles[1]] {
            let (mut pane, display) = (Pane::on(0, (100, 100)), usable()[0]);
            pane.slow = 20;
            let goal = match to {
                Move::Cycle(side) => display.part(side.part(Share::Half)),
                _ => display.part([4, 0, 2, 6]),
            };
            let (at, mut trip) = (pane.seen(), Trip::new(&mut pane));
            match to {
                Move::Cycle(side) => {
                    let stand = trip.go_on((at, at), display, side, None).unwrap();
                    assert_eq!(stand.at, goal, "the next press goes on from there");
                }
                _ => _ = trip.send(at, goal, display).unwrap(),
            }
            assert_eq!(at_last(&mut pane), goal, "{to:?}");
        }
    }

    #[test]
    fn waits_for_an_app_that_is_busy() {
        for maximized in [false, true] {
            let (mut pane, displays) = (Pane::on(0, (100, 100)), usable());
            let (goal, display) = destination(pane.seen(), &displays, Move::NextDisplay).unwrap();
            if maximized {
                pane.maximize(true).unwrap();
                at_last(&mut pane);
            }
            // It is just starting, and then takes its time for each step.
            (pane.busy, pane.works, pane.slow) = (10, 10, 1);
            place(&mut pane, &displays, Move::NextDisplay).unwrap();
            let at = at_last(&mut pane);
            assert_eq!(at, if maximized { display } else { goal });
        }
    }

    /// It was all right until it was asked for something.
    #[derive(Default)]
    struct Hangs {
        already: bool,
        asked: Vec<&'static str>,
    }

    impl Movable for Hangs {
        const PATIENCE: Duration = Duration::from_secs(60);
        const LONGEST: Duration = Duration::from_millis(30);
        const RESCALES: bool = true;

        fn id(&self) -> u64 {
            1
        }

        fn answers(&mut self) -> Result<bool> {
            Ok(!self.already && self.asked.is_empty())
        }

        fn area(&mut self) -> Result<Area> {
            Ok(usable()[0])
        }

        fn is_maximized(&self, _: Area) -> bool {
            true
        }

        fn maximize(&mut self, on: bool) -> Result<()> {
            self.asked.push(if on { "maximise" } else { "restore" });
            Ok(())
        }

        fn ask(&mut self, _: Area) -> Result<()> {
            self.asked.push("move");
            Ok(())
        }
    }

    #[test]
    fn gives_up_on_a_window_that_hangs() {
        for (already, expected) in [(true, &[][..]), (false, &["restore", "maximise"])] {
            let (asked, begun) = (vec![], Instant::now());
            let mut window = Hangs { already, asked };
            let error = place(&mut window, &usable(), Move::NextDisplay).unwrap_err();
            assert_eq!(error.to_string(), "the app does not answer");
            assert_eq!(window.asked, expected, "it stays maximised");
            assert!(begun.elapsed() < Duration::from_secs(5));
        }
        assert!(place(&mut Hangs::default(), &[], Move::Middle).is_err());
    }
}
