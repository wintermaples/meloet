//! A track that gives nothing costs next to nothing: a slot whose effect rests is left out
//! while its sound is silent, and runs again as soon as there is something to hear
//! (docs/architecture.md 27-1). That nothing changes in the sound is checked with the real
//! effects in `meloet-sound/tests/silence_exact.rs`.

mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};

use meloet_engine::{
    BlockTiming, Effect, EffectContext, Engine, EngineCommand, EngineConfig, EngineParts,
    Instrument, InstrumentEvent, MixStrip, sends_ab,
};

const BLOCK: usize = 256;
/// The frames of silence the tail of [`Tail`] lasts.
const TAIL: usize = 1000;

/// 0.25 on both sides while switched on, else silence.
struct Switch(Arc<AtomicBool>);

impl Instrument for Switch {
    fn prepare(&mut self, _sample_rate: f32, _max_frames: usize) {}
    fn event(&mut self, _ev: InstrumentEvent) {}
    fn render(&mut self, left: &mut [f32], right: &mut [f32]) {
        let level = if self.0.load(Relaxed) { 0.25 } else { 0.0 };
        left.fill(level);
        right.fill(level);
    }
    fn reset(&mut self) {}
}

/// Adds 0.125 for [`TAIL`] frames after the last frame that was not silent, and says it rests
/// once that is over. Counts the frames it is given.
struct Tail {
    left: usize,
    frames: Arc<AtomicUsize>,
    /// Whether it ever says it rests.
    tells: bool,
}

impl Effect for Tail {
    fn prepare(&mut self, _sample_rate: f32, _max_frames: usize) {}
    fn set_param(&mut self, _index: u32, _value: f32) {}
    fn process(&mut self, left: &mut [f32], right: &mut [f32], _ctx: &EffectContext) {
        self.frames.fetch_add(left.len(), Relaxed);
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            if *l != 0.0 || *r != 0.0 {
                self.left = TAIL;
            } else if self.left > 0 {
                self.left -= 1;
                *l = 0.125;
                *r = 0.125;
            }
        }
    }
    fn process_keyed(
        &mut self,
        left: &mut [f32],
        right: &mut [f32],
        key_l: &[f32],
        key_r: &[f32],
        ctx: &EffectContext,
    ) {
        if key_l.iter().chain(key_r).any(|k| *k != 0.0) {
            self.left = TAIL;
        }
        self.process(left, right, ctx);
    }
    fn reset(&mut self) {
        self.left = 0;
    }
    fn resting(&self) -> bool {
        self.tells && self.left == 0
    }
}

struct Rig {
    parts: EngineParts,
    on: [Arc<AtomicBool>; 2],
    frames: [Arc<AtomicUsize>; 2],
}

impl Rig {
    /// Two tracks of [`Switch`], each with a [`Tail`] in its first slot (`tells`: whether it
    /// says it rests), sending to return A.
    fn new(tells: bool) -> Rig {
        let mut parts = Engine::new(EngineConfig::default());
        let on = [(); 2].map(|_| Arc::new(AtomicBool::new(false)));
        let frames = [(); 2].map(|_| Arc::new(AtomicUsize::new(0)));
        for track in 0..2 {
            let switch = Box::new(Switch(on[track].clone()));
            assert!(parts.handle.swap_instrument(track, switch).is_ok());
            let tail = Box::new(Tail {
                left: 0,
                frames: frames[track].clone(),
                tells,
            });
            assert!(
                (parts.handle)
                    .set_effect(MixStrip::Track(track), 0, Some(tail))
                    .is_ok()
            );
            let sends = EngineCommand::SetSends {
                track,
                sends: sends_ab(0.5, 0.0),
                pre: 0,
            };
            assert!(parts.handle.send(sends).is_ok());
        }
        let mut rig = Rig { parts, on, frames };
        rig.blocks(4);
        rig
    }

    /// Returns the peak of the output over the blocks.
    fn blocks(&mut self, n: usize) -> f32 {
        let mut out = [0.0f32; BLOCK * 2];
        let mut peak = 0.0f32;
        for _ in 0..n {
            self.parts.engine.process(&mut out, BlockTiming::default());
            peak = out.iter().fold(peak, |p, s| p.max(s.abs()));
        }
        peak
    }

    fn frames(&self, track: usize) -> usize {
        self.frames[track].load(Relaxed)
    }

    fn peak(&self, track: usize) -> [f32; 2] {
        self.parts.handle.meters().take_track_peak(track)
    }
}

#[test]
fn a_resting_slot_of_a_silent_track_is_left_out_until_there_is_sound() {
    let mut rig = Rig::new(true);
    // Silent since it was made: the slot rests, so it is not run at all.
    let before = rig.frames(0);
    assert_eq!(rig.blocks(10), 0.0);
    assert_eq!(rig.frames(0), before);
    assert_eq!(rig.peak(0), [0.0; 2]);

    rig.on[0].store(true, Relaxed);
    assert!(rig.blocks(2) > 0.0);
    assert_eq!(rig.frames(0), before + 2 * BLOCK);
    assert!(rig.peak(0)[0] > 0.0);

    // Its tail is heard to the end, and then it is left out again.
    rig.on[0].store(false, Relaxed);
    let tail_blocks = TAIL.div_ceil(BLOCK);
    assert!(rig.blocks(tail_blocks) > 0.0);
    let after_tail = rig.frames(0);
    assert_eq!(after_tail, before + (2 + tail_blocks) * BLOCK);
    rig.peak(0);
    rig.parts.handle.meters().take_return_peak(0);
    assert_eq!(rig.blocks(10), 0.0);
    assert_eq!(rig.frames(0), after_tail);
    assert_eq!(rig.peak(0), [0.0; 2]);
    assert_eq!(rig.parts.handle.meters().take_return_peak(0), [0.0; 2]);
}

#[test]
fn a_slot_that_cannot_tell_runs_through_silence() {
    let mut rig = Rig::new(false);
    let before = rig.frames(0);
    assert_eq!(rig.blocks(10), 0.0);
    assert_eq!(rig.frames(0), before + 10 * BLOCK);
}

#[test]
fn a_slot_that_hears_a_sounding_track_runs_while_its_own_is_silent() {
    let mut rig = Rig::new(true);
    let key = EngineCommand::SetKey {
        track: 1,
        slot: 0,
        source: Some(0),
    };
    assert!(rig.parts.handle.send(key).is_ok());
    rig.blocks(1);
    let before = rig.frames(1);
    rig.on[0].store(true, Relaxed);
    rig.blocks(3);
    assert_eq!(rig.frames(1), before + 3 * BLOCK);
    // What it heard gave it a tail on the silent track.
    assert!(rig.peak(1)[0] > 0.0);

    // The tail of the track it hears, then its own.
    rig.on[0].store(false, Relaxed);
    rig.blocks((2 * TAIL).div_ceil(BLOCK) + 1);
    let rested = rig.frames(1);
    rig.blocks(5);
    assert_eq!(rig.frames(1), rested);
}

#[test]
fn a_silent_block_allocates_nothing() {
    let mut rig = Rig::new(true);
    rig.on[0].store(true, Relaxed);
    rig.blocks(2);
    rig.on[0].store(false, Relaxed);
    let before = common::audio_block_counts();
    rig.blocks(20);
    assert_eq!(common::audio_block_counts(), before);
}
