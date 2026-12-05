//! What the main thread sleeps on in `host` mode (`crate::control`): the control channel and
//! the window messages of this thread, in one `MsgWaitForMultipleObjectsEx`.
//!
//! The messages are those of every window on the thread: the ones made here
//! (`super::window`) and the plugins' own, with their timers (`SetTimer`) and what they post
//! themselves. [`MainLoop::turn`] dispatches them; nothing else is needed for a VST3 view on
//! Windows, which has no run loop of its own.
//!
//! A wait with a time limit ends at a tick of the system timer (15.6 ms here), longer than the
//! tick of `control`; a high-resolution waitable timer beside the channel ends it on time.
//!
//! A modal loop on this thread (the person dragging a window made here, a plugin's menu or
//! dialog) dispatches the messages itself, and this loop waits until it ends: requests are
//! answered after it (docs/architecture.md 20-14).

use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::ptr::{null, null_mut};
use std::time::{Duration, Instant};

use meloet_plugin::launch::{self, Channel};
use windows_sys::Win32::Foundation::{HANDLE, WAIT_FAILED};
use windows_sys::Win32::System::Threading::{
    CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, CreateWaitableTimerExW, INFINITE, SetWaitableTimer,
    TIMER_ALL_ACCESS,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, MSG, MWMO_INPUTAVAILABLE, MsgWaitForMultipleObjectsEx, PM_REMOVE,
    PeekMessageW, QS_ALLINPUT, TranslateMessage, WM_QUIT,
};

use crate::window::Display;

/// Past its timer a sleep still ends by itself, this much later.
const BACKSTOP: Duration = Duration::from_millis(20);
/// One turn dispatches messages for no longer than this: a plugin that posts to itself again
/// and again must not keep the thread from the channel. What is left is seen by the next
/// sleep, which then does not sleep.
const MOST_PUMP: Duration = Duration::from_millis(8);
/// What a sleep whose wait failed sleeps instead, so the loop does not spin.
const FAILED_NAP: Duration = Duration::from_millis(5);

pub struct MainLoop {
    timer: Option<OwnedHandle>,
}

impl Default for MainLoop {
    fn default() -> MainLoop {
        // SAFETY: no name, default security; the result is checked.
        let timer = unsafe {
            CreateWaitableTimerExW(
                null(),
                null(),
                CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
                TIMER_ALL_ACCESS,
            )
        };
        MainLoop {
            // SAFETY: a new handle nobody else owns.
            timer: (!timer.is_null()).then(|| unsafe { OwnedHandle::from_raw_handle(timer) }),
        }
    }
}

/// The milliseconds of a wait, rounded up: a nap cut short would spin until its time came.
fn ms(nap: Duration) -> u32 {
    nap.as_nanos()
        .div_ceil(1_000_000)
        .min(u128::from(INFINITE - 1)) as u32
}

impl MainLoop {
    /// Sets the timer to end a sleep `after` from now. False when it could not be set.
    fn arm(&self, after: Duration) -> Option<HANDLE> {
        let timer = self.timer.as_ref()?;
        // Negative: from now, in units of 100 ns.
        let due = -(after.as_nanos().div_ceil(100).clamp(1, i64::MAX as u128) as i64);
        // SAFETY: a live timer; `due` lives through the call; no routine, no period.
        let set = unsafe { SetWaitableTimer(timer.as_raw_handle(), &due, 0, None, null(), 0) };
        (set != 0).then(|| timer.as_raw_handle())
    }

    /// Sleeps until the channel has something, a message comes for a window of this thread,
    /// or for `nap` at most (`None`: no limit). Whether the channel has something (or closed).
    pub fn sleep(&mut self, channel: &Channel, _: Option<&Display>, nap: Option<Duration>) -> bool {
        launch::wait_readable_with(channel, |arrived| {
            let mut handles = [arrived, null_mut()];
            let (count, limit) = match nap {
                None => (1, INFINITE),
                Some(nap) if nap.is_zero() => (1, 0),
                Some(nap) => match self.arm(nap) {
                    Some(timer) => {
                        handles[1] = timer;
                        (2, ms(nap + BACKSTOP))
                    }
                    None => (1, ms(nap)),
                },
            };
            // SAFETY: `count` live handles; any input that came, also input a plugin has
            // looked at without taking it, ends the wait.
            let woke = unsafe {
                MsgWaitForMultipleObjectsEx(
                    count,
                    handles.as_ptr(),
                    limit,
                    QS_ALLINPUT,
                    MWMO_INPUTAVAILABLE,
                )
            };
            if woke == WAIT_FAILED {
                std::thread::sleep(nap.map_or(FAILED_NAP, |nap| nap.min(FAILED_NAP)));
            }
        })
    }

    /// Dispatches the messages that came for the windows of this thread.
    pub fn turn(&self) {
        let until = Instant::now() + MOST_PUMP;
        // SAFETY: an all-zero MSG is a valid one; it is filled before it is read.
        let mut message: MSG = unsafe { std::mem::zeroed() };
        // SAFETY: plain calls with a live MSG; every window of the thread, every message.
        unsafe {
            while PeekMessageW(&mut message, null_mut(), 0, 0, PM_REMOVE) != 0 {
                // A plugin that asks the thread to end does not end this process: meloet does.
                if message.message != WM_QUIT {
                    TranslateMessage(&message);
                    DispatchMessageW(&message);
                }
                if Instant::now() >= until {
                    break;
                }
            }
        }
    }
}

/// No timer of a plugin is kept here: a plugin's timers are window messages.
pub fn next_timer() -> Option<Duration> {
    None
}
