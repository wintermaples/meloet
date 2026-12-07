//! The wakes of a mapping whose host process runs under Wine, where a futex on a word is not
//! to be had: the FIFOs of `super::fifo`, a byte in one a token as in a semaphore of
//! `crate::windows::wake`, where the argument is written (no wake is lost, a token reaches a
//! sleeper it is good for, a token nobody needed is harmless, a token taken is one the
//! sleeper's word was stored before). A byte written stays until it is read, so all of it
//! holds here as it does there, with two differences:
//!
//! - **A sleep for an answer takes every token there is**, not one. The host writes a byte
//!   only after it stored the slot's `done`, so every byte a sleeper reads away stands for a
//!   store made before the read, and the sleeper looks at `done` again after every sleep:
//!   it sees them all. No store is left whose token was read away unseen.
//! - **The tokens of a slot are not bounded at one**: the host leaves one whenever it sees
//!   the engine about to sleep, also when the engine then saw the answer and did not sleep.
//!   The host's write must never find the FIFO full (under Wine it would wait), so the
//!   engine also empties it before every block it asks for ([`FifoWakes::drain_done`]): by
//!   the same argument nothing is lost, as the answer to a block not asked yet cannot have
//!   been stored. One block leaves one token at most, so the FIFO never holds more than a
//!   few bytes.
//!
//! This is meloet's side only: it sleeps for answers and rings the bell. The host's side is
//! `crate::windows::wine::wake`.
//!
//! On an audio thread nothing here takes memory or waits on a lock: a wake is one `write`
//! that never waits (a full FIFO holds tokens enough, and the byte is left out), a sleep is
//! one `ppoll` and the `read`s that empty the FIFO.

use std::io;
use std::os::fd::{AsRawFd, RawFd};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering::SeqCst};

use meloet_os::futex::Wait;

use super::fifo::FifoSet;

/// The most sleepers one ring for all of them wakes, as on Windows.
const ALL_AT_MOST: usize = 64;
/// The bytes one read takes.
const GULP: usize = 64;
/// The reads that empty a FIFO as full as Linux makes one (64 KiB), and one more that finds
/// it empty. A host that writes without end does not keep the audio thread reading.
const GULPS_AT_MOST: usize = 65_536 / GULP + 1;

pub(crate) struct FifoWakes {
    set: FifoSet,
}

impl FifoWakes {
    /// Makes the FIFOs, in a new folder ([`FifoWakes::dir`]).
    pub(crate) fn make(slots: u32) -> io::Result<FifoWakes> {
        Ok(FifoWakes {
            set: FifoSet::make(slots)?,
        })
    }

    /// The folder the host process opens the FIFOs in, until [`FifoWakes::forget_dir`].
    pub(crate) fn dir(&self) -> Option<PathBuf> {
        self.set.dir()
    }

    pub(crate) fn forget_dir(&self) {
        self.set.forget();
    }

    /// Sleeps while `word`, a slot's `done`, holds `expected`, for `timeout_ns` at most, and
    /// takes every token of the slot. One thread at a slot at a time.
    #[inline]
    pub(crate) fn wait_done(
        &self,
        slot: u32,
        word: &AtomicU32,
        expected: u32,
        timeout_ns: u64,
    ) -> Wait {
        if word.load(SeqCst) != expected {
            return Wait::NotEqual;
        }
        let Some(done) = self.set.done.get(slot as usize) else {
            return Wait::Interrupted;
        };
        let mut poll = libc::pollfd {
            fd: done.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        let limit = libc::timespec {
            tv_sec: (timeout_ns / 1_000_000_000) as libc::time_t,
            tv_nsec: (timeout_ns % 1_000_000_000) as libc::c_long,
        };
        // SAFETY: one descriptor and a time limit that live through the call; no signal mask.
        match unsafe { libc::ppoll(&mut poll, 1, &limit, std::ptr::null()) } {
            0 => Wait::TimedOut,
            1 if poll.revents & libc::POLLIN != 0 => {
                drain(poll.fd);
                Wait::Woken
            }
            _ => Wait::Interrupted,
        }
    }

    /// Takes every token of a slot without sleeping.
    #[inline]
    pub(crate) fn drain_done(&self, slot: u32) {
        if let Some(done) = self.set.done.get(slot as usize) {
            drain(done.as_raw_fd());
        }
    }

    /// The host's call: meloet's side wakes nobody on a `done`.
    #[inline]
    pub(crate) fn wake_done(&self, _slot: u32, _word: &AtomicU32) {}

    /// The host's call: nothing of meloet's side sleeps on the bell.
    #[inline]
    pub(crate) fn wait_bell(&self, _word: &AtomicU32, _expected: u32, _timeout_ns: u64) -> Wait {
        Wait::Interrupted
    }

    /// Wakes one thread that sleeps on the bell, or the next sleep there.
    #[inline]
    pub(crate) fn wake_bell(&self, _word: &AtomicU32) {
        leave(self.set.bell.as_raw_fd(), 1);
    }

    /// Wakes the `sleeping` threads that sleep on the bell.
    #[inline]
    pub(crate) fn wake_bell_all(&self, _word: &AtomicU32, sleeping: u32) {
        leave(
            self.set.bell.as_raw_fd(),
            (sleeping as usize).min(ALL_AT_MOST),
        );
    }

    /// The tokens of a slot that nobody took yet.
    #[cfg(test)]
    pub(crate) fn queued_done(&self, slot: u32) -> usize {
        queued(self.set.done[slot as usize].as_raw_fd())
    }
}

/// Leaves `tokens` tokens (64 at most) in one write.
#[inline]
fn leave(fifo: RawFd, tokens: usize) {
    let bytes = [1u8; ALL_AT_MOST];
    // A FIFO too full for them (EAGAIN) holds more tokens than there are sleepers.
    // SAFETY: `bytes` is at least `tokens` long; the descriptor is non-blocking.
    unsafe { libc::write(fifo, bytes.as_ptr().cast(), tokens.min(bytes.len())) };
}

/// Reads away what is in the FIFO.
#[inline]
fn drain(fifo: RawFd) {
    let mut bytes = [0u8; GULP];
    for _ in 0..GULPS_AT_MOST {
        // SAFETY: `bytes` is `GULP` long; the descriptor is non-blocking.
        let read = unsafe { libc::read(fifo, bytes.as_mut_ptr().cast(), GULP) };
        // Less than was asked for, nothing (EAGAIN) or an error: nothing more to take now.
        if read < GULP as isize {
            break;
        }
    }
}

#[cfg(test)]
fn queued(fifo: RawFd) -> usize {
    let mut bytes: libc::c_int = 0;
    // SAFETY: FIONREAD writes one int.
    assert_eq!(unsafe { libc::ioctl(fifo, libc::FIONREAD, &mut bytes) }, 0);
    bytes as usize
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::{File, OpenOptions};
    use std::io::{Read, Write};
    use std::sync::Arc;
    use std::time::Duration;

    use meloet_os::clock::monotonic_ns;

    /// The ends the host process opens, as it opens them: by the folder.
    fn host_done(wakes: &FifoWakes, slot: u32) -> File {
        let path = wakes.dir().unwrap().join(format!("done-{slot}"));
        OpenOptions::new().write(true).open(path).unwrap()
    }

    fn host_bell(wakes: &FifoWakes) -> File {
        File::open(wakes.dir().unwrap().join("bell")).unwrap()
    }

    /// Small numbers that differ from run to run of the loop, the same in every run of the
    /// test.
    struct Dice(u64);

    impl Dice {
        fn roll(&mut self, below: u64) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0 % below
        }

        /// Mostly a few turns of a loop, now and then a sleep long enough for the other side
        /// to fall asleep.
        fn dawdle(&mut self) {
            match self.roll(64) {
                0 => std::thread::sleep(Duration::from_micros(self.roll(80))),
                1 => std::thread::yield_now(),
                n => (0..n * 4).for_each(|_| std::hint::spin_loop()),
            }
        }
    }

    #[test]
    fn a_token_left_before_the_sleep_ends_it_and_the_sleep_takes_them_all() {
        let wakes = FifoWakes::make(2).unwrap();
        let word = AtomicU32::new(0);
        let mut done = host_done(&wakes, 1);
        done.write_all(&[1; 300]).unwrap();
        assert_eq!(wakes.queued_done(1), 300);
        let began = monotonic_ns();
        assert_eq!(wakes.wait_done(1, &word, 0, 5_000_000_000), Wait::Woken);
        assert!(monotonic_ns() - began < 1_000_000_000);
        assert_eq!(wakes.queued_done(1), 0);
        assert_eq!(wakes.wait_done(1, &word, 0, 2_000_000), Wait::TimedOut);
        // The other slot's FIFO is another one.
        done.write_all(&[1]).unwrap();
        assert_eq!(wakes.wait_done(0, &word, 0, 2_000_000), Wait::TimedOut);
        assert_eq!(wakes.queued_done(1), 1);
        // A word that changed is not slept on, and its tokens stay for the next sleep.
        assert_eq!(wakes.wait_done(1, &word, 5, u64::MAX), Wait::NotEqual);
        assert_eq!(wakes.queued_done(1), 1);
        wakes.drain_done(1);
        assert_eq!(wakes.queued_done(1), 0);
        wakes.drain_done(1);
        // No such slot: nothing to sleep on, nothing to empty.
        assert_eq!(wakes.wait_done(2, &word, 0, u64::MAX), Wait::Interrupted);
        wakes.drain_done(2);
    }

    #[test]
    fn a_sleep_for_an_answer_ends_at_its_time_limit_and_not_before() {
        let wakes = FifoWakes::make(1).unwrap();
        let word = AtomicU32::new(7);
        for limit in [0u64, 300_000, 1_000_000, 2_400_000, 20_000_000] {
            let began = monotonic_ns();
            assert_eq!(wakes.wait_done(0, &word, 7, limit), Wait::TimedOut);
            let took = monotonic_ns() - began;
            // The upper limit is one for a busy PC.
            assert!((limit..limit + 100_000_000).contains(&took), "{took}");
        }
    }

    #[test]
    fn a_token_from_another_thread_ends_a_sleep_under_way() {
        let wakes = FifoWakes::make(1).unwrap();
        let word = Arc::new(AtomicU32::new(0));
        let mut done = host_done(&wakes, 0);
        let host = {
            let word = word.clone();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(50));
                word.store(1, SeqCst);
                done.write_all(&[1]).unwrap();
            })
        };
        let began = monotonic_ns();
        assert_eq!(wakes.wait_done(0, &word, 0, 20_000_000_000), Wait::Woken);
        let took = monotonic_ns() - began;
        assert!((40_000_000..10_000_000_000).contains(&took), "{took}");
        assert_eq!(word.load(SeqCst), 1);
        host.join().unwrap();
    }

    /// The engine's and the host's halves of an answer as `crate::ipc` runs them, the host's
    /// on a thread that writes into the FIFO it opened by its path. A wake that was lost
    /// would leave the engine asleep until its time limit.
    #[test]
    fn no_wake_is_lost_whatever_is_drained() {
        const ROUNDS: u32 = 100_000;
        let wakes = FifoWakes::make(1).unwrap();
        let words = Arc::new([const { AtomicU32::new(0) }; 3]);
        let mut fifo = host_done(&wakes, 0);
        let host = {
            let words = words.clone();
            std::thread::spawn(move || {
                let [request, done, engine_waiting] = &*words;
                let mut dice = Dice(0x9e37_79b9_7f4a_7c15);
                let mut left = 0u32;
                for round in 1..=ROUNDS {
                    while request.load(SeqCst) != round {
                        std::hint::spin_loop();
                    }
                    dice.dawdle();
                    done.store(round, SeqCst);
                    if engine_waiting.load(SeqCst) != 0 {
                        fifo.write_all(&[1]).unwrap();
                        left += 1;
                    }
                }
                left
            })
        };

        let [request, done, engine_waiting] = &*words;
        let mut dice = Dice(0x2545_f491_4f6c_dd1d);
        let (mut slept, mut most) = (0u32, 0usize);
        for round in 1..=ROUNDS {
            // As a block begins: what the rounds before left is taken away.
            most = most.max(wakes.queued_done(0));
            wakes.drain_done(0);
            request.store(round, SeqCst);
            dice.dawdle();
            loop {
                let seen = done.load(SeqCst);
                if seen == round {
                    break;
                }
                engine_waiting.store(1, SeqCst);
                if done.load(SeqCst) == seen {
                    let ended = wakes.wait_done(0, done, seen, 10_000_000_000);
                    assert_ne!(ended, Wait::TimedOut, "round {round}");
                    slept += u32::from(ended == Wait::Woken);
                }
                engine_waiting.store(0, SeqCst);
            }
        }
        let left = host.join().unwrap();
        // The test met what it is about: sleeps that tokens ended.
        assert!(slept > 100 && left >= slept, "{slept} {left}");
        // A round leaves one token at most, and the one before may still be on its way.
        assert!(most <= 2, "{most}");
    }

    #[test]
    fn ringing_never_waits_even_when_the_bell_is_full() {
        let wakes = FifoWakes::make(1).unwrap();
        let word = AtomicU32::new(0);
        let mut bell = host_bell(&wakes);
        let queued = || queued(wakes.set.bell.as_raw_fd());

        wakes.wake_bell(&word);
        assert_eq!(queued(), 1);
        wakes.wake_bell_all(&word, 4);
        assert_eq!(queued(), 5);
        // A count out of all reason leaves a bounded number of tokens.
        wakes.wake_bell_all(&word, u32::MAX);
        assert_eq!(queued(), 5 + ALL_AT_MOST);
        wakes.wake_bell_all(&word, 0);
        assert_eq!(queued(), 5 + ALL_AT_MOST);
        // Each sleeper of the host takes one.
        let mut byte = [0];
        bell.read_exact(&mut byte).unwrap();
        assert_eq!((byte, queued()), ([1], 4 + ALL_AT_MOST));

        let began = monotonic_ns();
        for _ in 0..70_000 {
            wakes.wake_bell(&word);
        }
        for _ in 0..2_000 {
            wakes.wake_bell_all(&word, 64);
        }
        assert!(monotonic_ns() - began < 5_000_000_000);
        let full = queued();
        assert!((4096..=1 << 20).contains(&full), "{full}");
        wakes.wake_bell(&word);
        wakes.wake_bell_all(&word, 64);
        assert_eq!(queued(), full);
    }

    #[test]
    fn a_full_fifo_of_a_slot_is_emptied_in_one_go() {
        let wakes = FifoWakes::make(1).unwrap();
        let word = AtomicU32::new(0);
        // Filled through meloet's own end, which does not wait at a full FIFO.
        let fill = || {
            let fifo = wakes.set.done[0].as_raw_fd();
            for tokens in [ALL_AT_MOST, 1] {
                loop {
                    let before = queued(fifo);
                    leave(fifo, tokens);
                    if queued(fifo) == before {
                        break;
                    }
                }
            }
            assert!(queued(fifo) >= 4096);
        };
        fill();
        wakes.drain_done(0);
        assert_eq!(wakes.queued_done(0), 0);
        fill();
        assert_eq!(wakes.wait_done(0, &word, 0, 1_000_000_000), Wait::Woken);
        assert_eq!(wakes.queued_done(0), 0);
    }

    #[test]
    fn the_hosts_calls_do_nothing_on_meloets_side() {
        let wakes = FifoWakes::make(1).unwrap();
        let word = AtomicU32::new(0);
        let began = monotonic_ns();
        assert_eq!(wakes.wait_bell(&word, 0, 10_000_000_000), Wait::Interrupted);
        assert!(monotonic_ns() - began < 1_000_000_000);
        wakes.wake_done(0, &word);
        assert_eq!(wakes.queued_done(0), 0);
        assert_eq!(queued(wakes.set.bell.as_raw_fd()), 0);
    }

    #[test]
    fn the_folder_goes_when_it_is_forgotten_and_the_wakes_stay() {
        let wakes = FifoWakes::make(1).unwrap();
        let word = AtomicU32::new(0);
        let mut done = host_done(&wakes, 0);
        let dir = wakes.dir().unwrap();
        wakes.forget_dir();
        assert!(!dir.exists());
        assert_eq!(wakes.dir(), None);
        done.write_all(&[1]).unwrap();
        assert_eq!(wakes.wait_done(0, &word, 0, 5_000_000_000), Wait::Woken);
    }
}
