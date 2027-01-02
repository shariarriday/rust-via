//! What is under way. Programs show the progress of a copy, a download or an
//! installation on their taskbar button. Windows has no way to ask for it, but
//! the taskbar describes itself to screen readers, progress bars included. Songs
//! and films come from the media controls that the volume flyout shows.

use std::sync::mpsc::{self, Sender};
use std::time::Duration;

use anyhow::{Context, Result};
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session,
    GlobalSystemMediaTransportControlsSessionManager as Sessions,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Playback,
};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, CoIncrementMTAUsage};
use windows::Win32::System::SystemInformation::GetSystemTimeAsFileTime;
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, IUIAutomationCondition, IUIAutomationElement,
    IUIAutomationRangeValuePattern, TreeScope_Descendants, UIA_ControlTypePropertyId,
    UIA_ProgressBarControlTypeId, UIA_RangeValuePatternId,
};
use windows::Win32::UI::WindowsAndMessaging::FindWindowExW;
use windows::core::{PCWSTR, w};

use crate::platform::Progress;

/// The main taskbar, and those on further displays.
const TASKBARS: [PCWSTR; 2] = [w!("Shell_TrayWnd"), w!("Shell_SecondaryTrayWnd")];

/// How long a player may take to say what it plays.
const PATIENCE: Duration = Duration::from_secs(1);

pub struct Watcher {
    automation: IUIAutomation,
    progress_bars: IUIAutomationCondition,
    sessions: Option<Sessions>,
}

// SAFETY: `open` keeps the process's multithreaded apartment alive and creates the
// objects in it; COM lets every thread of that apartment use them.
unsafe impl Send for Watcher {}

impl Watcher {
    pub fn open() -> Result<Self> {
        // SAFETY: plain COM calls. The apartment is never let go of, so the objects
        // cannot outlive it.
        unsafe {
            CoIncrementMTAUsage()?;
            let automation: IUIAutomation =
                CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)
                    .context("cannot look at the taskbar")?;
            let progress_bars = automation.CreatePropertyCondition(
                UIA_ControlTypePropertyId,
                &VARIANT::from(UIA_ProgressBarControlTypeId.0),
            )?;
            Ok(Self {
                automation,
                progress_bars,
                sessions: soon(|tell| {
                    Sessions::RequestAsync()?.when(move |all| _ = tell.send(all))
                }),
            })
        }
    }

    /// What programs show progress for on the taskbar, from left to right.
    pub fn tasks(&mut self) -> Vec<Progress> {
        let mut tasks: Vec<Progress> = Vec::new();
        for taskbar in taskbars() {
            // The taskbars of further displays repeat the main one.
            let known = tasks.len();
            for task in self.on_taskbar(taskbar).unwrap_or_default() {
                if tasks[..known].iter().all(|other| other.name != task.name) {
                    tasks.push(task);
                }
            }
        }
        tasks
    }

    fn on_taskbar(&self, taskbar: HWND) -> windows::core::Result<Vec<Progress>> {
        // SAFETY: plain COM calls; a taskbar that is gone makes them fail.
        unsafe {
            let bars = self
                .automation
                .ElementFromHandle(taskbar)?
                .FindAll(TreeScope_Descendants, &self.progress_bars)?;
            let bars = (0..bars.Length()?).map(|i| bars.GetElement(i));
            bars.map(|bar| self.task(&bar?)).collect()
        }
    }

    fn task(&self, bar: &IUIAutomationElement) -> windows::core::Result<Progress> {
        // SAFETY: plain COM calls on an element that is alive.
        unsafe {
            let button = self.automation.RawViewWalker()?.GetParentElement(bar)?;
            // A bar that only says "busy" has no value.
            let value = bar
                .GetCurrentPatternAs::<IUIAutomationRangeValuePattern>(UIA_RangeValuePatternId)
                .and_then(|range| Ok(range.CurrentValue()? / range.CurrentMaximum()?));
            Ok(Progress {
                name: program(&button.CurrentName()?.to_string()).to_owned(),
                done: value.ok().map(|done| done.clamp(0.0, 1.0) as f32),
            })
        }
    }

    /// The song or film that plays now, if its length is known.
    pub fn media(&mut self) -> Option<Progress> {
        let sessions = self.sessions.as_ref()?.GetSessions().ok()?;
        sessions
            .into_iter()
            .find_map(|s| playing(&s).ok().flatten())
    }
}

fn taskbars() -> impl Iterator<Item = HWND> {
    TASKBARS.into_iter().flat_map(|class| {
        let next = move |after: Option<HWND>| {
            // SAFETY: a plain query; `class` is a constant string.
            unsafe { FindWindowExW(None, after, class, None) }.ok()
        };
        std::iter::successors(next(None), move |&last| next(Some(last)))
    })
}

/// `Files - 2 running windows` without the part about windows.
fn program(button: &str) -> &str {
    button.rsplit_once(" - ").map_or(button, |(name, _)| name)
}

/// Asks for something, but does not wait for ever: a player that hangs never answers.
fn soon<T>(
    ask: impl FnOnce(Sender<windows::core::Result<T>>) -> windows::core::Result<()>,
) -> Option<T> {
    let (tell, told) = mpsc::channel();
    ask(tell).ok()?;
    told.recv_timeout(PATIENCE).ok()?.ok()
}

fn playing(session: &Session) -> windows::core::Result<Option<Progress>> {
    let info = session.GetPlaybackInfo()?;
    if info.PlaybackStatus()? != Playback::Playing {
        return Ok(None);
    }
    let timeline = session.GetTimelineProperties()?;
    let start = Duration::from(timeline.StartTime()?);
    let length = Duration::from(timeline.EndTime()?).saturating_sub(start);
    let position = Duration::from(timeline.Position()?).saturating_sub(start);
    // Players report their position now and then: work out where they are by now.
    // SAFETY: a plain query.
    let now = unsafe { GetSystemTimeAsFileTime() };
    let now = (i64::from(now.dwHighDateTime) << 32) | i64::from(now.dwLowDateTime);
    let since =
        Duration::from_nanos((now - timeline.LastUpdatedTime()?.UniversalTime).max(0) as u64 * 100);
    let rate = info
        .PlaybackRate()
        .and_then(|rate| rate.Value())
        .unwrap_or(1.0);
    let about = soon(|tell| {
        let asked = session.TryGetMediaPropertiesAsync()?;
        asked.when(move |about| _ = tell.send(about))
    });
    let title = about.and_then(|about| about.Title().ok());
    let title = title.unwrap_or_default();
    Ok(played(position, since, rate, length).map(|done| Progress {
        name: title.to_string(),
        done: Some(done),
    }))
}

/// How far something is that was at `position` a while ago; `None` for a live
/// stream, which has no length.
fn played(position: Duration, since: Duration, rate: f64, length: Duration) -> Option<f32> {
    if length.is_zero() {
        return None;
    }
    // Longer ago than it lasts: the player does not say when it reported.
    let since = if since > length {
        Duration::ZERO
    } else {
        since
    };
    let now = position.as_secs_f64() + since.as_secs_f64() * rate.max(0.0);
    Some((now / length.as_secs_f64()).min(1.0) as f32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_the_program_of_a_button() {
        assert_eq!(program("Files - 2 running windows"), "Files");
        assert_eq!(program("a - b - 1 running window"), "a - b");
        assert_eq!(program("Files"), "Files");
    }

    #[test]
    fn does_not_wait_for_a_player_that_hangs() {
        let answers = |tell: Sender<_>| {
            _ = tell.send(Ok(1));
            Ok(())
        };
        assert_eq!(soon(answers), Some(1));
        // It could still answer.
        let mut kept = None;
        let hangs = |tell: Sender<windows::core::Result<i32>>| {
            kept = Some(tell);
            Ok(())
        };
        assert_eq!(soon(hangs), None);
        assert!(kept.is_some());
    }

    #[test]
    fn works_out_where_a_player_is_by_now() {
        let s = Duration::from_secs;
        assert_eq!(played(s(30), s(0), 1.0, s(120)), Some(0.25));
        assert_eq!(played(s(30), s(30), 1.0, s(120)), Some(0.5));
        assert_eq!(played(s(30), s(15), 2.0, s(120)), Some(0.5));
        assert_eq!(played(s(100), s(60), 1.0, s(120)), Some(1.0));
        assert_eq!(played(s(30), s(9_999_999), 1.0, s(120)), Some(0.25));
        assert_eq!(played(s(30), s(0), 1.0, s(0)), None);
    }
}
