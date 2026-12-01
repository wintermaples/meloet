//! Leaving out what a silent track would only multiply or add zeros with, and the slots that
//! rest (docs/architecture.md 27-1), changes nothing that is heard or metered: a song of the
//! built-in sounds and effects gives the same samples, bit for bit, and the same meters as an
//! engine that runs everything through silence too.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

use meloet_engine::{
    AutoLane, BlockTiming, Chord, Effect, EffectContext, Engine, EngineCommand, EngineConfig,
    EngineParts, Instrument, InstrumentEvent, MixStrip, RETURNS, Sequence, SequenceEvent,
};
use meloet_model::TICKS_PER_QUARTER as Q;
use meloet_model::effects::{EffectKind, compressor, eq4};
use meloet_model::tempo_map::{TempoMap, Timeline};
use meloet_model::time::{Meter, Tempo};
use meloet_model::{AutoTarget, InsertId};
use meloet_sound::effects::create;
use meloet_sound::knobs::Knobbed;
use meloet_sound::synth::{ElectroKit, PolySynth, SineSynth};

const TRACKS: usize = 6;
/// Bars of 4 quarter notes; 240 a minute, so a bar is a second.
const BAR: u64 = 4 * Q;
const SIZES: [usize; 6] = [256, 128, 333, 64, 512, 7];

/// An effect as it is, counting the frames it is given.
struct Counted {
    inner: Box<dyn Effect>,
    frames: Arc<AtomicUsize>,
}

impl Effect for Counted {
    fn prepare(&mut self, sample_rate: f32, max_frames: usize) {
        self.inner.prepare(sample_rate, max_frames);
    }
    fn set_param(&mut self, index: u32, value: f32) {
        self.inner.set_param(index, value);
    }
    fn process(&mut self, left: &mut [f32], right: &mut [f32], ctx: &EffectContext) {
        self.frames.fetch_add(left.len(), Relaxed);
        self.inner.process(left, right, ctx);
    }
    fn process_keyed(
        &mut self,
        left: &mut [f32],
        right: &mut [f32],
        key_l: &[f32],
        key_r: &[f32],
        ctx: &EffectContext,
    ) {
        self.frames.fetch_add(left.len(), Relaxed);
        self.inner.process_keyed(left, right, key_l, key_r, ctx);
    }
    fn reset(&mut self) {
        self.inner.reset();
    }
    fn reduction_db(&self) -> f32 {
        self.inner.reduction_db()
    }
    fn is_limiter(&self) -> bool {
        self.inner.is_limiter()
    }
    fn resting(&self) -> bool {
        self.inner.resting()
    }
}

fn effect(
    counts: &mut Vec<Arc<AtomicUsize>>,
    kind: EffectKind,
    params: &[(u32, f32)],
) -> Option<Box<dyn Effect>> {
    let mut inner = create(kind);
    for &(param, value) in params {
        inner.set_param(param, value);
    }
    let frames = Arc::new(AtomicUsize::new(0));
    counts.push(frames.clone());
    Some(Box::new(Counted { inner, frames }))
}

fn instrument(track: usize) -> Box<dyn Instrument> {
    match track {
        0 => Box::new(Knobbed::new(PolySynth::lead())),
        1 => Box::new(Knobbed::new(ElectroKit::new())),
        2 => Box::new(Knobbed::new(SineSynth::new())),
        3 => Box::new(Knobbed::new(PolySynth::pad())),
        4 => Box::new(Knobbed::new(PolySynth::bass())),
        _ => Box::new(Knobbed::new(SineSynth::new())),
    }
}

/// A few notes in the bars `bars`, with long silences between; the last track has none.
fn sequence(track: usize, bars: &[u64]) -> Sequence {
    let mut events = Vec::new();
    if track + 1 < TRACKS {
        for &bar in bars {
            for beat in 0..3 {
                let tick = bar * BAR + beat * Q + track as u64 * 37;
                let note = 40 + (track as u8 * 7 + beat as u8 * 5) % 36;
                events.push(SequenceEvent {
                    tick,
                    event: InstrumentEvent::NoteOn {
                        note,
                        velocity: 110,
                    },
                });
                events.push(SequenceEvent {
                    tick: tick + Q / 2,
                    event: InstrumentEvent::NoteOff { note },
                });
            }
        }
    }
    events.sort_by_key(|e| e.tick);
    Sequence::new(events)
}

/// An effect, what is set on it, and where it goes.
type Slot = (MixStrip, usize, EffectKind, &'static [(u32, f32)]);

fn insert_lane(slot: usize, param: u32, kind: EffectKind, points: &[(u64, f32)]) -> AutoLane {
    AutoLane {
        target: AutoTarget::Insert {
            insert: InsertId(slot as u32 + 1),
            param,
        },
        step: false,
        points: points.to_vec(),
        curves: Vec::new(),
        slot,
        effect: Some(kind),
    }
}

fn level_lane(target: AutoTarget, points: &[(u64, f32)]) -> AutoLane {
    AutoLane {
        target,
        step: false,
        points: points.to_vec(),
        curves: Vec::new(),
        slot: 0,
        effect: None,
    }
}

struct Rig {
    parts: EngineParts,
    out: Vec<f32>,
    meters: Vec<[f32; 2]>,
    block: usize,
    /// The frames each effect was given: the slots of the tracks first.
    counts: Vec<Arc<AtomicUsize>>,
}

impl Rig {
    fn new(skip: bool) -> Rig {
        let mut parts = Engine::new(EngineConfig::default());
        if !skip {
            parts.engine.run_silence();
        }
        let tempo = Tempo::from_centi(24_000).unwrap();
        let map = Arc::new(TempoMap::new(&Timeline::new(tempo, Meter::FOUR_FOUR)));
        assert!(parts.handle.set_tempo_map(map).is_ok());
        let mut rig = Rig {
            parts,
            out: Vec::new(),
            meters: Vec::new(),
            block: 0,
            counts: Vec::new(),
        };
        let h = &mut rig.parts.handle;
        for track in 0..TRACKS {
            assert!(h.swap_instrument(track, instrument(track)).is_ok());
            let bars: &[u64] = if track % 2 == 0 { &[0, 4] } else { &[2] };
            assert!(h.swap_sequence(track, sequence(track, bars)).is_ok());
        }
        use EffectKind as K;
        const FAST: [(u32, f32); 2] = [(compressor::THRESHOLD, -40.0), (compressor::RELEASE, 10.0)];
        let slots: [Slot; 12] = [
            (
                MixStrip::Track(0),
                0,
                K::Eq4,
                &[(eq4::LOW_GAIN, 6.0), (eq4::HIGH_CUT, 1.0)],
            ),
            (MixStrip::Track(0), 1, K::Compressor, &FAST),
            (
                MixStrip::Track(1),
                0,
                K::Compressor,
                &[(compressor::THRESHOLD, -50.0)],
            ),
            (
                MixStrip::Track(2),
                0,
                K::Eq4,
                &[(eq4::EXTRA + eq4::ON, 1.0)],
            ),
            (MixStrip::Track(2), 2, K::Compressor, &[]),
            (
                MixStrip::Track(3),
                1,
                K::Eq4,
                &[(eq4::LOW_CUT, 1.0), (eq4::LOW_SLOPE, 48.0)],
            ),
            (MixStrip::Track(4), 0, K::Compressor, &FAST),
            (MixStrip::Track(5), 0, K::Eq4, &[]),
            (MixStrip::Return(0), 0, K::Reverb, &[]),
            (MixStrip::Return(1), 0, K::Delay, &[]),
            (MixStrip::Folder(0), 0, K::Eq4, &[]),
            (MixStrip::Master, 0, K::Limiter, &[]),
        ];
        for (strip, slot, kind, params) in slots {
            let effect = effect(&mut rig.counts, kind, params);
            assert!(rig.parts.handle.set_effect(strip, slot, effect).is_ok());
        }
        for track in 0..TRACKS {
            rig.send(EngineCommand::SetSends {
                track,
                sends: meloet_engine::sends_ab(0.3, if track == 3 { 0.4 } else { 0.0 }),
                pre: if track == 3 { 0b10 } else { 0 },
            });
            rig.send(EngineCommand::SetStrip {
                strip: MixStrip::Track(track),
                gain: 0.7,
                pan: track as f32 / 5.0 - 0.5,
            });
        }
        rig.send(EngineCommand::SetKey {
            track: 1,
            slot: 0,
            source: Some(0),
        });
        rig.send(EngineCommand::SetTrackFolder {
            track: 4,
            folder: Some(0),
        });
        let lanes = vec![
            insert_lane(
                0,
                eq4::LOW_GAIN,
                K::Eq4,
                &[(0, 0.5), (3 * BAR, 0.9), (6 * BAR, 0.2)],
            ),
            level_lane(AutoTarget::Volume, &[(BAR, 0.8), (3 * BAR, 0.3)]),
        ];
        assert!(rig.parts.handle.set_automation(2, lanes).is_ok());
        rig.send(EngineCommand::SetLoop {
            start: 0,
            end: 8 * BAR,
            on: true,
        });
        rig
    }

    fn send(&mut self, command: EngineCommand) {
        assert!(self.parts.handle.send(command).is_ok(), "the ring is full");
    }

    /// Renders `seconds`, in blocks of the sizes in turn, and keeps every sample and the
    /// meters after each block.
    fn run(&mut self, seconds: f32) {
        let mut left = (seconds * 48_000.0) as usize;
        let mut out = vec![0.0f32; 2 * 512];
        while left > 0 {
            let frames = SIZES[self.block % SIZES.len()].min(left);
            self.block += 1;
            left -= frames;
            let out = &mut out[..2 * frames];
            self.parts.engine.process(out, BlockTiming::default());
            self.out.extend_from_slice(out);
            let meters = self.parts.handle.meters();
            for track in 0..TRACKS {
                self.meters.push(meters.take_track_peak(track));
            }
            for bus in 0..RETURNS {
                self.meters.push(meters.take_return_peak(bus));
            }
            self.meters.push(meters.take_folder_peak(0));
            self.meters.push(meters.take_master_peak());
            while self.parts.handle.take_retired().is_some() {}
            while self.parts.handle.take_retired_effect().is_some() {}
            while self.parts.handle.take_retired_sequence().is_some() {}
        }
    }
}

/// Plays, changes the mixer while things are silent, stops, auditions, plays again.
fn render(skip: bool) -> Rig {
    let mut rig = Rig::new(skip);
    rig.run(0.5);
    rig.send(EngineCommand::Play { from: 0 });
    rig.run(2.6);
    // In the silence after the first notes of the even tracks.
    rig.send(EngineCommand::SetStrip {
        strip: MixStrip::Track(0),
        gain: 0.4,
        pan: 0.3,
    });
    rig.send(EngineCommand::SetBypass {
        strip: MixStrip::Track(5),
        slot: 0,
        bypassed: true,
    });
    rig.send(EngineCommand::SetEffectParam {
        strip: MixStrip::Track(4),
        slot: 0,
        param: compressor::THRESHOLD,
        value: -20.0,
    });
    rig.send(EngineCommand::SetSends {
        track: 0,
        sends: meloet_engine::sends_ab(0.1, 0.2),
        pre: 0b01,
    });
    rig.run(6.6);
    rig.send(EngineCommand::Stop { t_us: 0 });
    rig.run(3.0);
    rig.send(EngineCommand::Audition {
        track: 3,
        keys: Chord::new(&[60, 64]),
        velocity: 100,
    });
    rig.run(0.4);
    rig.send(EngineCommand::AuditionOff);
    rig.run(2.0);
    rig.send(EngineCommand::Play { from: 2 * BAR });
    rig.run(5.0);
    rig
}

#[test]
fn a_song_sounds_and_meters_the_same_with_silence_left_out() {
    let left_out = render(true);
    let all_run = render(false);
    assert!(all_run.out.iter().any(|s| *s != 0.0));
    assert_eq!(left_out.out.len(), all_run.out.len());
    let first =
        (left_out.out.iter().zip(&all_run.out)).position(|(a, b)| a.to_bits() != b.to_bits());
    assert_eq!(first, None, "the outputs part at sample {first:?}");
    // Something was silent long enough to rest, else nothing was left out.
    let lines = TRACKS + RETURNS + 2;
    let silent_blocks = (left_out.meters.chunks(lines))
        .filter(|meters| meters[TRACKS - 1] == [0.0; 2] && meters[0] == [0.0; 2])
        .count();
    assert!(silent_blocks > 100, "{silent_blocks}");
    let parted = (left_out.meters.iter().zip(&all_run.meters))
        .position(|(a, b)| a.map(f32::to_bits) != b.map(f32::to_bits));
    assert_eq!(parted, None, "the meters part at {parted:?}");

    let frames = |rig: &Rig| {
        rig.counts
            .iter()
            .map(|c| c.load(Relaxed))
            .collect::<Vec<_>>()
    };
    let (fewer, all) = (frames(&left_out), frames(&all_run));
    // The EQ of the track that never sounds rests from the start; the slots of the other
    // tracks rest in their silences; the returns, the bus and the master always run.
    assert!(fewer[7] < all[7] / 10, "{fewer:?} {all:?}");
    for slot in [0, 1, 3, 5, 6] {
        assert!(fewer[slot] < all[slot], "slot {slot}: {fewer:?} {all:?}");
    }
    assert_eq!(fewer[8..], all[8..]);
}
