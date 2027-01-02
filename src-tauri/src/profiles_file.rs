//! The profiles on disk. The app works without them, and tells the user why: a file
//! that cannot be used is set aside rather than lost, and one that cannot be written
//! keeps nothing from starting.

use std::fs;
use std::path::PathBuf;

use anyhow::{Context as _, Result};

use crate::profiles::{Compiled, Parted};
use crate::store;

#[derive(Debug)]
pub struct ProfilesFile {
    path: PathBuf,
    /// Why the file there cannot be used. It goes aside before anything takes its place.
    damaged: Option<String>,
    /// What happened, until the user has read it. It is kept in a file of its own, since
    /// the next start may come first.
    pub notice: Option<String>,
    /// Why profiles cannot be saved now.
    pub problem: Option<String>,
}

/// The profiles to begin with.
#[derive(Debug)]
pub struct Loaded {
    pub config: Parted,
    pub compiled: Compiled,
    /// There were none yet, and from now on there are.
    pub first: bool,
}

impl ProfilesFile {
    /// Reads the profiles, or starts new ones.
    pub fn open(path: PathBuf) -> (Self, Loaded) {
        let mut file = Self {
            path,
            damaged: None,
            notice: None,
            problem: None,
        };
        file.notice = store::load(&file.notice_path()).unwrap_or_default();
        let new = match file.read() {
            Ok(Some((config, compiled))) => {
                let first = false;
                let loaded = Loaded {
                    config,
                    compiled,
                    first,
                };
                return (file, loaded);
            }
            Ok(None) => true,
            Err(error) => {
                file.damaged = Some(format!("{error:#}"));
                false
            }
        };
        let config = Parted::default();
        // What goes wrong is remembered in `problem`.
        let saved = file.save(&config).is_ok();
        let compiled = config.compile().unwrap_or_default();
        let loaded = Loaded {
            config,
            compiled,
            first: new && saved,
        };
        (file, loaded)
    }

    fn read(&self) -> Result<Option<(Parted, Compiled)>> {
        let Some(config) = Parted::read(&self.path)? else {
            return Ok(None);
        };
        let compiled = config.compile()?;
        Ok(Some((config, compiled)))
    }

    /// Whether the file has what was to be saved last.
    pub fn is_up_to_date(&self) -> bool {
        self.damaged.is_none() && self.problem.is_none()
    }

    pub fn save(&mut self, config: &Parted) -> Result<()> {
        let saved = self.replace(config);
        self.problem = saved
            .as_ref()
            .err()
            .map(|error| format!("Profiles cannot be saved: {error:#}"));
        saved
    }

    fn replace(&mut self, config: &Parted) -> Result<()> {
        if let Some(reason) = &self.damaged {
            let kept = store::set_aside(&self.path)
                .with_context(|| format!("{reason}; it could not be set aside"))?;
            let new = format!("{reason}. It was kept as {kept}; new profiles were started.");
            // An earlier one still counts: the user's own profiles may be in that copy.
            let all: Vec<String> = self.notice.take().into_iter().chain([new]).collect();
            let notice = all.join(" ");
            // If this fails, it is at least shown until the next start.
            let _ = store::save(&self.notice_path(), &notice);
            self.notice = Some(notice);
            self.damaged = None;
        }
        store::save(&self.path, config).with_context(|| self.path.display().to_string())
    }

    fn notice_path(&self) -> PathBuf {
        self.path.with_extension("notice.json")
    }

    /// The user has read what happened.
    pub fn dismiss_notice(&mut self) {
        self.notice = None;
        let _ = fs::remove_file(self.notice_path());
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    /// A folder of its own for each test.
    fn folder(name: &str) -> PathBuf {
        let name = format!("rust-via-{name}-{}", std::process::id());
        let dir = std::env::temp_dir().join(name);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Keeps the file from being written, whoever tries.
    fn block(dir: &Path) {
        fs::create_dir(dir.join("profiles.json.tmp")).unwrap();
    }

    fn unblock(dir: &Path) {
        fs::remove_dir(dir.join("profiles.json.tmp")).unwrap();
    }

    #[test]
    fn begins_with_new_profiles_once() {
        let dir = folder("new");
        let path = dir.join("profiles.json");
        let (file, loaded) = ProfilesFile::open(path.clone());
        assert!(loaded.first);
        assert_eq!((file.notice, file.problem), (None, None));
        let (_, loaded) = ProfilesFile::open(path);
        assert!(!loaded.first);
        assert_eq!(loaded.config, Parted::default());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn sets_damaged_profiles_aside_and_keeps_saying_so() {
        let dir = folder("damaged");
        let path = dir.join("profiles.json");
        fs::write(&path, "{").unwrap();
        let (mut file, loaded) = ProfilesFile::open(path.clone());
        assert!(!loaded.first);
        let notice = file.notice.clone().unwrap();
        assert!(notice.contains("is not valid") && notice.contains("profiles.json.broken"));
        let kept = || fs::read_to_string(dir.join("profiles.json.broken")).unwrap();
        assert_eq!(kept(), "{");
        // Such as pausing from the tray.
        file.save(&loaded.config).unwrap();
        assert_eq!(file.notice, Some(notice));
        assert_eq!(kept(), "{");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn says_what_happened_until_the_user_has_read_it() {
        let dir = folder("notice");
        let path = dir.join("profiles.json");
        let open = || ProfilesFile::open(path.clone()).0;
        fs::write(&path, "{").unwrap();
        let first = open().notice.unwrap();
        assert!(first.contains("kept as profiles.json.broken;"));
        assert_eq!(open().notice, Some(first.clone()), "also after a restart");

        fs::write(&path, "[").unwrap();
        let both = open().notice.unwrap();
        assert!(both.starts_with(&first) && both.contains("kept as profiles.json.broken-2;"));
        let kept = |n| fs::read_to_string(store::copy(&path, n)).unwrap();
        assert_eq!([kept(1), kept(2)], ["{", "["]);

        open().dismiss_notice();
        assert_eq!(open().notice, None);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn starts_in_a_folder_that_cannot_be_written() {
        let dir = folder("read-only");
        let path = dir.join("profiles.json");
        block(&dir);
        let (mut file, loaded) = ProfilesFile::open(path.clone());
        assert_eq!(loaded.config, Parted::default());
        assert!(!file.is_up_to_date());
        assert!(loaded.compiled.has_profile("Default"));
        assert!(!loaded.first, "or it would begin anew each time");
        let problem = file.problem.clone().unwrap();
        assert!(problem.starts_with("Profiles cannot be saved: "));
        assert!(problem.contains("profiles.json"), "{problem}");

        unblock(&dir);
        file.save(&loaded.config).unwrap();
        assert_eq!(file.problem, None);
        assert!(file.is_up_to_date());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn keeps_what_is_unfinished_until_the_next_start() {
        let dir = folder("begun");
        let path = dir.join("profiles.json");
        let (mut file, loaded) = ProfilesFile::open(path.clone());
        let mut config = loaded.config.whole();
        let begun = r#"{ "trigger": "", "action": "open", "value": "Word" }"#;
        let bindings = &mut config.profiles[0].bindings;
        bindings.push(serde_json::from_str(begun).unwrap());
        file.save(&config.part(&loaded.config)).unwrap();
        let (file, again) = ProfilesFile::open(path);
        assert_eq!((file.notice, file.problem), (None, None));
        assert_eq!(again.config.whole(), config);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn never_writes_over_profiles_it_could_not_set_aside() {
        let dir = folder("stuck");
        let path = dir.join("profiles.json");
        fs::write(&path, "{").unwrap();
        // Something is in the way, whatever the copy would be called.
        let copies = || (1..=store::COPIES).map(|n| store::copy(&path, n));
        copies().for_each(|copy| fs::create_dir_all(copy.join("full")).unwrap());
        let (mut file, loaded) = ProfilesFile::open(path.clone());
        assert!(
            file.problem
                .clone()
                .unwrap()
                .contains("could not be set aside")
        );
        assert!(file.save(&loaded.config).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "{");

        copies().for_each(|copy| fs::remove_dir_all(copy).unwrap());
        file.save(&loaded.config).unwrap();
        assert_eq!(fs::read_to_string(store::copy(&path, 1)).unwrap(), "{");
        assert!(file.notice.is_some() && file.problem.is_none());
        fs::remove_dir_all(dir).unwrap();
    }
}
