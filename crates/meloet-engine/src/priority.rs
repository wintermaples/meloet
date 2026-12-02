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
//! The crew's workers ([`crate::crew`]) get the same priority, one after another
//! ([`raise_in_turn`]). Through rtkit the process gets a soft `RLIMIT_RTTIME` below the hard
//! one, and a SIGXCPU handler: a real-time thread that runs past the soft limit without
//! sleeping makes the kernel send SIGXCPU, and the handler drops the workers and the stream's
//! own thread to a normal priority (the crew then leaves the workers out, and the stream may
//! be late where it was on time) instead of the default action, which ends the process. Past
//! the hard limit the kernel sends SIGKILL, as before.

use std::sync::atomic::{AtomicI32, AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

/// The same as the plugin host's audio threads (the most rtkit gives), so meloet's thread
/// never stands below the threads it waits for. PipeWire's own threads stay above (88 by
/// limit, 20 through rtkit for its clients).
pub(crate) const PRIORITY: u32 = 20;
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
            // SAFETY: a plain call.
            let id = unsafe { libc::gettid() };
            self.thread.store(id, Ordering::Release);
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

fn report(what: &str, got: Result<(u32, &'static str), String>) {
    match got {
        Ok((priority, how)) => {
            eprintln!("meloet: the {what} thread runs at real-time priority {priority} ({how})")
        }
        Err(why) => eprintln!("meloet: no real-time priority for the {what} thread: {why}"),
    }
}

/// What raises one thread: [`raise`], or a stand-in in tests.
pub(crate) type Raise = fn(libc::pid_t) -> Result<(u32, &'static str), String>;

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
    ids: &[libc::pid_t],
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
pub(crate) fn raise(id: libc::pid_t) -> Result<(u32, &'static str), String> {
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

fn by_limit(id: libc::pid_t) -> Result<u32, String> {
    let mut limit = libc::rlimit {
        rlim_cur: 0,
        rlim_max: 0,
    };
    // SAFETY: plain calls; `limit` is written by the first before it is read.
    unsafe {
        if libc::getrlimit(libc::RLIMIT_RTPRIO, &mut limit) != 0 || limit.rlim_cur < 1 {
            return Err("RLIMIT_RTPRIO is 0".into());
        }
        let priority = u64::from(PRIORITY).min(limit.rlim_cur) as u32;
        let param = libc::sched_param {
            sched_priority: priority as i32,
        };
        let policy = libc::SCHED_FIFO | libc::SCHED_RESET_ON_FORK;
        if libc::sched_setscheduler(id, policy, &param) != 0 {
            return Err(format!(
                "sched_setscheduler: {}",
                std::io::Error::last_os_error()
            ));
        }
        Ok(priority)
    }
}

fn by_rtkit(id: libc::pid_t) -> Result<u32, String> {
    use dbus::blocking::Connection;
    use dbus::blocking::stdintf::org_freedesktop_dbus::Properties;

    const RTKIT: &str = "org.freedesktop.RealtimeKit1";
    let error = |e: dbus::Error| format!("rtkit: {e}");
    let bus = Connection::new_system().map_err(error)?;
    let rtkit = bus.with_proxy(
        RTKIT,
        "/org/freedesktop/RealtimeKit1",
        Duration::from_secs(2),
    );
    let most: i32 = rtkit.get(RTKIT, "MaxRealtimePriority").map_err(error)?;
    let run_us: i64 = rtkit.get(RTKIT, "RTTimeUSecMax").map_err(error)?;
    let priority = PRIORITY.min(most.max(1) as u32);
    let guarded = guard_rttime();
    // rtkit refuses a process whose real-time threads may run without end: it wants a limit
    // on how long one runs without sleeping, no longer than its own. It looks at the hard
    // limit only; the soft one below it gives the SIGXCPU handler its turn first.
    // SAFETY: plain calls; `limit` is written by the first before it is read.
    unsafe {
        let mut limit = libc::rlimit {
            rlim_cur: 0,
            rlim_max: 0,
        };
        libc::getrlimit(libc::RLIMIT_RTTIME, &mut limit);
        let most = run_us.max(0) as libc::rlim_t;
        limit.rlim_max = limit.rlim_max.min(most);
        let soft = if guarded {
            limit.rlim_max / 2
        } else {
            limit.rlim_max
        };
        limit.rlim_cur = limit.rlim_cur.min(soft);
        if libc::setrlimit(libc::RLIMIT_RTTIME, &limit) != 0 {
            return Err(format!(
                "RLIMIT_RTTIME: {}",
                std::io::Error::last_os_error()
            ));
        }
    }
    rtkit
        .method_call::<(), _, _, _>(RTKIT, "MakeThreadRealtime", (id as u64, priority))
        .map_err(error)?;
    Ok(priority)
}

/// Seats for the SIGXCPU handler: the threads of the streams and the workers of every crew
/// of the process that run at a real-time priority, by thread id (0 = free).
const SEATS: usize = 128;
static SEATED: [AtomicI32; SEATS] = [const { AtomicI32::new(0) }; SEATS];
/// How often the handler ran.
static DROPS: AtomicU64 = AtomicU64::new(0);
static GUARDED: OnceLock<bool> = OnceLock::new();

fn seat(id: libc::pid_t) -> bool {
    SEATED.iter().any(|seat| {
        seat.compare_exchange(0, id, Ordering::SeqCst, Ordering::SeqCst)
            .is_ok()
    })
}

/// Gives back the seat of thread `id`, if it has one. A thread calls this for itself before
/// it ends, so the handler sees an id the kernel may give to another thread only when the
/// thread ends between the handler's read of the seat and its call.
pub(crate) fn unseat(id: libc::pid_t) {
    for seat in &SEATED {
        let _ = seat.compare_exchange(id, 0, Ordering::SeqCst, Ordering::SeqCst);
    }
}

/// How often SIGXCPU dropped the seated threads to a normal priority, in this process.
pub(crate) fn drops() -> u64 {
    DROPS.load(Ordering::SeqCst)
}

/// Puts [`on_xcpu`] in place of SIGXCPU's default action, once; false when the process
/// already does something else with it (then the soft limit stays at the hard one).
pub(crate) fn guard_rttime() -> bool {
    *GUARDED.get_or_init(|| {
        // SAFETY: plain calls on zeroed `sigaction` values, which are valid ("no handler, no
        // flags, empty mask"); `old` is written by the first call before it is read.
        unsafe {
            let mut old: libc::sigaction = std::mem::zeroed();
            if libc::sigaction(libc::SIGXCPU, std::ptr::null(), &mut old) != 0
                || old.sa_sigaction != libc::SIG_DFL
            {
                return false;
            }
            let mut new: libc::sigaction = std::mem::zeroed();
            new.sa_sigaction = on_xcpu as extern "C" fn(libc::c_int) as libc::sighandler_t;
            new.sa_flags = libc::SA_RESTART;
            libc::sigemptyset(&mut new.sa_mask);
            libc::sigaction(libc::SIGXCPU, &new, std::ptr::null_mut()) == 0
        }
    })
}

/// The SIGXCPU handler. Only what is safe in a signal handler: atomics and raw system calls,
/// with the thread's errno put back.
extern "C" fn on_xcpu(_: libc::c_int) {
    // SAFETY: this thread's errno, a valid pointer for the thread's life.
    let errno = unsafe { *libc::__errno_location() };
    let normal = libc::sched_param { sched_priority: 0 };
    for seat in &SEATED {
        let id = seat.load(Ordering::SeqCst);
        if id != 0 {
            // SAFETY: a raw system call; `normal` lives through it. A thread that has just
            // ended gives ESRCH, which is left alone. Without CAP_SYS_NICE the
            // reset-on-fork mark it was raised with cannot be taken off, so it stays.
            unsafe {
                libc::syscall(
                    libc::SYS_sched_setscheduler,
                    id as libc::c_long,
                    (libc::SCHED_OTHER | libc::SCHED_RESET_ON_FORK) as libc::c_long,
                    &normal as *const libc::sched_param,
                );
            }
        }
    }
    DROPS.fetch_add(1, Ordering::SeqCst);
    // SAFETY: as above.
    unsafe { *libc::__errno_location() = errno };
}

#[cfg(test)]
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
        let seated = |id: libc::pid_t| SEATED.iter().any(|s| s.load(Ordering::SeqCst) == id);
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
