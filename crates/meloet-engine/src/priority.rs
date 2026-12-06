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
//! On Windows MMCSS takes a thread only from the thread itself ([`rt::ONLY_ITSELF`]): the
//! output's and the input's threads of their own ask before their loops start
//! ([`raise_this`]), and give their task back before they end ([`rt::leave`]). A
//! [`ThreadNote`] there has its thread ask at its first callback, before the block; no stream
//! of meloet uses one on Windows.
//!
//! The crew's workers ([`crate::crew`]) get the same priority, one after another
//! ([`raise_in_turn`]). Through rtkit the process gets a soft `RLIMIT_RTTIME` below the hard
//! one, and a SIGXCPU handler: a real-time thread that runs past the soft limit without
//! sleeping makes the kernel send SIGXCPU, and the handler drops the workers and the stream's
//! own thread to a normal priority (the crew then leaves the workers out, and the stream may
//! be late where it was on time) instead of the default action, which ends the process. Past
//! the hard limit the kernel sends SIGKILL, as before.

use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

#[cfg(all(test, target_os = "linux"))]
pub(crate) use meloet_os::rt::guard_rttime;
use meloet_os::rt::{self, Ask, Tid, seat};
pub(crate) use meloet_os::rt::{drops, leave, unseat};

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
#[cfg_attr(windows, allow(dead_code))]
const LOOK: Duration = Duration::from_millis(10);
/// How [`by_limit`] raised a thread, for the log: on Windows it is MMCSS's task.
const BY_LIMIT: &str = if cfg!(windows) { "MMCSS" } else { "limit" };

/// What asking for a thread's priority came to: the priority and how it was got, or why not.
pub(crate) type Answer = Result<(u32, &'static str), String>;

/// Lives in a stream's callback. [`ThreadNote::note`] once per callback.
#[cfg_attr(windows, allow(dead_code))]
pub(crate) struct ThreadNote {
    noted: Arc<Noted>,
    choice: Choice,
    done: bool,
}

#[cfg_attr(windows, allow(dead_code))]
struct Noted {
    /// The callback's thread, once it has run.
    thread: AtomicI32,
    /// Where only the thread itself can ask ([`rt::ONLY_ITSELF`]): what it got, set before
    /// `thread`.
    answer: OnceLock<Answer>,
}

impl Drop for ThreadNote {
    fn drop(&mut self) {
        // The callback is gone, and its thread goes with the stream.
        let id = self.noted.thread.load(Ordering::Acquire);
        if id != 0 {
            unseat(id);
            // Only the thread itself gives its MMCSS task back; cpal drops the callback on it.
            if rt::ONLY_ITSELF && id == rt::thread_id() {
                leave();
            }
        }
    }
}

impl ThreadNote {
    /// At the first call, before the block: where only the thread itself can ask, it asks
    /// here, once and never inside the block (asking may wait, and a refusal's text takes
    /// memory).
    #[inline]
    #[cfg_attr(windows, allow(dead_code))]
    pub(crate) fn note(&mut self) {
        if !self.done {
            self.done = true;
            let me = rt::thread_id();
            if rt::ONLY_ITSELF {
                let _ = self.noted.answer.set(raise_as(self.choice, me));
            }
            self.noted.thread.store(me, Ordering::Release);
        }
    }
}

/// Starts the helper for one stream (`what` names it in the log). The helper ends when it
/// has asked (or, where only the thread itself can ask, has heard what it got), or when the
/// stream is gone before its first callback.
#[cfg_attr(windows, allow(dead_code))]
pub(crate) fn ask_for(what: &'static str) -> ThreadNote {
    let noted = Arc::new(Noted {
        thread: AtomicI32::new(0),
        answer: OnceLock::new(),
    });
    let choice = choice();
    let seen = noted.clone();
    let started = std::thread::Builder::new()
        .name("meloet-rt-ask".into())
        .spawn(move || {
            loop {
                let id = seen.thread.load(Ordering::Acquire);
                // The count says the callback still lives, so its thread does too.
                if Arc::strong_count(&seen) == 1 {
                    return;
                }
                if id != 0 {
                    // Seated first, for the SIGXCPU handler; without a seat it is raised all
                    // the same.
                    let seated = seat(id);
                    let got = match rt::ONLY_ITSELF {
                        true => (seen.answer.get().cloned())
                            .unwrap_or_else(|| Err("the thread did not ask".into())),
                        false => raise_as(choice, id),
                    };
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
        noted,
        choice,
        done: false,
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

fn report(what: &str, got: Answer) {
    match got {
        Ok((priority, how)) => eprintln!("meloet: the {what} thread runs {}", at(priority, how)),
        Err(why) => eprintln!("meloet: no real-time priority for the {what} thread: {why}"),
    }
}

/// How a priority that was got reads in the log: MMCSS gives a task, whose level Windows
/// shows as a thread priority (15, time critical), not a `SCHED_FIFO` priority.
pub(crate) fn at(priority: u32, how: &str) -> String {
    match how {
        "MMCSS" => format!("in MMCSS's task Pro Audio (thread priority {priority})"),
        _ => format!("at real-time priority {priority} ({how})"),
    }
}

/// What raises one thread: [`raise`], or a stand-in in tests.
pub(crate) type Raise = fn(Tid) -> Answer;

/// What `MELOET_ENGINE_RT` asks for, read off the audio thread.
#[derive(Clone, Copy)]
struct Choice {
    off: bool,
    rtkit: bool,
}

fn choice() -> Choice {
    #[cfg(feature = "dev-hooks")]
    let asked = std::env::var(RT_ENV).unwrap_or_default();
    #[cfg(not(feature = "dev-hooks"))]
    let asked = "";
    Choice {
        off: asked == "off",
        rtkit: asked == "rtkit",
    }
}

/// False when `MELOET_ENGINE_RT=off` asks for no real-time priority at all.
pub(crate) fn wanted() -> bool {
    !choice().off
}

/// Raises the threads of `ids` one after another with `raise` (which hears each one's place
/// in `ids` too), and stops at the first one refused: rtkit counts the requests of all the
/// user's processes (25 in 20 s, 25 threads), so asking on would only use up what the plugin
/// hosts may need; MMCSS takes 32 threads of a process and 128 of the PC. Each thread is
/// seated for the SIGXCPU handler before it is raised. `told` hears each answer; returns how
/// many were raised (the first ones of `ids`).
pub(crate) fn raise_in_turn(
    ids: &[Tid],
    mut raise: impl FnMut(usize, Tid) -> Answer,
    mut told: impl FnMut(usize, &Answer),
) -> usize {
    for (i, &id) in ids.iter().enumerate() {
        let got = if seat(id) {
            raise(i, id)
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

/// Asks for [`PRIORITY`] for thread `id` of this process, as `MELOET_ENGINE_RT` says. On
/// Windows `id` must be the calling thread.
pub(crate) fn raise(id: Tid) -> Answer {
    raise_as(choice(), id)
}

fn raise_as(choice: Choice, id: Tid) -> Answer {
    if choice.off {
        return Err("switched off".into());
    }
    if choice.rtkit {
        return by_rtkit(id)
            .map(|p| (p, "rtkit"))
            .map_err(|e| e.to_string());
    }
    by_limit(id)
        .map(|p| (p, BY_LIMIT))
        .or_else(|limit| match by_rtkit(id) {
            Ok(p) => Ok((p, "rtkit")),
            // No rtkit on this OS: the refusal is the limit's alone.
            Err(rtkit) if rtkit.kind() == std::io::ErrorKind::Unsupported => Err(limit),
            Err(rtkit) => Err(format!("{limit}; {rtkit}")),
        })
}

fn by_limit(id: Tid) -> Result<u32, String> {
    rt::by_limit(id, ASK).map_err(|e| e.to_string())
}

fn by_rtkit(id: Tid) -> std::io::Result<u32> {
    rt::by_rtkit(id, ASK)
}

/// Those that look at the thread's scheduling do it through the OS.
#[cfg(test)]
#[allow(clippy::disallowed_methods)]
mod tests {
    use super::*;

    #[cfg(target_os = "linux")]
    fn policy(id: libc::pid_t) -> (i32, i32) {
        let mut param = libc::sched_param { sched_priority: 0 };
        // SAFETY: plain calls; `param` is written by the second.
        unsafe {
            let policy = libc::sched_getscheduler(id);
            libc::sched_getparam(id, &mut param);
            (policy & !libc::SCHED_RESET_ON_FORK, param.sched_priority)
        }
    }

    #[cfg(target_os = "linux")]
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
    #[cfg(target_os = "linux")]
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
        let slot = Arc::downgrade(&note.noted);
        drop(note);
        for _ in 0..100 {
            if slot.strong_count() == 0 {
                return;
            }
            std::thread::sleep(LOOK);
        }
        panic!("the helper still holds the slot");
    }

    #[cfg(windows)]
    fn shown() -> i32 {
        use windows::Win32::System::Threading::{GetCurrentThread, GetThreadPriority};
        // SAFETY: a plain call on this thread's pseudo handle.
        unsafe { GetThreadPriority(GetCurrentThread()) }
    }

    /// The callback's thread joins MMCSS itself at its first call, the helper hears what it
    /// got, and the thread leaves the task when the callback is dropped on it.
    #[cfg(windows)]
    #[test]
    fn the_thread_of_the_first_callback_joins_mmcss_itself_and_leaves_it() {
        let mut note = ask_for("test");
        let noted = note.noted.clone();
        let callback = std::thread::spawn(move || {
            let before = shown();
            note.note();
            let during = shown();
            note.note();
            drop(note);
            (before, during, shown())
        });
        let (before, during, after) = callback.join().unwrap();
        // What Windows gives differs by edition (15 on Windows 11, more on a server).
        assert_eq!(noted.answer.get(), Some(&Ok((during as u32, "MMCSS"))));
        assert!(
            during > before && during >= 15,
            "raised while in the task: {during}"
        );
        assert_eq!(after, before, "as it was once the callback is gone");
        assert_eq!(
            at(15, "MMCSS"),
            "in MMCSS's task Pro Audio (thread priority 15)"
        );
    }
}
