//! `WaitOnAddress` and `WakeByAddress*`: they reach the sleepers of this process only. A wake
//! for a word in memory another process shares does not reach a sleeper there, which wakes at
//! its time limit.

use std::sync::atomic::{AtomicU32, Ordering::SeqCst};

use windows_sys::Win32::Foundation::{ERROR_TIMEOUT, GetLastError};
use windows_sys::Win32::System::Threading::{WaitOnAddress, WakeByAddressAll, WakeByAddressSingle};

use crate::clock::monotonic_ns;
use crate::futex::Wait;

/// Above this many, a wake wakes every sleeper of the word: one call in place of many, and a
/// sleeper woken for nothing looks at the word again.
const ONE_BY_ONE: u32 = 64;
/// The longest single wait, in ms, below `INFINITE` (which would have no time limit).
const LONGEST_MS: u64 = u32::MAX as u64 - 1;

pub(crate) fn wait(word: &AtomicU32, expected: u32, timeout_ns: u64) -> Wait {
    // Windows says nothing when the word differs: it returns as if woken.
    if word.load(SeqCst) != expected {
        return Wait::NotEqual;
    }
    let deadline = monotonic_ns().saturating_add(timeout_ns);
    loop {
        // Waits end at the system's clock ticks and may end a little early by this clock:
        // the rest is slept again.
        let left = deadline.saturating_sub(monotonic_ns());
        let ms = left.div_ceil(1_000_000).min(LONGEST_MS) as u32;
        // SAFETY: `word` is a live, aligned u32 for the whole call, and `expected` lives on
        // this stack through it; both are read only.
        let woken = unsafe {
            WaitOnAddress(
                word.as_ptr() as *const _,
                &expected as *const u32 as *const _,
                size_of::<u32>(),
                ms,
            )
        } != 0;
        if woken {
            return Wait::Woken;
        }
        // SAFETY: a plain call, right after the one that failed.
        if unsafe { GetLastError() } != ERROR_TIMEOUT {
            return Wait::Interrupted;
        }
        if monotonic_ns() >= deadline {
            return Wait::TimedOut;
        }
    }
}

/// Windows does not say how many it woke: 0.
pub(crate) fn wake(word: &AtomicU32, count: u32) -> usize {
    let address = word.as_ptr() as *const _;
    // SAFETY: only the address is used; it is that of a live word.
    unsafe {
        match count {
            0 => {}
            1..=ONE_BY_ONE => {
                for _ in 0..count {
                    WakeByAddressSingle(address);
                }
            }
            _ => WakeByAddressAll(address),
        }
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::futex::{store_and_wake, wait_until};
    use std::sync::Arc;
    use std::sync::atomic::AtomicUsize;
    use std::time::Duration;

    #[test]
    fn a_wait_ends_at_its_time_limit_and_not_before() {
        let word = AtomicU32::new(7);
        for limit in [1_000_000, 20_000_000] {
            let began = monotonic_ns();
            assert_eq!(wait(&word, 7, limit), Wait::TimedOut);
            let took = monotonic_ns() - began;
            assert!((limit..2_000_000_000).contains(&took), "{took}");
        }
        let began = monotonic_ns();
        assert_eq!(wait(&word, 7, 0), Wait::TimedOut);
        assert!(monotonic_ns() - began < 2_000_000_000);
    }

    #[test]
    fn a_wait_on_a_changed_word_returns_at_once() {
        let word = AtomicU32::new(8);
        let began = monotonic_ns();
        assert_eq!(wait(&word, 7, 5_000_000_000), Wait::NotEqual);
        assert!(monotonic_ns() - began < 1_000_000_000);
    }

    #[test]
    fn a_sleeper_is_woken_by_another_thread() {
        let word = Arc::new(AtomicU32::new(0));
        let asleep = Arc::new(AtomicU32::new(0));
        let (theirs, their_flag) = (word.clone(), asleep.clone());
        let sleeper = std::thread::spawn(move || {
            their_flag.store(1, SeqCst);
            let began = monotonic_ns();
            let mut how = wait(&theirs, 0, 10_000_000_000);
            // A wake that came for nothing: sleep on.
            while how == Wait::Woken && theirs.load(SeqCst) == 0 {
                how = wait(&theirs, 0, 10_000_000_000);
            }
            (how, monotonic_ns() - began)
        });
        while asleep.load(SeqCst) == 0 {
            std::thread::sleep(Duration::from_millis(1));
        }
        std::thread::sleep(Duration::from_millis(50));
        word.store(1, SeqCst);
        assert_eq!(wake(&word, 1), 0);
        let (how, took) = sleeper.join().unwrap();
        // Woken, or (when the store came first) the word had changed.
        assert!(matches!(how, Wait::Woken | Wait::NotEqual), "{how:?}");
        assert!(took < 5_000_000_000, "{took}");
    }

    #[test]
    fn wait_until_is_woken_by_store_and_wake() {
        let pair = Arc::new((AtomicU32::new(0), AtomicU32::new(0)));
        let other = pair.clone();
        let waker = std::thread::spawn(move || {
            while other.1.load(SeqCst) == 0 {
                std::thread::sleep(Duration::from_millis(1));
            }
            std::thread::sleep(Duration::from_millis(20));
            store_and_wake(&other.0, 5, &other.1);
        });
        let began = monotonic_ns();
        assert!(wait_until(&pair.0, &pair.1, began + 10_000_000_000, |v| v == 5));
        assert!(monotonic_ns() - began < 5_000_000_000);
        assert_eq!(pair.1.load(SeqCst), 0);
        waker.join().unwrap();
    }

    #[test]
    fn wait_until_gives_up_at_the_deadline() {
        let (word, sleeping) = (AtomicU32::new(0), AtomicU32::new(0));
        let began = monotonic_ns();
        assert!(!wait_until(&word, &sleeping, began + 10_000_000, |v| v == 1));
        assert!(monotonic_ns() - began >= 10_000_000);
        assert!(!wait_until(&word, &sleeping, 0, |v| v == 1));
        assert!(wait_until(&word, &sleeping, 0, |v| v == 0));
    }

    /// One sleeper for each wake asked for, all of them above [`ONE_BY_ONE`].
    #[test]
    fn a_wake_reaches_as_many_sleepers_as_asked() {
        let bell = Arc::new(AtomicU32::new(0));
        let up = Arc::new(AtomicUsize::new(0));
        let sleepers: Vec<_> = (0..4)
            .map(|_| {
                let (bell, up) = (bell.clone(), up.clone());
                std::thread::spawn(move || {
                    // Each sleeps until woken: a time limit far away, and no change of the word.
                    while wait(&bell, 0, 20_000_000_000) != Wait::Woken {}
                    up.fetch_add(1, SeqCst);
                })
            })
            .collect();
        // Until all four sleep (a wake before that would be lost).
        std::thread::sleep(Duration::from_millis(200));
        wake(&bell, 2);
        let until = monotonic_ns() + 5_000_000_000;
        while up.load(SeqCst) < 2 && monotonic_ns() < until {
            std::thread::sleep(Duration::from_millis(1));
        }
        std::thread::sleep(Duration::from_millis(50));
        assert_eq!(up.load(SeqCst), 2);
        wake(&bell, u32::MAX);
        for sleeper in sleepers {
            sleeper.join().unwrap();
        }
        assert_eq!(up.load(SeqCst), 4);
    }

    #[test]
    fn no_wake_call_is_needed_when_nobody_sleeps() {
        let (word, sleeping) = (AtomicU32::new(0), AtomicU32::new(0));
        store_and_wake(&word, 3, &sleeping);
        assert_eq!(word.load(SeqCst), 3);
        assert_eq!(wake(&word, 1), 0);
        assert_eq!(wake(&word, 0), 0);
    }
}
