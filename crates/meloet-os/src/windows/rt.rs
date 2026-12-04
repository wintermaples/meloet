//! The Multimedia Class Scheduler Service (MMCSS): a thread that joins its "Pro Audio" task
//! runs in the real-time range, and MMCSS keeps some of each period for the rest of the PC by
//! itself. A thread can only ask for itself.

use std::cell::Cell;
use std::io;
use std::sync::atomic::{AtomicI32, Ordering};

use windows_sys::Win32::Foundation::HANDLE;
use windows_sys::Win32::System::Threading::{
    AvRevertMmThreadCharacteristics, AvSetMmThreadCharacteristicsW, GetCurrentThreadId,
};

use crate::rt::{Ask, Tid};

thread_local! {
    /// The calling thread's MMCSS task, null when it has none.
    static TASK: Cell<HANDLE> = const { Cell::new(std::ptr::null_mut()) };
}

pub(crate) fn thread_id() -> Tid {
    // SAFETY: a plain call. Thread ids are never 0.
    unsafe { GetCurrentThreadId() as Tid }
}

/// The task "Pro Audio" for the calling thread; `thread` must be it. Windows has no scale that
/// matches the priority asked for: MMCSS sets the level from the task's settings, and the
/// number asked for is given back as it was. Asked again, nothing changes.
pub(crate) fn by_limit(thread: Tid, ask: Ask) -> io::Result<u32> {
    if thread != thread_id() {
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "MMCSS can only be asked for by the thread itself",
        ));
    }
    if !TASK.get().is_null() {
        return Ok(ask.priority);
    }
    let name: Vec<u16> = "Pro Audio".encode_utf16().chain([0]).collect();
    let mut index = 0u32;
    // SAFETY: `name` is NUL-terminated and `index` writable; both live through the call.
    let task = unsafe { AvSetMmThreadCharacteristicsW(name.as_ptr(), &mut index) };
    if task.is_null() {
        return Err(io::Error::other(format!(
            "MMCSS: {}",
            io::Error::last_os_error()
        )));
    }
    TASK.set(task);
    Ok(ask.priority)
}

/// The calling thread leaves its MMCSS task, if it has one, and runs as before; true when it
/// had one. Only this thread can: call it before the thread ends, as with
/// [`crate::rt::unseat`]. The common face has no such call yet; only the tests use it.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn revert() -> bool {
    let task = TASK.replace(std::ptr::null_mut());
    // SAFETY: the task this thread was given, handed back once.
    !task.is_null() && unsafe { AvRevertMmThreadCharacteristics(task) } != 0
}

pub(crate) fn by_rtkit(_: Tid, _: Ask) -> io::Result<u32> {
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

    #[test]
    fn a_thread_joins_pro_audio_and_leaves_it() {
        std::thread::spawn(|| {
            let me = thread_id();
            assert!(me > 0);
            assert!(!revert(), "nothing to leave yet");
            match by_limit(me, ASK) {
                Ok(priority) => assert_eq!(priority, 20),
                Err(e) => panic!("MMCSS refused: {e}"),
            }
            let task = TASK.get();
            assert!(!task.is_null());
            assert_eq!(by_limit(me, ASK).unwrap(), 20, "asked again");
            assert_eq!(TASK.get(), task, "the same task");
            assert!(revert());
            assert!(!revert(), "left already");
            // And again, after leaving.
            by_limit(me, ASK).unwrap();
            assert!(revert());
        })
        .join()
        .unwrap();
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
