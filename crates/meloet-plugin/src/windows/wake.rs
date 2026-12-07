//! The wakes of a mapping, where a sleep on a word (`WaitOnAddress`) is not woken from
//! another process: a semaphore for the bell and one for each slot's `done`, which the two
//! processes open by a name made from the memory's tag (`super::shm`).
//!
//! A wake leaves a token in the semaphore; a sleep takes one, or ends at its time limit.
//! `crate::ipc` uses them as it uses a futex: the sleeper raises its flag (or its count),
//! looks at the word once more and only then sleeps; the waker stores the word and only then
//! looks at the flag.
//!
//! - **No wake is lost.** Of a sleeper and a waker, one sees the other: the sleeper sees the
//!   new word and does not sleep, or the waker sees the flag and leaves a token. A token stays
//!   until a sleep takes it, so it does not matter whether the sleeper sleeps yet when the
//!   token is left. (A futex wake that comes before the sleep is lost, and the kernel's look at
//!   the word makes up for it; here nothing needs to.)
//! - **A token reaches a sleeper it is good for.** A slot's `done` has one sleeper, the one
//!   engine thread at that slot, and its semaphore holds one token at most. The bell's tokens
//!   are for any audio thread of the host: whichever takes one looks at every slot.
//! - **A token nobody needed is harmless.** The sleeper it was left for saw the new word and
//!   did not sleep, so the token ends a later sleep early. Every sleeper looks at its word
//!   again after a sleep, whatever ended it, and sleeps again: one turn for nothing. There is
//!   at most one such token for a slot, and one for each ring of the bell.
//! - **A token taken is one the sleeper's word was stored before.** A sleep that takes a
//!   token returns after the token was left, so after the store that came before it: the look
//!   that follows sees that store.
//!
//! A wait of Windows ends at a tick of the system's timer (15.6 ms unless a program asked for
//! finer ones). The answer to a block is waited for with a high-resolution timer of the slot's
//! own beside the semaphore, which ends within about half a millisecond of its time; the
//! bell's sleeps, which are only looks whether the process should end, wait in whole ticks.
//!
//! A host process under Wine has FIFOs of meloet on Linux in the semaphores' place
//! (`super::wine::wake`): a byte in one is a token, and the argument above is theirs too.
//!
//! Nothing here takes memory or waits on a lock after the wakes are made: a wake is one
//! system call (`ReleaseSemaphore`), a sleep for an answer two (`SetWaitableTimer`,
//! `WaitForMultipleObjects`).

use std::io;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicU32, Ordering::SeqCst};
use std::time::Duration;

use meloet_os::clock::monotonic_ns;
use meloet_os::futex::Wait;
use windows_sys::Win32::Foundation::{
    ERROR_ALREADY_EXISTS, GetLastError, HANDLE, WAIT_OBJECT_0, WAIT_TIMEOUT,
};
use windows_sys::Win32::System::Threading::{
    CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, CreateSemaphoreW, CreateWaitableTimerExW,
    OpenSemaphoreW, ReleaseSemaphore, SEMAPHORE_MODIFY_STATE, SYNCHRONIZATION_SYNCHRONIZE,
    SetWaitableTimer, TIMER_ALL_ACCESS, WaitForMultipleObjects, WaitForSingleObject,
};

use super::security::{UNNAMED, only_this_user};
use super::shm::Memory;
use super::wine::wake::WineFifoWakes;
use super::{wait_ms, wide};

/// The most sleepers one ring for all of them wakes; more wake at their time limits. The
/// count comes from the shared memory, and a wrong one must not leave tokens without end.
const ALL_AT_MOST: u32 = 64;
/// Past its timer a sleep for an answer still ends by itself, this much later.
const BACKSTOP: Duration = Duration::from_secs(1);

struct SlotWake {
    done: OwnedHandle,
    /// A high-resolution timer for the one thread that sleeps on `done`; `None` where
    /// Windows has none, and the sleep ends at a tick.
    timer: Option<OwnedHandle>,
}

pub(crate) struct SemaphoreWakes {
    bell: Option<OwnedHandle>,
    slots: Box<[SlotWake]>,
}

/// The wakes of a mapping: the semaphores of this file, or in a host process under Wine the
/// FIFOs of meloet on Linux (`super::wine::wake`).
pub(crate) enum Wakes {
    Semaphores(SemaphoreWakes),
    Fifo(WineFifoWakes),
}

impl Wakes {
    /// Of a mapping whose slots are not known yet: nothing sleeps or wakes through it.
    pub(crate) fn none() -> Wakes {
        Wakes::Semaphores(SemaphoreWakes::none())
    }

    /// Makes the semaphores of `memory`, which this process made.
    pub(crate) fn make(memory: &Memory, slots: u32) -> io::Result<Wakes> {
        SemaphoreWakes::with(memory, slots, true).map(Wakes::Semaphores)
    }

    /// Opens the semaphores of `memory`, which its maker holds as long as the mapping.
    pub(crate) fn open(memory: &Memory, slots: u32) -> io::Result<Wakes> {
        SemaphoreWakes::with(memory, slots, false).map(Wakes::Semaphores)
    }

    /// Opens the wakes meloet on Linux made, in the folder at the Windows path `dir`.
    ///
    /// # Safety
    /// `sleepers`, the mapping's count of sleepers on the bell, is valid until what this
    /// returns is dropped.
    pub(crate) unsafe fn wine(
        dir: &str,
        slots: u32,
        sleepers: *const AtomicU32,
    ) -> io::Result<Wakes> {
        // SAFETY: as the caller says.
        unsafe { WineFifoWakes::open(dir, slots, sleepers) }.map(Wakes::Fifo)
    }

    /// Sleeps while `word`, a slot's `done`, holds `expected`, for `timeout_ns` at most. One
    /// thread at a slot at a time.
    #[inline]
    pub(crate) fn wait_done(
        &self,
        slot: u32,
        word: &AtomicU32,
        expected: u32,
        timeout_ns: u64,
    ) -> Wait {
        match self {
            Wakes::Semaphores(wakes) => wakes.wait_done(slot, word, expected, timeout_ns),
            Wakes::Fifo(wakes) => wakes.wait_done(slot, word, expected, timeout_ns),
        }
    }

    /// Takes away the wakes of a slot's `done` that nobody slept for. Nothing to do here: a
    /// slot's semaphore holds one token at most, and the FIFOs are emptied by meloet on Linux.
    #[inline]
    pub(crate) fn drain_done(&self, _slot: u32) {}

    /// Wakes the thread that sleeps on a slot's `done`, or the next sleep there.
    #[inline]
    pub(crate) fn wake_done(&self, slot: u32, word: &AtomicU32) {
        match self {
            Wakes::Semaphores(wakes) => wakes.wake_done(slot, word),
            Wakes::Fifo(wakes) => wakes.wake_done(slot, word),
        }
    }

    /// Sleeps while `word`, the bell, holds `expected`, for `timeout_ns` at most (in whole
    /// ticks of the system's timer; under Wine until the bell is rung, which it is about
    /// ten times a second while anyone sleeps). Any number of threads.
    #[inline]
    pub(crate) fn wait_bell(&self, word: &AtomicU32, expected: u32, timeout_ns: u64) -> Wait {
        match self {
            Wakes::Semaphores(wakes) => wakes.wait_bell(word, expected, timeout_ns),
            Wakes::Fifo(wakes) => wakes.wait_bell(word, expected, timeout_ns),
        }
    }

    /// Wakes one thread that sleeps on the bell.
    #[inline]
    pub(crate) fn wake_bell(&self, word: &AtomicU32) {
        match self {
            Wakes::Semaphores(wakes) => wakes.wake_bell(word),
            Wakes::Fifo(wakes) => wakes.wake_bell(word),
        }
    }

    /// Wakes the `sleeping` threads that sleep on the bell.
    #[inline]
    pub(crate) fn wake_bell_all(&self, word: &AtomicU32, sleeping: u32) {
        match self {
            Wakes::Semaphores(wakes) => wakes.wake_bell_all(word, sleeping),
            Wakes::Fifo(wakes) => wakes.wake_bell_all(word, sleeping),
        }
    }
}

enum Ended {
    Token,
    Time,
    Failed,
}

impl SemaphoreWakes {
    fn none() -> SemaphoreWakes {
        SemaphoreWakes {
            bell: None,
            slots: Box::default(),
        }
    }

    fn with(memory: &Memory, slots: u32, make: bool) -> io::Result<SemaphoreWakes> {
        let tag = memory.tag()?.text();
        let semaphore = |name: String, most: i32| {
            let name = format!("Local\\{tag}-{name}");
            if make {
                made(&name, most)
            } else {
                opened(&name)
            }
        };
        Ok(SemaphoreWakes {
            bell: Some(semaphore("bell".into(), i32::MAX)?),
            slots: (0..slots)
                .map(|slot| {
                    Ok(SlotWake {
                        done: semaphore(format!("done-{slot}"), 1)?,
                        timer: timer(),
                    })
                })
                .collect::<io::Result<_>>()?,
        })
    }

    fn wait_done(&self, slot: u32, word: &AtomicU32, expected: u32, timeout_ns: u64) -> Wait {
        if word.load(SeqCst) != expected {
            return Wait::NotEqual;
        }
        let Some(wake) = self.slots.get(slot as usize) else {
            return Wait::Interrupted;
        };
        let done = wake.done.as_raw_handle();
        let deadline = monotonic_ns().saturating_add(timeout_ns);
        loop {
            let left = Duration::from_nanos(deadline.saturating_sub(monotonic_ns()));
            let ended = match &wake.timer {
                Some(timer) if !left.is_zero() && set(timer, left) => {
                    one_of(done, timer.as_raw_handle(), wait_ms(left + BACKSTOP))
                }
                _ => one(done, wait_ms(left)),
            };
            match ended {
                Ended::Token => return Wait::Woken,
                Ended::Failed => return Wait::Interrupted,
                Ended::Time if monotonic_ns() >= deadline => return Wait::TimedOut,
                // Ended a little early by this clock: the rest is slept again.
                Ended::Time => {}
            }
        }
    }

    #[inline]
    fn wake_done(&self, slot: u32, _word: &AtomicU32) {
        if let Some(wake) = self.slots.get(slot as usize) {
            release(&wake.done, 1);
        }
    }

    fn wait_bell(&self, word: &AtomicU32, expected: u32, timeout_ns: u64) -> Wait {
        if word.load(SeqCst) != expected {
            return Wait::NotEqual;
        }
        let Some(bell) = &self.bell else {
            return Wait::Interrupted;
        };
        let deadline = monotonic_ns().saturating_add(timeout_ns);
        loop {
            let left = Duration::from_nanos(deadline.saturating_sub(monotonic_ns()));
            match one(bell.as_raw_handle(), wait_ms(left)) {
                Ended::Token => return Wait::Woken,
                Ended::Failed => return Wait::Interrupted,
                Ended::Time if monotonic_ns() >= deadline => return Wait::TimedOut,
                Ended::Time => {}
            }
        }
    }

    #[inline]
    fn wake_bell(&self, _word: &AtomicU32) {
        if let Some(bell) = &self.bell {
            release(bell, 1);
        }
    }

    fn wake_bell_all(&self, _word: &AtomicU32, sleeping: u32) {
        if let Some(bell) = &self.bell {
            release(bell, sleeping.min(ALL_AT_MOST) as i32);
        }
    }
}

/// A new semaphore without tokens that only this user opens. An error when one of the name
/// was there already: it is somebody else's.
fn made(name: &str, most: i32) -> io::Result<OwnedHandle> {
    let (name, security) = (wide(name), only_this_user()?);
    // SAFETY: `security` and the NUL-terminated `name` live through the call.
    let semaphore = unsafe { CreateSemaphoreW(&security, 0, most, name.as_ptr()) };
    // SAFETY: a plain call, right after the one it tells of.
    let there = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
    if semaphore.is_null() {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: a new handle nobody else owns.
    let semaphore = unsafe { OwnedHandle::from_raw_handle(semaphore) };
    if there {
        return Err(io::ErrorKind::AlreadyExists.into());
    }
    Ok(semaphore)
}

fn opened(name: &str) -> io::Result<OwnedHandle> {
    let name = wide(name);
    let rights = SYNCHRONIZATION_SYNCHRONIZE | SEMAPHORE_MODIFY_STATE;
    // SAFETY: `name` is NUL-terminated and lives through the call.
    let semaphore = unsafe { OpenSemaphoreW(rights, 0, name.as_ptr()) };
    if semaphore.is_null() {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: a new handle nobody else owns.
    Ok(unsafe { OwnedHandle::from_raw_handle(semaphore) })
}

/// A timer that ends one sleep at a time (it is no longer signalled once a sleep took it, or
/// once it is set again).
fn timer() -> Option<OwnedHandle> {
    // SAFETY: no name, default security; the result is checked.
    let timer = unsafe {
        CreateWaitableTimerExW(
            UNNAMED,
            null(),
            CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
            TIMER_ALL_ACCESS,
        )
    };
    // SAFETY: a new handle nobody else owns.
    (!timer.is_null()).then(|| unsafe { OwnedHandle::from_raw_handle(timer) })
}

/// Sets `timer` to end a sleep `after` from now. False when it could not be set.
#[inline]
fn set(timer: &OwnedHandle, after: Duration) -> bool {
    // Negative: from now, in units of 100 ns.
    let due = -(after.as_nanos().div_ceil(100).clamp(1, i64::MAX as u128) as i64);
    // SAFETY: a live timer; `due` lives through the call; no routine, no period.
    unsafe { SetWaitableTimer(timer.as_raw_handle(), &due, 0, None, null(), 0) != 0 }
}

#[inline]
fn release(semaphore: &OwnedHandle, tokens: i32) {
    // A semaphore that is full already refuses: it holds a token for the sleeper.
    // SAFETY: a live semaphore; the count before is not asked for.
    unsafe { ReleaseSemaphore(semaphore.as_raw_handle(), tokens, null_mut()) };
}

#[inline]
fn one(semaphore: HANDLE, ms: u32) -> Ended {
    // SAFETY: a live handle.
    match unsafe { WaitForSingleObject(semaphore, ms) } {
        WAIT_OBJECT_0 => Ended::Token,
        WAIT_TIMEOUT => Ended::Time,
        _ => Ended::Failed,
    }
}

/// Sleeps until `semaphore` has a token, `timer` ends or `ms` passed. A token wins when
/// both are there.
#[inline]
fn one_of(semaphore: HANDLE, timer: HANDLE, ms: u32) -> Ended {
    let both = [semaphore, timer];
    // SAFETY: two live handles in an array that lives through the call.
    match unsafe { WaitForMultipleObjects(2, both.as_ptr(), 0, ms) } {
        WAIT_OBJECT_0 => Ended::Token,
        WAIT_TIMEOUT => Ended::Time,
        ended if ended == WAIT_OBJECT_0 + 1 => Ended::Time,
        _ => Ended::Failed,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    fn wakes(slots: u32) -> (Memory, Wakes) {
        let memory = Memory::create(64).unwrap();
        let wakes = Wakes::make(&memory, slots).unwrap();
        (memory, wakes)
    }

    #[test]
    fn a_sleep_for_an_answer_ends_near_its_time_limit_and_not_before() {
        let (_memory, wakes) = wakes(1);
        let word = AtomicU32::new(7);
        for limit in [300_000u64, 1_000_000, 2_400_000, 20_000_000] {
            let began = monotonic_ns();
            assert_eq!(wakes.wait_done(0, &word, 7, limit), Wait::TimedOut);
            let took = monotonic_ns() - began;
            // Far less than a tick of the system's timer late, on a PC that is not busy; the
            // limit here is one for a busy PC.
            assert!((limit..limit + 100_000_000).contains(&took), "{took}");
        }
        assert_eq!(wakes.wait_done(0, &word, 8, u64::MAX), Wait::NotEqual);
        assert_eq!(wakes.wait_done(5, &word, 7, u64::MAX), Wait::Interrupted);
    }

    #[test]
    fn a_token_left_before_the_sleep_ends_it_and_only_one_is_kept_for_a_slot() {
        let (_memory, wakes) = wakes(2);
        let word = AtomicU32::new(0);
        wakes.wake_done(1, &word);
        wakes.wake_done(1, &word);
        let began = monotonic_ns();
        assert_eq!(wakes.wait_done(1, &word, 0, 5_000_000_000), Wait::Woken);
        assert!(monotonic_ns() - began < 1_000_000_000);
        assert_eq!(wakes.wait_done(1, &word, 0, 2_000_000), Wait::TimedOut);
        // The other slot's semaphore is another one.
        assert_eq!(wakes.wait_done(0, &word, 0, 2_000_000), Wait::TimedOut);
    }

    #[test]
    fn the_wakes_opened_by_the_memorys_tag_are_the_ones_made() {
        let (memory, ours) = wakes(2);
        let theirs = Arc::new(Wakes::open(&memory, 2).unwrap());
        let word = Arc::new(AtomicU32::new(0));
        let sleeper = {
            let (theirs, word) = (theirs.clone(), word.clone());
            std::thread::spawn(move || {
                let began = monotonic_ns();
                while theirs.wait_bell(&word, 0, 10_000_000_000) != Wait::NotEqual {}
                monotonic_ns() - began
            })
        };
        std::thread::sleep(Duration::from_millis(50));
        word.store(1, SeqCst);
        ours.wake_bell(&word);
        assert!(sleeper.join().unwrap() < 5_000_000_000);

        theirs.wake_done(1, &word);
        assert_eq!(ours.wait_done(1, &word, 1, 5_000_000_000), Wait::Woken);
        // Made once: the names are taken while the first ones live.
        assert!(Wakes::make(&memory, 2).is_err());
        // Nothing of a memory whose wakes were never made can be opened.
        assert!(Wakes::open(&Memory::create(64).unwrap(), 1).is_err());
    }

    #[test]
    fn a_ring_for_all_wakes_every_sleeper_on_the_bell() {
        let (_memory, wakes) = wakes(1);
        let wakes = Arc::new(wakes);
        let word = Arc::new(AtomicU32::new(0));
        let sleepers: Vec<_> = (0..4)
            .map(|_| {
                let (wakes, word) = (wakes.clone(), word.clone());
                std::thread::spawn(move || wakes.wait_bell(&word, 0, 20_000_000_000))
            })
            .collect();
        std::thread::sleep(Duration::from_millis(100));
        let began = monotonic_ns();
        wakes.wake_bell_all(&word, 4);
        for sleeper in sleepers {
            assert_eq!(sleeper.join().unwrap(), Wait::Woken);
        }
        assert!(monotonic_ns() - began < 5_000_000_000);
        // A count out of all reason leaves a bounded number of tokens.
        wakes.wake_bell_all(&word, u32::MAX);
        let taken = (0..2 * ALL_AT_MOST)
            .take_while(|_| wakes.wait_bell(&word, 0, 0) == Wait::Woken)
            .count();
        assert_eq!(taken, ALL_AT_MOST as usize);
    }
}
