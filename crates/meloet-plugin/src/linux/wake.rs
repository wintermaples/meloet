//! The wakes of a mapping are futexes on its own words (no `FUTEX_PRIVATE_FLAG`, so they
//! cross processes): nothing is made, opened or handed over.

use std::io;
use std::sync::atomic::AtomicU32;

use meloet_os::futex::{self, Wait};

use super::shm::Memory;

pub(crate) struct Wakes;

impl Wakes {
    pub(crate) fn none() -> Wakes {
        Wakes
    }

    pub(crate) fn make(_memory: &Memory, _slots: u32) -> io::Result<Wakes> {
        Ok(Wakes)
    }

    pub(crate) fn open(_memory: &Memory, _slots: u32) -> io::Result<Wakes> {
        Ok(Wakes)
    }

    /// Sleeps while `word`, a slot's `done`, holds `expected`, for `timeout_ns` at most.
    #[inline]
    pub(crate) fn wait_done(
        &self,
        _slot: u32,
        word: &AtomicU32,
        expected: u32,
        timeout_ns: u64,
    ) -> Wait {
        futex::wait(word, expected, timeout_ns)
    }

    /// Wakes the thread that sleeps on a slot's `done`.
    #[inline]
    pub(crate) fn wake_done(&self, _slot: u32, word: &AtomicU32) {
        futex::wake(word, 1);
    }

    /// Sleeps while `word`, the bell, holds `expected`, for `timeout_ns` at most.
    #[inline]
    pub(crate) fn wait_bell(&self, word: &AtomicU32, expected: u32, timeout_ns: u64) -> Wait {
        futex::wait(word, expected, timeout_ns)
    }

    /// Wakes one thread that sleeps on the bell.
    #[inline]
    pub(crate) fn wake_bell(&self, word: &AtomicU32) {
        futex::wake(word, 1);
    }

    /// Wakes every thread that sleeps on the bell.
    #[inline]
    pub(crate) fn wake_bell_all(&self, word: &AtomicU32, _sleeping: u32) {
        futex::wake(word, u32::MAX);
    }
}
