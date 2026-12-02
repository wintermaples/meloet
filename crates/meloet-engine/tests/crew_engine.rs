//! The engine with workers (docs/architecture.md 27-41): a small song stays on the audio
//! thread and a dense one is shared out; a worker that keeps the audio thread waiting makes
//! the block late but never wrong, and after three late blocks the audio thread works alone
//! for a while; nothing is allocated on any thread, also while instruments and effects are
//! swapped.

// The instruments of these tests burn time and sleep (a slow track); the engine never does.
#![allow(clippy::disallowed_methods)]

mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::time::{Duration, Instant};

use meloet_engine::crew::CrewPriority;
use meloet_engine::{
    BlockTiming, Effect, EffectContext, Engine, EngineCommand, EngineConfig, EngineParts,
    Instrument, InstrumentEvent, MixStrip, Sequence, SequenceEvent,
};

/// Blocks as a sound card gives them.
const RATE: u32 = 48_000;
const BLOCK: usize = 256;
/// Blocks of 256 ms for the tests that time the work. Every share of a block the engine goes
/// by (a tenth waited to be late, 15 % and 25 % of work to share) is then many milliseconds,
/// far more than a busy PC keeps a thread waiting; in blocks of 5 ms, other builds running at
/// the same time make blocks late by themselves.
const TIMED_RATE: u32 = 4_000;
const TIMED_BLOCK: usize = 1_024;
const TIMED: Duration = Duration::from_millis(TIMED_BLOCK as u64 * 1_000 / TIMED_RATE as u64);
/// How long the slow track sleeps on a worker: about four times the wait that makes a timed
/// block late.
const SLOW: Duration = Duration::from_millis(100);
const TRACKS: usize = 8;
/// What each track gives on every frame, and what all of them come to.
const EACH: f32 = 1.0 / 64.0;
const ALL: f32 = TRACKS as f32 * EACH;

/// The same value on every frame, after `work` of busy work for each call. `slow`: while it
/// says so, a call on a worker's thread sleeps for [`SLOW`] first.
struct Busy {
    work: Duration,
    slow: Option<Arc<AtomicBool>>,
    /// Calls that slept.
    slept: Arc<AtomicU64>,
}

impl Instrument for Busy {
    fn prepare(&mut self, _sample_rate: f32, _max_frames: usize) {}
    fn event(&mut self, _ev: InstrumentEvent) {}
    fn render(&mut self, left: &mut [f32], right: &mut [f32]) {
        let on_worker = || {
            let thread = std::thread::current();
            thread.name().is_some_and(|n| n.starts_with("meloet-crew"))
        };
        if (self.slow.as_ref()).is_some_and(|slow| slow.load(Relaxed)) && on_worker() {
            std::thread::sleep(SLOW);
            self.slept.fetch_add(1, Relaxed);
        }
        let began = Instant::now();
        while began.elapsed() < self.work {
            std::hint::spin_loop();
        }
        left.fill(EACH);
        right.fill(EACH);
    }
    fn reset(&mut self) {}
}

/// Leaves the sound as it is.
struct Thru;

impl Effect for Thru {
    fn prepare(&mut self, _sample_rate: f32, _max_frames: usize) {}
    fn set_param(&mut self, _index: u32, _value: f32) {}
    fn process(&mut self, _left: &mut [f32], _right: &mut [f32], _ctx: &EffectContext) {}
    fn reset(&mut self) {}
}

struct Rig {
    parts: EngineParts,
    rate: u32,
    out: Vec<f32>,
    slow: Arc<AtomicBool>,
    slept: Arc<AtomicU64>,
    /// Instruments are swapped: the one that goes fades out under the one that comes.
    swapping: bool,
}

impl Rig {
    /// Timed blocks, with tracks that together take `share` of a block.
    fn timed(share: f64) -> Rig {
        let work = TIMED.mul_f64(share / TRACKS as f64);
        Rig::new(TIMED_RATE, TIMED_BLOCK, work)
    }

    /// [`TRACKS`] tracks that each take `work` a block of `frames` at `rate`, with 3 workers
    /// at the priority they start with (all can take part at once).
    fn new(rate: u32, frames: usize, work: Duration) -> Rig {
        let parts = Engine::new(EngineConfig {
            sample_rate: rate,
            max_frames: 1024,
            max_tracks: 16,
            workers: 3,
            worker_priority: CrewPriority::Normal,
        });
        assert_eq!(parts.engine.crew_fit(), 3);
        let mut rig = Rig {
            parts,
            rate,
            out: vec![0.0; frames * 2],
            slow: Arc::new(AtomicBool::new(false)),
            slept: Arc::new(AtomicU64::new(0)),
            swapping: false,
        };
        for track in 0..TRACKS {
            // The last track is the slow one.
            let slow = (track == TRACKS - 1).then(|| rig.slow.clone());
            rig.busy(track, work, slow);
        }
        rig
    }

    fn busy(&mut self, track: usize, work: Duration, slow: Option<Arc<AtomicBool>>) {
        let busy = Box::new(Busy {
            work,
            slow,
            slept: self.slept.clone(),
        });
        assert!(self.parts.handle.swap_instrument(track, busy).is_ok());
    }

    fn send(&mut self, command: EngineCommand) {
        assert!(self.parts.handle.send(command).is_ok(), "command ring full");
    }

    /// One block; every frame of it is whole.
    fn block(&mut self) {
        let out = &mut self.out;
        self.parts.engine.process(out, BlockTiming::default());
        self.parts.handle.drop_retired();
        let most = match self.swapping {
            true => 2.0 * ALL + 1e-4,
            false => ALL,
        };
        assert!(
            out.iter().all(|x| (ALL - 1e-4..=most).contains(x)),
            "a track is missing or twice in the sum: {:?}",
            &out[..4]
        );
    }

    fn blocks(&mut self, blocks: usize) {
        for _ in 0..blocks {
            self.block();
        }
    }

    /// Blocks for `seconds` of the song.
    fn seconds(&mut self, seconds: f64) {
        let frames = self.out.len() / 2;
        self.blocks((seconds * f64::from(self.rate) / frames as f64).ceil() as usize);
    }
}

#[test]
fn a_small_song_never_wakes_a_worker() {
    let mut rig = Rig::timed(0.0);
    rig.blocks(1_000);
    let meters = rig.parts.handle.meters();
    assert_eq!(meters.crew_batches(), 0);
    assert_eq!(meters.crew_woken(), 0);
    assert_eq!(meters.crew_threads(), 1);
    assert_eq!(common::audio_block_counts(), (0, 0));
}

#[test]
fn a_dense_song_is_shared_out_and_a_light_one_again_is_not() {
    // 8 tracks of 12.8 ms in blocks of 256 ms: 40 % of a block.
    let mut rig = Rig::timed(0.4);
    rig.seconds(4.0);
    let meters = rig.parts.handle.meters().clone();
    assert!(meters.crew_batches() > 0);
    assert!(meters.crew_threads() >= 2, "{}", meters.crew_threads());
    // Light again: after a second of that the audio thread is alone.
    rig.swapping = true;
    for track in 0..TRACKS {
        rig.busy(track, Duration::ZERO, None);
    }
    rig.seconds(6.0);
    assert_eq!(meters.crew_threads(), 1);
    let batches = meters.crew_batches();
    rig.blocks(100);
    assert_eq!(meters.crew_batches(), batches);
    assert_eq!(common::audio_block_counts(), (0, 0));
}

/// A track that sleeps on a worker: the audio thread waits for it (the block is late, and
/// whole), the late blocks are counted, after three within a second the audio thread works
/// alone, and after the pause the workers are back.
#[test]
fn a_late_worker_makes_blocks_late_not_wrong_and_is_left_out_for_a_while() {
    let mut rig = Rig::timed(0.4);
    rig.seconds(4.0);
    let meters = rig.parts.handle.meters().clone();
    assert!(meters.crew_threads() >= 2);
    assert_eq!((meters.crew_late(), meters.crew_backoffs()), (0, 0));
    assert_eq!(meters.crew_pause_s(), 0);

    rig.slow.store(true, Relaxed);
    let mut blocks = 0;
    while meters.crew_backoffs() == 0 {
        rig.block();
        blocks += 1;
        assert!(
            blocks < 200,
            "the slow track never held the audio thread up"
        );
    }
    assert!(meters.crew_late() >= 3, "{}", meters.crew_late());
    assert_eq!(meters.crew_pause_s(), 5);
    assert!(rig.slept.load(Relaxed) >= 3);
    assert!(meters.crew_waited_ns() >= 3 * TIMED.as_nanos() as u64 / 10);
    // Alone now: nothing is handed out, however slow a worker would be.
    let (batches, slept) = (meters.crew_batches(), rig.slept.load(Relaxed));
    rig.seconds(1.0);
    assert_eq!(meters.crew_threads(), 1);
    assert_eq!(meters.crew_batches(), batches);
    assert_eq!(rig.slept.load(Relaxed), slept);

    // The pause is 5 s of blocks; then the workers take part again.
    rig.slow.store(false, Relaxed);
    rig.seconds(5.0);
    assert!(meters.crew_threads() >= 2);
    assert!(meters.crew_batches() > batches);
    assert_eq!(meters.crew_backoffs(), 1);
    assert_eq!(common::audio_block_counts(), (0, 0));
}

/// Two seconds of a song that is always shared out, with instruments and effects swapped, an
/// effect passed by, a track sent to a folder and the folder cleared meanwhile: nothing is
/// allocated or freed inside a block on any thread, and every block is whole.
#[test]
fn nothing_is_allocated_on_any_thread_while_things_are_swapped() {
    let mut rig = Rig::new(RATE, BLOCK, Duration::from_micros(20));
    rig.parts.engine.crew_always();
    rig.swapping = true;
    for track in 0..TRACKS {
        let events = (0..64)
            .map(|n| SequenceEvent {
                tick: n * 60 + track as u64 * 7,
                event: match n % 2 {
                    0 => InstrumentEvent::NoteOn {
                        note: 60,
                        velocity: 100,
                    },
                    _ => InstrumentEvent::NoteOff { note: 60 },
                },
            })
            .collect();
        let sequence = Sequence::new(events);
        assert!(rig.parts.handle.swap_sequence(track, sequence).is_ok());
        let thru: Box<dyn Effect> = Box::new(Thru);
        let strip = MixStrip::Track(track);
        assert!(rig.parts.handle.set_effect(strip, 0, Some(thru)).is_ok());
    }
    rig.send(EngineCommand::SetLoop {
        start: 0,
        end: 3_840,
        on: true,
    });
    rig.send(EngineCommand::Play { from: 0 });
    for block in 0..375 {
        let track = block / 10 % TRACKS;
        let strip = MixStrip::Track(track);
        match block % 50 {
            5 => rig.busy(track, Duration::from_micros(20), None),
            15 => {
                let thru: Box<dyn Effect> = Box::new(Thru);
                assert!(rig.parts.handle.set_effect(strip, 0, Some(thru)).is_ok());
            }
            25 => rig.send(EngineCommand::SetBypass {
                strip,
                slot: 0,
                bypassed: block % 100 < 50,
            }),
            35 => rig.send(EngineCommand::SetTrackFolder {
                track,
                folder: (block % 100 < 50).then_some(0),
            }),
            45 => rig.send(EngineCommand::ClearFolder { folder: 0 }),
            _ => {}
        }
        rig.block();
    }
    let meters = rig.parts.handle.meters();
    assert!(meters.crew_batches() >= 375);
    assert_eq!(common::audio_block_counts(), (0, 0));
}
