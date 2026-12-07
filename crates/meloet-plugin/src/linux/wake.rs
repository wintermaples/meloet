//! The wakes of a mapping are futexes on its own words (no `FUTEX_PRIVATE_FLAG`, so they
//! cross processes): nothing is made, opened or handed over. Only a mapping whose host
//! process runs under Wine, where that process cannot reach a futex, has FIFOs in their
//! place (`super::wine::wake`).

use std::io;
use std::path::PathBuf;
use std::sync::atomic::AtomicU32;

use meloet_os::futex::{self, Wait};

use super::shm::Memory;
use super::wine::wake::FifoWakes;

pub(crate) enum Wakes {
    Futex,
    Fifo(FifoWakes),
}

impl Wakes {
    pub(crate) fn none() -> Wakes {
        Wakes::Futex
    }

    pub(crate) fn make(_memory: &Memory, _slots: u32) -> io::Result<Wakes> {
        Ok(Wakes::Futex)
    }

    pub(crate) fn open(_memory: &Memory, _slots: u32) -> io::Result<Wakes> {
        Ok(Wakes::Futex)
    }

    /// Makes the wakes of a mapping for a host process under Wine.
    pub(crate) fn fifo(slots: u32) -> io::Result<Wakes> {
        Ok(Wakes::Fifo(FifoWakes::make(slots)?))
    }

    /// The folder a host process under Wine opens the wakes in, while it is there.
    pub(crate) fn fifo_dir(&self) -> Option<PathBuf> {
        match self {
            Wakes::Futex => None,
            Wakes::Fifo(fifo) => fifo.dir(),
        }
    }

    pub(crate) fn forget_fifo_dir(&self) {
        if let Wakes::Fifo(fifo) = self {
            fifo.forget_dir();
        }
    }

    #[cfg(test)]
    pub(crate) fn as_fifo(&self) -> Option<&FifoWakes> {
        match self {
            Wakes::Futex => None,
            Wakes::Fifo(fifo) => Some(fifo),
        }
    }

    /// Sleeps while `word`, a slot's `done`, holds `expected`, for `timeout_ns` at most.
    #[inline]
    pub(crate) fn wait_done(
        &self,
        slot: u32,
        word: &AtomicU32,
        expected: u32,
        timeout_ns: u64,
    ) -> Wait {
        match self {
            Wakes::Futex => futex::wait(word, expected, timeout_ns),
            Wakes::Fifo(fifo) => fifo.wait_done(slot, word, expected, timeout_ns),
        }
    }

    /// Takes away the wakes of a slot's `done` that nobody slept for. Before a block is
    /// asked of the slot: none of them is for its answer.
    #[inline]
    pub(crate) fn drain_done(&self, slot: u32) {
        match self {
            Wakes::Futex => {}
            Wakes::Fifo(fifo) => fifo.drain_done(slot),
        }
    }

    /// Wakes the thread that sleeps on a slot's `done`.
    #[inline]
    pub(crate) fn wake_done(&self, slot: u32, word: &AtomicU32) {
        match self {
            Wakes::Futex => {
                futex::wake(word, 1);
            }
            Wakes::Fifo(fifo) => fifo.wake_done(slot, word),
        }
    }

    /// Sleeps while `word`, the bell, holds `expected`, for `timeout_ns` at most.
    #[inline]
    pub(crate) fn wait_bell(&self, word: &AtomicU32, expected: u32, timeout_ns: u64) -> Wait {
        match self {
            Wakes::Futex => futex::wait(word, expected, timeout_ns),
            Wakes::Fifo(fifo) => fifo.wait_bell(word, expected, timeout_ns),
        }
    }

    /// Wakes one thread that sleeps on the bell.
    #[inline]
    pub(crate) fn wake_bell(&self, word: &AtomicU32) {
        match self {
            Wakes::Futex => {
                futex::wake(word, 1);
            }
            Wakes::Fifo(fifo) => fifo.wake_bell(word),
        }
    }

    /// Wakes every thread that sleeps on the bell.
    #[inline]
    pub(crate) fn wake_bell_all(&self, word: &AtomicU32, sleeping: u32) {
        match self {
            Wakes::Futex => {
                futex::wake(word, u32::MAX);
            }
            Wakes::Fifo(fifo) => fifo.wake_bell_all(word, sleeping),
        }
    }
}
