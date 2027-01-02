//! Hears when something is plugged in or out: its file in `/dev` comes, goes, or is opened up
//! to the user a moment later.

use std::ffi::{CStr, CString};
use std::fs::File;
use std::io::{self, Read};
use std::os::fd::FromRawFd;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;
use std::thread;

use anyhow::{Result, ensure};

/// Calls `tell` each time a keyboard, a mouse or the like comes or goes, for as long as the
/// app runs.
pub fn watch_plugs(tell: impl Fn() + Send + Sync + 'static) -> Result<()> {
    watch(Path::new("/dev"), tell)
}

fn watch(folder: &Path, tell: impl Fn() + Send + 'static) -> Result<()> {
    let path = CString::new(folder.as_os_str().as_bytes())?;
    let what = libc::IN_CREATE | libc::IN_DELETE | libc::IN_ATTRIB;
    // SAFETY: plain calls with a path that ends with a zero. The new handle belongs to the
    // file alone, which closes it.
    let (mut news, watched) = unsafe {
        let handle = libc::inotify_init1(libc::IN_CLOEXEC);
        ensure!(handle >= 0, io::Error::last_os_error());
        let news = File::from_raw_fd(handle);
        (news, libc::inotify_add_watch(handle, path.as_ptr(), what))
    };
    ensure!(watched >= 0, io::Error::last_os_error());
    thread::spawn(move || {
        let mut buffer = [0; 4096];
        while let Ok(read) = news.read(&mut buffer) {
            if is_about_hid(&buffer[..read]) {
                tell();
            }
        }
    });
    Ok(())
}

/// Whether one of these events is about a HID device, or some were lost that may have been.
fn is_about_hid(mut events: &[u8]) -> bool {
    /// Which watch it is, what happened, what belongs together, and how long the name is.
    const HEAD: usize = size_of::<libc::inotify_event>();
    while let Some((head, rest)) = events.split_at_checked(HEAD) {
        let number = |at: usize| {
            let bytes = head[at..].first_chunk().copied();
            u32::from_ne_bytes(bytes.unwrap_or_default())
        };
        let (what, length) = (number(4), number(12) as usize);
        let Some((name, rest)) = rest.split_at_checked(length) else {
            return false;
        };
        let name = CStr::from_bytes_until_nul(name).unwrap_or_default();
        if what & libc::IN_Q_OVERFLOW != 0 || name.to_bytes().starts_with(b"hidraw") {
            return true;
        }
        events = rest;
    }
    false
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::sync::mpsc;
    use std::time::Duration;

    use super::*;

    #[test]
    fn hears_of_keyboards_that_come_and_go() {
        let folder = std::env::temp_dir().join(format!("rust-via-plugs-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let (told, news) = mpsc::channel();
        watch(&folder, move || _ = told.send(())).unwrap();
        let heard = || news.recv_timeout(Duration::from_secs(10)).is_ok();

        fs::write(folder.join("tty7"), "").unwrap();
        assert!(news.recv_timeout(Duration::from_millis(50)).is_err());
        let keyboard = folder.join("hidraw3");
        fs::write(&keyboard, "").unwrap();
        assert!(heard(), "it is there");
        let mut rights = fs::metadata(&keyboard).unwrap().permissions();
        rights.set_readonly(true);
        fs::set_permissions(&keyboard, rights).unwrap();
        assert!(heard(), "who may use it is settled");
        fs::remove_file(&keyboard).unwrap();
        assert!(heard(), "it is gone");
        fs::remove_dir_all(&folder).unwrap();
        assert!(watch(&folder, || ()).is_err(), "no such folder");
    }

    #[test]
    fn looks_rather_than_miss_something() {
        let event = |what: u32, name: &str| {
            let mut event = 1_u32.to_ne_bytes().to_vec();
            let numbers = [what, 0, name.len() as u32 + 1];
            event.extend(numbers.into_iter().flat_map(u32::to_ne_bytes));
            event.extend(name.bytes().chain([0]));
            event
        };
        let all = [
            event(libc::IN_CREATE, "a"),
            event(libc::IN_CREATE, "hidraw0"),
        ]
        .concat();
        assert!(is_about_hid(&all));
        assert!(!is_about_hid(&event(libc::IN_CREATE, "input")));
        assert!(is_about_hid(&event(libc::IN_Q_OVERFLOW, "")));
        assert!(!is_about_hid(&all[..20]), "cut off");
        assert!(!is_about_hid(&[]));
    }
}
