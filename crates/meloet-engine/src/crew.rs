//! The crew: the audio thread and a few worker threads that share out the jobs of a batch.
//!
//! The caller of [`Crew::run`] publishes a batch with one atomic store, wakes as many
//! sleeping workers as it is told to, and takes jobs itself like any worker, so it never
//! depends on a worker waking up. Then it waits only for jobs a worker has already begun: it
//! spins a while, then sleeps on a futex in slices. On the caller's side nothing allocates,
//! locks or blocks without a time limit.
//!
//! Workers spin a while after a batch, then sleep on a futex until the next one. On Linux a
//! real-time thread that never sleeps is stopped by the kernel once it passes `RLIMIT_RTTIME`;
//! only a real sleep and wake-up starts its count again, so there a worker kept busy without a
//! pause naps for a moment now and then. Where the OS keeps no such count
//! ([`meloet_os::rt::COUNTS_RUN_TIME`]) it never naps.
//!
//! A helper thread raises the workers of a real-time crew one after another before their first
//! job. Where only a thread can ask for its own priority (Windows' MMCSS), the helper tells the
//! worker to ask ([`ASK`]) and waits for its answer, in the same turn; such a worker gives its
//! task back before it ends.
//!
//! # What makes sharing sound
//!
//! While a batch runs, a job may write only what its job number names and its own thread's
//! scratch, and it reads only what stays as it is during the batch. The caller touches
//! nothing a job writes until [`Crew::run`] returns, and `run` returns only when every job of
//! the batch has ended. Outside a batch no worker holds anything of the caller's: the
//! function and the job list are borrowed for the call alone.
//!
//! # The protocol
//!
//! - `state` packs the batch's epoch (32 bits), the next job to hand out and the count of
//!   jobs (16 bits each). A job is claimed by a compare-and-swap of `next` to `next + 1`.
//!   With the epoch in the same word, a thread that loaded the state of a batch that is over
//!   cannot claim in a later one (unless 2^32 batches went by between its load and its CAS).
//! - The caller writes the batch and then stores the new `state`. A thread reads the batch
//!   only after a successful claim, which read that store or a claim after it, so it sees that
//!   batch. The caller writes the next batch only after every claimed job counted itself in
//!   `done`, which a thread does after its last read of the batch.
//! - A worker that goes to sleep counts itself in `sleepers` and then looks at `state` again;
//!   the caller stores `state`, moves `bell` and then looks at `sleepers`. All four are
//!   sequentially consistent, so one side sees the other; and the futex wait on `bell` returns
//!   at once if the bell moved after the worker read it.
//! - The caller sleeps on `done` the same way ([`futex::wait_until`] with `waiting`); a worker
//!   that counts a job done wakes it when `waiting` says it sleeps.

use std::cell::UnsafeCell;
use std::panic::{self, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, AtomicU64, Ordering::*};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use meloet_os::clock::monotonic_ns;
use meloet_os::futex::{self, Wait};

use crate::priority::{self, Answer, Raise};
use crate::rt;

/// The most workers a crew starts.
pub const MOST_WORKERS: usize = 63;
/// The most jobs in one batch (16 bits of `state`).
pub const MOST_JOBS: usize = u16::MAX as usize;
/// How long a worker spins after a batch, and the caller before it sleeps: the next level or
/// stretch of a block usually comes at once.
pub const SPIN_NS: u64 = 100_000;
/// After the deadline given to [`Crew::run`], the caller looks again this often.
const SLICE_NS: u64 = 1_000_000;
/// A worker that has not slept for this long naps for [`NAP_NS`] before its next job.
const NAP_AFTER_NS: u64 = 10_000_000;
const NAP_NS: u64 = 20_000;
/// The longest a sleeping worker sleeps before it looks again by itself.
const IDLE_NS: u64 = 10_000_000_000;
/// The longest a worker waiting to be told whether it may work sleeps before it looks again.
const FATE_NS: u64 = 100_000_000;
/// Clock reads in a spin come once in this many turns.
const SPINS: u32 = 32;
/// How long the helper waits for a worker's thread to say its id.
const ID_WAIT: Duration = Duration::from_secs(5);

const UNDECIDED: u32 = 0;
const GO: u32 = 1;
const LEAVE: u32 = 2;
/// The helper asks the worker to ask for its own priority ([`meloet_os::rt::ONLY_ITSELF`]).
const ASK: u32 = 3;
/// The worker has answered [`ASK`]; the helper decides.
const ANSWERED: u32 = 4;

/// What priority the workers run at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CrewPriority {
    /// The audio thread's real-time priority, asked for one worker after another by a helper
    /// thread; a worker that does not get it is not used. With the `dev-hooks` feature and
    /// `MELOET_ENGINE_RT=off`, as [`CrewPriority::Normal`].
    RealTime,
    /// The priority they start with; all are used at once (an export, tests).
    Normal,
}

/// What one [`Crew::run`] did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Ran {
    /// Jobs of the batch the caller ran itself (the pinned ones not counted).
    pub mine: usize,
    /// Sleeping workers the publish woke.
    pub woken: usize,
    /// How long the caller waited, after it found no job left to take, for the jobs workers
    /// held.
    pub waited_ns: u64,
    /// How much of that wait some thread was asleep for something outside the crew
    /// ([`Crew::excuse`]); 0 without one.
    pub excused_ns: u64,
}

/// For how long at least one thread has been asleep for something that is not the crew's to
/// hurry (a plugin's answer in another process). A thread counts itself in before such a
/// sleep and out after it; the time several threads sleep at once is counted once.
///
/// One word holds everything, so a reader sees one moment of it: how many sleep now (8 bits)
/// and, in 56 bits, the time slept so far while nobody sleeps, or the moment the sleep began
/// less the time slept before it while somebody does. All times are modulo 2^56 ns; only
/// differences are used.
#[derive(Default)]
pub struct Asleep(AtomicU64);

const ASLEEP_TIME: u64 = (1 << 56) - 1;
const ASLEEP_ONE: u64 = 1 << 56;

impl Asleep {
    /// The calling thread goes to sleep now, as `clock` ([`monotonic_ns`]) says; returns
    /// that moment.
    pub fn begin(&self, clock: impl Fn() -> u64) -> u64 {
        self.change(clock, |word, now_ns| match word >> 56 {
            0 => ASLEEP_ONE | (now_ns.wrapping_sub(word) & ASLEEP_TIME),
            _ => word + ASLEEP_ONE,
        })
    }

    /// The calling thread, which called [`Asleep::begin`], is awake again now, as `clock`
    /// says; returns that moment.
    pub fn end(&self, clock: impl Fn() -> u64) -> u64 {
        self.change(clock, |word, now_ns| match word >> 56 {
            0 => word,
            1 => Asleep::slept(word, now_ns),
            _ => word - ASLEEP_ONE,
        })
    }

    /// The clock is read after the word is seen, at every try: a moment read before, by a
    /// thread held up before it got here, can lie before a sleep that was counted in the
    /// meantime, and that time would be counted twice.
    fn change(&self, clock: impl Fn() -> u64, to: impl Fn(u64, u64) -> u64) -> u64 {
        let mut seen = self.0.load(Acquire);
        loop {
            let now_ns = clock();
            match (self.0).compare_exchange_weak(seen, to(seen, now_ns), AcqRel, Acquire) {
                Ok(_) => return now_ns,
                Err(word) => seen = word,
            }
        }
    }

    /// The time slept up to `now_ns`, modulo 2^56 ns: for [`Asleep::between`].
    pub fn so_far(&self, now_ns: u64) -> u64 {
        Asleep::slept(self.0.load(Acquire), now_ns)
    }

    /// The time slept between two [`Asleep::so_far`], the earlier one first.
    pub fn between(from: u64, to: u64) -> u64 {
        let slept = to.wrapping_sub(from) & ASLEEP_TIME;
        // Two threads read the clock and came here in the other order.
        if slept > ASLEEP_TIME / 2 { 0 } else { slept }
    }

    fn slept(word: u64, now_ns: u64) -> u64 {
        match word >> 56 {
            0 => word,
            _ => now_ns.wrapping_sub(word) & ASLEEP_TIME,
        }
    }
}

/// The sums of every [`Ran`] of a crew.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Totals {
    pub batches: u64,
    pub jobs_on_workers: u64,
    pub woken: u64,
    pub waited_ns: u64,
}

/// How often SIGXCPU dropped the workers of the crews of this process to a normal priority
/// (a real-time thread ran past the soft `RLIMIT_RTTIME` without sleeping). Workers of a crew
/// made before a drop leave; [`Crew::fit`] says 0 for that crew from then on.
pub fn rttime_drops() -> u64 {
    priority::drops()
}

/// The batch a claimed job belongs to. Written by the caller only between batches.
struct Batch<S> {
    jobs: *const u16,
    data: *const (),
    call: unsafe fn(*const (), usize, &mut S),
}

impl<S> Clone for Batch<S> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<S> Copy for Batch<S> {}

/// Stands in for the function before the first batch; no job can be claimed then.
unsafe fn never<S>(_: *const (), _: usize, _: &mut S) {}

/// The function of a batch, called through its type-erased pointer.
///
/// # Safety
///
/// `data` must point to a live `F`.
unsafe fn call<S, F: Fn(usize, &mut S) + Sync>(data: *const (), job: usize, scratch: &mut S) {
    // SAFETY: `data` is the `&F` given to `run`, which returns only after this call ended;
    // `F: Sync`, so it may be called from this thread.
    let f = unsafe { &*data.cast::<F>() };
    f(job, scratch)
}

#[derive(Default)]
struct Seat {
    /// The worker's thread id, once its thread runs.
    id: AtomicI32,
    /// [`UNDECIDED`], [`ASK`], [`ANSWERED`], [`GO`] or [`LEAVE`]; a futex word.
    fate: AtomicU32,
    /// What the worker got when it asked for its own priority, set before [`ANSWERED`].
    answer: OnceLock<Answer>,
}

struct Shared<S> {
    state: AtomicU64,
    /// Jobs of the batch that workers finished.
    done: AtomicU32,
    /// The caller sleeps on `done`.
    waiting: AtomicU32,
    /// Moves at every publish and at the stop; workers sleep on it.
    bell: AtomicU32,
    sleepers: AtomicU32,
    stop: AtomicBool,
    /// A job panicked on a worker in this batch.
    panicked: AtomicBool,
    batch: UnsafeCell<Batch<S>>,
    seats: Box<[Seat]>,
    /// Workers told to go that have not left.
    fit: AtomicU32,
    undecided: AtomicU32,
    realtime: bool,
    /// A worker that has not slept for [`NAP_AFTER_NS`] naps: a real-time crew where the OS
    /// counts how long such a thread runs without sleeping.
    naps: bool,
    #[cfg(test)]
    napped: AtomicU32,
    /// What raises a worker, where a worker raises itself.
    raise: Option<Raise>,
    /// [`priority::drops`] when the crew was made.
    drops_at_start: u64,
    #[cfg(feature = "dev-hooks")]
    jitter: AtomicU64,
}

// SAFETY: `batch` is the only field that is not shared safely by itself. The caller writes it
// only between batches, when no thread holds a claimed job that is not counted done; a thread
// reads it only after it claimed a job of the batch it belongs to (see the protocol at the
// top). The pointers in it are to a `&[u16]` and an `F: Sync` that outlive the batch.
unsafe impl<S: Send> Sync for Shared<S> {}
// SAFETY: as above; nothing in it belongs to one thread.
unsafe impl<S: Send> Send for Shared<S> {}

impl<S> Shared<S> {
    fn dropped(&self) -> bool {
        self.realtime && priority::drops() != self.drops_at_start
    }

    fn decide(&self, worker: usize, fate: u32) {
        let seat = &self.seats[worker];
        let open = |now| matches!(now, UNDECIDED | ASK | ANSWERED);
        if (seat.fate)
            .try_update(SeqCst, SeqCst, |now| open(now).then_some(fate))
            .is_ok()
        {
            if fate == GO {
                self.fit.fetch_add(1, SeqCst);
            }
            self.undecided.fetch_sub(1, SeqCst);
            futex::wake(&seat.fate, 1);
        }
    }
}

const fn pack(epoch: u32, next: usize, count: usize) -> u64 {
    ((epoch as u64) << 32) | ((next as u64) << 16) | count as u64
}

const fn has_work(state: u64) -> bool {
    (state >> 16) & 0xffff < state & 0xffff
}

/// Takes the next job of the batch in `state`, if one is left: its place in the batch. Only a
/// successful claim orders what comes after it.
fn claim(state: &AtomicU64) -> Option<usize> {
    let mut seen = state.load(Relaxed);
    loop {
        if !has_work(seen) {
            return None;
        }
        match state.compare_exchange_weak(seen, seen + (1 << 16), AcqRel, Relaxed) {
            Ok(_) => return Some(((seen >> 16) & 0xffff) as usize),
            Err(now) => seen = now,
        }
    }
}

/// The audio thread's handle on its workers. Made off the audio thread; [`Crew::run`] is for
/// one thread at a time (it takes `&mut self`). Dropping it tells the workers to end, without
/// waiting for them.
pub struct Crew<S: Send + 'static> {
    shared: Arc<Shared<S>>,
    epoch: u32,
    started: usize,
    totals: Totals,
    excuse: Option<Arc<Asleep>>,
    jitter: Jitter,
}

impl<S: Send + 'static> Crew<S> {
    /// Starts `workers` threads (at most [`MOST_WORKERS`]), each with a scratch of `make`.
    pub fn new(workers: usize, priority: CrewPriority, make: impl FnMut() -> S) -> Crew<S> {
        let raise = match priority {
            CrewPriority::RealTime if priority::wanted() => Some(priority::raise as Raise),
            _ => None,
        };
        Crew::start(workers, raise, make)
    }

    fn start(workers: usize, raise: Option<Raise>, mut make: impl FnMut() -> S) -> Crew<S> {
        let workers = workers.min(MOST_WORKERS);
        let shared = Arc::new(Shared {
            state: AtomicU64::new(0),
            done: AtomicU32::new(0),
            waiting: AtomicU32::new(0),
            bell: AtomicU32::new(0),
            sleepers: AtomicU32::new(0),
            stop: AtomicBool::new(false),
            panicked: AtomicBool::new(false),
            batch: UnsafeCell::new(Batch {
                jobs: std::ptr::null(),
                data: std::ptr::null(),
                call: never::<S>,
            }),
            seats: (0..workers).map(|_| Seat::default()).collect(),
            fit: AtomicU32::new(0),
            undecided: AtomicU32::new(0),
            realtime: raise.is_some(),
            naps: raise.is_some() && meloet_os::rt::COUNTS_RUN_TIME,
            #[cfg(test)]
            napped: AtomicU32::new(0),
            raise,
            drops_at_start: priority::drops(),
            #[cfg(feature = "dev-hooks")]
            jitter: AtomicU64::new(0),
        });
        let mut started = 0;
        for worker in 0..workers {
            let scratch = make();
            let theirs = shared.clone();
            let spawned = std::thread::Builder::new()
                .name(format!("meloet-crew-{worker}"))
                .spawn(move || work(theirs, worker, scratch));
            if let Err(e) = spawned {
                eprintln!("meloet: {started} of {workers} render workers started: {e}");
                break;
            }
            started += 1;
            shared.undecided.fetch_add(1, SeqCst);
            if raise.is_none() {
                shared.decide(worker, GO);
            }
        }
        if let Some(raise) = raise
            && started > 0
        {
            let theirs = shared.clone();
            let helper = std::thread::Builder::new()
                .name("meloet-crew-rt".into())
                .spawn(move || lift(&theirs, started, raise));
            if let Err(e) = helper {
                eprintln!("meloet: no real-time priority for the render workers: no helper: {e}");
                for worker in 0..started {
                    shared.decide(worker, LEAVE);
                }
            }
        }
        Crew {
            shared,
            epoch: 0,
            started,
            totals: Totals::default(),
            excuse: None,
            jitter: Jitter::new(u64::MAX),
        }
    }

    /// Where the jobs count their sleeps for something outside: [`Ran::excused_ns`] is the
    /// part of the caller's wait that lies in them.
    pub fn excuse(&mut self, asleep: Arc<Asleep>) {
        self.excuse = Some(asleep);
    }

    /// Worker threads started.
    pub fn workers(&self) -> usize {
        self.started
    }

    /// Workers that may be counted on now: told to go (with their real-time priority, where
    /// one was asked for) and not left. 0 after a SIGXCPU drop ([`rttime_drops`]).
    pub fn fit(&self) -> usize {
        if self.shared.dropped() {
            return 0;
        }
        self.shared.fit.load(SeqCst) as usize
    }

    /// Every worker has been told whether it may work.
    pub fn settled(&self) -> bool {
        self.shared.undecided.load(SeqCst) == 0
    }

    /// Workers asleep between batches (or just about to sleep).
    pub fn sleeping(&self) -> usize {
        self.shared.sleepers.load(SeqCst) as usize
    }

    /// The thread id of each worker started (0 until its thread has said it).
    pub fn thread_ids(&self) -> Vec<i32> {
        self.shared.seats[..self.started]
            .iter()
            .map(|seat| seat.id.load(SeqCst))
            .collect()
    }

    pub fn totals(&self) -> Totals {
        self.totals
    }

    /// Spins or yields for random times at each step of the protocol, on the caller and on
    /// the workers; 0 stops it.
    #[cfg(feature = "dev-hooks")]
    pub fn set_jitter(&mut self, seed: u64) {
        self.shared.jitter.store(seed, SeqCst);
    }

    /// Runs `f(job, scratch)` once for every job number of `jobs` (each number at most once),
    /// on this thread or on a worker, with that thread's scratch (`own` for this one), and
    /// returns when all have ended. `pinned` jobs run on this thread only, while the workers
    /// take the others. Wakes at most `wake` sleeping workers; workers still spinning from
    /// the last batch take jobs anyway. While jobs that workers began are still running, the
    /// caller spins for [`SPIN_NS`], then sleeps in slices that end at `deadline_ns`
    /// ([`monotonic_ns`]) and after it every millisecond: it never goes on without a job.
    ///
    /// A panic in a job comes out of `run`, after every job has ended.
    pub fn run<F>(
        &mut self,
        jobs: &[u16],
        pinned: &[u16],
        wake: usize,
        own: &mut S,
        deadline_ns: u64,
        f: &F,
    ) -> Ran
    where
        F: Fn(usize, &mut S) + Sync,
    {
        let count = jobs.len();
        assert!(count <= MOST_JOBS, "{count} jobs in one batch");
        let shared = &*self.shared;
        let mut ran = Ran::default();
        if count > 0 {
            // SAFETY: every job of the last batch counted itself done before the last `run`
            // returned, and a thread reads the batch only after it claimed a job of the
            // epoch stored below, so nothing reads this while it is written.
            unsafe {
                *shared.batch.get() = Batch {
                    jobs: jobs.as_ptr(),
                    data: (f as *const F).cast(),
                    call: call::<S, F>,
                };
            }
            shared.done.store(0, Relaxed);
            self.epoch = self.epoch.wrapping_add(1);
            shared.state.store(pack(self.epoch, 0, count), SeqCst);
            shared.bell.fetch_add(1, SeqCst);
            self.jitter.step(shared);
            if wake > 0 && shared.sleepers.load(SeqCst) > 0 {
                ran.woken = futex::wake(&shared.bell, wake.min(u32::MAX as usize) as u32);
            }
        }
        let mut failed = None;
        for &job in pinned {
            if let Err(p) = panic::catch_unwind(AssertUnwindSafe(|| f(job as usize, own))) {
                failed.get_or_insert(p);
            }
        }
        if count > 0 {
            loop {
                self.jitter.step(shared);
                let Some(place) = claim(&shared.state) else {
                    break;
                };
                let job = jobs[place] as usize;
                if let Err(p) = panic::catch_unwind(AssertUnwindSafe(|| f(job, own))) {
                    failed.get_or_insert(p);
                }
                ran.mine += 1;
            }
            self.jitter.step(shared);
            let theirs = (count - ran.mine) as u32;
            let excuse = self.excuse.as_deref();
            (ran.waited_ns, ran.excused_ns) = wait_done(shared, theirs, deadline_ns, excuse);
            self.totals.batches += 1;
            self.totals.jobs_on_workers += (count - ran.mine) as u64;
            self.totals.woken += ran.woken as u64;
            self.totals.waited_ns += ran.waited_ns;
        }
        if let Some(p) = failed {
            shared.panicked.store(false, SeqCst);
            panic::resume_unwind(p);
        }
        if shared.panicked.swap(false, SeqCst) {
            panic!("a job of the crew panicked on a worker");
        }
        ran
    }
}

/// Waits until workers have counted `target` jobs done; how long it waited, and how much of
/// that lies in `excuse`.
fn wait_done<S>(
    shared: &Shared<S>,
    target: u32,
    deadline_ns: u64,
    excuse: Option<&Asleep>,
) -> (u64, u64) {
    if shared.done.load(Acquire) >= target {
        return (0, 0);
    }
    let began = monotonic_ns();
    let slept = excuse.map(|asleep| asleep.so_far(began));
    'spin: loop {
        for _ in 0..SPINS {
            if shared.done.load(Acquire) >= target {
                break 'spin;
            }
            std::hint::spin_loop();
        }
        if monotonic_ns() - began >= SPIN_NS {
            loop {
                let now = monotonic_ns();
                let until = if now < deadline_ns {
                    deadline_ns
                } else {
                    now + SLICE_NS
                };
                if futex::wait_until(&shared.done, &shared.waiting, until, |done| done >= target) {
                    break 'spin;
                }
            }
        }
    }
    let ended = monotonic_ns();
    let waited = ended - began;
    let excused = match (excuse, slept) {
        (Some(asleep), Some(slept)) => Asleep::between(slept, asleep.so_far(ended)).min(waited),
        _ => 0,
    };
    (waited, excused)
}

impl<S: Send + 'static> Drop for Crew<S> {
    fn drop(&mut self) {
        let shared = &*self.shared;
        shared.stop.store(true, SeqCst);
        shared.bell.fetch_add(1, SeqCst);
        futex::wake(&shared.bell, u32::MAX);
    }
}

/// The helper of a real-time crew: raises the workers one after another, and tells each
/// whether it may work.
fn lift<S>(shared: &Shared<S>, started: usize, raise: Raise) {
    let mut ids = Vec::with_capacity(started);
    let mut refused = None;
    for (worker, seat) in shared.seats[..started].iter().enumerate() {
        let asked = Instant::now();
        let id = loop {
            let id = seat.id.load(SeqCst);
            if id != 0 || asked.elapsed() > ID_WAIT {
                break id;
            }
            // The helper's own thread.
            #[allow(clippy::disallowed_methods)]
            std::thread::sleep(Duration::from_millis(1));
        };
        if id == 0 {
            refused = Some(format!(
                "render worker {worker} gave no thread id within {} s",
                ID_WAIT.as_secs()
            ));
            break;
        }
        ids.push(id);
    }
    let mut how = None;
    let ask = |worker: usize, id: meloet_os::rt::Tid| match meloet_os::rt::ONLY_ITSELF {
        true => ask_itself(shared, worker),
        false => raise(id),
    };
    let raised = if shared.stop.load(SeqCst) {
        0
    } else {
        priority::raise_in_turn(&ids, ask, |worker, got| match got {
            Ok(got) => {
                how = Some(*got);
                shared.decide(worker, GO);
            }
            Err(why) => {
                refused = Some(why.clone());
                shared.decide(worker, LEAVE);
            }
        })
    };
    for worker in raised..started {
        shared.decide(worker, LEAVE);
    }
    match (how, refused) {
        (Some((priority, how)), None) => eprintln!(
            "meloet: {raised} render workers run {}",
            priority::at(priority, how)
        ),
        (Some((priority, how)), Some(why)) => eprintln!(
            "meloet: {raised} of {started} render workers run {}; the others are not used: \
             {why}",
            priority::at(priority, how)
        ),
        (None, Some(why)) => {
            eprintln!("meloet: no real-time priority for the render workers, not used: {why}")
        }
        (None, None) => {}
    }
}

/// Where only a thread can ask for its own priority: tells `worker` to ask, and waits for
/// what it got.
fn ask_itself<S>(shared: &Shared<S>, worker: usize) -> Answer {
    let seat = &shared.seats[worker];
    if (seat.fate)
        .compare_exchange(UNDECIDED, ASK, SeqCst, SeqCst)
        .is_err()
    {
        return Err(format!("render worker {worker} was decided already"));
    }
    futex::wake(&seat.fate, 1);
    let asked = Instant::now();
    while seat.fate.load(SeqCst) == ASK {
        if asked.elapsed() > ID_WAIT {
            return Err(format!(
                "render worker {worker} did not answer within {} s",
                ID_WAIT.as_secs()
            ));
        }
        futex::wait(&seat.fate, ASK, 1_000_000);
    }
    (seat.answer.get().cloned()).unwrap_or_else(|| Err(format!("render worker {worker} left")))
}

/// A worker thread: says its id, waits to be told whether it may work (asking for its own
/// priority when told to), works.
fn work<S>(shared: Arc<Shared<S>>, worker: usize, mut scratch: S) {
    let seat = &shared.seats[worker];
    let id = meloet_os::rt::thread_id();
    seat.id.store(id, SeqCst);
    let fate = loop {
        match seat.fate.load(SeqCst) {
            ASK => {
                // Before the first job: asking may take memory and wait.
                if let Some(raise) = shared.raise {
                    let _ = seat.answer.set(raise(id));
                }
                if (seat.fate)
                    .compare_exchange(ASK, ANSWERED, SeqCst, SeqCst)
                    .is_ok()
                {
                    futex::wake(&seat.fate, 1);
                }
            }
            fate @ (GO | LEAVE) => break fate,
            seen => {
                futex::wait(&seat.fate, seen, FATE_NS);
            }
        }
    };
    if fate == GO {
        let dropped = serve(&shared, worker, &mut scratch);
        shared.fit.fetch_sub(1, SeqCst);
        if dropped {
            static TOLD: AtomicBool = AtomicBool::new(false);
            if !TOLD.swap(true, Relaxed) {
                eprintln!(
                    "meloet: a real-time thread ran past RLIMIT_RTTIME's soft limit; the \
                     render workers were dropped to a normal priority and are not used"
                );
            }
        }
    }
    if shared.realtime {
        priority::unseat(id);
        priority::leave();
    }
}

/// The loop of a worker, inside an audio block for the allocation guard. True when it left
/// because SIGXCPU dropped it to a normal priority.
fn serve<S>(shared: &Shared<S>, worker: usize, scratch: &mut S) -> bool {
    let _block = rt::enter();
    let nap = AtomicU32::new(0);
    let mut slept = monotonic_ns();
    let mut jitter = Jitter::new(worker as u64);
    loop {
        if shared.stop.load(SeqCst) {
            return false;
        }
        if shared.dropped() {
            return true;
        }
        let now = monotonic_ns();
        if shared.naps && now - slept > NAP_AFTER_NS {
            // Nobody changes `nap`: this sleeps, and the wake-up starts the kernel's count of
            // time run without sleeping again.
            futex::wait(&nap, 0, NAP_NS);
            slept = monotonic_ns();
            #[cfg(test)]
            shared.napped.fetch_add(1, SeqCst);
        }
        jitter.step(shared);
        if let Some(place) = claim(&shared.state) {
            jitter.step(shared);
            // SAFETY: the claim was of the batch now in `batch` (see the protocol at the top),
            // which stays as it is, with its job list and function alive, until this job is
            // counted done below.
            let Batch { jobs, data, call } = unsafe { *shared.batch.get() };
            // SAFETY: `place` is below the batch's count, the length of its job list.
            let job = unsafe { *jobs.add(place) } as usize;
            // SAFETY: `data` and `call` were made together by `run` for its `F`.
            if panic::catch_unwind(AssertUnwindSafe(|| unsafe { call(data, job, scratch) }))
                .is_err()
            {
                shared.panicked.store(true, SeqCst);
            }
            jitter.step(shared);
            shared.done.fetch_add(1, SeqCst);
            if shared.waiting.load(SeqCst) != 0 {
                futex::wake(&shared.done, 1);
            }
            continue;
        }
        let mut turns = 0u32;
        let busy = loop {
            if has_work(shared.state.load(Relaxed)) || shared.stop.load(Relaxed) {
                break true;
            }
            turns += 1;
            if turns.is_multiple_of(SPINS) && monotonic_ns() - now >= SPIN_NS {
                break false;
            }
            std::hint::spin_loop();
        };
        if busy {
            continue;
        }
        let bell = shared.bell.load(SeqCst);
        shared.sleepers.fetch_add(1, SeqCst);
        jitter.step(shared);
        if !has_work(shared.state.load(SeqCst)) && !shared.stop.load(SeqCst) {
            match futex::wait(&shared.bell, bell, IDLE_NS) {
                Wait::Woken | Wait::TimedOut => slept = monotonic_ns(),
                Wait::NotEqual | Wait::Interrupted => {}
            }
        }
        shared.sleepers.fetch_sub(1, SeqCst);
    }
}

/// Random spins and yields at the steps of the protocol, while [`Crew::set_jitter`] says so.
#[cfg(feature = "dev-hooks")]
struct Jitter {
    salt: u64,
    seed: u64,
    state: u64,
}

#[cfg(not(feature = "dev-hooks"))]
struct Jitter;

#[cfg(not(feature = "dev-hooks"))]
impl Jitter {
    fn new(_: u64) -> Jitter {
        Jitter
    }

    #[inline(always)]
    fn step<S>(&mut self, _: &Shared<S>) {}
}

#[cfg(feature = "dev-hooks")]
impl Jitter {
    fn new(salt: u64) -> Jitter {
        Jitter {
            salt,
            seed: 0,
            state: 0,
        }
    }

    fn step<S>(&mut self, shared: &Shared<S>) {
        let seed = shared.jitter.load(Relaxed);
        if seed == 0 {
            return;
        }
        if seed != self.seed {
            self.seed = seed;
            self.state = (seed ^ self.salt.wrapping_mul(0x9e37_79b9_7f4a_7c15)) | 1;
        }
        let mut x = self.state;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.state = x;
        match x % 16 {
            0 => std::thread::yield_now(),
            1..=5 => {
                for _ in 0..(x >> 8) % 4096 {
                    std::hint::spin_loop();
                }
            }
            _ => {}
        }
    }
}

/// Those that look at the workers' threads and scheduling do it through the OS.
#[cfg(test)]
#[allow(clippy::disallowed_methods)]
mod tests {
    use super::*;
    use meloet_os::rt::Tid;
    #[cfg(target_os = "linux")]
    use std::process::Command;

    fn settle<S: Send + 'static>(crew: &Crew<S>) {
        let until = Instant::now() + Duration::from_secs(20);
        while !crew.settled() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(1));
        }
        assert!(crew.settled(), "the helper never decided");
    }

    #[cfg(target_os = "linux")]
    fn running(id: Tid) -> bool {
        std::path::Path::new(&format!("/proc/self/task/{id}")).exists()
    }

    /// Waits up to `ms` for the thread to end; whether it is still there.
    #[cfg(windows)]
    fn still_there(id: Tid, ms: u32) -> bool {
        use windows::Win32::Foundation::{CloseHandle, WAIT_TIMEOUT};
        use windows::Win32::System::Threading::{
            OpenThread, THREAD_SYNCHRONIZE, WaitForSingleObject,
        };
        // SAFETY: plain calls; the handle is closed once.
        unsafe {
            let Ok(thread) = OpenThread(THREAD_SYNCHRONIZE, false, id as u32) else {
                return false;
            };
            let there = WaitForSingleObject(thread, ms) == WAIT_TIMEOUT;
            let _ = CloseHandle(thread);
            there
        }
    }

    #[cfg(windows)]
    fn running(id: Tid) -> bool {
        still_there(id, 0)
    }

    fn ended(id: Tid) -> bool {
        let until = Instant::now() + Duration::from_secs(5);
        while Instant::now() < until {
            if !running(id) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        false
    }

    fn on_worker() -> bool {
        std::thread::current()
            .name()
            .is_some_and(|name| name.starts_with("meloet-crew-"))
    }

    #[cfg(target_os = "linux")]
    fn policy(id: i32) -> i32 {
        // SAFETY: a plain call.
        unsafe { libc::sched_getscheduler(id) & !libc::SCHED_RESET_ON_FORK }
    }

    static ASKED: AtomicU32 = AtomicU32::new(0);
    /// Asks made by the worker for itself.
    static BY_ITSELF: AtomicU32 = AtomicU32::new(0);

    fn first_only(id: Tid) -> Answer {
        if id == meloet_os::rt::thread_id() && on_worker() {
            BY_ITSELF.fetch_add(1, SeqCst);
        }
        match ASKED.fetch_add(1, SeqCst) {
            0 => Ok((20, "test")),
            _ => Err("refused".into()),
        }
    }

    /// Where only a thread can ask for its own priority, each worker asks for itself when the
    /// helper tells it to, in the same turn.
    #[test]
    fn a_worker_without_priority_is_not_fit_and_nobody_is_asked_after_it() {
        let crew = Crew::start(3, Some(first_only), || ());
        settle(&crew);
        assert_eq!(crew.fit(), 1);
        assert_eq!(ASKED.load(SeqCst), 2, "asked on after a refusal");
        let itself = if meloet_os::rt::ONLY_ITSELF { 2 } else { 0 };
        assert_eq!(BY_ITSELF.load(SeqCst), itself);
        let ids = crew.thread_ids();
        assert!(
            ended(ids[1]) && ended(ids[2]),
            "a worker left out still runs"
        );
        assert!(running(ids[0]));
        // Every job still runs: the one fit worker and the caller.
        let hits: Vec<AtomicU32> = (0..64).map(|_| AtomicU32::new(0)).collect();
        let jobs: Vec<u16> = (0..64).collect();
        let mut crew = crew;
        crew.run(&jobs, &[], 3, &mut (), u64::MAX, &|job, _| {
            hits[job].fetch_add(1, SeqCst);
        });
        assert!(hits.iter().all(|hit| hit.load(SeqCst) == 1));
        drop(crew);
        assert!(ended(ids[0]));
    }

    fn granted(_: Tid) -> Answer {
        Ok((20, "test"))
    }

    /// A worker of a real-time crew that worked longer than [`NAP_AFTER_NS`] without a sleep
    /// naps before its next job only where the OS counts how long it ran.
    #[test]
    fn a_busy_worker_naps_only_where_the_os_counts_its_run_time() {
        let mut crew = Crew::start(1, Some(granted), || ());
        settle(&crew);
        assert_eq!(crew.fit(), 1);
        for _ in 0..3 {
            let taken = AtomicBool::new(false);
            crew.run(&[0, 1], &[], 1, &mut (), u64::MAX, &|_, _| {
                if on_worker() {
                    taken.store(true, SeqCst);
                    let until = monotonic_ns() + 2 * NAP_AFTER_NS;
                    while monotonic_ns() < until {
                        std::hint::spin_loop();
                    }
                } else {
                    // Leaves the other job to the worker.
                    let until = Instant::now() + Duration::from_secs(2);
                    while !taken.load(SeqCst) && Instant::now() < until {
                        std::hint::spin_loop();
                    }
                }
            });
            assert!(taken.load(SeqCst), "the worker took no job");
        }
        // The worker looked whether to nap before each job after the first.
        let napped = crew.shared.napped.load(SeqCst);
        match meloet_os::rt::COUNTS_RUN_TIME {
            true => assert!(napped >= 2, "{napped}"),
            false => assert_eq!(napped, 0),
        }
        // A crew of a normal priority never naps.
        assert!(!Crew::new(1, CrewPriority::Normal, || ()).shared.naps);
    }

    #[test]
    fn a_panic_on_a_worker_comes_out_of_run_after_every_job() {
        let mut crew = Crew::new(2, CrewPriority::Normal, || ());
        let hits: Vec<AtomicU32> = (0..32).map(|_| AtomicU32::new(0)).collect();
        let jobs: Vec<u16> = (0..32).collect();
        let panicked = AtomicBool::new(false);
        let ran = panic::catch_unwind(AssertUnwindSafe(|| {
            crew.run(&jobs, &[], 2, &mut (), u64::MAX, &|job, _| {
                if on_worker() && !panicked.swap(true, SeqCst) {
                    panic!("a job that fails");
                }
                if !on_worker() {
                    // Leaves jobs to the workers until one of them has failed.
                    let until = Instant::now() + Duration::from_secs(2);
                    while !panicked.load(SeqCst) && Instant::now() < until {
                        std::hint::spin_loop();
                    }
                }
                hits[job].fetch_add(1, SeqCst);
            })
        }));
        assert!(ran.is_err());
        assert_eq!(hits.iter().map(|hit| hit.load(SeqCst)).sum::<u32>(), 31);
        // The crew goes on.
        let more = AtomicU32::new(0);
        crew.run(&jobs, &[], 2, &mut (), u64::MAX, &|_, _| {
            more.fetch_add(1, SeqCst);
        });
        assert_eq!(more.load(SeqCst), 32);
    }

    #[test]
    fn a_panic_in_a_pinned_job_waits_for_the_jobs_of_the_workers() {
        let mut crew = Crew::new(1, CrewPriority::Normal, || ());
        let late_done = AtomicBool::new(false);
        let began = AtomicBool::new(false);
        let ran = panic::catch_unwind(AssertUnwindSafe(|| {
            crew.run(&[1], &[0], 1, &mut (), u64::MAX, &|job, _| {
                if job == 0 {
                    let until = Instant::now() + Duration::from_secs(2);
                    while !began.load(SeqCst) && Instant::now() < until {
                        std::hint::spin_loop();
                    }
                    panic!("a pinned job that fails");
                }
                began.store(true, SeqCst);
                std::thread::sleep(Duration::from_millis(20));
                late_done.store(true, SeqCst);
            })
        }));
        assert!(ran.is_err());
        assert!(
            late_done.load(SeqCst),
            "run went on before the worker's job ended"
        );
    }

    #[cfg(target_os = "linux")]
    const CHILD: &str = "MELOET_CREW_CHILD";
    #[cfg(target_os = "linux")]
    const NOT_TRIED: &str = "this PC gives no real-time priority";

    /// Runs `rttime_child` in a process of its own: it lowers `RLIMIT_RTTIME`, which holds
    /// for the whole process. None when the PC gives no real-time priority.
    #[cfg(target_os = "linux")]
    fn child(what: &str) -> Option<String> {
        let out = Command::new(std::env::current_exe().unwrap())
            .args([
                "crew::tests::rttime_child",
                "--exact",
                "--nocapture",
                "--test-threads=1",
            ])
            .env(CHILD, what)
            .output()
            .unwrap();
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(out.status.success(), "{:?}\n{text}", out.status);
        assert!(text.contains("1 passed"), "{text}");
        if text.contains(NOT_TRIED) {
            eprintln!("{NOT_TRIED}; not tried");
            return None;
        }
        Some(text)
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn rttime_child() {
        let Ok(what) = std::env::var(CHILD) else {
            return;
        };
        assert!(priority::guard_rttime(), "SIGXCPU had a handler already");
        let limit = libc::rlimit {
            rlim_cur: 30_000,
            rlim_max: 2_000_000,
        };
        // SAFETY: a plain call; this process is the child alone.
        assert_eq!(unsafe { libc::setrlimit(libc::RLIMIT_RTTIME, &limit) }, 0);
        let workers = if what == "hog" { 1 } else { 3 };
        let mut crew = Crew::start(workers, Some(priority::raise), || ());
        settle(&crew);
        if crew.fit() < workers {
            println!("{NOT_TRIED}");
            return;
        }
        let ids = crew.thread_ids();
        assert!(ids.iter().all(|&id| policy(id) == libc::SCHED_FIFO));
        match what.as_str() {
            "hog" => {
                let hogging = AtomicBool::new(false);
                // Read on the worker itself: once its job has ended, a dropped worker leaves
                // and its thread may be gone before this thread could look.
                let after = AtomicI32::new(-1);
                crew.run(&[0, 1], &[], 1, &mut (), u64::MAX, &|_, _| {
                    let until = Instant::now() + Duration::from_secs(2);
                    if on_worker() {
                        hogging.store(true, SeqCst);
                        let until = Instant::now() + Duration::from_millis(150);
                        while Instant::now() < until {
                            std::hint::spin_loop();
                        }
                        after.store(policy(0), SeqCst);
                    } else {
                        while !hogging.load(SeqCst) && Instant::now() < until {
                            std::hint::spin_loop();
                        }
                    }
                });
                assert!(hogging.load(SeqCst));
                assert!(rttime_drops() >= 1, "no SIGXCPU");
                assert_eq!(after.load(SeqCst), libc::SCHED_OTHER);
                assert_eq!(crew.fit(), 0);
                assert!(ended(ids[0]), "a dropped worker stays");
                // Every job still runs, on the caller.
                let hits = AtomicU32::new(0);
                let ran = crew.run(&[0, 1, 2], &[], 1, &mut (), u64::MAX, &|_, _| {
                    hits.fetch_add(1, SeqCst);
                });
                assert_eq!((hits.load(SeqCst), ran.mine), (3, 3));
            }
            "busy" => {
                let jobs: Vec<u16> = (0..64).collect();
                let end = Instant::now() + Duration::from_millis(400);
                while Instant::now() < end {
                    crew.run(&jobs, &[], 3, &mut (), u64::MAX, &|_, _| {
                        let until = monotonic_ns() + 20_000;
                        while monotonic_ns() < until {
                            std::hint::spin_loop();
                        }
                    });
                }
                assert!(crew.totals().jobs_on_workers > 1000);
                assert_eq!(rttime_drops(), 0, "a busy worker never slept");
                assert_eq!(crew.fit(), 3);
            }
            _ => panic!("{what}"),
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_worker_that_runs_past_the_soft_rttime_is_dropped_and_the_process_lives() {
        child("hog");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn workers_kept_busy_without_a_pause_still_sleep_enough() {
        child("busy");
    }
}
