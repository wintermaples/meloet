use std::io;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicI32, AtomicU64, Ordering};
use std::time::Duration;

use crate::rt::{Ask, Tid};

pub(crate) const ONLY_ITSELF: bool = false;

pub(crate) const COUNTS_RUN_TIME: bool = true;

pub(crate) fn thread_id() -> Tid {
    // SAFETY: a plain call.
    unsafe { libc::gettid() }
}

pub(crate) fn by_limit(thread: Tid, ask: Ask) -> io::Result<u32> {
    let mut limit = libc::rlimit {
        rlim_cur: 0,
        rlim_max: 0,
    };
    // SAFETY: plain calls; `limit` is written by the first before it is read.
    unsafe {
        if libc::getrlimit(libc::RLIMIT_RTPRIO, &mut limit) != 0 || limit.rlim_cur < 1 {
            return Err(io::Error::other("RLIMIT_RTPRIO is 0"));
        }
        let priority = u64::from(ask.priority).min(limit.rlim_cur) as u32;
        let param = libc::sched_param {
            sched_priority: priority as i32,
        };
        let policy = match ask.reset_on_fork {
            true => libc::SCHED_FIFO | libc::SCHED_RESET_ON_FORK,
            false => libc::SCHED_FIFO,
        };
        if libc::sched_setscheduler(thread, policy, &param) != 0 {
            return Err(io::Error::other(format!(
                "sched_setscheduler: {}",
                io::Error::last_os_error()
            )));
        }
        Ok(priority)
    }
}

/// `SCHED_FIFO` belongs to the thread and ends with it.
pub(crate) fn revert() -> bool {
    false
}

const RTKIT: &str = "org.freedesktop.RealtimeKit1";

fn rtkit_error(e: dbus::Error) -> io::Error {
    io::Error::other(format!("rtkit: {e}"))
}

/// Asks rtkit over the system bus. `limit` is given rtkit's longest run without sleeping, in
/// microseconds, and puts a limit in place before the call; `call` makes the call with the
/// priority rtkit allows.
fn ask_rtkit(
    ask: Ask,
    limit: impl FnOnce(i64) -> io::Result<()>,
    call: impl FnOnce(
        &dbus::blocking::Proxy<'_, &dbus::blocking::Connection>,
        u32,
    ) -> Result<(), dbus::Error>,
) -> io::Result<u32> {
    use dbus::blocking::Connection;
    use dbus::blocking::stdintf::org_freedesktop_dbus::Properties;

    let bus = Connection::new_system().map_err(rtkit_error)?;
    let rtkit = bus.with_proxy(
        RTKIT,
        "/org/freedesktop/RealtimeKit1",
        Duration::from_secs(2),
    );
    let most: i32 = rtkit
        .get(RTKIT, "MaxRealtimePriority")
        .map_err(rtkit_error)?;
    let run_us: i64 = rtkit.get(RTKIT, "RTTimeUSecMax").map_err(rtkit_error)?;
    let priority = ask.priority.min(most.max(1) as u32);
    limit(run_us)?;
    call(&rtkit, priority).map_err(rtkit_error)?;
    Ok(priority)
}

pub(crate) fn by_rtkit(thread: Tid, ask: Ask) -> io::Result<u32> {
    let limit = |run_us: i64| {
        let guarded = ask.guard && guard_rttime();
        // rtkit refuses a process whose real-time threads may run without end: it wants a
        // limit on how long one runs without sleeping, no longer than its own. It looks at the
        // hard limit only; the soft one below it gives the SIGXCPU handler its turn first.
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
                return Err(io::Error::other(format!(
                    "RLIMIT_RTTIME: {}",
                    io::Error::last_os_error()
                )));
            }
        }
        Ok(())
    };
    ask_rtkit(ask, limit, |rtkit, priority| {
        rtkit.method_call::<(), _, _, _>(RTKIT, "MakeThreadRealtime", (thread as u64, priority))
    })
}

pub(crate) fn by_rtkit_of(pid: u32, thread: Tid, ask: Ask) -> io::Result<u32> {
    ask_rtkit(
        ask,
        |_| Ok(()),
        |rtkit, priority| {
            rtkit.method_call::<(), _, _, _>(
                RTKIT,
                "MakeThreadRealtimeWithPID",
                (u64::from(pid), thread as u64, priority),
            )
        },
    )
}

pub(crate) fn limit_rttime_of(pid: u32, us: u64) -> io::Result<()> {
    let failed = |what: &str| {
        io::Error::other(format!(
            "RLIMIT_RTTIME of {pid} ({what}): {}",
            io::Error::last_os_error()
        ))
    };
    let mut old = libc::rlimit {
        rlim_cur: 0,
        rlim_max: 0,
    };
    // SAFETY: plain calls; `old` is written by the first before it is read, `new` lives
    // through the second.
    unsafe {
        if libc::prlimit(
            pid as libc::pid_t,
            libc::RLIMIT_RTTIME,
            std::ptr::null(),
            &mut old,
        ) != 0
        {
            return Err(failed("read"));
        }
        // Raising a hard limit takes a privilege; a lower one is kept.
        let us = (us as libc::rlim_t).min(old.rlim_max);
        let new = libc::rlimit {
            rlim_cur: us,
            rlim_max: us,
        };
        if libc::prlimit(
            pid as libc::pid_t,
            libc::RLIMIT_RTTIME,
            &new,
            std::ptr::null_mut(),
        ) != 0
        {
            return Err(failed("set"));
        }
    }
    Ok(())
}

/// Seats for the SIGXCPU handler: the threads of the process that run at a real-time
/// priority, by thread id (0 = free).
const SEATS: usize = 128;
static SEATED: [AtomicI32; SEATS] = [const { AtomicI32::new(0) }; SEATS];
/// How often the handler ran.
static DROPS: AtomicU64 = AtomicU64::new(0);
static GUARDED: OnceLock<bool> = OnceLock::new();

pub(crate) fn seat(thread: Tid) -> bool {
    SEATED.iter().any(|seat| {
        seat.compare_exchange(0, thread, Ordering::SeqCst, Ordering::SeqCst)
            .is_ok()
    })
}

pub(crate) fn unseat(thread: Tid) {
    for seat in &SEATED {
        let _ = seat.compare_exchange(thread, 0, Ordering::SeqCst, Ordering::SeqCst);
    }
}

pub(crate) fn is_seated(thread: Tid) -> bool {
    SEATED.iter().any(|s| s.load(Ordering::SeqCst) == thread)
}

pub(crate) fn drops() -> u64 {
    DROPS.load(Ordering::SeqCst)
}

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
mod tests {
    use super::*;

    fn policy(id: Tid) -> (i32, i32) {
        let mut param = libc::sched_param { sched_priority: 0 };
        // SAFETY: plain calls; `param` is written by the second.
        unsafe {
            let policy = libc::sched_getscheduler(id);
            libc::sched_getparam(id, &mut param);
            (policy, param.sched_priority)
        }
    }

    /// By the limits where they allow it: the thread runs `SCHED_FIFO` at the priority asked
    /// for or below, and the reset-on-fork mark is there only when asked for.
    #[test]
    fn a_thread_is_raised_as_the_limits_allow() {
        for reset_on_fork in [false, true] {
            let ask = Ask {
                priority: 5,
                reset_on_fork,
                guard: false,
            };
            let got = std::thread::spawn(move || {
                let me = thread_id();
                by_limit(me, ask).map(|p| (p, policy(me)))
            })
            .join()
            .unwrap();
            match got {
                Ok((priority, (policy, now))) => {
                    assert!((1..=5).contains(&priority));
                    assert_eq!(now, priority as i32);
                    assert_eq!(policy & !libc::SCHED_RESET_ON_FORK, libc::SCHED_FIFO);
                    assert_eq!(policy & libc::SCHED_RESET_ON_FORK != 0, reset_on_fork);
                }
                Err(e) => eprintln!("this PC's limits give no real-time priority: {e}"),
            }
        }
    }

    /// Done to a child, which ends right after: the soft and the hard limit are both what was
    /// asked for.
    #[test]
    fn the_run_time_limit_of_another_process_is_set() {
        let mut child = std::process::Command::new("sleep")
            .arg("10")
            .spawn()
            .unwrap();
        let set = limit_rttime_of(child.id(), 150_000);
        let mut now = libc::rlimit {
            rlim_cur: 0,
            rlim_max: 0,
        };
        // SAFETY: a plain call; `now` is written by it.
        let read = unsafe {
            libc::prlimit(
                child.id() as libc::pid_t,
                libc::RLIMIT_RTTIME,
                std::ptr::null(),
                &mut now,
            )
        };
        let _ = child.kill();
        let _ = child.wait();
        set.unwrap();
        assert_eq!(read, 0);
        assert!(now.rlim_max <= 150_000);
        assert_eq!(now.rlim_cur, now.rlim_max);
    }

    #[test]
    fn a_seat_is_given_back() {
        let me = thread_id();
        assert!(me > 0);
        assert!(!is_seated(me));
        assert!(seat(me));
        assert!(is_seated(me));
        unseat(me);
        assert!(!is_seated(me));
    }
}
