//! Ends the app in good order when the system tells it to, such as at logout.

use std::io::{self, Read};
use std::mem::zeroed;
use std::os::fd::IntoRawFd;
use std::os::unix::net::UnixStream;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicI32, Ordering};
use std::thread;

use anyhow::{Result, ensure};

/// Where the signal handler leaves word: it may do hardly anything itself.
static WORD: AtomicI32 = AtomicI32::new(-1);

extern "C" fn told(_: libc::c_int) {
    // SAFETY: a signal handler may call `write`. The byte lives for the whole call, and
    // the socket is never closed.
    unsafe { libc::write(WORD.load(Ordering::Relaxed), [0_u8].as_ptr().cast(), 1) };
}

/// Calls `end` when the system wants the app to end. The second time, it ends at once.
pub fn on_ending(end: impl FnOnce() + Send + 'static) -> Result<()> {
    let (mut word, writer) = UnixStream::pair()?;
    WORD.store(writer.into_raw_fd(), Ordering::Relaxed);
    for signal in [libc::SIGTERM, libc::SIGHUP] {
        // SAFETY: a zeroed `sigaction` is valid, with an empty mask and no flags. The handler
        // has the signature it is called with, and all pointers live for the calls.
        let done = unsafe {
            let (mut action, mut before): (libc::sigaction, libc::sigaction) = (zeroed(), zeroed());
            action.sa_sigaction = told as extern "C" fn(libc::c_int) as libc::sighandler_t;
            action.sa_flags = libc::SA_RESTART | libc::SA_RESETHAND;
            let done = libc::sigaction(signal, &action, &mut before);
            // Started with `nohup`, to outlive its terminal.
            if before.sa_sigaction == libc::SIG_IGN {
                libc::sigaction(signal, &before, null_mut());
            }
            done
        };
        ensure!(done == 0, io::Error::last_os_error());
    }
    thread::spawn(move || {
        if word.read_exact(&mut [0]).is_ok() {
            end();
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::time::Duration;

    #[test]
    fn hears_that_the_system_ends_it() {
        let (send, ended) = mpsc::channel();
        on_ending(move || send.send(()).unwrap()).unwrap();
        // SAFETY: only sends a signal to this test, which handles it from here on.
        unsafe { libc::raise(libc::SIGTERM) };
        ended.recv_timeout(Duration::from_secs(5)).unwrap();
    }
}
