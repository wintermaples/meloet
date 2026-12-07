//! The Multimedia Class Scheduler Service (MMCSS): a thread that joins its "Pro Audio" task
//! runs in the real-time range, and MMCSS keeps some of each period for the rest of the PC by
//! itself. A thread can only ask for itself. MMCSS takes at most 32 threads of a process and
//! 128 of the whole PC (the defaults, read here); past them it refuses (565,
//! `ERROR_TOO_MANY_THREADS`), and the thread runs as it was.

use std::cell::Cell;
use std::io;
use std::sync::atomic::{AtomicI32, Ordering};

use windows_sys::Win32::Foundation::HANDLE;
use windows_sys::Win32::System::Threading::{
    AvRevertMmThreadCharacteristics, AvSetMmThreadCharacteristicsW, GetCurrentThread,
    GetCurrentThreadId, GetThreadPriority,
};

use crate::rt::{Ask, Tid};

pub(crate) const ONLY_ITSELF: bool = true;

/// MMCSS keeps no count of how long a thread runs without sleeping (see [`guard_rttime`]).
pub(crate) const COUNTS_RUN_TIME: bool = false;

/// "Pro Audio", NUL-terminated: no memory is taken to ask.
const TASK_NAME: [u16; 10] = {
    let name = b"Pro Audio\0";
    let mut wide = [0u16; 10];
    let mut i = 0;
    while i < wide.len() {
        wide[i] = name[i] as u16;
        i += 1;
    }
    wide
};

thread_local! {
    /// The calling thread's MMCSS task, null when it has none.
    static TASK: Cell<HANDLE> = const { Cell::new(std::ptr::null_mut()) };
}

pub(crate) fn thread_id() -> Tid {
    // SAFETY: a plain call. Thread ids are never 0.
    unsafe { GetCurrentThreadId() as Tid }
}

/// The task "Pro Audio" for the calling thread; `thread` must be it. Windows has no scale that
/// matches the priority asked for: MMCSS sets the level from the task's settings. What comes
/// back is the priority `GetThreadPriority` shows then: 15 (time critical) while the thread is
/// in the task. Asked again, nothing changes.
pub(crate) fn by_limit(thread: Tid, _: Ask) -> io::Result<u32> {
    if thread != thread_id() {
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "MMCSS can only be asked for by the thread itself",
        ));
    }
    if TASK.get().is_null() {
        let mut index = 0u32;
        // SAFETY: the name is NUL-terminated and `index` writable; both live through the call.
        let task = unsafe { AvSetMmThreadCharacteristicsW(TASK_NAME.as_ptr(), &mut index) };
        if task.is_null() {
            return Err(io::Error::other(format!(
                "MMCSS: {}",
                io::Error::last_os_error()
            )));
        }
        TASK.set(task);
    }
    // SAFETY: a plain call on this thread's pseudo handle.
    let shown = unsafe { GetThreadPriority(GetCurrentThread()) };
    Ok(u32::try_from(shown).unwrap_or(0))
}

/// The calling thread leaves its MMCSS task, if it has one, and runs as before; true when it
/// had one. Only this thread can: call it before the thread ends, as with
/// [`crate::rt::unseat`].
pub(crate) fn revert() -> bool {
    let task = TASK.replace(std::ptr::null_mut());
    // SAFETY: the task this thread was given, handed back once.
    !task.is_null() && unsafe { AvRevertMmThreadCharacteristics(task) } != 0
}

pub(crate) fn by_rtkit(_: Tid, _: Ask) -> io::Result<u32> {
    Err(crate::unsupported())
}

pub(crate) fn by_rtkit_of(_: u32, _: Tid, _: Ask) -> io::Result<u32> {
    Err(crate::unsupported())
}

pub(crate) fn limit_rttime_of(_: u32, _: u64) -> io::Result<()> {
    Err(crate::unsupported())
}

/// No time limit comes with MMCSS: it holds back a thread that keeps the processor by itself,
/// with nothing a process could catch.
pub(crate) fn guard_rttime() -> bool {
    false
}

/// Seats as on Linux, so a thread is raised the same way there; no handler reads them here.
const SEATS: usize = 128;
static SEATED: [AtomicI32; SEATS] = [const { AtomicI32::new(0) }; SEATS];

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
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    const ASK: Ask = Ask {
        priority: 20,
        reset_on_fork: true,
        guard: true,
    };

    /// The tests that join MMCSS take turns: one of them fills what MMCSS takes of a process.
    static TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn shown() -> i32 {
        // SAFETY: a plain call on this thread's pseudo handle.
        unsafe { GetThreadPriority(GetCurrentThread()) }
    }

    #[test]
    fn a_thread_joins_pro_audio_and_leaves_it() {
        let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
        std::thread::spawn(|| {
            let me = thread_id();
            assert!(me > 0);
            assert!(!revert(), "nothing to leave yet");
            let before = shown();
            match by_limit(me, ASK) {
                Ok(priority) => assert!(priority >= 15, "time critical or more: {priority}"),
                Err(e) => panic!("MMCSS refused: {e}"),
            }
            let task = TASK.get();
            assert!(!task.is_null());
            assert!(by_limit(me, ASK).unwrap() >= 15, "asked again");
            assert_eq!(TASK.get(), task, "the same task");
            assert!(revert());
            assert_eq!(shown(), before, "as it was");
            assert!(!revert(), "left already");
            // And again, after leaving.
            by_limit(me, ASK).unwrap();
            assert!(revert());
        })
        .join()
        .unwrap();
    }

    /// MMCSS takes 32 threads of one process; the others are refused and run as they were.
    #[test]
    fn past_the_threads_mmcss_takes_a_thread_is_refused_and_runs_as_it_was() {
        const THREADS: usize = 40;
        let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
        let all = std::sync::Arc::new(std::sync::Barrier::new(THREADS));
        let threads: Vec<_> = (0..THREADS)
            .map(|_| {
                let all = all.clone();
                std::thread::spawn(move || {
                    let got = by_limit(thread_id(), ASK).map_err(|e| e.to_string());
                    let now = shown();
                    // Every thread asks while the others hold their task.
                    all.wait();
                    revert();
                    (got, now)
                })
            })
            .collect();
        let answers: Vec<_> = threads.into_iter().map(|t| t.join().unwrap()).collect();
        let joined = answers.iter().filter(|(got, _)| got.is_ok()).count();
        eprintln!("{joined} of {THREADS} threads joined Pro Audio");
        assert!(joined >= 1);
        for (got, now) in &answers {
            match got {
                Ok(_) => assert!(*now >= 15, "{now}"),
                Err(why) => {
                    assert!(why.contains("565"), "{why}");
                    assert_eq!(*now, 0, "as it was");
                }
            }
        }
    }

    #[test]
    fn another_thread_cannot_be_raised() {
        let other = std::thread::spawn(thread_id).join().unwrap();
        assert_ne!(other, thread_id());
        let e = by_limit(other, ASK).unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::Unsupported);
        assert!(by_rtkit(thread_id(), ASK).is_err());
        assert!(!guard_rttime());
        assert_eq!(drops(), 0);
    }

    #[test]
    fn a_seat_is_given_back() {
        let me = thread_id();
        assert!(!is_seated(me));
        assert!(seat(me));
        assert!(is_seated(me));
        unseat(me);
        assert!(!is_seated(me));
    }
}
