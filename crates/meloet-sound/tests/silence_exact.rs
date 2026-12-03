//! Leaving out what a silent track would only multiply or add zeros with, and the slots that
//! rest (docs/architecture.md 27-1), changes nothing that is heard or metered: a song of the
//! built-in sounds and effects gives the same samples, bit for bit, and the same meters as an
//! engine that runs everything through silence too. So with the sounds that rest while they
//! have nothing to sound (`Instrument::resting`).

mod support;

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
use meloet_sound::sampler::{SampleBank, Sampler};
use meloet_sound::synth::{ElectroKit, PolySynth, SineSynth};
use support::pack::{Storm, everything};
use support::sf2::{TempFile, rich};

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
    tracks: usize,
    out: Vec<f32>,
    meters: Vec<[f32; 2]>,
    block: usize,
    /// The frames each effect was given: the slots of the tracks first.
    counts: Vec<Arc<AtomicUsize>>,
}

impl Rig {
    /// An engine at 240 a minute with nothing on it.
    fn bare(skip: bool, tracks: usize) -> Rig {
        let mut parts = Engine::new(EngineConfig::default());
        if !skip {
            parts.engine.run_silence();
        }
        let tempo = Tempo::from_centi(24_000).unwrap();
        let map = Arc::new(TempoMap::new(&Timeline::new(tempo, Meter::FOUR_FOUR)));
        assert!(parts.handle.set_tempo_map(map).is_ok());
        Rig {
            parts,
            tracks,
            out: Vec::new(),
            meters: Vec::new(),
            block: 0,
            counts: Vec::new(),
        }
    }

    fn new(skip: bool) -> Rig {
        let mut rig = Rig::bare(skip, TRACKS);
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
            for track in 0..self.tracks {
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

/// An instrument as it is, counting the frames it renders and the frames it rests.
struct Watched {
    inner: Box<dyn Instrument>,
    rendered: Arc<AtomicUsize>,
    rested: Arc<AtomicUsize>,
}

impl Instrument for Watched {
    fn prepare(&mut self, sample_rate: f32, max_frames: usize) {
        self.inner.prepare(sample_rate, max_frames);
    }
    fn event(&mut self, ev: InstrumentEvent) {
        self.inner.event(ev);
    }
    fn song_note_on(&mut self, note: u8, velocity: u8, place: meloet_engine::SongPlace<'_>) {
        self.inner.song_note_on(note, velocity, place);
    }
    fn song_pedal(&mut self, value: u8, place: meloet_engine::SongPlace<'_>) {
        self.inner.song_pedal(value, place);
    }
    fn render(&mut self, left: &mut [f32], right: &mut [f32]) {
        self.rendered.fetch_add(left.len(), Relaxed);
        self.inner.render(left, right);
    }
    fn reset(&mut self) {
        self.inner.reset();
    }
    fn ask(&mut self, frames: usize) {
        self.inner.ask(frames);
    }
    fn played(&mut self, ev: InstrumentEvent) {
        self.inner.played(ev);
    }
    fn latency(&self) -> u32 {
        self.inner.latency()
    }
    fn set_param_at(&mut self, frame: u32, id: u32, value: f32) -> bool {
        self.inner.set_param_at(frame, id, value)
    }
    fn set_knob(&mut self, knob: u32, place: f32) {
        self.inner.set_knob(knob, place);
    }
    fn resting(&self) -> bool {
        self.inner.resting()
    }
    fn rest(&mut self, frames: usize) {
        self.rested.fetch_add(frames, Relaxed);
        self.inner.rest(frames);
    }
}

const SOUNDS: usize = 8;
/// A tick is 6.25 frames: this is 2.5 ms, shorter than any glide.
const SOON: u64 = 19;
/// Where the knobs are moved by hand while the song plays, in ticks.
const HAND_A: u64 = 26 * BAR / 10;
const HAND_B: u64 = 36 * BAR / 10;
/// After a move by hand: 300 frames, inside the glide of a knob.
const AFTER_HAND: u64 = 48;

struct Banks {
    pack: Arc<SampleBank>,
    font: Arc<SampleBank>,
}

fn sound(track: usize, banks: &Banks) -> Box<dyn Instrument> {
    match track {
        0 => Box::new(Knobbed::new(PolySynth::lead())),
        1 => Box::new(Knobbed::new(ElectroKit::new())),
        2 => Box::new(Knobbed::new(PolySynth::pad())),
        3 => Box::new(Knobbed::new(PolySynth::bass())),
        4 | 6 => Box::new(Knobbed::new(Sampler::new(banks.pack.clone()))),
        5 => Box::new(Knobbed::new(Sampler::new(banks.font.clone()))),
        _ => Box::new(Knobbed::new(PolySynth::lead())),
    }
}

struct Score(Vec<SequenceEvent>);

impl Score {
    fn at(&mut self, tick: u64, event: InstrumentEvent) {
        self.0.push(SequenceEvent { tick, event });
    }
    fn note(&mut self, tick: u64, long: u64, note: u8) {
        self.at(
            tick,
            InstrumentEvent::NoteOn {
                note,
                velocity: 100,
            },
        );
        self.at(tick + long, InstrumentEvent::NoteOff { note });
    }
    fn control(&mut self, tick: u64, controller: u8, value: u8) {
        self.at(tick, InstrumentEvent::Control { controller, value });
    }
    fn bend(&mut self, tick: u64, value: i16) {
        self.at(tick, InstrumentEvent::PitchBend { value });
    }
}

/// Notes with long silences between, and in the silences what moves a sound that sounds
/// nothing: the wheel, bends, the pedal, the volume and the pan. A note often comes [`SOON`]
/// after a move, while the sound is still on its way there.
fn score(track: usize) -> Sequence {
    let mut s = Score(Vec::new());
    let (wheel, pedal, volume, pan) = (1, 64, 7, 10);
    match track {
        0 => {
            s.note(0, Q / 2, 60);
            s.note(Q, Q / 2, 67);
            // The wheel up and down again with nothing sounding, then up just before a note.
            s.control(BAR + 2 * Q, wheel, 100);
            s.control(2 * BAR, wheel, 0);
            s.control(3 * BAR, wheel, 90);
            s.note(3 * BAR + SOON, Q, 64);
            s.control(3 * BAR + 2 * Q, wheel, 0);
            s.bend(4 * BAR - SOON, 4000);
            s.note(4 * BAR, Q, 62);
            s.bend(4 * BAR + Q + 10, 0);
            s.bend(5 * BAR, -3000);
            s.bend(5 * BAR + Q, 0);
            s.control(6 * BAR, pedal, 127);
            s.note(6 * BAR + Q, Q / 2, 55);
            s.control(6 * BAR + 3 * Q, pedal, 0);
            // Long after the last note: the phase of the wheel's vibrato has run on.
            s.control(7 * BAR + 2 * Q, wheel, 127);
            s.note(7 * BAR + 2 * Q + 4 * SOON, Q / 2, 72);
            s.control(7 * BAR + 3 * Q + SOON, wheel, 0);
        }
        1 => {
            for bar in [2, 6] {
                for (beat, note) in [36, 42, 38, 46, 49, 36].into_iter().enumerate() {
                    s.note(bar * BAR + beat as u64 * Q / 2, Q / 4, note);
                }
            }
            s.note(HAND_B + AFTER_HAND, Q / 4, 38);
        }
        2 => {
            s.note(0, Q, 52);
            s.note(HAND_A + AFTER_HAND, Q, 59);
            s.note(4 * BAR, 2 * Q, 48);
            s.bend(5 * BAR + 2 * Q, 2000);
            s.note(5 * BAR + 2 * Q + SOON, Q, 55);
            s.bend(6 * BAR, 0);
        }
        3 => {
            s.note(2 * BAR, Q, 36);
            s.note(2 * BAR + 2 * Q, Q / 2, 43);
            s.note(HAND_B + AFTER_HAND, Q, 40);
            s.note(6 * BAR, Q, 38);
        }
        4 => {
            s.note(0, Q, 50);
            // A sample that ends under a key held on: the sound of the key coming up is as
            // loud as the time the key was down makes it.
            s.note(BAR, BAR + Q, 72);
            s.note(HAND_A + AFTER_HAND, Q, 45);
            s.control(3 * BAR, pedal, 127);
            s.note(3 * BAR + Q, Q / 2, 55);
            s.control(3 * BAR + 3 * Q, pedal, 0);
            s.bend(4 * BAR - SOON, 5000);
            s.note(4 * BAR, Q, 48);
            s.bend(4 * BAR + 2 * Q + 13, 0);
            s.bend(5 * BAR, -8000);
            s.note(5 * BAR + SOON, Q / 2, 80);
            s.bend(5 * BAR + 3 * Q, 0);
        }
        5 => {
            s.control(2 * BAR - SOON, volume, 40);
            s.note(2 * BAR, Q, 48);
            s.note(2 * BAR + Q, Q, 72);
            s.control(4 * BAR, volume, 127);
            s.control(4 * BAR + Q, pan, 20);
            s.bend(5 * BAR, 6000);
            s.control(6 * BAR - SOON, pan, 110);
            s.note(6 * BAR, Q, 60);
            s.bend(6 * BAR + SOON, 0);
            s.note(6 * BAR + 2 * Q, Q / 2, 30);
            s.control(7 * BAR, pan, 64);
            s.control(7 * BAR + 1, volume, 100);
        }
        6 => {
            s.note(0, Q / 2, 96);
            s.note(Q / 2, Q / 2, 96);
            s.note(Q, Q / 2, 98);
            s.note(Q + Q / 4, Q / 2, 97);
            s.note(HAND_B + AFTER_HAND, Q, 66);
            s.note(4 * BAR, Q, 40);
            s.note(4 * BAR + Q, 2 * BAR, 90);
        }
        _ => {}
    }
    s.0.sort_by_key(|e| e.tick);
    Sequence::new(s.0)
}

fn knobs(rig: &mut Rig, track: usize, knobs: [f32; 4]) {
    rig.send(EngineCommand::SetKnobs { track, knobs });
}

/// Plays the score with the knobs moved by hand in silences, stops, auditions, plays again.
/// Returns the rig and, for each track, the frames its sound rendered and rested.
fn play_sounds(skip: bool, banks: &Banks) -> (Rig, Vec<[usize; 2]>) {
    let mut rig = Rig::bare(skip, SOUNDS);
    let mut watches = Vec::new();
    for track in 0..SOUNDS {
        let watched = Watched {
            inner: sound(track, banks),
            rendered: Arc::default(),
            rested: Arc::default(),
        };
        watches.push((watched.rendered.clone(), watched.rested.clone()));
        let h = &mut rig.parts.handle;
        assert!(h.swap_instrument(track, Box::new(watched)).is_ok());
        assert!(h.swap_sequence(track, score(track)).is_ok());
        rig.send(EngineCommand::SetStrip {
            strip: MixStrip::Track(track),
            gain: 0.6,
            pan: track as f32 / 7.0 - 0.5,
        });
    }
    // 「明るさ」 by a lane that moves through silences and notes.
    let lane = level_lane(
        AutoTarget::Instrument { param: 0 },
        &[
            (BAR, 0.5),
            (BAR + 2 * Q, 0.2),
            (2 * BAR + Q, 0.9),
            (3 * BAR, 0.5),
        ],
    );
    assert!(rig.parts.handle.set_automation(1, vec![lane]).is_ok());
    rig.send(EngineCommand::SetLoop {
        start: 0,
        end: 8 * BAR,
        on: true,
    });
    rig.run(0.5);
    // A first note right behind a knob: the sounds have rendered before, so the knob glides.
    knobs(&mut rig, 0, [0.5, 0.5, 0.5, 0.7]);
    knobs(&mut rig, 4, [0.5, 0.5, 0.5, 0.7]);
    knobs(&mut rig, 3, [0.3, 0.5, 0.5, 0.0]);
    knobs(&mut rig, 6, [0.85, 0.2, 0.9, 0.5]);
    knobs(&mut rig, 1, [0.5, 0.5, 0.8, 0.0]);
    rig.send(EngineCommand::Play { from: 0 });
    rig.run(2.6);
    knobs(&mut rig, 2, [0.5, 0.8, 0.5, 0.6]);
    knobs(&mut rig, 4, [0.5, 0.5, 0.5, 0.2]);
    rig.run(1.0);
    knobs(&mut rig, 3, [0.8, 0.5, 0.5, 0.0]);
    knobs(&mut rig, 6, [0.2, 0.2, 0.9, 0.5]);
    knobs(&mut rig, 1, [0.5, 0.5, 0.1, 0.0]);
    rig.run(5.6);
    rig.send(EngineCommand::Stop { t_us: 0 });
    rig.run(3.0);
    rig.send(EngineCommand::Audition {
        track: 4,
        keys: Chord::new(&[50, 72]),
        velocity: 100,
    });
    rig.run(0.4);
    rig.send(EngineCommand::AuditionOff);
    rig.run(2.0);
    knobs(&mut rig, 0, [0.5, 0.5, 0.5, 0.0]);
    rig.send(EngineCommand::Play { from: 2 * BAR });
    rig.run(7.0);
    let frames = (watches.iter())
        .map(|(rendered, rested)| [rendered.load(Relaxed), rested.load(Relaxed)])
        .collect();
    (rig, frames)
}

#[test]
fn the_sounds_that_rest_in_their_silences_sound_the_same() {
    let pack = everything("silence-exact");
    let font = TempFile::new("silence-exact", &rich().bytes());
    let banks = Banks {
        pack: pack.load(),
        font: font.open().load(0, 0, 48_000.0).unwrap().into(),
    };
    let (rested, rests) = play_sounds(true, &banks);
    let (all_run, runs) = play_sounds(false, &banks);
    assert_eq!(rested.out.len(), all_run.out.len());
    let first = (rested.out.iter().zip(&all_run.out)).position(|(a, b)| a.to_bits() != b.to_bits());
    assert_eq!(first, None, "the outputs part at sample {first:?}");
    let parted = (rested.meters.iter().zip(&all_run.meters))
        .position(|(a, b)| a.map(f32::to_bits) != b.map(f32::to_bits));
    assert_eq!(parted, None, "the meters part at {parted:?}");

    // Every sound was heard, and every sound rested for a good part of its silences.
    let lines = SOUNDS + RETURNS + 2;
    for track in 0..SOUNDS - 1 {
        let heard = (rested.meters.chunks(lines)).any(|meters| meters[track] != [0.0; 2]);
        assert!(heard, "track {track} never sounded");
    }
    let total = rested.out.len() / 2;
    for (track, ([rendered, rest], [all, none])) in rests.iter().zip(&runs).enumerate() {
        assert_eq!((*all, *none), (total, 0), "track {track}");
        assert_eq!(rendered + rest, total, "track {track}");
        assert!(*rest > total / 20, "track {track}: {rests:?}");
    }
    // The track with no notes renders once and rests from then on.
    assert!(rests[SOUNDS - 1][0] <= 512, "{rests:?}");
}

/// The same numbers on every run.
struct Dice(u64);

impl Dice {
    fn below(&mut self, n: u64) -> u64 {
        self.0 = (self.0)
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (self.0 >> 33) % n
    }
    fn place(&mut self) -> f32 {
        [0.0, 0.5, 1.0, self.below(101) as f32 / 100.0][self.below(4) as usize]
    }
}

/// Two of the same sound get the same keys, wheels, pedals, knobs and resets, busy for a
/// while and then let alone; `rests` rests whenever it says it can. Every sample of the two
/// is the same. Returns the frames rested and all the frames.
fn alone(runs: Box<dyn Instrument>, rests: Box<dyn Instrument>, seed: u32) -> [usize; 2] {
    const LENGTHS: [usize; 9] = [1, 7, 32, 33, 64, 128, 256, 300, 512];
    fn both(pair: &mut [Box<dyn Instrument>; 2], act: &dyn Fn(&mut dyn Instrument)) {
        for sound in pair {
            act(&mut **sound);
        }
    }
    let mut pair = [runs, rests];
    both(&mut pair, &|sound| sound.prepare(48_000.0, 512));
    let mut storm = Storm::new(seed);
    let mut dice = Dice(u64::from(seed));
    let (mut rested, mut total) = (0, 0);
    let mut out = [[0.0f32; 512]; 4];
    for step in 0..9000 {
        let at = step % 900;
        if at < 60 {
            for _ in 0..dice.below(3) {
                let event = storm.next();
                both(&mut pair, &|sound| sound.event(event));
            }
        } else if at == 60 {
            // Let alone, sometimes with a wheel or a pedal left where it was.
            both(&mut pair, &|sound| {
                sound.event(InstrumentEvent::AllNotesOff)
            });
            for (chance, event) in [
                (5, InstrumentEvent::PitchBend { value: 0 }),
                (
                    5,
                    InstrumentEvent::Control {
                        controller: 1,
                        value: 0,
                    },
                ),
                (
                    3,
                    InstrumentEvent::Control {
                        controller: 64,
                        value: 0,
                    },
                ),
            ] {
                if dice.below(chance) > 0 {
                    both(&mut pair, &|sound| sound.event(event));
                }
            }
        } else if dice.below(12) == 0 {
            let value = dice.below(128) as u8;
            let (knob, place) = (dice.below(4) as u32, dice.place());
            match dice.below(12) {
                0 => {
                    let value = dice.below(16_384) as i16 - 8192;
                    both(&mut pair, &|sound| {
                        sound.event(InstrumentEvent::PitchBend { value })
                    });
                }
                1 => both(&mut pair, &|sound| {
                    sound.event(InstrumentEvent::PitchBend { value: 0 })
                }),
                2 | 3 => {
                    let controller = [1, 7, 10, 11, 64][dice.below(5) as usize];
                    let event = InstrumentEvent::Control { controller, value };
                    both(&mut pair, &|sound| sound.event(event));
                }
                4 => {
                    let event = InstrumentEvent::Control {
                        controller: 1,
                        value: 0,
                    };
                    both(&mut pair, &|sound| sound.event(event));
                }
                5 | 6 => both(&mut pair, &|sound| sound.set_knob(knob, place)),
                7 => {
                    let frame = dice.below(7) as u32;
                    both(&mut pair, &|sound| {
                        sound.set_param_at(frame, knob, place);
                    });
                }
                8 => both(&mut pair, &|sound| sound.reset()),
                9 => {
                    // A knob, and a short note right behind it.
                    both(&mut pair, &|sound| sound.set_knob(knob, place));
                    let note = 40 + value % 57;
                    both(&mut pair, &|sound| {
                        sound.event(InstrumentEvent::NoteOn { note, velocity: 90 })
                    });
                    both(&mut pair, &|sound| {
                        sound.event(InstrumentEvent::NoteOff { note })
                    });
                }
                10 => {
                    both(&mut pair, &|sound| sound.reset());
                    both(&mut pair, &|sound| sound.set_knob(3, place));
                    let note = 40 + value % 57;
                    both(&mut pair, &|sound| {
                        sound.event(InstrumentEvent::NoteOn { note, velocity: 90 })
                    });
                    both(&mut pair, &|sound| {
                        sound.event(InstrumentEvent::NoteOff { note })
                    });
                }
                _ => {
                    let note = 96 + value % 3;
                    both(&mut pair, &|sound| {
                        sound.event(InstrumentEvent::NoteOn { note, velocity: 70 })
                    });
                }
            }
        }
        let frames = LENGTHS[dice.below(LENGTHS.len() as u64) as usize];
        let [run_l, run_r, rest_l, rest_r] = &mut out;
        let [runs, rests] = &mut pair;
        runs.render(&mut run_l[..frames], &mut run_r[..frames]);
        if rests.resting() {
            rests.rest(frames);
            rest_l[..frames].fill(0.0);
            rest_r[..frames].fill(0.0);
            rested += frames;
        } else {
            rests.render(&mut rest_l[..frames], &mut rest_r[..frames]);
        }
        total += frames;
        for (run, rest) in [(&*run_l, &*rest_l), (&*run_r, &*rest_r)] {
            let same = (run[..frames].iter().zip(&rest[..frames]))
                .all(|(a, b)| a.to_bits() == b.to_bits());
            assert!(
                same,
                "seed {seed}: the two part in the block of step {step}"
            );
        }
    }
    [rested, total]
}

#[test]
fn each_sound_alone_rests_exactly() {
    let pack = everything("silence-exact-alone");
    let font = TempFile::new("silence-exact-alone", &rich().bytes());
    let pack = pack.load();
    let font: Arc<SampleBank> = font.open().load(0, 0, 48_000.0).unwrap().into();
    type Make<'a> = &'a dyn Fn() -> Box<dyn Instrument>;
    let sounds: [(&str, Make); 9] = [
        ("lead", &|| Box::new(PolySynth::lead())),
        ("pad", &|| Box::new(PolySynth::pad())),
        ("bass", &|| Box::new(PolySynth::bass())),
        ("kit", &|| Box::new(ElectroKit::new())),
        ("sampler", &|| Box::new(Sampler::new(pack.clone()))),
        ("sf2", &|| Box::new(Sampler::new(font.clone()))),
        ("lead with knobs", &|| {
            Box::new(Knobbed::new(PolySynth::lead()))
        }),
        ("kit with knobs", &|| {
            Box::new(Knobbed::new(ElectroKit::new()))
        }),
        ("sampler with knobs", &|| {
            Box::new(Knobbed::new(Sampler::new(pack.clone())))
        }),
    ];
    for (name, make) in sounds {
        for seed in 1..=4 {
            let [rested, total] = alone(make(), make(), seed);
            assert!(
                rested > total / 20,
                "{name}, seed {seed}: {rested} of {total}"
            );
        }
    }
}
