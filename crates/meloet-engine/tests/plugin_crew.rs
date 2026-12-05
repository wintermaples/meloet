//! Plugin slots with the crew (docs/architecture.md 27-41): the 16 slots of one host process
//! are asked and waited for from the audio thread and 7 workers at once, and the host's
//! threads answer them side by side. No answer is lost and no slot is stopped; when the host
//! does not answer, every waiting thread gives up at the block's deadline and the tracks
//! without a plugin are whole; nothing is allocated on any thread.
//!
//! The threads run at a normal priority. For measurements, `MELOET_TEST_CREW=mmcss` (Windows)
//! puts the test's thread, the workers and the host's threads in MMCSS's task "Pro Audio", as
//! the audio threads of meloet and of a host process are; MMCSS takes 32 threads of a process,
//! so run them one at a time (`--test-threads 1`).

// The plugin's end of the tests sleeps (a slow or frozen host) and keeps its seats behind
// mutexes it only ever tries; the engine's side does neither.
#![allow(clippy::disallowed_methods, clippy::disallowed_types)]

mod common;

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use meloet_engine::crew::CrewPriority;
use meloet_engine::{
    BlockTiming, Engine, EngineCommand, EngineConfig, EngineHandle, EngineParts, Instrument,
    InstrumentEvent, MixStrip, PluginBlock, PluginEffect, PluginInstrument, PluginSlot,
    PluginWatch, Sequence, SequenceEvent,
};
use meloet_os::clock::monotonic_ns;
use meloet_plugin::ipc::{Bell, EngineEnd, Geometry, Mapping, PluginEnd};

const RATE: u32 = 48_000;
/// Long blocks, so that their deadline (most of a block: 77 ms) is far away. A busy PC still
/// passes it now and then: a thread that yields or sleeps for less than a millisecond can be
/// away for a whole turn of the scheduler (on Windows 10 to 35 ms).
const FRAMES: usize = 4096;
const BLOCK_NS: u64 = FRAMES as u64 * 1_000_000_000 / RATE as u64;
/// Tracks 0 to 9 sound with a plugin: slots 0 to 9.
const INSTRUMENTS: usize = 10;
/// Tracks 10 to 15 sound by themselves and have a plugin as their effect: slots 10 to 15.
const EFFECTS: usize = 6;
/// Tracks 16 and 17 have no plugin.
const PLAIN: usize = 2;
const SLOTS: usize = INSTRUMENTS + EFFECTS;
const WORKERS: usize = 7;
/// The audio threads of a real host process (`MOST_THREADS` of meloet-plughost).
const HOST_THREADS: usize = 4;
const NOBODY: u32 = u32::MAX;

const GEOMETRY: Geometry = Geometry {
    max_frames: FRAMES as u32,
    channels: 2,
    slots: SLOTS as u32,
    to_plugin_events: 256,
    from_plugin_events: 16,
};

/// Whether the threads join MMCSS (`MELOET_TEST_CREW=mmcss`).
fn mmcss() -> bool {
    cfg!(windows) && std::env::var("MELOET_TEST_CREW").is_ok_and(|v| v == "mmcss")
}

/// The calling thread joins MMCSS's "Pro Audio", where [`mmcss`] says so.
fn join_mmcss() {
    if mmcss() {
        let ask = meloet_os::rt::Ask {
            priority: 20,
            reset_on_fork: true,
            guard: false,
        };
        meloet_os::rt::by_limit(meloet_os::rt::thread_id(), ask).expect("MMCSS takes the thread");
    }
}

/// What the plugin of an instrument slot gives on every frame.
fn voice(slot: usize) -> f32 {
    (slot + 1) as f32 / 256.0
}

/// What a track that sounds by itself gives on every frame; a plugin effect halves it.
const FLAT: f32 = 1.0 / 16.0;

/// Every frame of the output while every slot answers.
fn all_answered() -> f32 {
    (0..INSTRUMENTS).map(voice).sum::<f32>() + (EFFECTS as f32 * 0.5 + PLAIN as f32) * FLAT
}

/// Every frame of the output while no slot answers: the plugin instruments are silent and
/// the plugin effects let the sound through.
const NONE_ANSWERED: f32 = (EFFECTS + PLAIN) as f32 * FLAT;

/// What a frame of the output has more than [`all_answered`] where `slot` went without its
/// answer: its instrument is silent there, its effect lets the sound through.
fn hole(slot: usize) -> f32 {
    if slot < INSTRUMENTS {
        -voice(slot)
    } else {
        0.5 * FLAT
    }
}

struct Flat;

impl Instrument for Flat {
    fn prepare(&mut self, _sample_rate: f32, _max_frames: usize) {}
    fn event(&mut self, _ev: InstrumentEvent) {}
    fn render(&mut self, left: &mut [f32], right: &mut [f32]) {
        left.fill(FLAT);
        right.fill(FLAT);
    }
    fn reset(&mut self) {}
}

/// The host process's side as `rt.rs` of meloet-plughost runs it: [`HOST_THREADS`] threads
/// sleep on the bell, and each runs whatever block is asked for at a seat no other thread is
/// at.
struct FakeHost {
    shared: Arc<HostShared>,
    threads: Vec<JoinHandle<()>>,
}

struct HostShared {
    map: Arc<Mapping>,
    seats: Vec<Mutex<PluginEnd>>,
    quit: AtomicBool,
    /// No thread takes a request any more, as in a process that got SIGSTOP.
    frozen: AtomicBool,
    /// The slot whose plugin never comes back from its next block.
    hangs: AtomicU32,
    /// Threads spin, yield and sleep for random times around their blocks.
    jitter: AtomicBool,
    /// How long each plugin takes for a block, in nanoseconds.
    takes_ns: AtomicU64,
    /// The frames answered at each slot.
    frames: Vec<AtomicU64>,
    /// The threads that have had their first turn.
    running: AtomicU32,
}

impl FakeHost {
    fn start(map: &Arc<Mapping>) -> FakeHost {
        let shared = Arc::new(HostShared {
            map: map.clone(),
            seats: (0..SLOTS as u32)
                .map(|slot| Mutex::new(PluginEnd::new(map.clone(), slot).unwrap()))
                .collect(),
            quit: AtomicBool::new(false),
            frozen: AtomicBool::new(false),
            hangs: AtomicU32::new(NOBODY),
            jitter: AtomicBool::new(false),
            takes_ns: AtomicU64::new(0),
            frames: (0..SLOTS).map(|_| AtomicU64::new(0)).collect(),
            running: AtomicU32::new(0),
        });
        let threads = (0..HOST_THREADS)
            .map(|n| {
                let shared = shared.clone();
                std::thread::spawn(move || shared.run(n as u64))
            })
            .collect();
        // A host process has said that it is there before anything is asked of its slots. On
        // a busy PC a new thread can wait for its first turn for longer than two blocks take,
        // and a host that takes nothing for that long is one that is gone.
        while shared.running.load(Relaxed) < HOST_THREADS as u32 {
            std::thread::sleep(Duration::from_millis(1));
        }
        FakeHost { shared, threads }
    }

    fn answered(&self, slot: usize) -> u64 {
        self.shared.frames[slot].load(Relaxed)
    }

    /// The host process is gone: nothing answers any more.
    fn stop(&mut self) {
        self.shared.quit.store(true, Relaxed);
        Bell::new(self.shared.map.clone()).ring();
        for thread in self.threads.drain(..) {
            thread.join().unwrap();
        }
    }
}

impl Drop for FakeHost {
    fn drop(&mut self) {
        self.stop();
    }
}

impl HostShared {
    fn run(&self, thread: u64) {
        let bell = Bell::new(self.map.clone());
        let mut random =
            0x9e37_79b9_7f4a_7c15u64 ^ (thread + 1).wrapping_mul(0xd1b5_4a32_d192_ed03);
        let mut buffer = vec![0.0f32; FRAMES];
        join_mmcss();
        self.running.fetch_add(1, Relaxed);
        while !self.quit.load(Relaxed) {
            let seen = bell.count();
            if self.frozen.load(Relaxed) {
                std::thread::sleep(Duration::from_millis(1));
                continue;
            }
            let mut worked = false;
            for (slot, seat) in self.seats.iter().enumerate() {
                let Ok(mut end) = seat.try_lock() else {
                    continue;
                };
                let Some(block) = end.take_request() else {
                    continue;
                };
                if self.hangs.load(Relaxed) == slot as u32 {
                    // Inside the plugin for good, at the seat and with the request.
                    while !self.quit.load(Relaxed) {
                        std::thread::sleep(Duration::from_millis(1));
                    }
                    meloet_os::rt::leave();
                    return;
                }
                while end.pop_event().is_some() {}
                let buffer = &mut buffer[..block.frames];
                for channel in 0..2 {
                    if slot < INSTRUMENTS {
                        buffer.fill(voice(slot));
                    } else {
                        end.read_input(channel, buffer);
                        buffer.iter_mut().for_each(|x| *x *= 0.5);
                    }
                    end.write_output(channel, buffer);
                }
                if self.jitter.load(Relaxed) {
                    random ^= random << 13;
                    random ^= random >> 7;
                    random ^= random << 17;
                    match random % 16 {
                        0 => std::thread::sleep(Duration::from_micros(random >> 8 & 0xff)),
                        1 | 2 => std::thread::yield_now(),
                        3..=5 => (0..random >> 8 & 0xfff).for_each(|_| std::hint::spin_loop()),
                        _ => {}
                    }
                }
                let takes = self.takes_ns.load(Relaxed);
                if takes > 0 {
                    std::thread::sleep(Duration::from_nanos(takes));
                }
                self.frames[slot].fetch_add(block.frames as u64, Relaxed);
                end.finish();
                worked = true;
            }
            if !worked {
                bell.wait(seen, 20_000_000);
            }
        }
        meloet_os::rt::leave();
    }
}

struct Rig {
    engine: Engine,
    handle: EngineHandle,
    map: Arc<Mapping>,
    host: FakeHost,
    watches: Vec<Arc<PluginWatch>>,
    /// The engine's word on its block: the deadline of the one rendered last.
    block: Arc<PluginBlock>,
    out: Vec<f32>,
}

impl Rig {
    /// Seven workers that take part in every block.
    fn new() -> Rig {
        let mut rig = Rig::with(WORKERS);
        rig.engine.crew_always();
        rig
    }

    /// `workers` that take part when the engine finds the work worth sharing, as in a stream.
    fn with(workers: usize) -> Rig {
        let map = Arc::new(Mapping::create(GEOMETRY).unwrap());
        let EngineParts {
            mut engine,
            mut handle,
            ..
        } = Engine::new(EngineConfig {
            sample_rate: RATE,
            max_frames: FRAMES,
            max_tracks: SLOTS + PLAIN,
            workers,
            worker_priority: match mmcss() {
                true => CrewPriority::RealTime,
                false => CrewPriority::Normal,
            },
        });
        join_mmcss();
        let until = std::time::Instant::now() + Duration::from_secs(5);
        while engine.crew_fit() < workers && std::time::Instant::now() < until {
            std::thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(engine.crew_fit(), workers);
        engine.prepare(RATE);
        let block = handle.plugin_block().clone();
        let mut watches = Vec::new();
        let mut slot = |at: usize| {
            let end = EngineEnd::new(map.clone(), at as u32).unwrap();
            let (slot, watch) = PluginSlot::new(end, block.clone(), 0);
            watches.push(watch);
            slot
        };
        for track in 0..INSTRUMENTS {
            let instrument = Box::new(PluginInstrument(slot(track)));
            assert!(handle.swap_instrument(track, instrument).is_ok());
        }
        for track in INSTRUMENTS..SLOTS + PLAIN {
            assert!(handle.swap_instrument(track, Box::new(Flat)).is_ok());
        }
        for track in INSTRUMENTS..SLOTS {
            let effect = Box::new(PluginEffect(slot(track)));
            let strip = MixStrip::Track(track);
            assert!(handle.set_effect(strip, 0, Some(effect)).is_ok());
        }
        let host = FakeHost::start(&map);
        Rig {
            engine,
            handle,
            map,
            host,
            watches,
            block,
            out: vec![0.0; FRAMES * 2],
        }
    }

    /// One block; how long it took, in nanoseconds.
    fn block(&mut self) -> u64 {
        let began = monotonic_ns();
        self.engine.process(&mut self.out, BlockTiming::default());
        let took = monotonic_ns() - began;
        self.handle.drop_retired();
        took
    }

    /// A few blocks with every slot answering: the fades of the first ones are over.
    fn settle(&mut self) {
        for _ in 0..4 {
            self.block();
        }
        self.sounds(all_answered(), "settled");
        self.unanswered(|_, n| n == 0, "settled");
    }

    #[track_caller]
    fn sounds(&self, value: f32, when: &str) {
        let off = self.out.iter().position(|x| (x - value).abs() > 1e-5);
        assert_eq!(
            off.map(|at| (at / 2, self.out[at])),
            None,
            "{when}: not {value} on every frame"
        );
    }

    /// Every frame is [`all_answered`] but for the holes of some of `slots`: nothing else is
    /// ever in the output, whichever answers were missed.
    #[track_caller]
    fn sounds_but_for(&self, slots: &[usize], when: &str) {
        let mut values = vec![all_answered()];
        for &slot in slots {
            let with: Vec<f32> = values.iter().map(|value| value + hole(slot)).collect();
            values.extend(with);
            values.sort_by(f32::total_cmp);
            values.dedup();
        }
        let off = (self.out.iter()).position(|x| !values.iter().any(|v| (x - v).abs() <= 1e-5));
        assert_eq!(
            off.map(|at| (at / 2, self.out[at])),
            None,
            "{when}: not {} but for the holes of {slots:?} on every frame",
            all_answered()
        );
    }

    fn counts(&self) -> Vec<u64> {
        self.watches.iter().map(|w| w.unanswered()).collect()
    }

    #[track_caller]
    fn unanswered(&self, right: impl Fn(usize, u64) -> bool, when: &str) {
        let counts = self.counts();
        assert!(
            counts.iter().enumerate().all(|(slot, n)| right(slot, *n)),
            "{when}: unanswered {counts:?}"
        );
    }

    fn stopped(&self) -> usize {
        self.watches.iter().filter(|w| w.stopped()).count()
    }

    fn end(mut self) {
        assert_eq!(common::audio_block_counts(), (0, 0));
        self.host.stop();
        drop(self.engine);
        while self.handle.take_retired().is_some() || self.handle.take_retired_effect().is_some() {}
    }
}

/// A block in which threads waited for answers that did not come: it ends at the deadline
/// (0.9 of the block), not before and not long after.
#[track_caller]
fn ended_at_the_deadline(took: u64, when: &str) {
    assert!(
        (BLOCK_NS * 8 / 10..BLOCK_NS * 5 / 2).contains(&took),
        "{when}: {} ms",
        took / 1_000_000
    );
}

/// A block in which nothing was waited for long.
#[track_caller]
fn did_not_wait(took: u64, when: &str) {
    assert!(took < BLOCK_NS / 2, "{when}: {} ms", took / 1_000_000);
}

/// 10 000 blocks of a playing song. Every track is cut at its own keys, so most blocks ask
/// each plugin several times: the first stretch ahead, from the audio thread, the others from
/// the thread that has the track's job. Both sides spin, yield and sleep at random.
///
/// A block in which every slot is answered is whole. The only other block there may be is
/// one that outlasted its deadline, on a PC too busy to give these threads their turns in
/// time: what is asked of a slot from then on is not waited for, so the block ends, and where
/// a slot went without its answer its instrument is silent and its effect lets the sound
/// through (docs/architecture.md 20-2). That is all such a block may differ in, each of its
/// slots says so in its count, and few blocks are such blocks.
#[test]
fn sixteen_slots_of_one_host_answer_eight_threads_for_ten_thousand_blocks() {
    const BLOCKS: usize = 10_000;
    /// One block in this many may outlast its deadline. More than a PC far too busy made
    /// late (16 CPUs with 16 threads that never sleep, a build and four more of this test:
    /// one block in 50, in the worst of 50 runs one in 10), and far from every block, which
    /// is what a fault that makes the threads wait for nothing would come to.
    const MOST_LATE: usize = 4;
    let mut rig = Rig::new();
    // At 120 a tick is 12.5 frames: a key or a key let go every 1 200 to 7 800 frames, at
    // other places on every track.
    let ticks = (BLOCKS * FRAMES) as u64 * 2 / 25 + 1;
    for track in 0..SLOTS + PLAIN {
        let every = 97 + 31 * track as u64;
        let events = (0..ticks / every)
            .map(|n| SequenceEvent {
                tick: n * every + 5 + track as u64,
                event: match n % 2 {
                    0 => InstrumentEvent::NoteOn {
                        note: 60,
                        velocity: 100,
                    },
                    _ => InstrumentEvent::NoteOff { note: 60 },
                },
            })
            .collect();
        assert!(
            rig.handle
                .swap_sequence(track, Sequence::new(events))
                .is_ok()
        );
    }
    rig.host.shared.jitter.store(true, Relaxed);
    assert!(rig.handle.send(EngineCommand::Play { from: 0 }).is_ok());

    // The blocks in which each slot went without an answer, and whether the last was one.
    let mut missed = [0u64; SLOTS];
    let mut missed_last = [false; SLOTS];
    let mut late_blocks = 0;
    let mut counts = rig.counts();
    for block in 0..BLOCKS {
        if block % 250 == 0 {
            rig.engine.crew_jitter(1 + (block / 250) as u64);
        }
        rig.block();
        let ended = monotonic_ns();
        let when = format!("block {block}");
        let before = std::mem::replace(&mut counts, rig.counts());
        let late: Vec<usize> = (0..SLOTS).filter(|s| counts[*s] != before[*s]).collect();
        if late.is_empty() {
            missed_last = [false; SLOTS];
            if block >= 2 {
                rig.sounds(all_answered(), &when);
            }
            continue;
        }
        // An answer is given up on at the block's deadline and not before. (A slot that was
        // left behind in the block before may be given up on at once: the host's thread has
        // had its request for too long.)
        if late.iter().any(|slot| !missed_last[*slot]) {
            let deadline = rig.block.deadline_ns();
            assert!(
                ended >= deadline,
                "{when}: {late:?} unanswered {} us before the deadline",
                (deadline - ended) / 1_000
            );
        }
        assert!(
            !rig.map.is_stopped() && rig.stopped() == 0,
            "{when}: stopped"
        );
        if block >= 2 {
            rig.sounds_but_for(&late, &when);
        }
        missed_last = [false; SLOTS];
        for &slot in &late {
            missed[slot] += 1;
            missed_last[slot] = true;
        }
        late_blocks += 1;
    }

    eprintln!("{late_blocks} blocks outlasted their deadline; slots unanswered in {missed:?}");
    assert!(
        late_blocks <= BLOCKS / MOST_LATE,
        "{late_blocks} late blocks"
    );
    assert_eq!(rig.stopped(), 0);
    assert!(!rig.map.is_stopped());
    // Every frame of every block went through every plugin once, but for the blocks in which
    // the slot went without an answer: what was left of those was not asked for, or its
    // answer is still on its way.
    let all = (BLOCKS * FRAMES) as u64;
    for (slot, missed) in missed.iter().enumerate() {
        let answered = rig.host.answered(slot);
        assert!(
            (all.saturating_sub(missed * FRAMES as u64)..=all).contains(&answered),
            "slot {slot}: {answered} of {all} frames answered, {missed} blocks missed"
        );
    }
    let meters = rig.handle.meters();
    assert!(meters.crew_batches() >= BLOCKS as u64);
    assert!(meters.track_stretches() > (BLOCKS * (SLOTS + PLAIN) * 2) as u64);
    rig.end();
}

/// Plugins that take 10 ms for each block, in blocks of 85 ms. Alone, the audio thread sleeps
/// for the six effects one after another on top of the instruments, and passes the deadline
/// in every block. Shared out, the threads sleep for them side by side and the block fits.
/// Those sleeps are the plugins' time, not workers that are late: the workers are not sent
/// off, and stay in for the sound to be whole.
#[test]
fn plugins_that_take_their_time_do_not_send_the_workers_off() {
    const BLOCKS: usize = 60;
    const TAKES_NS: u64 = 10_000_000;
    /// The blocks until the work is found worth sharing, and the ones the answers left
    /// behind before that take to be caught up with.
    const SETTLE: usize = 20;

    let mut alone = Rig::with(0);
    alone.settle();
    alone.host.shared.takes_ns.store(TAKES_NS, Relaxed);
    for _ in 0..BLOCKS {
        alone.block();
    }
    let unanswered_alone: u64 = alone.watches.iter().map(|w| w.unanswered()).sum();
    assert_eq!(alone.handle.meters().crew_batches(), 0);
    alone.end();

    let mut rig = Rig::with(WORKERS);
    rig.settle();
    rig.host.shared.takes_ns.store(TAKES_NS, Relaxed);
    let meters = rig.handle.meters().clone();
    let mut settled = 0;
    for block in 0..BLOCKS {
        if block == SETTLE {
            settled = rig.watches.iter().map(|w| w.unanswered()).sum();
        }
        let took = rig.block();
        if block >= SETTLE {
            rig.sounds(all_answered(), &format!("block {block}"));
            assert!(
                took < BLOCK_NS * 9 / 10,
                "block {block}: {} ms",
                took / 1_000_000
            );
        }
    }
    let unanswered: u64 = rig.watches.iter().map(|w| w.unanswered()).sum();
    let waited = meters.crew_waited_ns();
    let said = format!(
        "unanswered {unanswered} (alone {unanswered_alone}), late {}, sent off {}, waited {} ms",
        meters.crew_late(),
        meters.crew_backoffs(),
        waited / 1_000_000,
    );
    eprintln!("{said}");
    assert_eq!(meters.crew_backoffs(), 0, "{said}");
    assert!(meters.crew_threads() >= 2, "{said}");
    // The audio thread did wait for workers, for longer than three late blocks take: all
    // of it for plugins.
    assert!(waited > 10 * TAKES_NS, "{said}");
    assert_eq!(meters.crew_late(), 0, "{said}");
    assert_eq!(unanswered, settled, "{said}");
    assert!(unanswered < unanswered_alone / 2, "{said}");
    assert_eq!(rig.stopped(), 0);
    rig.end();
}

/// The host process freezes (SIGSTOP, or every thread of it stuck): each thread that waits
/// for one of its slots gives up at the block's deadline, the block after waits once more and
/// stops all 16 slots, and from then on nothing is waited for. The tracks without a plugin
/// are whole all the time.
#[test]
fn a_frozen_host_costs_every_thread_the_deadline_and_no_more() {
    let mut rig = Rig::new();
    rig.settle();
    rig.host.shared.frozen.store(true, Relaxed);
    // Whatever a thread of the host was just doing is over.
    std::thread::sleep(Duration::from_millis(20));

    let took = rig.block();
    ended_at_the_deadline(took, "the first block without answers");
    rig.sounds(NONE_ANSWERED, "the first block without answers");
    rig.unanswered(|_, n| n == 1, "the first block without answers");
    assert_eq!(rig.stopped(), 0);

    let took = rig.block();
    ended_at_the_deadline(took, "the second block without answers");
    rig.sounds(NONE_ANSWERED, "the second block without answers");
    // The slots whose thread slept for the answer once more count it; those whose turn came
    // after the mapping was stopped do not.
    rig.unanswered(|_, n| n == 1 || n == 2, "the second block without answers");
    assert_eq!(rig.stopped(), SLOTS);
    assert!(rig.map.is_stopped());

    let before: Vec<u64> = rig.watches.iter().map(|w| w.unanswered()).collect();
    for _ in 0..3 {
        let took = rig.block();
        did_not_wait(took, "stopped");
        rig.sounds(NONE_ANSWERED, "stopped");
    }
    rig.unanswered(|slot, n| n == before[slot], "stopped");
    rig.end();
}

/// One plugin never comes back from a block. Its slot costs two blocks their deadline and is
/// not slept for after that; the other 15 slots are answered by the host's other threads all
/// the while. After `HANG_MS` the slot is stopped, and the others with it.
#[test]
fn a_plugin_that_hangs_leaves_the_other_slots_answered_until_it_is_stopped() {
    const HUNG: usize = 3;
    let mut rig = Rig::new();
    rig.settle();
    rig.host.shared.hangs.store(HUNG as u32, Relaxed);
    let without = all_answered() - voice(HUNG);
    let hung = monotonic_ns();

    for block in 0..2 {
        let took = rig.block();
        ended_at_the_deadline(took, &format!("block {block} of the hang"));
        rig.sounds(without, &format!("block {block} of the hang"));
    }
    rig.unanswered(
        |slot, n| n == if slot == HUNG { 2 } else { 0 },
        "two blocks",
    );
    assert_eq!(rig.stopped(), 0);

    // No sleep for it from here on. (A block is 85 ms of sound; they run faster here.)
    let mut blocks = 0;
    while !rig.watches[HUNG].stopped() {
        assert!(
            monotonic_ns() - hung < 8_000_000_000,
            "not stopped after 8 s ({blocks} blocks)"
        );
        std::thread::sleep(Duration::from_millis(2));
        let took = rig.block();
        if rig.map.is_stopped() {
            break;
        }
        did_not_wait(took, "the hang goes on");
        rig.sounds(without, "the hang goes on");
        rig.unanswered(|slot, n| slot == HUNG || n == 0, "the hang goes on");
        blocks += 1;
    }
    assert!(monotonic_ns() - hung >= 4_900_000_000, "{blocks} blocks");
    assert!(blocks > 100);

    for _ in 0..2 {
        did_not_wait(rig.block(), "stopped");
    }
    assert_eq!(rig.stopped(), SLOTS);
    rig.sounds(NONE_ANSWERED, "stopped");
    // An instrument that was asked ahead in the block the mapping was stopped in counts
    // that block.
    rig.unanswered(|slot, n| slot == HUNG || n <= 1, "stopped");
    rig.end();
}

/// The host process ends while threads wait for it, and the control side says so in the
/// middle of the block: that block still ends at its deadline, and the next waits for
/// nothing.
#[test]
fn a_host_that_ends_in_the_middle_of_a_block_costs_one_deadline() {
    let mut rig = Rig::new();
    rig.settle();
    rig.host.stop();
    let marker = {
        let map = rig.map.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(20));
            map.mark_stopped();
        })
    };
    let took = rig.block();
    marker.join().unwrap();
    ended_at_the_deadline(took, "the block it ended in");
    rig.sounds(NONE_ANSWERED, "the block it ended in");
    // The instruments were asked before the process was known to be gone. An effect whose
    // turn came after that was not asked at all.
    let once = |slot: usize, n: u64| n == 1 || (slot >= INSTRUMENTS && n == 0);
    rig.unanswered(once, "the block it ended in");

    for _ in 0..3 {
        did_not_wait(rig.block(), "stopped");
        rig.sounds(NONE_ANSWERED, "stopped");
    }
    assert_eq!(rig.stopped(), SLOTS);
    rig.unanswered(once, "stopped");
    rig.end();
}
