//! Watches every key press with a low-level keyboard hook, and carries out what bound
//! keys do. It all happens on one thread, so everything keeps its order.

use std::cell::{Cell, RefCell};
use std::sync::mpsc::Sender;
use std::sync::{Arc, LazyLock, Mutex, OnceLock};
use std::time::{Duration, Instant};
use std::{mem, ptr, thread};

use anyhow::Result;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, WINEVENTPROC};
use windows_sys::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::StationsAndDesktops::{
    GetThreadDesktop, GetUserObjectInformationW, UOI_IO,
};
use windows_sys::Win32::System::SystemInformation::GetTickCount;
use windows_sys::Win32::System::Threading::{
    GetCurrentThread, GetCurrentThreadId, SetThreadPriority, THREAD_PRIORITY_TIME_CRITICAL,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, MAPVK_VK_TO_VSC_EX, MapVirtualKeyW, VK_LBUTTON, VK_LSHIFT, VK_LWIN,
    VK_MBUTTON, VK_MENU, VK_RBUTTON, VK_RMENU, VK_RWIN, VK_SHIFT,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, EVENT_SYSTEM_DESKTOPSWITCH, EVENT_SYSTEM_FOREGROUND, GetMessageW, HC_ACTION,
    HHOOK, KBDLLHOOKSTRUCT, KillTimer, LLKHF_EXTENDED, LLKHF_INJECTED, MSG, PostThreadMessageW,
    SetTimer, SetWindowsHookExW, UnhookWindowsHookEx, WH_KEYBOARD_LL, WINEVENT_OUTOFCONTEXT,
    WM_APP, WM_KEYDOWN, WM_SYSKEYDOWN, WM_TIMER,
};
use windows_sys::core::BOOL;

use super::desktop::front_is_out_of_reach;
use super::{OURS, Output};
use crate::device::{Bell, Connection};
use crate::engine::{Engine, Press, Step};
use crate::keys::Key;
use crate::lock;
use crate::platform::dropped::{is_late, note_dropped};
use crate::platform::line::Line;
use crate::platform::{Problem, dispatch};
use crate::worker::Task;

/// Milliseconds until the hook is put in place anew, and until the next try when it
/// could not be.
const RENEW: u32 = 60_000;
const RETRY: u32 = 1_000;
/// After so many tries it is renewed although a key seems to be down. Some keys, such as
/// the one that switches to Japanese, look like that for ever.
const TRIES: u32 = 30;
/// How often to look whether a macro has ended that modifiers were let go for, and whether
/// this app still hears the keys while one of them holds the microphone.
const LOOK: Duration = Duration::from_millis(200);
/// The scan code of the left Ctrl that Windows adds to AltGr. No key has it.
const CTRL_OF_ALT_GR: u32 = 0x21D;

struct Hook {
    engine: Arc<Mutex<Engine>>,
    later: Sender<Task>,
}

static HOOK: OnceLock<Hook> = OnceLock::new();
/// Rings when another window comes to the front.
pub(super) static FRONT: LazyLock<Bell> = LazyLock::new(Bell::default);

thread_local! {
    /// Wakes the hook's thread when a key is due, once it was needed.
    static TIMER: Cell<usize> = const { Cell::new(0) };
    /// The timer that puts the hook in place anew.
    static RENEWAL: Cell<usize> = const { Cell::new(0) };
    static LINE: RefCell<Line> = RefCell::default();
    /// Windows may tell about a key while others are being typed.
    static TYPING: Cell<bool> = const { Cell::new(false) };
}

/// Watches every key press, carrying out what bound keys do.
pub fn watch_keys(
    engine: Arc<Mutex<Engine>>,
    _keyboard: Arc<Connection>,
    later: Sender<Task>,
    problem: Problem,
) -> Output {
    if HOOK.set(Hook { engine, later }).is_ok() {
        thread::spawn(move || {
            hurry();
            match install() {
                Some(hook) => watch(hook),
                None => {
                    *lock(&problem) =
                        Some("Key bindings are off: Windows refused to report key presses.".into());
                }
            }
        });
    }
    Output
}

/// The hook always sees the keys, of every keyboard.
pub fn watches_keys(_: &Engine) -> bool {
    true
}

pub fn can_watch_keys(_: (u16, u16)) -> Result<()> {
    Ok(())
}

/// Goes before everything else, as Windows drops a hook that answers late. AutoHotkey does the
/// same.
fn hurry() {
    // SAFETY: a plain call about this very thread.
    unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL) };
}

fn install() -> Option<HHOOK> {
    // SAFETY: the hook procedure has the required signature. It only runs while the
    // thread that calls this waits for messages.
    let hook = unsafe {
        let module = GetModuleHandleW(ptr::null());
        SetWindowsHookExW(WH_KEYBOARD_LL, Some(on_key), module, 0)
    };
    (!hook.is_null()).then_some(hook)
}

fn watch(mut hook: HHOOK) {
    // SAFETY: the usual message loop. The timer belongs to this thread.
    unsafe {
        let mut tries = 0;
        let renewal = SetTimer(ptr::null_mut(), 0, RENEW, None);
        RENEWAL.set(renewal);
        listen(EVENT_SYSTEM_DESKTOPSWITCH, Some(on_desktop_switch));
        listen(EVENT_SYSTEM_FOREGROUND, Some(on_other_window));
        let mut msg: MSG = mem::zeroed();
        while GetMessageW(&mut msg, ptr::null_mut(), 0, 0) > 0 {
            match msg.message {
                WM_APP => type_on(),
                WM_TIMER if msg.wParam == renewal => {
                    // Better that a key repeats like a new one than that the microphone stays on.
                    let at_any_rate = tries >= TRIES || talks();
                    let renewed = renew(&mut hook, at_any_rate);
                    tries = if renewed { 0 } else { tries + 1 };
                    let next = if renewed && !talks() { RENEW } else { RETRY };
                    SetTimer(ptr::null_mut(), renewal, next, None);
                }
                WM_TIMER => on_time(),
                _ => {}
            }
        }
    }
}

/// Has Windows tell this thread about an event, while it waits for messages. Unlike the hook
/// for keys this one stays, as nobody waits for it: Windows queues what it has to tell.
fn listen(event: u32, tell: WINEVENTPROC) -> HWINEVENTHOOK {
    // SAFETY: a plain call. The procedure is part of this program, as it has to be out of
    // context, and its type is the required one.
    unsafe { SetWinEventHook(event, event, None, tell, 0, 0, WINEVENT_OUTOFCONTEXT) }
}

/// Windows drops a hook that took too long, without a word. So a new one takes its place now
/// and then, and soon after a late answer. This thread hears about keys only while it waits
/// for messages, so none gets past both hooks, and none is seen by both.
fn renew(hook: &mut HHOOK, at_any_rate: bool) -> bool {
    // A key that went down unseen has to come up first: its repeats would look new.
    if is_typing() || !at_any_rate && unseen_key_is_down() {
        return false;
    }
    let Some(new) = install() else { return false };
    // SAFETY: the old one is used nowhere else.
    if unsafe { UnhookWindowsHookEx(mem::replace(hook, new)) } == 0 {
        // It seems to be gone already, and with it whatever happened to the keys held then.
        note_dropped();
        let_go_of_all();
    }
    true
}

/// Whether a key is down that the engine knows nothing about.
fn unseen_key_is_down() -> bool {
    // Without the mouse buttons, and without Shift, Ctrl and Alt of either side.
    let keys = (0x08..0xFF).filter(|vk| !(0x10..=0x12).contains(vk));
    // SAFETY: a plain query; the high bit is set while the key is down.
    let down: Vec<i32> = keys
        .filter(|&vk| unsafe { GetAsyncKeyState(vk) } < 0)
        .collect();
    let Some(hook) = HOOK.get() else { return false };
    let engine = lock(&hook.engine);
    down.into_iter().any(|vk| {
        // SAFETY: a plain query.
        let code = unsafe { MapVirtualKeyW(vk as u32, MAPVK_VK_TO_VSC_EX) };
        !Key::from_scan_code(code as u16).is_some_and(|key| engine.holds(key))
    })
}

/// Whether Windows thinks a modifier key is down.
fn is_down(key: Key) -> bool {
    // Virtual keys of LCtrl, LShift, LAlt, LWin, RCtrl, RShift, RAlt and RWin.
    const VK: [i32; 8] = [0xA2, 0xA0, 0xA4, 0x5B, 0xA3, 0xA1, 0xA5, 0x5C];
    let vk = key.0.checked_sub(0xE0).and_then(|i| VK.get(usize::from(i)));
    // SAFETY: a plain query; the high bit is set while the key is down.
    vk.is_some_and(|&vk| unsafe { GetAsyncKeyState(vk) } < 0)
}

/// Whether the mouse was clicked since the last call. Windows tells one program only, so
/// now and then another one may have heard of it instead.
fn was_clicked() -> bool {
    // SAFETY: a plain query. The high bit is set while the button is down, and the lowest
    // one when it was meanwhile.
    let asked = [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON]
        .map(|button| unsafe { GetAsyncKeyState(button.into()) } != 0);
    asked.contains(&true)
}

/// Whether this app's desktop has the keyboard now, and not the lock screen or a question
/// for the administrator. Elsewhere, letting go of keys has no effect.
fn is_on_screen() -> bool {
    let mut on_screen: BOOL = 1;
    // SAFETY: the desktop of this very thread, whose handle nobody has to close. The
    // answer is a BOOL, and stays as it is when there is none.
    unsafe {
        GetUserObjectInformationW(
            GetThreadDesktop(GetCurrentThreadId()),
            UOI_IO,
            (&raw mut on_screen).cast(),
            size_of::<BOOL>() as u32,
            ptr::null_mut(),
        );
    }
    on_screen != 0
}

/// The lock screen came or went, or a question for the administrator: keys that are let
/// go there go unseen.
unsafe extern "system" fn on_desktop_switch(
    _: HWINEVENTHOOK,
    _: u32,
    _: HWND,
    _: i32,
    _: i32,
    _: u32,
    _: u32,
) {
    if is_on_screen() {
        let_go_of_all();
    }
}

/// Another window came to the front. Which one is for others to find out: every key waits for
/// this thread, and this may be one of many.
unsafe extern "system" fn on_other_window(
    _: HWINEVENTHOOK,
    _: u32,
    _: HWND,
    _: i32,
    _: i32,
    _: u32,
    _: u32,
) {
    FRONT.ring();
}

fn let_go_of_all() {
    let Some(hook) = HOOK.get() else { return };
    let steps = lock(&hook.engine).let_go_of_all(Instant::now());
    carry_out(steps);
}

fn carry_out(steps: Vec<Step>) {
    LINE.with_borrow_mut(|line| line.add(steps));
    type_on();
}

/// Types a few keys. Longer texts go on after the keys that were pressed meanwhile were
/// heard, so that Windows never waits for long.
fn type_on() {
    let Some(hook) = HOOK.get() else { return };
    if TYPING.replace(true) {
        return;
    }
    let few = LINE.with_borrow_mut(Line::take);
    dispatch(few, &mut Output, &hook.later);
    TYPING.set(false);
    if is_typing() {
        // SAFETY: only posts a message to this thread.
        unsafe { PostThreadMessageW(GetCurrentThreadId(), WM_APP, 0, 0) };
    }
}

/// Whether what comes next has to wait for its turn.
fn is_typing() -> bool {
    TYPING.get() || !LINE.with_borrow(Line::is_empty)
}

/// Calls `on_time` when a key that is held has to be decided about. It runs on
/// the hook's own thread, so it cannot get in the way of the next key.
fn set_timer(deadline: Instant) {
    let ms = deadline
        .saturating_duration_since(Instant::now())
        .as_millis() as u32;
    // SAFETY: a timer without a window or a procedure: it only posts WM_TIMER to
    // this thread. Passing its id again moves it.
    TIMER.set(unsafe { SetTimer(ptr::null_mut(), TIMER.get(), ms + 1, None) });
}

fn talks() -> bool {
    HOOK.get().is_some_and(|hook| lock(&hook.engine).talks())
}

/// Whether Windows tells about keys now: not on the lock screen, and not while a program
/// with more rights than this one is in front.
fn hears_keys() -> bool {
    is_on_screen() && !front_is_out_of_reach()
}

/// When something is due without another key.
fn next_look(engine: &Engine) -> Option<Instant> {
    let looks = engine.has_lifted() || engine.talks();
    let look = looks.then(|| Instant::now() + LOOK);
    engine.deadline().into_iter().chain(look).min()
}

fn on_time() {
    let Some(hook) = HOOK.get() else { return };
    // Asked before the engine is locked, as Windows may take its time.
    if talks() && !hears_keys() {
        lock(&hook.engine).stop_talking();
    }
    let steps = lock(&hook.engine).on_time(Instant::now());
    carry_out(steps);
    let next = next_look(&lock(&hook.engine));
    match next {
        Some(next) => set_timer(next),
        // SAFETY: stops this thread's own timer.
        None => _ = unsafe { KillTimer(ptr::null_mut(), TIMER.take()) },
    }
}

/// Handles a key press. `false` lets it through.
fn handle(info: &KBDLLHOOKSTRUCT, down: bool) -> bool {
    if info.scanCode == CTRL_OF_ALT_GR {
        let engine = HOOK.get().map(|hook| lock(&hook.engine));
        return engine.is_some_and(|mut engine| engine.keeps_ctrl_of_alt_gr(down));
    }
    let extended = match info.flags & LLKHF_EXTENDED {
        0 => 0,
        _ => 0xE000,
    };
    let key = Key::from_scan_code(info.scanCode as u16 | extended);
    let (Some(hook), Some(key)) = (HOOK.get(), key) else {
        return false;
    };
    let (steps, next, talks) = {
        let mut engine = lock(&hook.engine);
        // While something waits to be typed, Windows does not know yet what is down.
        if down && !is_typing() {
            engine.forget_released(is_down);
        }
        if down && engine.follows_last_word() && was_clicked() {
            engine.forget_last_word();
        }
        let steps = engine.on_key(key, down, Instant::now());
        (steps, next_look(&engine), engine.talks())
    };
    if let Some(next) = next {
        set_timer(next);
    }
    if talks {
        renew_soon();
    }
    let itself = || {
        let press = if down { Press::Down } else { Press::Up };
        vec![Step::Key(key, press)]
    };
    let steps = steps.or_else(|| is_typing().then(itself));
    let handled = steps.is_some();
    carry_out(steps.unwrap_or_default());
    handled
}

/// Sees whether Windows has dropped the hook, once no key has come for a moment.
fn renew_soon() {
    // SAFETY: moves this thread's own timer.
    unsafe { SetTimer(ptr::null_mut(), RENEWAL.get(), RETRY, None) };
}

/// Another program types. Some rewrite words, such as those for Vietnamese, or make another
/// key a Backspace.
fn meet_others(key: u16) {
    let is_modifier = matches!(key, VK_SHIFT..=VK_MENU | VK_LSHIFT..=VK_RMENU | VK_LWIN | VK_RWIN);
    if !is_modifier && let Some(hook) = HOOK.get() {
        lock(&hook.engine).meet_others();
    }
}

unsafe extern "system" fn on_key(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        // SAFETY: for HC_ACTION, `lparam` points at a KBDLLHOOKSTRUCT.
        let info = unsafe { &*(lparam as *const KBDLLHOOKSTRUCT) };
        let down = matches!(wparam as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
        // Typed by software, including this app: let it through untouched.
        if info.flags & LLKHF_INJECTED != 0 {
            if down && info.dwExtraInfo != OURS {
                meet_others(info.vkCode as u16);
            }
        } else {
            let handled = handle(info, down);
            // SAFETY: a plain query.
            if is_late(info.time, unsafe { GetTickCount() }) {
                renew_soon();
            }
            if handled {
                return 1;
            }
        }
    }
    // SAFETY: passes the event on unchanged, as the hook chain requires.
    unsafe { CallNextHookEx(ptr::null_mut(), code, wparam, lparam) }
}

#[cfg(test)]
mod tests {
    use windows::Win32::UI::Accessibility::UnhookWinEvent;

    use super::*;

    #[test]
    fn windows_takes_the_wish_to_hear_of_another_window_in_front() {
        let hook = listen(EVENT_SYSTEM_FOREGROUND, Some(on_other_window));
        // SAFETY: it belongs to this thread and is used nowhere else.
        assert!(!hook.is_invalid() && unsafe { UnhookWinEvent(hook) }.as_bool());
    }

    /// What `renew` goes by to tell a hook that was dropped.
    #[test]
    #[ignore = "watches the keys of the computer for an instant; run it by hand with --ignored"]
    fn a_hook_that_is_gone_cannot_be_taken_away() {
        let hook = install().unwrap();
        // SAFETY: it is used nowhere else, and Windows refuses the handle the second time.
        let taken = unsafe { [UnhookWindowsHookEx(hook), UnhookWindowsHookEx(hook)] };
        assert!(taken[0] != 0 && taken[1] == 0);
    }
}
