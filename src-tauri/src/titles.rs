//! Which window of an app is in front, for profiles that are for some windows only.
//!
//! Titles name people, mails and pages. So one is only read while a profile asks for it,
//! compared with the words there and dropped. What stays are the user's own words.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::engine::Engine;
use crate::lock;
use crate::platform::Title;

/// Text as it is compared: without upper case, and without what nobody sees, which browsers
/// put into their titles. The UI does the same (`wordsId` in src/lib/profiles/model.ts).
pub fn fold(text: &str) -> String {
    // The dot is what a Turkish capital `İ` has besides the `i`.
    let is_seen = |c: &char| {
        !matches!(c, '\u{AD}' | '\u{307}' | '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}'
            | '\u{2060}'..='\u{206F}' | '\u{FEFF}')
    };
    let seen: String = text.to_lowercase().chars().filter(is_seen).collect();
    seen.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Some titles blink, mostly once a second, such as between the name of a page and "New
/// message". So words that are gone from a title count for this much longer.
const LINGERS: Duration = Duration::from_millis(1500);

#[derive(Debug, Default)]
pub struct Titles {
    window: Option<u64>,
    /// The words that count.
    words: Option<String>,
    /// Since when the title does not have them.
    without: Option<Instant>,
    /// Whether the desktop told the last title that mattered; `None` before there was one.
    told: Option<bool>,
}

impl Titles {
    /// The words of a profile that count for the window in front. `read` tells its title,
    /// and is only asked when a profile for this app names words.
    pub fn look(
        &mut self,
        engine: &Mutex<Engine>,
        app: Option<&str>,
        read: impl FnOnce() -> Option<Title>,
        now: Instant,
    ) -> Option<String> {
        let app = app.filter(|app| lock(engine).wants_title(app));
        // Read while the engine is free, as every key press waits for it.
        let title = app.and_then(|_| read());
        if let Some(app) = app {
            self.told = Some(title.is_some());
            if let Some(Title { window, text }) = title {
                let found = lock(engine).words_in(app, &text);
                self.settle(window, found, now);
                return self.words.clone();
            }
        }
        (self.window, self.words, self.without) = Default::default();
        None
    }

    fn settle(&mut self, window: u64, found: Option<String>, now: Instant) {
        let is_other = self.window.replace(window) != Some(window);
        if found == self.words {
            self.without = None;
            return;
        }
        let since = *self.without.get_or_insert(now);
        if is_other || self.words.is_none() || now.duration_since(since) >= LINGERS {
            (self.words, self.without) = (found, None);
        }
    }

    /// Whether titles can be read, as far as that was tried.
    pub fn told(&self) -> Option<bool> {
        self.told
    }

    /// Why profiles for some windows only do not apply, for the UI.
    pub fn problem(&self) -> Option<String> {
        (self.told == Some(false)).then(|| {
            "This desktop does not tell the titles of windows, so profiles that ask for words in \
             the title are not used"
                .into()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profiles::Config;

    #[test]
    fn compares_what_can_be_seen() {
        for (text, folded) in [
            (" Microsoft\u{200B} Edge ", "microsoft edge"),
            ("YouTube\u{A0}Music", "youtube music"),
            ("İstanbul", "istanbul"),
            ("\u{202A}a\u{202C} \t b", "a b"),
            ("\u{200B}", ""),
            ("Straße", "straße"),
        ] {
            assert_eq!(fold(text), folded);
        }
    }

    /// A desktop with profiles for some windows, and a clock that only moves when told.
    struct Desk {
        engine: Mutex<Engine>,
        titles: Titles,
        now: Instant,
        /// How often a title was read.
        read: u32,
    }

    impl Desk {
        fn new() -> Self {
            let config: Config = serde_json::from_str(
                r#"{ "profiles": [
                    { "name": "Default" },
                    { "name": "Chrome", "apps": ["chrome"] },
                    { "name": "Video", "apps": ["chrome", "firefox"], "titleWords": ["YouTube"] },
                    { "name": "Mail", "apps": ["chrome"], "titleWords": ["Mail"] }
                ] }"#,
            )
            .unwrap();
            let engine = Mutex::<Engine>::default();
            lock(&engine).set_profiles(config.compile().unwrap());
            Self {
                engine,
                titles: Titles::default(),
                now: Instant::now(),
                read: 0,
            }
        }

        /// The profile in use some time later, with this window in front.
        fn after(&mut self, ms: u64, app: &str, window: u64, title: Option<&str>) -> String {
            self.now += Duration::from_millis(ms);
            let read = || {
                self.read += 1;
                title.map(|text| Title {
                    window,
                    text: text.into(),
                })
            };
            let words = self.titles.look(&self.engine, Some(app), read, self.now);
            let mut engine = lock(&self.engine);
            engine.set_app(Some(app.into()));
            engine.set_words(words);
            engine.profile_name().unwrap().to_owned()
        }
    }

    #[test]
    fn follows_the_title() {
        let mut desk = Desk::new();
        assert_eq!(desk.after(0, "chrome.exe", 1, Some("News")), "Chrome");
        // Another tab: words count at once, and for a moment longer.
        assert_eq!(desk.after(250, "chrome.exe", 1, Some("YOUTUBE")), "Video");
        assert_eq!(desk.after(250, "chrome.exe", 1, Some("News")), "Video");
        assert_eq!(desk.after(1500, "chrome.exe", 1, Some("News")), "Chrome");
        // Another window, and another app, are no blinking title.
        assert_eq!(desk.after(250, "chrome.exe", 1, Some("YouTube")), "Video");
        assert_eq!(desk.after(250, "chrome.exe", 2, Some("My mail")), "Mail");
        assert_eq!(desk.after(250, "chrome.exe", 2, Some("YouTube")), "Mail");
        assert_eq!(desk.after(250, "code.exe", 3, Some("YouTube")), "Default");
        assert_eq!(desk.after(250, "chrome.exe", 2, Some("YouTube")), "Video");
    }

    #[test]
    fn stays_calm_when_a_title_flickers() {
        let mut desk = Desk::new();
        assert_eq!(desk.after(0, "firefox", 1, Some("YouTube")), "Video");
        let blinking = ["(1) Jane says hi", "YouTube", "New mail!", "⠋ (2) YouTube"];
        for title in blinking.iter().cycle().take(40) {
            // As often as the title is looked at, for a second each.
            for _ in 0..4 {
                assert_eq!(desk.after(250, "firefox", 1, Some(title)), "Video");
            }
        }
    }

    #[test]
    fn reads_titles_only_when_they_matter() {
        let mut desk = Desk::new();
        desk.after(0, "code", 1, Some("Letter to Jane"));
        assert_eq!(desk.read, 0, "no profile for it asks");
        desk.after(0, "chrome", 1, Some("Letter to Jane"));
        assert_eq!(desk.read, 1);
        lock(&desk.engine).pin(Some("Chrome".into()));
        assert_eq!(desk.after(0, "chrome", 1, Some("YouTube")), "Chrome");
        assert_eq!(desk.read, 1, "stays with a profile whatever the title is");
    }

    #[test]
    fn says_when_the_desktop_does_not_tell() {
        let mut desk = Desk::new();
        desk.after(0, "code", 1, None);
        assert_eq!(desk.titles.told(), None, "nobody has asked");
        assert_eq!(desk.after(0, "chrome", 1, None), "Chrome");
        // Still so while the user looks at this app's own window, or another one.
        desk.after(0, "code", 1, None);
        assert!(desk.titles.problem().unwrap().contains("does not tell"));
        desk.after(0, "chrome", 1, Some("News"));
        assert!(desk.titles.problem().is_none());
        assert_eq!(desk.titles.told(), Some(true));
    }
}
