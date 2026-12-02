//! The one time base of meloet: the MIDI thread's key stamps, the engine's block times, the
//! deadlines of the plugin processes and the screen's `clock` all read this clock, in every
//! process, so their times can be compared. On Linux it is `CLOCK_MONOTONIC`.
//!
//! Read on the audio thread: no memory is taken and nothing waits.

/// Nanoseconds since a moment fixed for the whole PC (on Linux, about when it started). The
/// same in every process.
#[inline]
pub fn monotonic_ns() -> u64 {
    crate::imp::clock::monotonic_ns()
}

/// [`monotonic_ns`] in microseconds.
#[inline]
pub fn monotonic_us() -> u64 {
    monotonic_ns() / 1_000
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_clock_goes_forward_with_the_sleeps() {
        let ns = monotonic_ns();
        let us = monotonic_us();
        std::thread::sleep(std::time::Duration::from_millis(5));
        assert!(monotonic_ns() >= ns + 5_000_000);
        assert!(monotonic_us() >= us + 5_000);
        assert!(us + 1 >= ns / 1_000, "{us} {ns}");
    }

    /// The same clock as `CLOCK_MONOTONIC` read here: what other programs (and the kernel's
    /// MIDI stamps) compare with.
    #[cfg(target_os = "linux")]
    #[test]
    fn it_is_clock_monotonic() {
        let read = || {
            let mut ts = libc::timespec {
                tv_sec: 0,
                tv_nsec: 0,
            };
            // SAFETY: `ts` is a valid, writable timespec.
            unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut ts) };
            ts.tv_sec as u64 * 1_000_000_000 + ts.tv_nsec as u64
        };
        let before = read();
        let ours = monotonic_ns();
        let after = read();
        assert!((before..=after).contains(&ours), "{before} {ours} {after}");
    }
}
