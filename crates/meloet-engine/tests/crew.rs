//! The crew alone (`meloet_engine::crew`): every job once, random timing, workers that sleep,
//! a late job, borrowed data, the allocation guard, the stop, the priority; and, ignored, its
//! times (`cargo test --release -p meloet-engine --features dev-hooks --test crew --
//! --ignored --nocapture`).

#![allow(clippy::disallowed_methods)]

mod common;

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::*};
use std::thread::ThreadId;
use std::time::{Duration, Instant};

use meloet_engine::crew::{Asleep, Crew, CrewPriority, Ran};
use meloet_os::clock::monotonic_ns;

struct Scratch {
    owner: Option<ThreadId>,
    jobs: u64,
    buf: Box<[f32]>,
}

impl Scratch {
    fn new() -> Scratch {
        Scratch {
            owner: None,
            jobs: 0,
            buf: vec![0.0; 1024].into_boxed_slice(),
        }
    }
}

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
}

/// The job numbers 0..256 in a shuffled order.
fn shuffled(rng: &mut Rng) -> Vec<u16> {
    let mut all: Vec<u16> = (0..256).collect();
    for i in (1..all.len()).rev() {
        all.swap(i, rng.below(i + 1));
    }
    all
}

fn spin_ns(ns: u64) {
    if ns == 0 {
        return;
    }
    let until = monotonic_ns() + ns;
    while monotonic_ns() < until {
        std::hint::spin_loop();
    }
}

fn on_worker() -> bool {
    std::thread::current()
        .name()
        .is_some_and(|name| name.starts_with("meloet-crew-"))
}

/// What the jobs of a batch did.
struct Book {
    live: AtomicU64,
    hits: Vec<AtomicU32>,
    calls: AtomicU64,
    wrong: AtomicU64,
}

impl Book {
    fn new() -> Book {
        Book {
            live: AtomicU64::new(0),
            hits: (0..256).map(|_| AtomicU32::new(0)).collect(),
            calls: AtomicU64::new(0),
            wrong: AtomicU64::new(0),
        }
    }

    /// Runs batch `number` (never 0) and checks that every job of it ran once, inside it, with
    /// a scratch only its own thread uses. Each job spins `work(job)` ns.
    #[allow(clippy::too_many_arguments)]
    fn batch(
        &self,
        crew: &mut Crew<Scratch>,
        number: u64,
        jobs: &[u16],
        wake: usize,
        own: &mut Scratch,
        deadline_ns: u64,
        work: &(dyn Fn(usize) -> u64 + Sync),
    ) -> Ran {
        self.live.store(number, SeqCst);
        let ran = crew.run(
            jobs,
            &[],
            wake,
            own,
            deadline_ns,
            &|job, s: &mut Scratch| {
                if self.live.load(SeqCst) != number {
                    self.wrong.fetch_add(1, SeqCst);
                }
                let me = std::thread::current().id();
                if *s.owner.get_or_insert(me) != me {
                    self.wrong.fetch_add(1, SeqCst);
                }
                self.hits[job].fetch_add(1, SeqCst);
                self.calls.fetch_add(1, SeqCst);
                s.jobs += 1;
                spin_ns(work(job));
            },
        );
        self.live.store(0, SeqCst);
        assert_eq!(self.wrong.load(SeqCst), 0, "batch {number}");
        assert_eq!(
            self.calls.swap(0, SeqCst),
            jobs.len() as u64,
            "batch {number}"
        );
        for &job in jobs {
            assert_eq!(
                self.hits[job as usize].swap(0, SeqCst),
                1,
                "job {job} of {number}"
            );
        }
        assert!(ran.mine <= jobs.len());
        ran
    }
}

#[test]
fn every_job_runs_once_with_0_1_and_7_workers() {
    for workers in [0, 1, 7] {
        let mut crew = Crew::new(workers, CrewPriority::Normal, Scratch::new);
        assert_eq!((crew.workers(), crew.fit()), (workers, workers));
        let book = Book::new();
        let mut own = Scratch::new();
        let mut rng = Rng(0x5eed + workers as u64);
        let order = shuffled(&mut rng);
        for number in 1..=100_000u64 {
            let count = [0, 1, 40][number as usize % 3];
            let from = rng.below(order.len() - count + 1);
            let wake = rng.below(workers + 1);
            book.batch(
                &mut crew,
                number,
                &order[from..from + count],
                wake,
                &mut own,
                u64::MAX,
                &|_| 0,
            );
        }
        assert_eq!(crew.totals().batches, 66_667);
        if workers > 0 {
            // On a busy PC a worker's thread may not have had its first turn by now, or
            // never one while a batch was open: the caller takes every job it finds, and
            // these batches are over in microseconds. The workers do come.
            let until = Instant::now() + Duration::from_secs(20);
            let mut number = 100_000;
            while crew.totals().jobs_on_workers == 0 && Instant::now() < until {
                number += 1;
                let jobs = &order[..40];
                book.batch(
                    &mut crew,
                    number,
                    jobs,
                    workers,
                    &mut own,
                    u64::MAX,
                    &|_| 20_000,
                );
            }
            let jobs = crew.totals().jobs_on_workers;
            assert!(jobs > 0, "the workers never took a job");
        }
    }
}

#[cfg(feature = "dev-hooks")]
#[test]
fn random_timing_loses_and_repeats_no_job() {
    const COUNTS: [usize; 8] = [0, 1, 2, 3, 5, 8, 40, 256];
    for seed in 1..=8u64 {
        let mut crew = Crew::new(7, CrewPriority::Normal, Scratch::new);
        crew.set_jitter(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15));
        let book = Book::new();
        let mut own = Scratch::new();
        let mut rng = Rng(seed * 7919);
        let order = shuffled(&mut rng);
        let salt = rng.next();
        for number in 1..=2_000u64 {
            let count = COUNTS[rng.below(COUNTS.len())];
            let from = rng.below(order.len() - count + 1);
            let wake = rng.below(8);
            // Now and then a pause long enough for the workers to go to sleep.
            if rng.below(40) == 0 {
                std::thread::sleep(Duration::from_micros(300));
            }
            let deadline = match rng.below(3) {
                0 => u64::MAX,
                1 => 0,
                _ => monotonic_ns() + rng.below(2_000_000) as u64,
            };
            let work = |job: usize| {
                let x = (job as u64 ^ number ^ salt).wrapping_mul(0x2545_f491_4f6c_dd1d);
                if x.is_multiple_of(8) {
                    (x >> 40) % 50_000
                } else {
                    0
                }
            };
            book.batch(
                &mut crew,
                number,
                &order[from..from + count],
                wake,
                &mut own,
                deadline,
                &work,
            );
        }
    }
}

#[test]
fn workers_asleep_and_not_woken_leave_every_job_to_the_caller() {
    let mut crew = Crew::new(7, CrewPriority::Normal, Scratch::new);
    let until = Instant::now() + Duration::from_secs(5);
    while crew.sleeping() < 7 && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(1));
    }
    assert_eq!(crew.sleeping(), 7);
    std::thread::sleep(Duration::from_millis(5));
    let book = Book::new();
    let mut own = Scratch::new();
    let jobs: Vec<u16> = (0..40).collect();
    for number in 1..=20 {
        let ran = book.batch(&mut crew, number, &jobs, 0, &mut own, u64::MAX, &|_| 0);
        assert_eq!((ran.mine, ran.woken, ran.waited_ns), (40, 0, 0));
    }
    assert_eq!(own.jobs, 800);
    assert_eq!(crew.sleeping(), 7);
}

#[test]
fn a_late_job_on_a_worker_is_waited_for() {
    let mut crew = Crew::new(3, CrewPriority::Normal, Scratch::new);
    let late_began = AtomicBool::new(false);
    let late_ended = AtomicBool::new(false);
    let mut own = Scratch::new();
    let began = Instant::now();
    let ran = crew.run(
        &[0, 1, 2, 3],
        &[],
        3,
        &mut own,
        monotonic_ns() + 1_000_000,
        &|_, _| {
            if on_worker() {
                if !late_began.swap(true, SeqCst) {
                    std::thread::sleep(Duration::from_millis(20));
                    late_ended.store(true, SeqCst);
                }
            } else {
                // Leaves jobs to the workers until one of them is late.
                let until = Instant::now() + Duration::from_secs(2);
                while !late_began.load(SeqCst) && Instant::now() < until {
                    std::hint::spin_loop();
                }
            }
        },
    );
    assert!(
        late_ended.load(SeqCst),
        "run returned before the late job ended"
    );
    assert!(began.elapsed() >= Duration::from_millis(20));
    assert!(ran.waited_ns >= 15_000_000, "{ran:?}");
    assert_eq!(crew.totals().waited_ns, ran.waited_ns);
}

/// The time several threads sleep at once is counted once, a reader in the middle of a sleep
/// sees it up to its own moment, and the 56 bits of the clock may wrap.
#[test]
fn sleeps_that_overlap_are_counted_once() {
    for base in [1_000u64, (1 << 56) - 150, u64::MAX - 150] {
        let at = |ns: u64| base.wrapping_add(ns);
        let asleep = Asleep::default();
        let zero = asleep.so_far(at(0));
        let slept = |ns: u64| Asleep::between(zero, asleep.so_far(at(ns)));
        assert_eq!(slept(50), 0);
        // One thread 100..200.
        asleep.begin(|| at(100));
        assert_eq!(slept(130), 30);
        asleep.end(|| at(200));
        assert_eq!((slept(200), slept(250)), (100, 100));
        // Three threads: 300..400, 350..500, 380..390; then one more 600..610.
        asleep.begin(|| at(300));
        asleep.begin(|| at(350));
        asleep.begin(|| at(380));
        asleep.end(|| at(390));
        asleep.end(|| at(400));
        assert_eq!(slept(450), 250);
        asleep.end(|| at(500));
        assert_eq!(slept(550), 300);
        asleep.begin(|| at(600));
        asleep.end(|| at(610));
        assert_eq!(slept(700), 310);
        // A window in the middle.
        let from = asleep.so_far(at(700));
        asleep.begin(|| at(720));
        assert_eq!(Asleep::between(from, asleep.so_far(at(725))), 5);
        // A reader whose clock was read before the sleeper's sees nothing, not 2^56.
        assert_eq!(
            Asleep::between(asleep.so_far(at(725)), asleep.so_far(at(719))),
            0
        );
        asleep.end(|| at(730));
        // An end without a begin changes nothing.
        asleep.end(|| at(900));
        assert_eq!(slept(1_000), 320);
    }
}

#[test]
fn sleeps_counted_from_many_threads_add_up_to_the_time_somebody_slept() {
    let asleep = Asleep::default();
    let zero = asleep.so_far(monotonic_ns());
    let began = monotonic_ns();
    std::thread::scope(|scope| {
        for thread in 0..8u64 {
            let asleep = &asleep;
            scope.spawn(move || {
                let mut rng = Rng(0x9e37_79b9 + thread);
                for _ in 0..20_000 {
                    asleep.begin(monotonic_ns);
                    spin_ns(rng.next() % 2_000);
                    asleep.end(monotonic_ns);
                    spin_ns(rng.next() % 2_000);
                }
            });
        }
    });
    let ended = monotonic_ns();
    let slept = Asleep::between(zero, asleep.so_far(ended));
    // Nobody sleeps now: the count is back at 0 and the time stands still.
    assert_eq!(
        Asleep::between(zero, asleep.so_far(ended + 1_000_000)),
        slept
    );
    assert!(slept > 0 && slept <= ended - began, "{slept}");
}

/// A worker that sleeps for something outside (it says so) does not count as time the caller
/// was kept waiting; one that is only slow does.
///
/// The worker sleeps far longer than the caller works, so that the caller still finds it
/// asleep on a PC that keeps the caller from its turn for tens of milliseconds. What is not
/// excused of the wait is what came after the worker said its sleep was over, however long
/// the PC took to bring the caller back.
#[test]
fn a_wait_for_a_worker_that_sleeps_for_something_outside_is_excused() {
    const SLEEP: Duration = Duration::from_millis(200);
    for says in [true, false] {
        let mut crew = Crew::new(3, CrewPriority::Normal, Scratch::new);
        let asleep = std::sync::Arc::new(Asleep::default());
        crew.excuse(asleep.clone());
        let late_began = AtomicBool::new(false);
        let asleep_now = AtomicBool::new(false);
        // Just before the worker said that its sleep was over.
        let woke_ns = AtomicU64::new(0);
        let mut own = Scratch::new();
        let ran = crew.run(
            &[0, 1, 2, 3],
            &[],
            3,
            &mut own,
            monotonic_ns() + 1_000_000,
            &|_, _| {
                if on_worker() {
                    if !late_began.swap(true, SeqCst) {
                        if says {
                            asleep.begin(monotonic_ns);
                        }
                        asleep_now.store(true, SeqCst);
                        std::thread::sleep(SLEEP);
                        woke_ns.store(monotonic_ns(), SeqCst);
                        if says {
                            asleep.end(monotonic_ns);
                        }
                    }
                } else {
                    let until = Instant::now() + Duration::from_secs(20);
                    while !asleep_now.load(SeqCst) && Instant::now() < until {
                        std::hint::spin_loop();
                    }
                    // The sleep has begun before this thread starts to wait.
                    spin_ns(5_000_000);
                }
            },
        );
        let returned_ns = monotonic_ns();
        assert!(ran.waited_ns >= 25_000_000, "{ran:?}");
        assert!(ran.excused_ns <= ran.waited_ns, "{ran:?}");
        if says {
            // The wait began in the worker's sleep, and all of it up to the end of that
            // sleep is excused.
            let kept = ran.waited_ns - ran.excused_ns;
            let after = returned_ns - woke_ns.load(SeqCst);
            assert!(kept <= after, "{ran:?}, {after} ns after the sleep");
        } else {
            assert_eq!(ran.excused_ns, 0);
        }
    }
}

#[test]
fn a_batch_borrows_data_only_while_it_runs() {
    let mut crew = Crew::new(3, CrewPriority::Normal, Scratch::new);
    let mut own = Scratch::new();
    let jobs: Vec<u16> = (0..64).collect();
    let mut sums = vec![0u64; 64];
    for round in 0..2_000u64 {
        let cells: Vec<AtomicU64> = (0..64).map(|_| AtomicU64::new(0)).collect();
        let local = [round; 64];
        crew.run(&jobs, &[0], 3, &mut own, u64::MAX, &|job, _| {
            cells[job].fetch_add(local[job] + 1, SeqCst);
        });
        // The borrows ended with `run`: `cells` can be taken apart here.
        for (sum, cell) in sums.iter_mut().zip(cells) {
            *sum += cell.into_inner();
        }
    }
    let one = (0..2_000u64).map(|r| r + 1).sum::<u64>();
    assert_eq!(sums[0], 2 * one, "job 0 is in the batch and pinned");
    assert!(sums[1..].iter().all(|&sum| sum == one));
}

#[test]
fn nothing_is_allocated_or_freed_while_batches_run() {
    let mut crew = Crew::new(7, CrewPriority::Normal, Scratch::new);
    let mut own = Scratch::new();
    let jobs: Vec<u16> = (0..96).collect();
    let mut rng = Rng(77);
    let before = common::audio_block_counts();
    {
        let _block = meloet_engine::rt::enter();
        for round in 0..3_000u64 {
            let count = rng.below(jobs.len() + 1);
            if round % 100 == 0 {
                // Workers go to sleep, and are woken.
                std::thread::sleep(Duration::from_micros(300));
            }
            crew.run(
                &jobs[..count],
                &[0],
                rng.below(8),
                &mut own,
                monotonic_ns() + 500_000,
                &|job, s: &mut Scratch| {
                    s.buf[job] += 1.0;
                    if job % 17 == 3 {
                        spin_ns(200_000);
                    }
                },
            );
        }
    }
    assert_eq!(common::audio_block_counts(), before);
    assert!(crew.totals().jobs_on_workers > 0);
}

/// Whether every thread of `ids` has ended, within 5 s.
fn all_ended(ids: &[i32]) -> bool {
    let until = Instant::now() + Duration::from_secs(5);
    while Instant::now() < until {
        if ids.iter().all(|&id| !os::running(id)) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    false
}

#[test]
fn workers_end_when_the_crew_is_dropped_while_they_sleep() {
    let crew = Crew::new(4, CrewPriority::Normal, Scratch::new);
    let until = Instant::now() + Duration::from_secs(5);
    while crew.sleeping() < 4 && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(1));
    }
    assert_eq!(crew.sleeping(), 4);
    let ids = crew.thread_ids();
    assert!(ids.iter().all(|&id| id > 0));
    drop(crew);
    assert!(all_ended(&ids));
}

#[test]
fn workers_end_when_the_crew_is_dropped_while_they_spin() {
    let mut crew = Crew::new(4, CrewPriority::Normal, Scratch::new);
    let until = Instant::now() + Duration::from_secs(5);
    while crew.sleeping() < 4 && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(1));
    }
    let mut own = Scratch::new();
    let jobs: Vec<u16> = (0..64).collect();
    let worker_began = AtomicBool::new(false);
    let ran = crew.run(&jobs, &[], 4, &mut own, u64::MAX, &|_, _| {
        if on_worker() {
            worker_began.store(true, SeqCst);
        } else {
            let until = Instant::now() + Duration::from_secs(2);
            while !worker_began.load(SeqCst) && Instant::now() < until {
                std::hint::spin_loop();
            }
        }
        spin_ns(20_000);
    });
    assert!(ran.mine < 64, "no worker took part");
    let ids = crew.thread_ids();
    // Within the spin after the batch.
    drop(crew);
    assert!(all_ended(&ids));
}

fn settle(crew: &Crew<Scratch>) {
    let until = Instant::now() + Duration::from_secs(20);
    while !crew.settled() && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(crew.settled());
}

/// What looks at the threads through the OS.
#[cfg(target_os = "linux")]
mod os {
    use super::*;

    pub(crate) fn running(id: i32) -> bool {
        std::path::Path::new(&format!("/proc/self/task/{id}")).exists()
    }

    #[test]
    fn workers_run_at_the_audio_threads_real_time_priority() {
        if std::env::var("MELOET_ENGINE_RT").is_ok_and(|v| v == "off") {
            eprintln!("MELOET_ENGINE_RT=off: not tried");
            return;
        }
        let crew = Crew::new(3, CrewPriority::RealTime, Scratch::new);
        settle(&crew);
        if crew.fit() == 0 {
            eprintln!("this PC gave no real-time priority; no worker is used");
            return;
        }
        assert_eq!(crew.fit(), 3);
        for id in crew.thread_ids() {
            let mut param = libc::sched_param { sched_priority: 0 };
            // SAFETY: plain calls; `param` is written by the second.
            let policy = unsafe {
                let policy = libc::sched_getscheduler(id);
                libc::sched_getparam(id, &mut param);
                policy & !libc::SCHED_RESET_ON_FORK
            };
            assert_eq!((policy, param.sched_priority), (libc::SCHED_FIFO, 20));
        }
    }

    fn median_p99(mut ns: Vec<u64>) -> (f64, f64) {
        ns.sort_unstable();
        let at = |q: f64| ns[((ns.len() - 1) as f64 * q).round() as usize] as f64 / 1000.0;
        (at(0.5), at(0.99))
    }

    #[test]
    #[ignore = "times; run in release with --nocapture"]
    fn times() {
        const WORKERS: usize = 5;
        const ROUNDS: usize = 2_000;
        let mut crew = Crew::new(WORKERS, CrewPriority::RealTime, Scratch::new);
        let until = Instant::now() + Duration::from_secs(20);
        while !crew.settled() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(1));
        }
        let fit = crew.fit();
        // As the audio thread: a caller below the workers waits whenever one spins on its CPU.
        let param = libc::sched_param { sched_priority: 20 };
        // SAFETY: a plain call on this thread; `param` lives through it.
        let raised = unsafe {
            libc::sched_setscheduler(0, libc::SCHED_FIFO | libc::SCHED_RESET_ON_FORK, &param) == 0
        };
        println!("workers {WORKERS}, fit (real-time) {fit}, caller at SCHED_FIFO 20: {raised}");
        let mut own = Scratch::new();
        let jobs: Vec<u16> = (0..8).collect();
        let first = AtomicU64::new(u64::MAX);
        // The caller's jobs wait (up to 2 ms) until a worker has begun one, so the time measured
        // is the worker's.
        let job = |_: usize, _: &mut Scratch| {
            if on_worker() {
                first.fetch_min(monotonic_ns(), SeqCst);
            } else {
                let until = monotonic_ns() + 2_000_000;
                while first.load(SeqCst) == u64::MAX && monotonic_ns() < until {
                    std::hint::spin_loop();
                }
            }
        };
        let mut asleep = Vec::with_capacity(ROUNDS);
        let mut spinning = Vec::with_capacity(ROUNDS);
        for _ in 0..ROUNDS {
            std::thread::sleep(Duration::from_millis(2));
            first.store(u64::MAX, SeqCst);
            let t0 = monotonic_ns();
            crew.run(&jobs, &[], WORKERS, &mut own, u64::MAX, &job);
            asleep.push(first.load(SeqCst).saturating_sub(t0));
            // The workers spin after that batch.
            first.store(u64::MAX, SeqCst);
            let t0 = monotonic_ns();
            crew.run(&jobs, &[], WORKERS, &mut own, u64::MAX, &job);
            spinning.push(first.load(SeqCst).saturating_sub(t0));
        }
        let (m, p) = median_p99(asleep);
        println!("publish -> first claim by a sleeping worker: median {m:.1} us, p99 {p:.1} us");
        let (m, p) = median_p99(spinning);
        println!("publish -> first claim by a spinning worker: median {m:.1} us, p99 {p:.1} us");

        let empty = |_: usize, _: &mut Scratch| {};
        let mut cost = |count: usize, wake: usize, pause: bool| {
            let mut ns = Vec::with_capacity(ROUNDS);
            for _ in 0..ROUNDS {
                if pause {
                    std::thread::sleep(Duration::from_millis(2));
                }
                let t0 = monotonic_ns();
                crew.run(&jobs[..count], &[], wake, &mut own, u64::MAX, &empty);
                ns.push(monotonic_ns() - t0);
            }
            median_p99(ns)
        };
        for (what, count, wake, pause) in [
            ("0 jobs", 0, 0, false),
            ("1 empty job, workers asleep, none woken", 1, 0, true),
            ("8 empty jobs, workers asleep, all woken", 8, WORKERS, true),
            ("8 empty jobs, workers spinning", 8, WORKERS, false),
        ] {
            let (m, p) = cost(count, wake, pause);
            println!("run() of {what}: median {m:.2} us, p99 {p:.2} us");
        }
    }
}

/// What looks at the threads through the OS.
#[cfg(windows)]
mod os {
    use super::*;
    use windows::Win32::Foundation::{CloseHandle, WAIT_TIMEOUT};
    use windows::Win32::System::Threading::{
        GetThreadPriority, OpenThread, THREAD_QUERY_LIMITED_INFORMATION, THREAD_SYNCHRONIZE,
        WaitForSingleObject,
    };

    pub(crate) fn running(id: i32) -> bool {
        // SAFETY: plain calls; the handle is closed once.
        unsafe {
            let Ok(thread) = OpenThread(THREAD_SYNCHRONIZE, false, id as u32) else {
                return false;
            };
            let there = WaitForSingleObject(thread, 0) == WAIT_TIMEOUT;
            let _ = CloseHandle(thread);
            there
        }
    }

    /// The priority `GetThreadPriority` shows for a thread of this process.
    fn shown(id: i32) -> i32 {
        // SAFETY: plain calls; the handle is closed once.
        unsafe {
            let thread = OpenThread(THREAD_QUERY_LIMITED_INFORMATION, false, id as u32).unwrap();
            let shown = GetThreadPriority(thread);
            let _ = CloseHandle(thread);
            shown
        }
    }

    /// Each worker joins MMCSS's "Pro Audio" (time critical, 15) itself, and its jobs take no
    /// memory. MMCSS takes a limited number of threads of a process (32 by default): past it
    /// the workers are let go, and the caller does their jobs. Those that leave give their
    /// place back.
    #[test]
    fn workers_join_pro_audio_and_past_what_mmcss_takes_the_rest_are_let_go() {
        if std::env::var("MELOET_ENGINE_RT").is_ok_and(|v| v == "off") {
            eprintln!("MELOET_ENGINE_RT=off: not tried");
            return;
        }
        let mut three = Crew::new(3, CrewPriority::RealTime, Scratch::new);
        settle(&three);
        assert_eq!(three.fit(), 3, "MMCSS refused a worker");
        assert!(three.thread_ids().iter().all(|&id| shown(id) == 15));
        let mut own = Scratch::new();
        let jobs: Vec<u16> = (0..96).collect();
        let before = common::audio_block_counts();
        {
            let _block = meloet_engine::rt::enter();
            for round in 0..500 {
                if round % 50 == 0 {
                    std::thread::sleep(Duration::from_micros(300));
                }
                three.run(
                    &jobs,
                    &[0],
                    3,
                    &mut own,
                    u64::MAX,
                    &|job, s: &mut Scratch| {
                        s.buf[job] += 1.0;
                    },
                );
            }
        }
        assert_eq!(common::audio_block_counts(), before);
        assert!(three.totals().jobs_on_workers > 0);

        let mut many = Crew::new(40, CrewPriority::RealTime, Scratch::new);
        settle(&many);
        let fit = many.fit();
        let ids = many.thread_ids();
        eprintln!("{fit} of 40 more workers joined Pro Audio (3 had joined before)");
        assert!(fit >= 1);
        if fit < 40 {
            assert!(all_ended(&ids[fit..]), "a worker MMCSS refused still runs");
        }
        assert!(ids[..fit].iter().all(|&id| shown(id) == 15));
        let hits: Vec<AtomicU32> = (0..96).map(|_| AtomicU32::new(0)).collect();
        let jobs: Vec<u16> = (0..96).collect();
        many.run(&jobs, &[], 40, &mut Scratch::new(), u64::MAX, &|job, _| {
            hits[job].fetch_add(1, SeqCst);
        });
        assert!(hits.iter().all(|hit| hit.load(SeqCst) == 1));

        drop(many);
        drop(three);
        assert!(all_ended(&ids[..fit]));
        let again = Crew::new(fit + 3, CrewPriority::RealTime, Scratch::new);
        settle(&again);
        assert_eq!(again.fit(), fit + 3, "a place was not given back");
    }
}
