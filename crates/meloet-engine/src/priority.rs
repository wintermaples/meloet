//! A real-time priority for the thread cpal runs a stream's callbacks on.
//!
//! cpal (built without its `realtime` feature) runs them on a plain thread of its own
//! (`pw_out`, `pw_in`). The first callback leaves its thread id where a helper thread finds it,
//! and the helper asks for the priority the way the plugin host's audio threads do: with
//! `sched_setscheduler` where `RLIMIT_RTPRIO` allows it, through rtkit otherwise. The callback
//! makes no call that may wait. Without a priority the stream runs all the same, and the log
//! says so once. With the `dev-hooks` feature, `MELOET_ENGINE_RT` chooses for tests and
//! measurements: `off` asks for nothing, `rtkit` asks rtkit even where the limits allow.
//!
//! The output of its own on Windows asks for itself ([`raise_this`]) before its loop starts:
//! MMCSS takes a thread only from the thread itself.
//!
//! The crew's workers ([`crate::crew`]) get the same priority, one after another
//! ([`raise_in_turn`]). Through rtkit the process gets a soft `RLIMIT_RTTIME` below the hard
//! one, and a SIGXCPU handler: a real-time thread that runs past the soft limit without
//! sleeping makes the kernel send SIGXCPU, and the handler drops the workers and the stream's
//! own thread to a normal priority (the crew then leaves the workers out, and the stream may
//! be late where it was on time) instead of the default action, which ends the process. Past
//! the hard limit the kernel sends SIGKILL, as before.

use std::sync::Arc;
use std::sync::atomic::{AtomicI32, Ordering};
use std::time::Duration;

#[cfg(all(test, target_os = "linux"))]
pub(crate) use meloet_os::rt::guard_rttime;
use meloet_os::rt::{self, Ask, Tid, seat};
pub(crate) use meloet_os::rt::{drops, unseat};

/// The same as the plugin host's audio threads (the most rtkit gives), so meloet's thread
/// never stands below the threads it waits for. PipeWire's own threads stay above (88 by
/// limit, 20 through rtkit for its clients).
pub(crate) const PRIORITY: u32 = 20;
/// The stream's thread and the workers start no real-time children; through rtkit, the
/// SIGXCPU guard is put in place.
const ASK: Ask = Ask {
    priority: PRIORITY,
    reset_on_fork: true,
    guard: true,
};
#[cfg(feature = "dev-hooks")]
const RT_ENV: &str = "MELOET_ENGINE_RT";
/// How often the helper looks for the first callback.
const LOOK: Duration = Duration::from_millis(10);

/// Lives in a stream's callback. [`ThreadNote::note`] once per callback.
pub(crate) struct ThreadNote {
    thread: Arc<AtomicI32>,
    noted: bool,
}

impl Drop for ThreadNote {
    fn drop(&mut self) {
        // The callback is gone, and its thread goes with the stream.
        let id = self.thread.load(Ordering::Acquire);
        if id != 0 {
            unseat(id);
        }
    }
}

impl ThreadNote {
    #[inline]
    pub(crate) fn note(&mut self) {
        if !self.noted {
            self.noted = true;
            self.thread.store(rt::thread_id(), Ordering::Release);
        }
    }
}

/// Starts the helper for one stream (`what` names it in the log). The helper ends when it
/// has asked, or when the stream is gone before its first callback.
pub(crate) fn ask_for(what: &'static str) -> ThreadNote {
    let thread = Arc::new(AtomicI32::new(0));
    let seen = thread.clone();
    let started = std::thread::Builder::new()
        .name("meloet-rt-ask".into())
        .spawn(move || {
            loop {
                let id = seen.load(Ordering::Acquire);
                // The count says the callback still lives, so its thread does too.
                if Arc::strong_count(&seen) == 1 {
                    return;
                }
                if id != 0 {
                    // Seated first, for the SIGXCPU handler; without a seat it is raised all
                    // the same.
                    let seated = seat(id);
                    let got = raise(id);
                    if seated && (got.is_err() || Arc::strong_count(&seen) == 1) {
                        unseat(id);
                    }
                    report(what, got);
                    return;
                }
                // The helper's own thread, never the stream's.
                #[allow(clippy::disallowed_methods)]
                std::thread::sleep(LOOK);
            }
        });
    if let Err(e) = started {
        eprintln!("meloet: no real-time priority for the {what} thread: no helper: {e}");
    }
    ThreadNote {
        thread,
        noted: false,
    }
}

/// Asks for [`PRIORITY`] for the calling thread itself (`what` names it in the log); true when
/// it got it. Asks and may wait: call it before the thread's loop, and
/// [`meloet_os::rt::leave`] before the thread ends.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn raise_this(what: &'static str) -> bool {
    let got = raise(rt::thread_id());
    let raised = got.is_ok();
    report(what, got);
    raised
}

fn report(what: &str, got: Result<(u32, &'static str), String>) {
    match got {
        Ok((priority, how)) => {
            eprintln!("meloet: the {what} thread runs at real-time priority {priority} ({how})")
        }
        Err(why) => eprintln!("meloet: no real-time priority for the {what} thread: {why}"),
    }
}

/// What raises one thread: [`raise`], or a stand-in in tests.
pub(crate) type Raise = fn(Tid) -> Result<(u32, &'static str), String>;

/// False when `MELOET_ENGINE_RT=off` asks for no real-time priority at all.
pub(crate) fn wanted() -> bool {
    #[cfg(feature = "dev-hooks")]
    let off = std::env::var(RT_ENV).is_ok_and(|v| v == "off");
    #[cfg(not(feature = "dev-hooks"))]
    let off = false;
    !off
}

/// Raises the threads of `ids` one after another with `raise`, and stops at the first one
/// refused: rtkit counts the requests of all the user's processes (25 in 20 s, 25 threads),
/// so asking on would only use up what the plugin hosts may need. Each thread is seated for
/// the SIGXCPU handler before it is raised. `told` hears each answer; returns how many were
/// raised (the first ones of `ids`).
pub(crate) fn raise_in_turn(
    ids: &[Tid],
    raise: Raise,
    mut told: impl FnMut(usize, &Result<(u32, &'static str), String>),
) -> usize {
    for (i, &id) in ids.iter().enumerate() {
        let got = if seat(id) {
            raise(id)
        } else {
            Err("no seat left for the SIGXCPU handler".into())
        };
        if got.is_err() {
            unseat(id);
        }
        told(i, &got);
        if got.is_err() {
            return i;
        }
    }
    ids.len()
}

/// Asks for [`PRIORITY`] for thread `id` of this process, as `MELOET_ENGINE_RT` says.
pub(crate) fn raise(id: Tid) -> Result<(u32, &'static str), String> {
    #[cfg(feature = "dev-hooks")]
    match std::env::var(RT_ENV).unwrap_or_default().as_str() {
        "off" => return Err("switched off".into()),
        "rtkit" => return by_rtkit(id).map(|p| (p, "rtkit")),
        _ => {}
    }
    by_limit(id).map(|p| (p, "limit")).or_else(|limit| {
        by_rtkit(id)
            .map(|p| (p, "rtkit"))
            .map_err(|rtkit| format!("{limit}; {rtkit}"))
    })
}

fn by_limit(id: Tid) -> Result<u32, String> {
    rt::by_limit(id, ASK).map_err(|e| e.to_string())
}

fn by_rtkit(id: Tid) -> Result<u32, String> {
    rt::by_rtkit(id, ASK).map_err(|e| e.to_string())
}

/// They look at the thread's scheduling through the OS.
#[cfg(all(test, target_os = "linux"))]
#[allow(clippy::disallowed_methods)]
mod tests {
    use super::*;

    fn policy(id: libc::pid_t) -> (i32, i32) {
        let mut param = libc::sched_param { sched_priority: 0 };
        // SAFETY: plain calls; `param` is written by the second.
        unsafe {
            let policy = libc::sched_getscheduler(id);
            libc::sched_getparam(id, &mut param);
            (policy & !libc::SCHED_RESET_ON_FORK, param.sched_priority)
        }
    }

    #[test]
    fn the_helper_raises_the_thread_of_the_first_callback() {
        let mut note = ask_for("test");
        let callback = std::thread::spawn(move || {
            note.note();
            // SAFETY: a plain call.
            let me = unsafe { libc::gettid() };
            // The helper sees the callback alive until this thread ends.
            for _ in 0..200 {
                let (policy, priority) = policy(me);
                if policy == libc::SCHED_FIFO {
                    return Some(priority);
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            None
        });
        match callback.join().unwrap() {
            Some(priority) => assert!((1..=PRIORITY as i32).contains(&priority)),
            // A PC that gives no real-time priority runs the thread as it was.
            None => eprintln!("this PC gave no real-time priority; the thread ran as it was"),
        }
    }

    /// The stream's thread has a seat for the SIGXCPU handler while it runs at a real-time
    /// priority, and gives it back when the callback is gone.
    #[test]
    fn the_thread_of_a_stream_is_seated_while_it_is_raised() {
        let seated = rt::is_seated;
        let mut note = ask_for("test");
        let callback = std::thread::spawn(move || {
            note.note();
            // SAFETY: a plain call.
            let me = unsafe { libc::gettid() };
            let mut raised = false;
            for _ in 0..200 {
                if policy(me).0 == libc::SCHED_FIFO {
                    raised = true;
                    break;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            let was = seated(me);
            drop(note);
            (me, raised, was, seated(me))
        });
        let (id, raised, was, after) = callback.join().unwrap();
        if raised {
            assert!(was, "thread {id} was raised without a seat");
        } else {
            eprintln!("this PC gave no real-time priority; the thread ran as it was");
        }
        assert!(!after, "thread {id} kept its seat");
    }

    #[test]
    fn the_helper_ends_when_the_stream_goes_before_its_first_callback() {
        let note = ask_for("test");
        let slot = Arc::downgrade(&note.thread);
        drop(note);
        for _ in 0..100 {
            if slot.strong_count() == 0 {
                return;
            }
            std::thread::sleep(LOOK);
        }
        panic!("the helper still holds the slot");
    }
}
