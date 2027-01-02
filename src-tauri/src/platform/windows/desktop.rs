//! Windows on the desktop: which is in front, bringing one there and moving it.

use std::time::Duration;
use std::{mem, ptr};

use anyhow::{Result, bail, ensure};
use windows_sys::Win32::Foundation::{CloseHandle, HWND, LPARAM, RECT};
use windows_sys::Win32::Graphics::Dwm::{
    DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute,
};
use windows_sys::Win32::Security::{
    GetSidSubAuthority, GetSidSubAuthorityCount, GetTokenInformation, TOKEN_MANDATORY_LABEL,
    TOKEN_QUERY, TokenIntegrityLevel,
};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcessId, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION,
    QueryFullProcessImageNameW,
};
use windows_sys::Win32::UI::Shell::{
    SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SHELLEXECUTEINFOW, ShellExecuteExW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    ASFW_ANY, AllowSetForegroundWindow, EnumWindows, FindWindowExW, GA_ROOTOWNER, GW_OWNER,
    GWL_EXSTYLE, GetAncestor, GetClassNameW, GetForegroundWindow, GetShellWindow, GetWindow,
    GetWindowLongW, GetWindowRect, GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId,
    HWND_NOTOPMOST, HWND_TOPMOST, IsHungAppWindow, IsIconic, IsWindowVisible, IsZoomed,
    SHOW_WINDOW_CMD, SW_MAXIMIZE, SW_MINIMIZE, SW_RESTORE, SW_SHOWNORMAL, SWP_ASYNCWINDOWPOS,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SetForegroundWindow, SetWindowPos,
    ShowWindow, ShowWindowAsync, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
};
use windows_sys::w;

use super::answering::{answers, ensure_answers};
use super::apps::in_shell;
use super::hook::FRONT;
use super::{Output, screens};
use crate::actions::{Move, Turn};
use crate::platform::apps::{Program, file_name};
use crate::platform::places::{self, Movable};
use crate::platform::round::{Go, Windows};
use crate::platform::start_menu::started;
use crate::platform::store_apps::{self, Owned};
use crate::platform::{Area, NO_WINDOW, NOT_OWN_WINDOW, Title};

pub struct Foreground;

impl Foreground {
    pub fn new() -> Self {
        Self
    }

    /// The program file name of the app in front, such as `Code.exe`.
    pub fn app(&mut self) -> Option<String> {
        // SAFETY: a plain query.
        program(unsafe { GetForegroundWindow() })
    }

    /// The title of its window. Windows always tells.
    pub fn title(&mut self) -> Option<Title> {
        // SAFETY: a plain query.
        let window = unsafe { GetForegroundWindow() };
        Some(Title {
            window: window as usize as u64,
            text: title(window),
        })
    }

    /// Waits until another window comes to the front, but no longer than this. Tells whether
    /// one did.
    pub fn wait(&mut self, longest: Duration) -> bool {
        FRONT.wait(longest)
    }

    /// None is kept.
    pub fn forget_titles(&mut self) {}

    /// Windows always tells.
    pub fn problem(&self) -> Option<String> {
        None
    }
}

/// The app in front right now. In the old console that is the console, as it is what keys
/// go to, and not the program that runs in it.
pub fn app_in_front() -> Option<String> {
    // SAFETY: a plain query.
    let window = unsafe { GetForegroundWindow() };
    match is_console(window) {
        true => Some("conhost.exe".into()),
        false => program(window),
    }
}

/// Whether it is a window of the old console.
pub(super) fn is_console(window: HWND) -> bool {
    let mut class = [0u16; 32];
    // SAFETY: a plain query; the buffer and its length match.
    let len = unsafe { GetClassNameW(window, class.as_mut_ptr(), class.len() as i32) };
    String::from_utf16_lossy(&class[..len.max(0) as usize]) == "ConsoleWindowClass"
}

/// The program file name of a window. For a Store app that is the app itself.
pub(super) fn program(window: HWND) -> Option<String> {
    program_file(window).map(|path| file_name(&path).to_owned())
}

/// The same with its whole path.
fn program_file(window: HWND) -> Option<String> {
    let owner = owner(window)?;
    if !store_apps::is_frame(&owner) {
        return Some(owner);
    }
    let [inside, loose] = [window, ptr::null_mut()].map(store_app_windows);
    store_apps::content(&title(window), &inside, &loose)
}

/// The own windows of Store apps in a frame, or those in none.
fn store_app_windows(frame: HWND) -> Vec<Owned> {
    let mut found = Vec::new();
    let mut last = ptr::null_mut();
    loop {
        let class = w!("Windows.UI.Core.CoreWindow");
        // SAFETY: a plain query with a constant string. It ends when `last` is gone.
        last = unsafe { FindWindowExW(frame, last, class, ptr::null()) };
        if last.is_null() {
            return found;
        }
        let title = title(last);
        found.extend(owner(last).map(|program| Owned { program, title }));
    }
}

fn title(window: HWND) -> String {
    // Browsers put the name of the site at the end, after that of the page.
    let mut text = [0u16; 1024];
    // SAFETY: the buffer and its length match.
    let len = unsafe { GetWindowTextW(window, text.as_mut_ptr(), text.len() as i32) };
    String::from_utf16_lossy(&text[..len.max(0) as usize])
}

/// The program of the process that made a window, with its whole path.
fn owner(window: HWND) -> Option<String> {
    if window.is_null() {
        return None;
    }
    // SAFETY: plain Win32 calls; the buffer and its length match, and the handle is closed.
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(window, &mut pid);
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            return None;
        }
        let mut path = [0u16; 1024];
        let mut len = path.len() as u32;
        let found = QueryFullProcessImageNameW(process, 0, path.as_mut_ptr(), &mut len) != 0;
        CloseHandle(process);
        let path = String::from_utf16_lossy(&path[..len as usize]);
        found.then_some(path)
    }
}

/// Whether the program in front has more rights than this one, such as one that runs as
/// administrator: Windows does not tell about the keys it gets then.
pub(super) fn front_is_out_of_reach() -> bool {
    let mut process = 0;
    // SAFETY: plain queries.
    let own = unsafe {
        let window = GetForegroundWindow();
        // Only for a moment, while another one takes its place.
        if window.is_null() {
            return false;
        }
        GetWindowThreadProcessId(window, &mut process);
        GetCurrentProcessId()
    };
    let (Some(own), front) = (rights(own), rights(process)) else {
        return false;
    };
    // Windows may refuse to answer about just such a program.
    front.is_none_or(|front| front > own)
}

/// How much a program may do: its integrity level.
fn rights(process: u32) -> Option<u32> {
    // SAFETY: plain Win32 calls, and each handle is closed. The buffer is aligned for the
    // label, and large enough for it and the longest SID. That lives in the buffer, and its
    // last part exists.
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, process);
        if process.is_null() {
            return None;
        }
        let mut token = ptr::null_mut();
        let opened = OpenProcessToken(process, TOKEN_QUERY, &mut token) != 0;
        CloseHandle(process);
        if !opened {
            return None;
        }
        let mut buffer = [0_u64; 16];
        let size = size_of_val(&buffer) as u32;
        let into = buffer.as_mut_ptr().cast();
        let told = GetTokenInformation(token, TokenIntegrityLevel, into, size, &mut 0) != 0;
        CloseHandle(token);
        if !told {
            return None;
        }
        let sid = (*buffer.as_ptr().cast::<TOKEN_MANDATORY_LABEL>()).Label.Sid;
        let last = u32::from(*GetSidSubAuthorityCount(sid)).checked_sub(1)?;
        Some(*GetSidSubAuthority(sid, last))
    }
}

/// Whether `raise` can do anything here.
pub fn can_raise() -> bool {
    true
}

/// Has `choose` pick one of a program's windows, and shows or minimises it. `false` when
/// there is none.
pub fn raise(
    app: &Program,
    by_key: bool,
    choose: impl FnOnce(&Windows) -> Option<Go>,
) -> Result<bool> {
    let ours = |&window: &HWND| program_file(window).is_some_and(|file| app.is(&file));
    let number = |window: HWND| window as usize as u64;
    let all: Vec<u64> = windows().into_iter().filter(ours).map(number).collect();
    // SAFETY: plain queries. A dialogue in front stands for the window it belongs to.
    let front = number(unsafe { GetAncestor(GetForegroundWindow(), GA_ROOTOWNER) });
    let front = Some(front).filter(|front| all.contains(front));
    match choose(&Windows { all, front }) {
        None => return Ok(false),
        Some(Go::Minimize(window)) => {
            let window = window as usize as HWND;
            ensure_answers(window)?;
            // SAFETY: a plain call; it does nothing to a window that is gone.
            unsafe { ShowWindow(window, SW_MINIMIZE) };
        }
        Some(Go::Show(window)) => show(window as usize as HWND, &app.id, by_key)?,
    }
    Ok(true)
}

/// Has Windows take this program for the one that had the last input, which may choose the window
/// in front. Windows also takes it for somebody at the computer: lights and screen come back on.
/// So it is only for what somebody has pressed a key for.
fn have_last_input() {
    Output.mask();
}

fn show(window: HWND, app: &str, by_key: bool) -> Result<()> {
    if by_key {
        have_last_input();
    }
    // SAFETY: plain calls; they do nothing to a window that is gone.
    let raised = unsafe {
        if IsIconic(window) != 0 {
            ensure_answers(window)?;
            ShowWindow(window, SW_RESTORE);
        }
        SetForegroundWindow(window) != 0
    };
    // Otherwise its button on the taskbar flashes, and nobody waits for it.
    ensure!(
        raised || !by_key,
        "Windows did not let \"{app}\" come to the front"
    );
    Ok(())
}

/// The windows a user would switch between, the last used first.
fn windows() -> Vec<HWND> {
    unsafe extern "system" fn found(window: HWND, list: LPARAM) -> i32 {
        // SAFETY: `list` is the vector passed to EnumWindows below, alive for the
        // whole call; the rest are plain queries.
        unsafe {
            let mut cloaked = 0u32;
            let style = GetWindowLongW(window, GWL_EXSTYLE) as u32;
            DwmGetWindowAttribute(window, DWMWA_CLOAKED as u32, (&raw mut cloaked).cast(), 4);
            if IsWindowVisible(window) != 0
                && GetWindow(window, GW_OWNER).is_null()
                && GetWindowTextLengthW(window) > 0
                && cloaked == 0
                && style & WS_EX_TOOLWINDOW == 0
                // The desktop, which belongs to the program that shows folders.
                && window != GetShellWindow()
            {
                (*(list as *mut Vec<HWND>)).push(window);
            }
        }
        1
    }
    let mut list: Vec<HWND> = Vec::new();
    // SAFETY: the callback only runs during this call, while `list` is alive.
    unsafe { EnumWindows(Some(found), (&raw mut list) as LPARAM) };
    list
}

/// Starts a program by its name or path, or opens a link.
pub fn start(program: &str, by_key: bool) -> Result<()> {
    if by_key {
        allow_in_front();
    }
    in_shell(|| execute(program))?
}

/// Lets what is about to start come to the front. Otherwise Windows allows that only to the
/// program in front and what it started itself. It ends with the next key or click that goes
/// to another program. Where Windows refuses, the app opens all the same.
fn allow_in_front() {
    // Nobody else may allow it.
    have_last_input();
    // Everybody, as it need not be the program started: many only tell one that runs already,
    // and Windows itself starts those of the Store.
    // SAFETY: a plain call.
    unsafe { AllowSetForegroundWindow(ASFW_ANY) };
}

fn execute(program: &str) -> Result<()> {
    let program: Vec<u16> = program.encode_utf16().chain([0]).collect();
    let mut what = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        // This thread ends right after, and what it left to be done later would be lost.
        fMask: SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
        lpFile: program.as_ptr(),
        nShow: SW_SHOWNORMAL,
        ..SHELLEXECUTEINFOW::default()
    };
    // SAFETY: `program` ends with a zero and outlives the call; everything else may be null.
    if unsafe { ShellExecuteExW(&mut what) } != 0 {
        return Ok(());
    }
    started(what.hInstApp as usize)
}

/// Moves the window in front.
pub fn place_window(to: Move) -> Result<()> {
    // SAFETY: a plain query.
    let mut window = Front(unsafe { GetForegroundWindow() });
    ensure!(!window.0.is_null(), NO_WINDOW);
    match to {
        Move::Minimize => window.show(SW_MINIMIZE),
        Move::Maximize(turn) => window.maximize(turn.after(window.is_zoomed())),
        _ => {
            let usable: Vec<Area> = screens()?.iter().map(|screen| screen.usable).collect();
            let before = bounds(window.0);
            let placed = places::place(&mut window, &usable, to);
            // Windows does not always tell when it does nothing.
            let moved = bounds(window.0) != before;
            ensure!(moved || !front_is_out_of_reach(), REFUSED);
            placed
        }
    }
}

const REFUSED: &str = "Windows did not let this window move; does its app run as administrator?";

/// The window to move. All is asked of it without waiting, as it may hang and would take
/// every hotkey with it.
struct Front(HWND);

impl Front {
    fn is_zoomed(&self) -> bool {
        // SAFETY: a plain query.
        unsafe { IsZoomed(self.0) != 0 }
    }

    fn show(&self, how: SHOW_WINDOW_CMD) -> Result<()> {
        // SAFETY: a plain call; it fails for a window that is gone.
        ensure!(unsafe { ShowWindowAsync(self.0, how) } != 0, REFUSED);
        Ok(())
    }
}

impl Movable for Front {
    /// Since it last was busy.
    const PATIENCE: Duration = Duration::from_millis(100);
    /// Windows tells it the scale of the display it has come to (`WM_DPICHANGED`), and apps
    /// then take the size that goes with it, whatever size they were given.
    const RESCALES: bool = true;

    fn id(&self) -> u64 {
        self.0 as usize as u64
    }

    fn answers(&mut self) -> Result<bool> {
        let answers = answers(self.0);
        // After five seconds Windows itself no longer believes in it.
        // SAFETY: a plain query.
        let hangs = !answers && unsafe { IsHungAppWindow(self.0) } != 0;
        ensure!(!hangs, "the app does not answer");
        Ok(answers)
    }

    fn area(&mut self) -> Result<Area> {
        Ok(bounds(self.0).1)
    }

    fn is_maximized(&self, _: Area) -> bool {
        self.is_zoomed()
    }

    fn maximize(&mut self, on: bool) -> Result<()> {
        self.show(if on { SW_MAXIMIZE } else { SW_RESTORE })
    }

    fn ask(&mut self, to: Area) -> Result<()> {
        // Its borders have another width on each display.
        let (outer, seen) = bounds(self.0);
        let Area {
            x,
            y,
            width,
            height,
        } = to.with_borders_of(outer, seen);
        let flags = SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS;
        // SAFETY: a plain call; it fails for a window that is gone.
        let asked = unsafe { SetWindowPos(self.0, ptr::null_mut(), x, y, width, height, flags) };
        ensure!(asked != 0, REFUSED);
        Ok(())
    }
}

/// Keeps the window in front above all others, or lets go of it. Tells which it is then.
pub fn keep_on_top(turn: Turn) -> Result<bool> {
    let window = window_in_front()?;
    ensure_answers(window)?;
    // SAFETY: a plain query.
    let is_on_top = || unsafe { GetWindowLongW(window, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST != 0 };
    let on = turn.after(is_on_top());
    let place = if on { HWND_TOPMOST } else { HWND_NOTOPMOST };
    let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
    // SAFETY: a plain call; it fails for a window that is gone.
    unsafe { SetWindowPos(window, place, 0, 0, 0, 0, flags) };
    if is_on_top() != on {
        ensure!(
            !front_is_out_of_reach(),
            "Windows does not let others do that to the window of an app that runs as administrator"
        );
        bail!("Windows did not do that to this window");
    }
    Ok(on)
}

/// The window the user works in. A dialogue stands for the one it belongs to.
fn window_in_front() -> Result<HWND> {
    let mut process = 0;
    // SAFETY: plain queries.
    let (window, own) = unsafe {
        let front = GetForegroundWindow();
        let owner = GetAncestor(front, GA_ROOTOWNER);
        // Some programs have an owner that nobody sees.
        let window = if IsWindowVisible(owner) != 0 {
            owner
        } else {
            front
        };
        // The desktop and the taskbar can be in front, too.
        let is_one = GetWindowTextLengthW(window) > 0 && window != GetShellWindow();
        ensure!(is_one, NO_WINDOW);
        GetWindowThreadProcessId(window, &mut process);
        (window, process == GetCurrentProcessId())
    };
    ensure!(!own, NOT_OWN_WINDOW);
    Ok(window)
}

/// Where a window is: with its invisible borders, and as it looks.
fn bounds(window: HWND) -> (Area, Area) {
    // SAFETY: both calls fill in a RECT of the size they are told.
    unsafe {
        let mut outer: RECT = mem::zeroed();
        GetWindowRect(window, &mut outer);
        let mut seen = outer;
        let attribute = DWMWA_EXTENDED_FRAME_BOUNDS as u32;
        let size = mem::size_of::<RECT>() as u32;
        DwmGetWindowAttribute(window, attribute, (&raw mut seen).cast(), size);
        (outer.into(), seen.into())
    }
}

/// What is open now. Nothing tells which programs or titles those are.
#[cfg(test)]
mod tests {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};

    use super::*;

    #[test]
    fn names_the_app_in_front() {
        for app in [Foreground::new().app(), app_in_front()] {
            // There is none on a computer that nobody uses, and for a moment between two.
            println!("an app in front: {}", app.is_some());
            let is_name = |app: String| !app.is_empty() && !app.contains(['\\', '/', '\0']);
            assert!(app.is_none_or(is_name), "not the name of a program");
        }
    }

    #[test]
    fn knows_the_programs_of_the_open_windows() {
        let all = windows();
        let known = all.iter().filter_map(|window| program(*window)).count();
        println!("{} windows, and the programs of {known}", all.len());
        for window in all {
            let (outer, seen) = bounds(window);
            assert!(outer.width >= 0 && seen.width >= 0);
        }
    }

    #[test]
    fn knows_its_own_rights() {
        // SAFETY: a plain query.
        let own = unsafe { GetCurrentProcessId() };
        // From untrusted (0) over medium (0x2000) to those of Windows itself (0x4000).
        let own = rights(own).unwrap();
        assert!((0..=0x5000).contains(&own), "{own:#x}");
        assert_eq!(rights(u32::MAX), None, "no such program");
    }

    #[test]
    #[ignore = "asks Windows to start a program that does not exist; run it by hand with --ignored"]
    fn says_when_there_is_no_such_program() {
        let error = start(r"C:\no\such\app.exe", false).unwrap_err();
        assert!(error.is::<std::io::Error>(), "{error:#}");
    }

    #[test]
    #[ignore = "taps a key that no app knows; run it by hand with --ignored, hands off the keyboard and the mouse"]
    fn only_a_key_counts_as_somebody_at_the_computer() {
        let last_input = || {
            let mut last = LASTINPUTINFO {
                cbSize: size_of::<LASTINPUTINFO>() as u32,
                dwTime: 0,
            };
            // SAFETY: a plain query; `last` says how large it is.
            assert!(unsafe { GetLastInputInfo(&mut last) } != 0);
            last.dwTime
        };
        // Long enough for Windows' clock to go on, and to have taken the key in.
        let wait = || std::thread::sleep(Duration::from_millis(200));
        let before = last_input();
        for (by_key, counts) in [(false, false), (true, true)] {
            wait();
            assert!(start(r"C:\no\such\app.exe", by_key).is_err());
            wait();
            assert_eq!(last_input() != before, counts, "by a key: {by_key}");
        }
    }
}
