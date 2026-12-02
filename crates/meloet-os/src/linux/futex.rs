use std::sync::atomic::AtomicU32;

use crate::futex::Wait;

pub(crate) fn wait(word: &AtomicU32, expected: u32, timeout_ns: u64) -> Wait {
    let ts = libc::timespec {
        tv_sec: (timeout_ns / 1_000_000_000) as libc::time_t,
        tv_nsec: (timeout_ns % 1_000_000_000) as libc::c_long,
    };
    // SAFETY: the word is a live, aligned u32 for the whole call and `ts` is a valid timespec.
    // FUTEX_WAIT reads the word and sleeps; it writes nothing.
    let r = unsafe {
        libc::syscall(
            libc::SYS_futex,
            word.as_ptr(),
            libc::FUTEX_WAIT,
            expected,
            &ts as *const libc::timespec,
            0usize,
            0u32,
        )
    };
    if r == 0 {
        return Wait::Woken;
    }
    // SAFETY: errno of this thread, set by the call above.
    match unsafe { *libc::__errno_location() } {
        libc::EAGAIN => Wait::NotEqual,
        libc::ETIMEDOUT => Wait::TimedOut,
        _ => Wait::Interrupted,
    }
}

pub(crate) fn wake(word: &AtomicU32, count: u32) -> usize {
    // SAFETY: the word is a live, aligned u32; FUTEX_WAKE only uses its address.
    let r = unsafe {
        libc::syscall(
            libc::SYS_futex,
            word.as_ptr(),
            libc::FUTEX_WAKE,
            count.min(i32::MAX as u32),
            0usize,
            0usize,
            0u32,
        )
    };
    r.max(0) as usize
}
