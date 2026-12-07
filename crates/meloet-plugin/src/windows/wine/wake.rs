//! The wakes of a mapping in a host process under Wine, whose other side is meloet on Linux:
//! no object of Windows reaches it, so they are the FIFOs meloet made
//! (`crate::linux::wine::fifo`), opened as the files Wine shows them as, in the folder meloet
//! names. A byte in a FIFO is a token as in a semaphore of `super::super::wake`, where the
//! argument is written; it holds here as it does there, as a byte written stays until it is
//! read. This is the host's side only: it sleeps on the bell by reading one byte, and wakes
//! the engine thread at a slot by writing one into the slot's `done`.
//!
//! - **A sleep on the bell has no time limit of its own.** A read cannot be given one
//!   without going through an object Wine would have to wait on beside it. A thread of this
//!   module's own (the ticker) rings the bell once in every [`TICK`] while anyone sleeps
//!   there, so a sleeper still looks around about that often.
//! - **One handle is read by one thread at a time.** The sleepers take a handle each from a
//!   few opened ahead ([`READERS`]), by a bit in a word; more sleepers than handles share
//!   the first.
//! - **A write may wait** when its FIFO is full, as a file of Wine has no write that does
//!   not. meloet keeps the `done` of a slot from filling (it reads away what is there before
//!   every block it asks for), and the bell takes a token only while somebody sleeps on it.
//!
//! On an audio thread nothing here takes memory or waits on a lock: a wake is one
//! `WriteFile`, a sleep one `ReadFile`.

use std::io;
use std::os::windows::io::{AsRawHandle, OwnedHandle};
use std::ptr::null_mut;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::SeqCst};
use std::thread::JoinHandle;
use std::time::Duration;

use meloet_os::futex::Wait;
use windows_sys::Win32::Foundation::{GENERIC_READ, GENERIC_WRITE};
use windows_sys::Win32::Storage::FileSystem::{ReadFile, WriteFile};
use windows_sys::Win32::System::Threading::Sleep;

use super::super::wait_ms;
use super::shm::open_file;

/// The handles the bell is read through: as many as a host process has audio threads at
/// most (`MOST_THREADS` of meloet-plughost's rt.rs).
const READERS: usize = 4;
/// The most sleepers one ring for all of them wakes, as with the semaphores.
const ALL_AT_MOST: usize = 64;
/// How often the bell is rung for sleepers nobody woke: the time limit the host's audio
/// threads give their sleeps.
const TICK: Duration = Duration::from_millis(100);

/// Which of the bell's read handles no sleeper holds.
struct Pool(AtomicU32);

impl Pool {
    fn of(handles: usize) -> Pool {
        Pool(AtomicU32::new((1 << handles) - 1))
    }

    /// A handle nobody else reads until it is given back; `None` when all are taken.
    #[inline]
    fn take(&self) -> Option<usize> {
        let mut free = self.0.load(SeqCst);
        while free != 0 {
            let handle = free.trailing_zeros();
            match (self.0).compare_exchange_weak(free, free & !(1 << handle), SeqCst, SeqCst) {
                Ok(_) => return Some(handle as usize),
                Err(now) => free = now,
            }
        }
        None
    }

    #[inline]
    fn give(&self, handle: usize) {
        self.0.fetch_or(1 << handle, SeqCst);
    }
}

/// The count of sleepers on the bell, a word of the mapping.
struct Sleepers(*const AtomicU32);

// SAFETY: an atomic, valid for as long as the ticker runs (`WineFifoWakes::open`).
unsafe impl Send for Sleepers {}

impl Sleepers {
    fn any(&self) -> bool {
        // SAFETY: as above.
        unsafe { &*self.0 }.load(SeqCst) != 0
    }
}

/// The thread that rings the bell for sleepers nobody woke.
struct Ticker {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Ticker {
    fn start(bell: OwnedHandle, sleepers: Sleepers) -> io::Result<Ticker> {
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = stop.clone();
        // Not a name of an audio thread: meloet raises those by their names.
        let thread = std::thread::Builder::new()
            .name("plughost-ticker".into())
            .spawn(move || {
                loop {
                    std::thread::park_timeout(TICK);
                    if stopped.load(SeqCst) {
                        break;
                    }
                    if sleepers.any() {
                        leave(&bell, 1);
                    }
                }
            })?;
        Ok(Ticker {
            stop,
            thread: Some(thread),
        })
    }
}

impl Drop for Ticker {
    fn drop(&mut self) {
        self.stop.store(true, SeqCst);
        if let Some(thread) = self.thread.take() {
            thread.thread().unpark();
            let _ = thread.join();
        }
    }
}

pub(crate) struct WineFifoWakes {
    /// Stopped before anything else of the wakes goes.
    _ticker: Ticker,
    readers: [OwnedHandle; READERS],
    free: Pool,
    /// The bell, for writing.
    bell: OwnedHandle,
    done: Box<[OwnedHandle]>,
}

impl WineFifoWakes {
    /// Opens the FIFOs in the folder at the Windows path `dir` and starts the ticker.
    ///
    /// # Safety
    /// `sleepers`, the mapping's count of sleepers on the bell, is valid until what this
    /// returns is dropped.
    pub(crate) unsafe fn open(
        dir: &str,
        slots: u32,
        sleepers: *const AtomicU32,
    ) -> io::Result<WineFifoWakes> {
        let dir = dir.trim_end_matches(['\\', '/']);
        let bell_path = format!("{dir}\\bell");
        // meloet holds every FIFO open both ways, so no open here waits for another end.
        let reader = || open_file(&bell_path, GENERIC_READ);
        let readers = [reader()?, reader()?, reader()?, reader()?];
        let bell = open_file(&bell_path, GENERIC_WRITE)?;
        let done = (0..slots)
            .map(|slot| open_file(&format!("{dir}\\done-{slot}"), GENERIC_WRITE))
            .collect::<io::Result<_>>()?;
        Ok(WineFifoWakes {
            _ticker: Ticker::start(bell.try_clone()?, Sleepers(sleepers))?,
            readers,
            free: Pool::of(READERS),
            bell,
            done,
        })
    }

    /// meloet's call: the host's side sleeps on no `done`.
    #[inline]
    pub(crate) fn wait_done(
        &self,
        _slot: u32,
        _word: &AtomicU32,
        _expected: u32,
        _timeout_ns: u64,
    ) -> Wait {
        Wait::Interrupted
    }

    /// Wakes the thread that sleeps on a slot's `done`, or the next sleep there.
    #[inline]
    pub(crate) fn wake_done(&self, slot: u32, _word: &AtomicU32) {
        if let Some(done) = self.done.get(slot as usize) {
            leave(done, 1);
        }
    }

    /// Sleeps while `word`, the bell, holds `expected`, until a token is there: one left for
    /// a sleeper, or the ticker's. Any number of threads.
    #[inline]
    pub(crate) fn wait_bell(&self, word: &AtomicU32, expected: u32, timeout_ns: u64) -> Wait {
        if word.load(SeqCst) != expected {
            return Wait::NotEqual;
        }
        let own = self.free.take();
        let reader = &self.readers[own.unwrap_or(0)];
        let (mut token, mut read) = (0u8, 0u32);
        // SAFETY: a live handle; one byte and the count are written before the call returns
        // (the handle is not one for overlapped calls).
        let taken =
            unsafe { ReadFile(reader.as_raw_handle(), &mut token, 1, &mut read, null_mut()) } != 0
                && read == 1;
        if let Some(own) = own {
            self.free.give(own);
        }
        if taken {
            return Wait::Woken;
        }
        // A bell that cannot be read (meloet is gone) must not turn the sleeps of an audio
        // thread into a loop without one.
        // SAFETY: a plain call.
        unsafe { Sleep(wait_ms(Duration::from_nanos(timeout_ns).min(TICK))) };
        Wait::Interrupted
    }

    /// Wakes one thread that sleeps on the bell, or the next sleep there.
    #[inline]
    pub(crate) fn wake_bell(&self, _word: &AtomicU32) {
        leave(&self.bell, 1);
    }

    /// Wakes the `sleeping` threads that sleep on the bell: each takes one token.
    #[inline]
    pub(crate) fn wake_bell_all(&self, _word: &AtomicU32, sleeping: u32) {
        leave(&self.bell, (sleeping as usize).min(ALL_AT_MOST));
    }
}

/// Leaves `tokens` tokens (64 at most) in one write.
#[inline]
fn leave(fifo: &OwnedHandle, tokens: usize) {
    let bytes = [1u8; ALL_AT_MOST];
    let (tokens, mut written) = (tokens.min(bytes.len()) as u32, 0u32);
    // SAFETY: a live handle; `bytes` is at least `tokens` long, and the count is written
    // before the call returns.
    unsafe {
        WriteFile(
            fifo.as_raw_handle(),
            bytes.as_ptr(),
            tokens,
            &mut written,
            null_mut(),
        )
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_handle_of_the_pool_is_one_sleepers_until_it_is_given_back() {
        let pool = Pool::of(READERS);
        let taken: Vec<_> = (0..READERS).map(|_| pool.take().unwrap()).collect();
        assert_eq!(taken, [0, 1, 2, 3]);
        assert_eq!(pool.take(), None);
        pool.give(2);
        assert_eq!(pool.take(), Some(2));
        pool.give(3);
        pool.give(0);
        assert_eq!(pool.take(), Some(0));
        assert_eq!(pool.take(), Some(3));
        assert_eq!(pool.take(), None);
    }

    #[test]
    fn no_two_threads_hold_the_same_handle() {
        let pool = Arc::new(Pool::of(READERS));
        let held = Arc::new([const { AtomicU32::new(0) }; READERS]);
        let threads: Vec<_> = (0..8)
            .map(|_| {
                let (pool, held) = (pool.clone(), held.clone());
                std::thread::spawn(move || {
                    let mut got = 0u32;
                    for _ in 0..20_000 {
                        let Some(handle) = pool.take() else { continue };
                        assert_eq!(held[handle].fetch_add(1, SeqCst), 0);
                        std::hint::spin_loop();
                        assert_eq!(held[handle].fetch_sub(1, SeqCst), 1);
                        pool.give(handle);
                        got += 1;
                    }
                    got
                })
            })
            .collect();
        let got: u32 = threads.into_iter().map(|t| t.join().unwrap()).sum();
        assert!(got > 0);
        assert_eq!(pool.0.load(SeqCst), (1 << READERS) - 1);
    }

    /// Plain files stand for the FIFOs, which Windows has none of by a path: what is
    /// written into them is seen, and a bell that gives nothing is slept on all the same.
    #[test]
    fn tokens_go_into_the_files_of_the_folder() {
        let dir = meloet_testkit::temp_dir("wine-wakes");
        for name in ["bell", "done-0", "done-1"] {
            std::fs::write(dir.join(name), b"").unwrap();
        }
        let sleepers = AtomicU32::new(0);
        let word = AtomicU32::new(5);
        let folder = format!("{}\\", dir.to_str().unwrap());
        // SAFETY: `sleepers` outlives the wakes.
        let wakes = unsafe { WineFifoWakes::open(&folder, 2, &sleepers) }.unwrap();
        wakes.wake_done(1, &word);
        wakes.wake_done(1, &word);
        wakes.wake_done(7, &word);
        wakes.wake_bell(&word);
        wakes.wake_bell_all(&word, 3);
        wakes.wake_bell_all(&word, u32::MAX);
        let len = |name: &str| std::fs::metadata(dir.join(name)).unwrap().len() as usize;
        assert_eq!(len("done-0"), 0);
        assert_eq!(len("done-1"), 2);
        assert_eq!(len("bell"), 4 + ALL_AT_MOST);

        assert_eq!(wakes.wait_bell(&word, 6, u64::MAX), Wait::NotEqual);
        assert_eq!(wakes.wait_done(0, &word, 5, u64::MAX), Wait::Interrupted);
        // A byte read is a token taken, and the handle goes back for the next sleeper.
        for _ in 0..READERS + 1 {
            assert_eq!(wakes.wait_bell(&word, 5, u64::MAX), Wait::Woken);
        }
        assert_eq!(wakes.free.0.load(SeqCst), (1 << READERS) - 1);

        // While somebody sleeps, the ticker rings; it ends with the wakes.
        let before = len("bell");
        sleepers.store(1, SeqCst);
        meloet_testkit::wait_until("the ticker's ring", Duration::from_secs(10), || {
            len("bell") > before
        });
        drop(wakes);
        let after = len("bell");
        std::thread::sleep(3 * TICK);
        assert_eq!(len("bell"), after);

        // SAFETY: as above.
        assert!(unsafe { WineFifoWakes::open(&folder, 3, &sleepers) }.is_err());
    }
}
