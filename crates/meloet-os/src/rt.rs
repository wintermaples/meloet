//! A real-time priority for a thread, and the guard of the time limit that comes with it.
//!
//! On Linux a thread gets one with `sched_setscheduler` where `RLIMIT_RTPRIO` allows it
//! ([`by_limit`]), or from rtkit over the system bus ([`by_rtkit`]). Both may wait (for the
//! bus): ask before a thread's loop starts, or from a helper thread. rtkit wants a limit on how
//! long a real-time thread runs without sleeping (`RLIMIT_RTTIME`); past the hard limit the
//! kernel ends the process. With [`Ask::guard`] the soft limit is half the hard one, and a
//! SIGXCPU handler drops the seated threads ([`seat`]) to a normal priority when one of them
//! runs past it, instead of SIGXCPU's default action, which ends the process.
//!
//! On Windows a thread joins MMCSS's task "Pro Audio" itself ([`by_limit`], [`ONLY_ITSELF`])
//! and leaves it ([`leave`]) before it ends; there is no rtkit and no time limit to guard.

use std::io;

/// A thread of this process as the OS names it (on Linux the id `gettid` gives). 0 is no
/// thread.
pub type Tid = i32;

/// How a priority is asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ask {
    /// The priority wanted; less when the limit or rtkit allow less.
    pub priority: u32,
    /// With [`by_limit`]: the thread's children start at a normal priority
    /// (`SCHED_RESET_ON_FORK`). rtkit always sets it.
    pub reset_on_fork: bool,
    /// With [`by_rtkit`]: the SIGXCPU guard is put in place ([`guard_rttime`]), and the soft
    /// `RLIMIT_RTTIME` is half the hard one when it is.
    pub guard: bool,
}

/// True where a thread's priority can only be asked for by the thread itself (Windows'
/// MMCSS); false where another thread of the process may ask for it (Linux).
pub const ONLY_ITSELF: bool = crate::imp::rt::ONLY_ITSELF;

/// True where the OS counts how long a real-time thread runs without sleeping and stops it
/// past a limit (Linux's `RLIMIT_RTTIME`), so a busy one should sleep a moment now and then;
/// false where it keeps no such count (Windows: MMCSS holds a busy thread back by itself).
pub const COUNTS_RUN_TIME: bool = crate::imp::rt::COUNTS_RUN_TIME;

/// The calling thread. Does not take memory.
#[inline]
pub fn thread_id() -> Tid {
    crate::imp::rt::thread_id()
}

/// `SCHED_FIFO` at the priority asked for, as far as `RLIMIT_RTPRIO` allows; the priority
/// it got. On Windows, MMCSS's task "Pro Audio", for the calling thread only (`thread` must
/// be [`thread_id`]), without taking memory; the priority `GetThreadPriority` shows then (15,
/// time critical). MMCSS refuses past the threads it takes (32 of a process, 128 of the PC
/// by default); the thread then runs as it was.
pub fn by_limit(thread: Tid, ask: Ask) -> io::Result<u32> {
    crate::imp::rt::by_limit(thread, ask)
}

/// The calling thread gives back what [`by_limit`] gave it where the OS keeps it for the
/// thread: on Windows it leaves its MMCSS task (call it before the thread ends); true when it
/// had one. On Linux nothing is kept: false.
pub fn leave() -> bool {
    crate::imp::rt::revert()
}

/// Asks rtkit to make `thread` (of this process) real-time; the priority it got. Lowers
/// `RLIMIT_RTTIME` of the whole process first, as rtkit wants.
pub fn by_rtkit(thread: Tid, ask: Ask) -> io::Result<u32> {
    crate::imp::rt::by_rtkit(thread, ask)
}

/// Asks rtkit to make `thread` of the process `pid`, another process of this user, real-time;
/// the priority it got. rtkit refuses unless the process has a hard `RLIMIT_RTTIME` no longer
/// than its own: set it first ([`limit_rttime_of`]). [`Ask::guard`] means nothing here: the
/// SIGXCPU guard is a process's own.
pub fn by_rtkit_of(pid: u32, thread: Tid, ask: Ask) -> io::Result<u32> {
    crate::imp::rt::by_rtkit_of(pid, thread, ask)
}

/// Sets both the soft and the hard `RLIMIT_RTTIME` of the process `pid` to `us`
/// microseconds, so that a real-time thread of it that runs that long without sleeping is
/// ended without a SIGXCPU first (for a process whose handling of SIGXCPU is not known).
pub fn limit_rttime_of(pid: u32, us: u64) -> io::Result<()> {
    crate::imp::rt::limit_rttime_of(pid, us)
}

/// Puts the SIGXCPU handler in place, once; false when the process already does something
/// else with SIGXCPU (then the soft limit stays at the hard one), or the OS has no such
/// thing.
pub fn guard_rttime() -> bool {
    crate::imp::rt::guard_rttime()
}

/// Gives `thread` a seat: the SIGXCPU handler drops it to a normal priority. False when every
/// seat is taken.
pub fn seat(thread: Tid) -> bool {
    crate::imp::rt::seat(thread)
}

/// Gives back the seat of `thread`, if it has one. A thread calls this for itself before it
/// ends, so the handler sees an id the kernel may give to another thread only when the
/// thread ends between the handler's read of the seat and its call.
pub fn unseat(thread: Tid) {
    crate::imp::rt::unseat(thread)
}

/// Whether `thread` has a seat.
pub fn is_seated(thread: Tid) -> bool {
    crate::imp::rt::is_seated(thread)
}

/// How often the SIGXCPU handler dropped the seated threads, in this process. An atomic
/// read: fine on the audio thread.
#[inline]
pub fn drops() -> u64 {
    crate::imp::rt::drops()
}
