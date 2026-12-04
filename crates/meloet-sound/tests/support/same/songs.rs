//! The songs the compare tool renders. Each one puts the engine through a part of what it
//! does per stretch, per track and per block; together they reach every point that cuts a
//! block (notes, mute lanes, loop ends, jumps, the count-in, clicks, tempo and meter changes,
//! arpeggio steps), the lanes and the knobs that move per call, keys between tracks, folders,
//! returns, the rings for listening, vocal clips, a voice and a frozen track, and swaps.

use std::sync::Arc;

use meloet_engine::{
    AutoLane, Chord, ClipRegion, Effect, EffectContext, EngineCommand, Instrument, InstrumentEvent,
    KeyRoutes, MixStrip, Sequence, SequenceEvent, SongPlace, TrackSet, Voice, sends_ab,
};
use meloet_model::TICKS_PER_QUARTER as Q;
use meloet_model::effects::{
    EffectKind as K, chorus, compressor, delay, eq4, gate, limiter, saturation,
};
use meloet_model::mixer::Bus;
use meloet_model::{
    Arp, ArpRate, ArpShape, AutoTarget, Curve, CurveKind, InsertId, Meter, MeterChange, Tempo,
    TempoPoint, Timeline,
};
use meloet_sound::knobs::Knobbed;
use meloet_sound::phrases::{PhrasePlayer, lead_line};
use meloet_sound::sampler::{SampleBank, Sampler};
use meloet_sound::synth::{ElectroKit, PolySynth, SineSynth};

use super::{Mode, Rig};
use crate::support::pack::{TestPack, everything};
use crate::support::sf2::{TempFile, rich};

const BAR: u64 = 4 * Q;

/// What the songs share: the sample banks, loaded once.
pub struct Kit {
    pub pack: Arc<SampleBank>,
    pub font: Arc<SampleBank>,
    _files: (TestPack, TempFile),
}

impl Kit {
    pub fn new() -> Kit {
        let pack = everything("render-same");
        let font = TempFile::new("render-same", &rich().bytes());
        Kit {
            pack: pack.load(),
            font: font.open().load(0, 0, super::RATE as f32).unwrap().into(),
            _files: (pack, font),
        }
    }
}

pub struct Song {
    pub name: &'static str,
    pub mode: Mode,
    /// The tracks from 0 whose meters are kept, and the buses of folders.
    pub tracks: usize,
    pub folders: usize,
    /// The rings for listening are read (an export's engine never has them).
    pub listen: bool,
    pub play: fn(&mut Rig, &Kit),
}

fn song(name: &'static str, mode: Mode, tracks: usize, play: fn(&mut Rig, &Kit)) -> Song {
    Song {
        name,
        mode,
        tracks,
        folders: 2,
        listen: false,
        play,
    }
}

pub fn songs() -> Vec<Song> {
    use Mode::{Export, Live};
    vec![
        song("mixer", Live, 6, mixer),
        song("mixer-export", Export, 6, |rig, _| {
            mixer_setup(rig);
            rig.export_from(0);
            rig.run(9.0);
            rig.stop();
            rig.run(1.5);
        }),
        song("sounds", Live, SOUNDS, sounds),
        song("band8", Live, 8, |rig, _| band(rig, 8)),
        song("band64", Live, 64, |rig, _| band(rig, 64)),
        song("band64-export", Export, 64, |rig, _| {
            band_setup(rig, 64);
            rig.export_from(BAND_BARS * BAR - BAR / 2);
            rig.run(3.0);
            rig.stop();
            rig.run(1.0);
        }),
        song("ahead", Live, 5, ahead),
        song("ahead-export", Export, 5, |rig, _| {
            ahead_setup(rig);
            rig.export_from(0);
            rig.run(4.5);
            rig.stop();
            rig.run(0.8);
        }),
        song("count-in", Live, 4, count_in),
        song("arp", Live, 3, arp),
        song("ramp", Live, 4, ramp),
        song("ramp-export", Export, 4, |rig, _| {
            ramp_setup(rig);
            rig.export_from(0);
            rig.run(9.0);
            rig.stop();
            rig.run(1.5);
        }),
        Song {
            listen: true,
            ..song("listen", Live, 3, listen)
        },
        song("keys", Live, 7, keys),
        song("keys-export", Export, 7, |rig, _| {
            keys_setup(rig);
            rig.export_from(0);
            rig.run(4.5);
            rig.stop();
            rig.run(0.8);
        }),
        song("clips", Live, 4, clips),
        song("clips-export", Export, 4, |rig, _| {
            clips_setup(rig);
            rig.export_from(0);
            rig.run(5.0);
            rig.stop();
            rig.run(0.8);
        }),
        song("swaps", Live, 5, swaps),
    ]
}

// --- Parts ---

fn timeline(bpm_centi: u32) -> Timeline {
    Timeline::new(Tempo::from_centi(bpm_centi).unwrap(), Meter::FOUR_FOUR)
}

fn tracks(list: &[usize]) -> TrackSet {
    list.iter().copied().collect()
}

fn gain(db: f32) -> f32 {
    10f32.powf(db / 20.0)
}

fn on(note: u8, velocity: u8) -> InstrumentEvent {
    InstrumentEvent::NoteOn { note, velocity }
}

fn off(note: u8) -> InstrumentEvent {
    InstrumentEvent::NoteOff { note }
}

struct Score(Vec<SequenceEvent>);

impl Score {
    fn new() -> Score {
        Score(Vec::new())
    }
    fn at(&mut self, tick: u64, event: InstrumentEvent) {
        self.0.push(SequenceEvent { tick, event });
    }
    fn note(&mut self, tick: u64, long: u64, note: u8) {
        self.at(tick, on(note, 100));
        self.at(tick + long, off(note));
    }
    fn control(&mut self, tick: u64, controller: u8, value: u8) {
        self.at(tick, InstrumentEvent::Control { controller, value });
    }
    fn bend(&mut self, tick: u64, value: i16) {
        self.at(tick, InstrumentEvent::PitchBend { value });
    }
    fn done(mut self) -> Sequence {
        self.0.sort_by_key(|e| e.tick);
        Sequence::new(self.0)
    }
}

/// Notes of `long` ticks every `every` ticks over `[from, to)`, the keys going round `keys`.
fn notes(from: u64, to: u64, every: u64, long: u64, keys: &[u8]) -> Sequence {
    let mut s = Score::new();
    for (i, tick) in (from..to).step_by(every as usize).enumerate() {
        s.note(tick, long, keys[i % keys.len()]);
    }
    s.done()
}

fn lane(target: AutoTarget, step: bool, points: &[(u64, f32)]) -> AutoLane {
    AutoLane {
        target,
        step,
        points: points.to_vec(),
        curves: Vec::new(),
        slot: 0,
        effect: None,
    }
}

fn insert_lane(slot: usize, param: u32, kind: K, points: &[(u64, f32)]) -> AutoLane {
    AutoLane {
        target: AutoTarget::Insert {
            insert: InsertId(slot as u32 + 1),
            param,
        },
        slot,
        effect: Some(kind),
        ..lane(AutoTarget::Volume, false, points)
    }
}

fn lead() -> Box<dyn Instrument> {
    Box::new(Knobbed::new(PolySynth::lead()))
}
fn pad() -> Box<dyn Instrument> {
    Box::new(Knobbed::new(PolySynth::pad()))
}
fn bass() -> Box<dyn Instrument> {
    Box::new(Knobbed::new(PolySynth::bass()))
}
fn kit() -> Box<dyn Instrument> {
    Box::new(Knobbed::new(ElectroKit::new()))
}
fn sine() -> Box<dyn Instrument> {
    Box::new(Knobbed::new(SineSynth::new()))
}

fn strip(rig: &mut Rig, track: usize, db: f32, pan: f32) {
    rig.send(EngineCommand::SetStrip {
        strip: MixStrip::Track(track),
        gain: gain(db),
        pan,
    });
}

fn sends(rig: &mut Rig, track: usize, a: f32, b: f32, pre: u8) {
    rig.send(EngineCommand::SetSends {
        track,
        sends: sends_ab(a, b),
        pre,
    });
}

fn returns(rig: &mut Rig) {
    rig.builtin(MixStrip::Return(0), 0, K::Reverb, &[]);
    rig.builtin(MixStrip::Return(1), 0, K::Delay, &[]);
    rig.builtin(MixStrip::Master, 0, K::Limiter, &[(limiter::GAIN, 3.0)]);
}

fn set_loop(rig: &mut Rig, start: u64, end: u64) {
    rig.send(EngineCommand::SetLoop {
        start,
        end,
        on: true,
    });
}

fn play(rig: &mut Rig, from: u64) {
    rig.send(EngineCommand::Play { from });
}

/// An effect as it is, its sound coming `delay` frames late, and saying so, as a plugin with a
/// latency does.
struct Late {
    inner: Box<dyn Effect>,
    delay: usize,
    line: Vec<[f32; 2]>,
    at: usize,
}

impl Late {
    fn builtin(kind: K, delay: usize) -> Option<Box<dyn Effect>> {
        Some(Box::new(Late {
            inner: meloet_sound::effects::create(kind),
            delay: delay.max(1),
            line: Vec::new(),
            at: 0,
        }))
    }

    fn late(&mut self, left: &mut [f32], right: &mut [f32]) {
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            let was = self.line[self.at];
            self.line[self.at] = [*l, *r];
            [*l, *r] = was;
            self.at = (self.at + 1) % self.delay;
        }
    }
}

impl Effect for Late {
    fn prepare(&mut self, sample_rate: f32, max_frames: usize) {
        self.inner.prepare(sample_rate, max_frames);
        self.line = vec![[0.0; 2]; self.delay];
        self.at = 0;
    }
    fn set_param(&mut self, index: u32, value: f32) {
        self.inner.set_param(index, value);
    }
    fn process(&mut self, left: &mut [f32], right: &mut [f32], ctx: &EffectContext) {
        self.inner.process(left, right, ctx);
        self.late(left, right);
    }
    fn process_keyed(
        &mut self,
        left: &mut [f32],
        right: &mut [f32],
        key_l: &[f32],
        key_r: &[f32],
        ctx: &EffectContext,
    ) {
        self.inner.process_keyed(left, right, key_l, key_r, ctx);
        self.late(left, right);
    }
    fn reset(&mut self) {
        self.inner.reset();
        self.line.fill([0.0; 2]);
        self.at = 0;
    }
    fn latency(&self) -> u32 {
        self.delay as u32
    }
    fn reduction_db(&self) -> f32 {
        self.inner.reduction_db()
    }
}

/// An instrument as it is, its sound coming `delay` frames late, and saying so.
struct LateSound {
    inner: Box<dyn Instrument>,
    delay: usize,
    line: Vec<[f32; 2]>,
    at: usize,
}

impl LateSound {
    fn boxed(inner: Box<dyn Instrument>, delay: usize) -> Box<dyn Instrument> {
        Box::new(LateSound {
            inner,
            delay: delay.max(1),
            line: Vec::new(),
            at: 0,
        })
    }
}

impl Instrument for LateSound {
    fn prepare(&mut self, sample_rate: f32, max_frames: usize) {
        self.inner.prepare(sample_rate, max_frames);
        self.line = vec![[0.0; 2]; self.delay];
        self.at = 0;
    }
    fn event(&mut self, ev: InstrumentEvent) {
        self.inner.event(ev);
    }
    fn song_note_on(&mut self, note: u8, velocity: u8, place: SongPlace<'_>) {
        self.inner.song_note_on(note, velocity, place);
    }
    fn song_pedal(&mut self, value: u8, place: SongPlace<'_>) {
        self.inner.song_pedal(value, place);
    }
    fn render(&mut self, left: &mut [f32], right: &mut [f32]) {
        self.inner.render(left, right);
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            let was = self.line[self.at];
            self.line[self.at] = [*l, *r];
            [*l, *r] = was;
            self.at = (self.at + 1) % self.delay;
        }
    }
    fn reset(&mut self) {
        self.inner.reset();
        self.line.fill([0.0; 2]);
    }
    fn ask(&mut self, frames: usize) {
        self.inner.ask(frames);
    }
    fn played(&mut self, ev: InstrumentEvent) {
        self.inner.played(ev);
    }
    fn latency(&self) -> u32 {
        self.delay as u32
    }
    fn set_param_at(&mut self, frame: u32, id: u32, value: f32) -> bool {
        self.inner.set_param_at(frame, id, value)
    }
    fn set_knob(&mut self, knob: u32, place: f32) {
        self.inner.set_knob(knob, place);
    }
}

// --- The song of silence_exact.rs: a keyed compressor, lanes, a folder, returns, bypass and
// fader changes in silences, a stop, an audition. 240 a minute: a bar is a second. ---

fn mixer_instrument(track: usize) -> Box<dyn Instrument> {
    match track {
        0 => lead(),
        1 => kit(),
        3 => pad(),
        4 => bass(),
        _ => sine(),
    }
}

/// A few notes in the bars `bars`, with long silences between; the last track has none.
fn mixer_sequence(track: usize, bars: &[u64]) -> Sequence {
    let mut s = Score::new();
    if track < 5 {
        for &bar in bars {
            for beat in 0..3 {
                let tick = bar * BAR + beat * Q + track as u64 * 37;
                let note = 40 + (track as u8 * 7 + beat as u8 * 5) % 36;
                s.at(tick, on(note, 110));
                s.at(tick + Q / 2, off(note));
            }
        }
    }
    s.done()
}

/// An effect, what is set on it, and where it goes.
type Slot = (MixStrip, usize, K, &'static [(u32, f32)]);

fn mixer_setup(rig: &mut Rig) {
    rig.map(&timeline(24_000));
    for track in 0..6 {
        rig.instrument(track, mixer_instrument(track));
        let bars: &[u64] = if track % 2 == 0 { &[0, 4] } else { &[2] };
        rig.sequence(track, mixer_sequence(track, bars));
    }
    let fast: &[(u32, f32)] = &[(compressor::THRESHOLD, -40.0), (compressor::RELEASE, 10.0)];
    let slots: [Slot; 12] = [
        (
            MixStrip::Track(0),
            0,
            K::Eq4,
            &[(eq4::LOW_GAIN, 6.0), (eq4::HIGH_CUT, 1.0)],
        ),
        (MixStrip::Track(0), 1, K::Compressor, fast),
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
        (MixStrip::Track(4), 0, K::Compressor, fast),
        (MixStrip::Track(5), 0, K::Eq4, &[]),
        (MixStrip::Return(0), 0, K::Reverb, &[]),
        (MixStrip::Return(1), 0, K::Delay, &[]),
        (MixStrip::Folder(0), 0, K::Eq4, &[]),
        (MixStrip::Master, 0, K::Limiter, &[]),
    ];
    for (strip, slot, kind, params) in slots {
        rig.builtin(strip, slot, kind, params);
    }
    for track in 0..6 {
        let (b, pre) = if track == 3 { (0.4, 0b10) } else { (0.0, 0) };
        sends(rig, track, 0.3, b, pre);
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
        lane(AutoTarget::Volume, false, &[(BAR, 0.8), (3 * BAR, 0.3)]),
    ];
    rig.lanes(2, lanes);
    set_loop(rig, 0, 8 * BAR);
}

fn mixer(rig: &mut Rig, _: &Kit) {
    mixer_setup(rig);
    rig.run(0.5);
    play(rig, 0);
    rig.run(2.6);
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
    sends(rig, 0, 0.1, 0.2, 0b01);
    rig.run(6.6);
    rig.stop();
    rig.run(3.0);
    rig.send(EngineCommand::Audition {
        track: 3,
        keys: Chord::new(&[60, 64]),
        velocity: 100,
    });
    rig.run(0.4);
    rig.send(EngineCommand::AuditionOff);
    rig.run(2.0);
    play(rig, 2 * BAR);
    rig.run(5.0);
}

// --- The other song of silence_exact.rs: the sampled sounds and the knobs, moved by hand and
// by a lane, wheels, bends and pedals in silences. 240 a minute. ---

const SOUNDS: usize = 8;
/// A tick is 6.25 frames: this is 2.5 ms, shorter than any glide.
const SOON: u64 = 19;
const HAND_A: u64 = 26 * BAR / 10;
const HAND_B: u64 = 36 * BAR / 10;
const AFTER_HAND: u64 = 48;

fn sound(track: usize, kit: &Kit) -> Box<dyn Instrument> {
    match track {
        0 | 7 => lead(),
        1 => self::kit(),
        2 => pad(),
        3 => bass(),
        4 | 6 => Box::new(Knobbed::new(Sampler::new(kit.pack.clone()))),
        _ => Box::new(Knobbed::new(Sampler::new(kit.font.clone()))),
    }
}

fn score(track: usize) -> Sequence {
    let mut s = Score::new();
    let (wheel, pedal, volume, pan) = (1, 64, 7, 10);
    match track {
        0 => {
            s.note(0, Q / 2, 60);
            s.note(Q, Q / 2, 67);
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
    s.done()
}

fn knobs(rig: &mut Rig, track: usize, knobs: [f32; 4]) {
    rig.send(EngineCommand::SetKnobs { track, knobs });
}

fn sounds(rig: &mut Rig, kit: &Kit) {
    rig.map(&timeline(24_000));
    for track in 0..SOUNDS {
        rig.instrument(track, sound(track, kit));
        rig.sequence(track, score(track));
        rig.send(EngineCommand::SetStrip {
            strip: MixStrip::Track(track),
            gain: 0.6,
            pan: track as f32 / 7.0 - 0.5,
        });
    }
    let points = [
        (BAR, 0.5),
        (BAR + 2 * Q, 0.2),
        (2 * BAR + Q, 0.9),
        (3 * BAR, 0.5),
    ];
    rig.lanes(
        1,
        vec![lane(AutoTarget::Instrument { param: 0 }, false, &points)],
    );
    set_loop(rig, 0, 8 * BAR);
    rig.run(0.5);
    knobs(rig, 0, [0.5, 0.5, 0.5, 0.7]);
    knobs(rig, 4, [0.5, 0.5, 0.5, 0.7]);
    knobs(rig, 3, [0.3, 0.5, 0.5, 0.0]);
    knobs(rig, 6, [0.85, 0.2, 0.9, 0.5]);
    knobs(rig, 1, [0.5, 0.5, 0.8, 0.0]);
    play(rig, 0);
    rig.run(2.6);
    knobs(rig, 2, [0.5, 0.8, 0.5, 0.6]);
    knobs(rig, 4, [0.5, 0.5, 0.5, 0.2]);
    rig.run(1.0);
    knobs(rig, 3, [0.8, 0.5, 0.5, 0.0]);
    knobs(rig, 6, [0.2, 0.2, 0.9, 0.5]);
    knobs(rig, 1, [0.5, 0.5, 0.1, 0.0]);
    rig.run(5.6);
    rig.stop();
    rig.run(3.0);
    rig.send(EngineCommand::Audition {
        track: 4,
        keys: Chord::new(&[50, 72]),
        velocity: 100,
    });
    rig.run(0.4);
    rig.send(EngineCommand::AuditionOff);
    rig.run(2.0);
    knobs(rig, 0, [0.5, 0.5, 0.5, 0.0]);
    play(rig, 2 * BAR);
    rig.run(7.0);
}

// --- The layout of tracks_speed.rs (make_song.py --tracks N), with the computed sounds: 200
// notes a track over 16 bars at 96, a loop round those bars. ---

const BAND_BARS: u64 = 16;

/// The kind of sound, the keys, the inserts and the send to return A (dB) of a track.
type Member = (&'static str, (u8, u8), &'static [K], Option<f32>);

const BAND: [Member; 8] = [
    ("piano", (48, 85), &[K::Eq4, K::Compressor], Some(-15.0)),
    ("bass", (28, 53), &[K::Compressor], None),
    ("kit", (36, 52), &[K::Eq4, K::Compressor], Some(-24.0)),
    ("strings", (48, 85), &[K::Eq4], Some(-15.0)),
    ("epiano", (48, 85), &[], Some(-15.0)),
    ("lead", (60, 85), &[K::Compressor], Some(-15.0)),
    ("pad", (48, 73), &[], Some(-15.0)),
    ("organ", (48, 85), &[K::Eq4, K::Compressor], Some(-15.0)),
];
const PANS: [f32; 8] = [0.0, -0.2, 0.0, 0.3, -0.4, 0.2, -0.1, 0.4];

struct Lcg(u64);

impl Lcg {
    fn below(&mut self, n: u64) -> u64 {
        self.0 = (self.0)
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (self.0 >> 33) % n
    }
}

fn band_sequence(track: usize) -> Sequence {
    let (_, (lo, hi), ..) = BAND[track % BAND.len()];
    let length = BAND_BARS * BAR;
    let count = 200;
    let mut rng = Lcg(track as u64 * 1000 + 1);
    let mut s = Score::new();
    for i in 0..count {
        let start = (i * length / count + rng.below(Q / 8)).min(length - 1);
        let long = [Q / 4, Q / 2, Q, 2 * Q][rng.below(4) as usize].min(length - start);
        let note = lo + rng.below(u64::from(hi - lo)) as u8;
        let velocity = 40 + rng.below(61) as u8;
        s.at(start, on(note, velocity));
        s.at(start + long, off(note));
    }
    s.done()
}

fn band_setup(rig: &mut Rig, count: usize) {
    rig.map(&timeline(9_600));
    for track in 0..count {
        let (name, _, inserts, to_a) = BAND[track % BAND.len()];
        let instrument = match name {
            "lead" => lead(),
            "pad" => pad(),
            "bass" => bass(),
            "kit" => kit(),
            _ => sine(),
        };
        rig.instrument(track, instrument);
        rig.sequence(track, band_sequence(track));
        for (slot, kind) in inserts.iter().enumerate() {
            rig.builtin(MixStrip::Track(track), slot, *kind, &[]);
        }
        strip(rig, track, -6.0, PANS[track % PANS.len()]);
        if let Some(db) = to_a {
            sends(rig, track, gain(db), 0.0, 0);
        }
    }
    returns(rig);
    set_loop(rig, 0, BAND_BARS * BAR);
}

fn band(rig: &mut Rig, count: usize) {
    band_setup(rig, count);
    rig.run(0.4);
    // The loop goes round 2.5 s after this.
    play(rig, (BAND_BARS - 1) * BAR);
    rig.run(3.5);
    rig.silent(&[1, 3]);
    rig.run(0.5);
    rig.silent(&[]);
    rig.run(0.5);
    rig.stop();
    rig.run(0.5);
}

// --- Tracks that read ahead: the latency of an insert, of an instrument, and of the bus of a
// folder, round a loop of a bar at 120, while they change. ---

fn ahead_setup(rig: &mut Rig) {
    rig.map(&timeline(12_000));
    rig.instrument(0, lead());
    rig.effect(MixStrip::Track(0), 0, Late::builtin(K::Eq4, 300));
    rig.instrument(1, LateSound::boxed(kit(), 64));
    rig.instrument(2, pad());
    rig.instrument(3, bass());
    rig.effect(MixStrip::Track(3), 0, Late::builtin(K::Eq4, 100));
    rig.instrument(4, sine());
    rig.effect(MixStrip::Folder(0), 0, Late::builtin(K::Compressor, 500));
    for track in [2, 3] {
        rig.send(EngineCommand::SetTrackFolder {
            track,
            folder: Some(0),
        });
    }
    // Notes right at the loop's end and start, where a lane read ahead goes round first.
    let mut s = Score(notes(0, BAR, Q, Q / 2, &[60, 64, 67]).events().to_vec());
    s.note(BAR - Q / 4, Q / 8, 60);
    s.note(Q / 2, Q / 2, 64);
    s.note(BAR - 10, 5, 67);
    rig.sequence(0, s.done());
    rig.sequence(1, notes(0, BAR, Q / 2, Q / 4, &[36, 42, 38, 42]));
    rig.sequence(2, notes(Q / 3, BAR, 2 * Q, Q, &[52, 55]));
    rig.sequence(3, notes(0, BAR, Q, Q / 3, &[36, 43, 41, 31]));
    rig.sequence(4, notes(BAR - Q, BAR, Q, Q - 1, &[72]));
    for track in 0..5 {
        strip(rig, track, -8.0, track as f32 / 4.0 - 0.5);
    }
    sends(rig, 4, 0.4, 0.0, 0);
    returns(rig);
    set_loop(rig, 0, BAR);
}

fn ahead(rig: &mut Rig, _: &Kit) {
    ahead_setup(rig);
    rig.run(0.3);
    play(rig, 0);
    rig.run(3.0);
    rig.send(EngineCommand::SetBypass {
        strip: MixStrip::Track(0),
        slot: 0,
        bypassed: true,
    });
    rig.run(1.0);
    rig.send(EngineCommand::SetBypass {
        strip: MixStrip::Track(0),
        slot: 0,
        bypassed: false,
    });
    rig.run(1.0);
    rig.send(EngineCommand::SetTrackFolder {
        track: 2,
        folder: None,
    });
    rig.effect(MixStrip::Track(4), 1, Late::builtin(K::Saturation, 250));
    rig.run(1.0);
    rig.send(EngineCommand::Locate { tick: BAR / 2 });
    rig.run(1.5);
    rig.stop();
    rig.run(0.7);
}

// --- A recording with a count-in, the metronome, keys, a meter and a tempo change, a jump,
// a punch, and a sample that waits for the beat. ---

fn count_in(rig: &mut Rig, _: &Kit) {
    let mut line = timeline(12_000);
    line.meter_changes.push(MeterChange {
        bar: 2,
        meter: Meter::new(3, 4).unwrap(),
    });
    let changed = 2 * BAR + 3 * Q;
    line.tempo_points.push(TempoPoint {
        tick: changed,
        tempo: Tempo::from_centi(10_000).unwrap(),
        ramp: false,
    });
    rig.map(&line);
    let instruments: [fn() -> Box<dyn Instrument>; 4] = [lead, kit, bass, pad];
    for (track, make) in instruments.into_iter().enumerate() {
        rig.instrument(track, make());
        strip(rig, track, -6.0, 0.0);
    }
    rig.sequence(1, notes(0, 8 * BAR, Q / 2, Q / 4, &[36, 42, 38, 42]));
    rig.sequence(2, notes(0, 8 * BAR, Q, Q / 2, &[36, 36, 43, 41]));
    rig.sequence(3, notes(Q / 2, 8 * BAR, 3 * Q, 2 * Q, &[60, 64]));
    rig.send(EngineCommand::SetPlayTarget { track: 0 });
    rig.send(EngineCommand::SetMetronome { on: true });
    rig.send(EngineCommand::SetClick {
        sound: meloet_engine::ClickSound::Tick,
        gain: 0.8,
        recording_only: false,
    });
    rig.run(0.3);
    rig.send(EngineCommand::Record {
        from: BAR,
        count_in_beats: 4,
        muted: tracks(&[2]),
    });
    rig.key(1, on(60, 90));
    rig.run(0.6);
    rig.key(1, off(60));
    rig.run(1.0);
    rig.key(1, on(64, 100));
    rig.run(0.3);
    rig.key(1, off(64));
    rig.run(0.5);
    rig.send(EngineCommand::SetRecordMuted {
        muted: tracks(&[1]),
    });
    rig.key(1, on(67, 80));
    rig.run(0.8);
    rig.key(1, off(67));
    rig.stop();
    rig.run(0.5);
    rig.send(EngineCommand::SetClick {
        sound: meloet_engine::ClickSound::Cowbell,
        gain: 1.2,
        recording_only: true,
    });
    play(rig, 0);
    rig.send(EngineCommand::JumpAt {
        at: BAR,
        to: changed + Q,
    });
    rig.run(1.0);
    rig.sample_on_beat(Box::new(PhrasePlayer::new(lead(), lead_line())));
    rig.run(1.5);
    rig.send(EngineCommand::RecordRange {
        start: changed + 3 * Q,
        end: changed + 9 * Q,
    });
    rig.send(EngineCommand::RecordHere {
        muted: tracks(&[3]),
    });
    rig.key(1, on(72, 110));
    rig.run(0.4);
    rig.key(1, off(72));
    rig.run(1.1);
    rig.send(EngineCommand::StopSample);
    rig.stop();
    rig.run(0.8);
}

// --- The arpeggio of the play target, while the song stands still and while it plays, with a
// second keyboard on another track, and a new map under it. ---

fn arp(rig: &mut Rig, _: &Kit) {
    rig.map(&timeline(12_000));
    rig.instrument(0, lead());
    rig.instrument(1, pad());
    rig.instrument(2, kit());
    rig.sequence(2, notes(0, 2 * BAR, Q / 2, Q / 4, &[36, 42]));
    for track in 0..3 {
        strip(rig, track, -6.0, track as f32 / 2.0 - 0.5);
    }
    let mut also = [None; meloet_engine::MAX_ALSO_KEYS];
    also[0] = Some((1, 2));
    rig.send(EngineCommand::SetKeyRoutes {
        routes: KeyRoutes {
            target_from: 1,
            also,
        },
    });
    let arp = |shape, rate, triplet, octaves, hold| Arp {
        on: true,
        shape,
        rate,
        triplet,
        octaves,
        hold,
    };
    rig.send(EngineCommand::SetArp {
        track: 0,
        arp: arp(ArpShape::Up, ArpRate::Sixteenth, false, 2, false),
    });
    rig.run(0.2);
    for note in [60, 64, 67] {
        rig.key(1, on(note, 100));
    }
    rig.key(2, on(48, 90));
    rig.run(1.0);
    rig.key(1, off(64));
    rig.run(0.3);
    for note in [60, 67] {
        rig.key(1, off(note));
    }
    rig.key(2, off(48));
    rig.run(0.3);
    set_loop(rig, 0, 2 * BAR);
    play(rig, 0);
    for note in [62, 65, 69] {
        rig.key(1, on(note, 100));
    }
    rig.run(1.5);
    rig.send(EngineCommand::SetArp {
        track: 0,
        arp: arp(ArpShape::UpDown, ArpRate::Eighth, true, 1, true),
    });
    rig.run(1.0);
    for note in [62, 65, 69] {
        rig.key(1, off(note));
    }
    rig.run(1.0);
    rig.map(&timeline(15_000));
    rig.run(1.0);
    rig.send(EngineCommand::SetArp {
        track: 0,
        arp: arp(ArpShape::Random, ArpRate::ThirtySecond, false, 3, false),
    });
    rig.key(1, on(72, 120));
    rig.key(1, on(76, 120));
    rig.run(0.7);
    rig.send(EngineCommand::AllNotesOff);
    rig.run(0.3);
    rig.stop();
    rig.run(0.5);
}

// --- Tempo ramps under delays that follow the tempo, lanes of every kind (an insert's with
// curves, the fader's, the pan's, a send's, the mute lane, the instrument's, the master's),
// and knobs. ---

fn ramp_setup(rig: &mut Rig) {
    let mut line = timeline(12_000);
    line.head_ramp = true;
    let point = |tick, centi, ramp| TempoPoint {
        tick,
        tempo: Tempo::from_centi(centi).unwrap(),
        ramp,
    };
    line.tempo_points = vec![
        point(BAR, 20_000, true),
        point(2 * BAR, 9_000, false),
        point(3 * BAR, 14_000, false),
    ];
    rig.map(&line);
    let instruments: [fn() -> Box<dyn Instrument>; 4] = [lead, kit, pad, bass];
    for (track, make) in instruments.into_iter().enumerate() {
        rig.instrument(track, make());
        strip(rig, track, -6.0, 0.0);
    }
    rig.sequence(0, notes(0, 4 * BAR, Q, Q / 3, &[60, 67, 64, 72]));
    rig.sequence(1, notes(0, 4 * BAR, Q / 2, Q / 4, &[36, 42, 38, 46]));
    rig.sequence(2, notes(0, 4 * BAR, 2 * Q, 2 * Q - 7, &[48, 55, 52]));
    rig.sequence(3, notes(Q / 4, 4 * BAR, Q, Q / 2, &[36, 31, 41, 43]));
    let follows = [
        (delay::SYNC, 1.0),
        (delay::INTERVAL_STEP, 2.0),
        (delay::FEEDBACK, 45.0),
        (delay::MIX, 40.0),
    ];
    rig.builtin(MixStrip::Track(0), 0, K::Delay, &follows);
    rig.builtin(
        MixStrip::Track(1),
        0,
        K::Saturation,
        &[(saturation::DRIVE, 12.0)],
    );
    rig.builtin(MixStrip::Track(2), 0, K::Chorus, &[(chorus::DEPTH, 70.0)]);
    rig.builtin(MixStrip::Track(3), 0, K::Compressor, &[]);
    rig.builtin(MixStrip::Return(0), 0, K::Reverb, &[]);
    let back = [(delay::SYNC, 1.0), (delay::INTERVAL_STEP, 1.0)];
    rig.builtin(MixStrip::Return(1), 0, K::Delay, &back);
    sends(rig, 1, 0.3, 0.4, 0);
    sends(rig, 2, 0.4, 0.2, 0b01);
    let mut curved = insert_lane(
        0,
        delay::MIX,
        K::Delay,
        &[(0, 0.2), (BAR, 0.8), (2 * BAR + Q, 0.1), (3 * BAR, 0.6)],
    );
    curved.curves = vec![
        Curve::new(CurveKind::Bend, 0.6),
        Curve::new(CurveKind::S, -0.4),
        Curve::LINE,
        Curve::LINE,
    ];
    let mute = [
        (0, 0.0),
        (BAR + Q, 1.0),
        (BAR + 2 * Q + 5, 0.0),
        (3 * BAR, 1.0),
        (3 * BAR + Q, 0.0),
    ];
    rig.lanes(
        0,
        vec![
            curved,
            lane(AutoTarget::Pan, false, &[(0, 0.2), (2 * BAR, 0.8)]),
            lane(AutoTarget::Mute, true, &mute),
        ],
    );
    rig.lanes(
        1,
        vec![
            lane(AutoTarget::Send(Bus::B), false, &[(0, 0.0), (2 * BAR, 0.9)]),
            lane(
                AutoTarget::Volume,
                true,
                &[(0, 0.7), (BAR, 0.5), (3 * BAR, 0.8)],
            ),
        ],
    );
    let bright = [(0, 0.1), (BAR + Q / 2, 0.9), (3 * BAR, 0.3)];
    rig.lanes(
        2,
        vec![lane(AutoTarget::Instrument { param: 0 }, false, &bright)],
    );
    rig.master_lanes(vec![lane(
        AutoTarget::Volume,
        false,
        &[(0, 0.6), (2 * BAR, 0.8), (4 * BAR, 0.5)],
    )]);
    knobs(rig, 3, [0.7, 0.3, 0.5, 0.2]);
    set_loop(rig, 0, 4 * BAR);
}

fn ramp(rig: &mut Rig, _: &Kit) {
    ramp_setup(rig);
    rig.run(0.2);
    play(rig, 0);
    rig.run(5.0);
    knobs(rig, 3, [0.2, 0.8, 0.5, 0.6]);
    rig.run(4.0);
    rig.send(EngineCommand::Locate { tick: BAR + Q });
    rig.run(1.5);
    rig.stop();
    rig.run(1.0);
}

// --- The rings for listening: an insert compared in and out (with a latency, so the sound that
// goes past it is delayed), an EQ watched, on a track, a folder and the master; mono and the
// trim of the master. ---

fn listen(rig: &mut Rig, _: &Kit) {
    rig.map(&timeline(12_000));
    rig.instrument(0, lead());
    rig.instrument(1, kit());
    rig.instrument(2, pad());
    rig.sequence(0, notes(0, 2 * BAR, Q, Q / 2, &[60, 64, 67, 72]));
    rig.sequence(1, notes(0, 2 * BAR, Q / 2, Q / 4, &[36, 42, 38, 42]));
    rig.sequence(2, notes(0, 2 * BAR, 2 * Q, 2 * Q, &[48, 53]));
    rig.builtin(MixStrip::Track(0), 0, K::Eq4, &[(eq4::LOW_GAIN, 4.0)]);
    rig.builtin(MixStrip::Track(0), 1, K::Compressor, &[]);
    rig.effect(MixStrip::Track(1), 0, Late::builtin(K::Eq4, 200));
    rig.builtin(MixStrip::Track(1), 1, K::Saturation, &[]);
    rig.builtin(MixStrip::Folder(0), 0, K::Eq4, &[(eq4::HIGH_GAIN, -6.0)]);
    rig.send(EngineCommand::SetTrackFolder {
        track: 2,
        folder: Some(0),
    });
    returns(rig);
    set_loop(rig, 0, 2 * BAR);
    let listen = |rig: &mut Rig, at, out, heard, passed, serial| {
        rig.send(EngineCommand::SetListenSlot {
            at,
            out,
            heard,
            passed,
            serial,
        });
    };
    let watch = |rig: &mut Rig, at, serial| {
        rig.send(EngineCommand::SetWatchSlot { at, serial });
    };
    watch(rig, Some((MixStrip::Track(0), 0)), 1);
    listen(rig, Some((MixStrip::Track(1), 0)), false, 0.9, 1.1, 7);
    play(rig, 0);
    rig.run(1.2);
    listen(rig, Some((MixStrip::Track(1), 0)), true, 0.9, 1.1, 7);
    rig.run(1.0);
    rig.send(EngineCommand::MoveEffect {
        strip: MixStrip::Track(1),
        from: 0,
        to: 2,
    });
    rig.run(0.6);
    listen(rig, Some((MixStrip::Track(0), 1)), false, 1.0, 0.8, 8);
    watch(rig, Some((MixStrip::Folder(0), 0)), 2);
    rig.run(0.8);
    rig.send(EngineCommand::SetMonoListen { on: true });
    rig.send(EngineCommand::SetListenTrim { gain: 0.7 });
    watch(rig, Some((MixStrip::Master, 0)), 3);
    rig.run(0.6);
    listen(rig, None, false, 1.0, 1.0, 9);
    watch(rig, None, 0);
    rig.send(EngineCommand::SetMonoListen { on: false });
    rig.send(EngineCommand::SetListenTrim { gain: 1.0 });
    rig.run(0.5);
    rig.stop();
    rig.run(0.4);
}

// --- Keys between tracks: a chain of three, a loop of two, a track only the keys hear, and
// tracks gone silent. ---

fn keys_setup(rig: &mut Rig) {
    rig.map(&timeline(12_000));
    let instruments: [fn() -> Box<dyn Instrument>; 7] = [kit, bass, pad, lead, pad, lead, kit];
    for (track, make) in instruments.into_iter().enumerate() {
        rig.instrument(track, make());
        strip(rig, track, -8.0, track as f32 / 6.0 - 0.5);
    }
    rig.sequence(0, notes(0, 2 * BAR, Q, Q / 4, &[36]));
    rig.sequence(1, notes(0, 2 * BAR, Q / 2, Q / 3, &[36, 43, 41]));
    rig.sequence(2, notes(0, 2 * BAR, BAR / 2, BAR / 2 - 3, &[48, 52, 55]));
    rig.sequence(3, notes(Q / 4, 2 * BAR, Q / 2, Q / 4, &[72, 76, 79]));
    rig.sequence(4, notes(0, 2 * BAR, Q, Q - 5, &[50, 57]));
    rig.sequence(5, notes(Q / 3, 2 * BAR, Q, Q / 2, &[69, 74]));
    rig.sequence(6, notes(Q / 2, 2 * BAR, Q, Q / 8, &[42]));
    let fast = [(compressor::THRESHOLD, -40.0), (compressor::RELEASE, 20.0)];
    let keyed = [
        (1, 0, K::Compressor, Some(0)),
        (2, 0, K::Compressor, Some(1)),
        (3, 0, K::Gate, Some(2)),
        (3, 1, K::Multiband, Some(0)),
        (4, 0, K::Compressor, Some(5)),
        (5, 0, K::DynamicEq, Some(4)),
        (1, 1, K::Compressor, Some(6)),
    ];
    for (track, slot, kind, source) in keyed {
        let params: &[(u32, f32)] = match kind {
            K::Compressor => &fast,
            K::Gate => &[(gate::THRESHOLD, -30.0)],
            _ => &[],
        };
        rig.builtin(MixStrip::Track(track), slot, kind, params);
        rig.send(EngineCommand::SetKey {
            track,
            slot,
            source,
        });
    }
    rig.key_only(&[6]);
    returns(rig);
    set_loop(rig, 0, 2 * BAR);
}

fn keys(rig: &mut Rig, _: &Kit) {
    keys_setup(rig);
    play(rig, 0);
    rig.run(2.0);
    rig.send(EngineCommand::SetKey {
        track: 2,
        slot: 0,
        source: Some(4),
    });
    rig.run(1.0);
    rig.silent(&[0]);
    rig.run(0.8);
    rig.silent(&[]);
    rig.key_only(&[]);
    rig.run(0.8);
    rig.send(EngineCommand::SetKey {
        track: 3,
        slot: 0,
        source: None,
    });
    rig.run(0.8);
    rig.stop();
    rig.run(0.5);
}

// --- Vocal clips from a ring (fades, volumes that change, a jump, a splice, the loop laid out
// in the ring), a frozen track that thaws, and a voice from the input through its effects. An
// export has no voice and no baked sound. ---

fn regions(gains: [f32; 3]) -> Vec<ClipRegion> {
    let s = |seconds: f64| (seconds * f64::from(super::RATE)) as u64;
    vec![
        ClipRegion {
            start: s(0.2),
            end: s(1.5),
            fade_in: 480,
            fade_out: 960,
            gain: gains[0],
        },
        ClipRegion {
            start: s(1.5),
            end: s(3.0),
            fade_in: 0,
            fade_out: 0,
            gain: gains[1],
        },
        ClipRegion {
            start: s(3.3),
            end: s(6.0),
            fade_in: 2000,
            fade_out: 2000,
            gain: gains[2],
        },
    ]
}

fn clips_setup(rig: &mut Rig) {
    let live = rig.mode() == Mode::Live;
    rig.map(&timeline(12_000));
    rig.instrument(0, pad());
    rig.sequence(0, notes(0, 2 * BAR, 2 * Q, 2 * Q - 9, &[48, 52, 55, 59]));
    rig.builtin(MixStrip::Track(1), 0, K::Eq4, &[(eq4::LOW_CUT, 1.0)]);
    rig.clips(1, regions([0.8, 0.5, 1.2]), true);
    sends(rig, 1, 0.3, 0.0, 0);
    rig.instrument(2, lead());
    rig.sequence(2, notes(0, 2 * BAR, Q, Q / 2, &[64, 67, 71]));
    rig.builtin(MixStrip::Track(2), 0, K::Compressor, &[]);
    if live {
        rig.send(EngineCommand::SetFrozen { track: 2, on: true });
        let baked = vec![ClipRegion {
            start: 0,
            end: 8 * u64::from(super::RATE),
            fade_in: 0,
            fade_out: 0,
            gain: 1.0,
        }];
        rig.clips(2, baked, true);
        rig.input();
        rig.send(EngineCommand::SetVoice {
            track: 3,
            voice: Some(Voice {
                left: 0,
                right: 1,
                on: true,
            }),
        });
        let voice = meloet_sound::effects::create(K::Compressor);
        rig.voice_effects(3, Some(voice));
        rig.builtin(MixStrip::Track(3), 0, K::Eq4, &[(eq4::HIGH_GAIN, 3.0)]);
    }
    for track in 0..4 {
        strip(rig, track, -6.0, track as f32 / 3.0 - 0.5);
    }
    returns(rig);
    set_loop(rig, 0, 2 * BAR);
}

fn clips(rig: &mut Rig, _: &Kit) {
    clips_setup(rig);
    rig.run(0.4);
    play(rig, 0);
    rig.run(2.0);
    rig.clips(1, regions([0.4, 1.0, 0.7]), false);
    rig.run(1.0);
    rig.send(EngineCommand::Locate { tick: BAR / 2 });
    rig.run(1.5);
    rig.send(EngineCommand::SetFrozen {
        track: 2,
        on: false,
    });
    rig.run(1.0);
    rig.send(EngineCommand::SpliceClips { track: 1 });
    rig.run(1.0);
    rig.send(EngineCommand::SetVoice {
        track: 3,
        voice: Some(Voice {
            left: 1,
            right: 0,
            on: false,
        }),
    });
    rig.run(0.4);
    rig.stop();
    rig.run(0.6);
}

// --- What is swapped, moved, tried, cleared and held while the song plays, each with its
// overlap: instruments, effects, sequences, lanes, folders and their ways. ---

fn swaps(rig: &mut Rig, _: &Kit) {
    rig.map(&timeline(12_000));
    let instruments: [fn() -> Box<dyn Instrument>; 5] = [lead, kit, pad, bass, sine];
    for (track, make) in instruments.into_iter().enumerate() {
        rig.instrument(track, make());
        strip(rig, track, -6.0, track as f32 / 4.0 - 0.5);
        sends(rig, track, 0.2, 0.1, 0);
    }
    rig.sequence(0, notes(0, 2 * BAR, Q, Q / 2, &[60, 64, 67]));
    rig.sequence(1, notes(0, 2 * BAR, Q / 2, Q / 4, &[36, 42, 38, 42]));
    rig.sequence(2, notes(0, 2 * BAR, BAR / 2, BAR / 2 - 11, &[48, 52]));
    rig.sequence(3, notes(Q / 4, 2 * BAR, Q, Q / 2, &[36, 43]));
    rig.sequence(4, notes(Q / 2, 2 * BAR, Q, Q / 3, &[72, 79]));
    rig.builtin(MixStrip::Track(1), 0, K::Eq4, &[(eq4::HIGH_GAIN, 4.0)]);
    rig.builtin(MixStrip::Track(2), 0, K::Compressor, &[]);
    rig.builtin(MixStrip::Track(2), 1, K::Saturation, &[]);
    rig.builtin(MixStrip::Folder(0), 0, K::Eq4, &[(eq4::LOW_GAIN, 3.0)]);
    rig.builtin(MixStrip::Folder(1), 0, K::Compressor, &[]);
    rig.send(EngineCommand::SetTrackFolder {
        track: 4,
        folder: Some(1),
    });
    rig.send(EngineCommand::SetTrackFolder {
        track: 3,
        folder: Some(0),
    });
    rig.send(EngineCommand::SetFolderOut {
        folder: 1,
        to: Some(0),
    });
    rig.lanes(
        2,
        vec![lane(AutoTarget::Volume, false, &[(0, 0.4), (BAR, 0.9)])],
    );
    rig.master_lanes(vec![lane(
        AutoTarget::Volume,
        false,
        &[(0, 0.7), (2 * BAR, 0.9)],
    )]);
    returns(rig);
    set_loop(rig, 0, 2 * BAR);
    play(rig, 0);
    rig.run(1.0);
    rig.instrument(0, pad());
    rig.builtin(MixStrip::Track(1), 0, K::Compressor, &[]);
    rig.run(0.5);
    rig.send(EngineCommand::MoveEffect {
        strip: MixStrip::Track(2),
        from: 0,
        to: 2,
    });
    rig.try_instrument(3, lead());
    rig.run(0.5);
    rig.send(EngineCommand::EndTrial {
        track: 3,
        keep: false,
    });
    rig.run(0.3);
    rig.try_instrument(3, kit());
    rig.run(0.3);
    rig.send(EngineCommand::EndTrial {
        track: 3,
        keep: true,
    });
    rig.run(0.3);
    rig.send(EngineCommand::MoveInstrument { from: 4, to: 1 });
    rig.run(0.4);
    rig.send(EngineCommand::ClearTrack { track: 0 });
    rig.run(0.3);
    rig.send(EngineCommand::ClearFolder { folder: 1 });
    rig.send(EngineCommand::SetFolderOut {
        folder: 1,
        to: None,
    });
    rig.run(0.3);
    let mut s = Score(
        notes(0, 2 * BAR, BAR / 2, BAR / 2 - 11, &[48, 52])
            .events()
            .to_vec(),
    );
    for (tick, note) in [(Q / 4, 60), (BAR + Q / 3, 63)] {
        s.note(tick, Q / 2, note);
    }
    rig.grow(2, s.done());
    rig.sequence(3, notes(Q / 8, 2 * BAR, Q / 2, Q / 4, &[38, 45]));
    rig.run(0.5);
    rig.lanes(
        2,
        vec![lane(AutoTarget::Pan, false, &[(0, 0.1), (BAR, 0.9)])],
    );
    rig.send(EngineCommand::HoldLane {
        track: 2,
        target: AutoTarget::Pan,
        on: true,
    });
    rig.run(0.4);
    rig.send(EngineCommand::HoldLane {
        track: 2,
        target: AutoTarget::Pan,
        on: false,
    });
    rig.run(0.3);
    rig.master_lanes(vec![lane(
        AutoTarget::Volume,
        false,
        &[(0, 0.9), (BAR, 0.5)],
    )]);
    rig.send(EngineCommand::HoldMasterLane { on: true });
    rig.run(0.3);
    rig.send(EngineCommand::HoldMasterLane { on: false });
    knobs(rig, 3, [0.3, 0.7, 0.2, 0.9]);
    rig.send(EngineCommand::SetEffectParam {
        strip: MixStrip::Track(1),
        slot: 0,
        param: compressor::THRESHOLD,
        value: -35.0,
    });
    rig.run(0.5);
    rig.send(EngineCommand::SetTrackFolder {
        track: 3,
        folder: None,
    });
    rig.run(0.4);
    rig.stop();
    rig.run(0.4);
}

// --- A track beside another one (docs/architecture.md 27-41): what the first track sounds
// like must not depend on what the second one plays. The second track's fader is all the way
// down, so only how it cuts the work could be heard. ---

fn beside_setup(rig: &mut Rig, ramp: bool) {
    let mut line = timeline(11_000);
    if ramp {
        line.head_ramp = true;
        line.tempo_points = vec![
            TempoPoint {
                tick: BAR,
                tempo: Tempo::from_centi(18_000).unwrap(),
                ramp: true,
            },
            TempoPoint {
                tick: 2 * BAR,
                tempo: Tempo::from_centi(9_000).unwrap(),
                ramp: false,
            },
        ];
    }
    rig.map(&line);
    // Down before anything is on the track: an empty track's fader moves at once.
    rig.send(EngineCommand::SetStrip {
        strip: MixStrip::Track(1),
        gain: 0.0,
        pan: 0.0,
    });
    rig.run(0.1);
    rig.instrument(0, lead());
    rig.instrument(1, kit());
    strip(rig, 0, -6.0, 0.2);
    rig.sequence(0, notes(0, 3 * BAR, Q, Q / 3, &[60, 67, 64, 72]));
    rig.builtin(MixStrip::Track(0), 0, K::Eq4, &[(eq4::HIGH_GAIN, 4.0)]);
    rig.builtin(MixStrip::Track(0), 1, K::Compressor, &[]);
    let follows = [
        (delay::SYNC, 1.0),
        (delay::INTERVAL_STEP, 2.0),
        (delay::FEEDBACK, 45.0),
        (delay::MIX, 40.0),
    ];
    rig.builtin(MixStrip::Track(0), 2, K::Delay, &follows);
    rig.lanes(
        0,
        vec![
            insert_lane(2, delay::MIX, K::Delay, &[(0, 0.2), (2 * BAR, 0.8)]),
            lane(AutoTarget::Pan, false, &[(0, 0.2), (2 * BAR, 0.8)]),
            lane(AutoTarget::Volume, false, &[(0, 0.5), (BAR, 0.9)]),
        ],
    );
    knobs(rig, 0, [0.7, 0.3, 0.5, 0.6]);
    set_loop(rig, 0, 3 * BAR);
}

/// Many short notes off the first track's grid.
fn beside_busy(rig: &mut Rig) {
    rig.sequence(1, notes(7, 3 * BAR, Q / 4 + 3, Q / 9, &[36, 42, 38, 46]));
}

fn beside_run(rig: &mut Rig) {
    play(rig, 0);
    rig.run(7.0);
    rig.stop();
    rig.run(0.5);
}

fn beside_alone(rig: &mut Rig, _: &Kit) {
    beside_setup(rig, false);
    beside_run(rig);
}

fn beside_mix(rig: &mut Rig, _: &Kit) {
    beside_setup(rig, false);
    beside_busy(rig);
    beside_run(rig);
}

fn beside_ramp_alone(rig: &mut Rig, _: &Kit) {
    beside_setup(rig, true);
    beside_run(rig);
}

fn beside_ramp_mix(rig: &mut Rig, _: &Kit) {
    beside_setup(rig, true);
    beside_busy(rig);
    beside_run(rig);
}

fn beside_ramp_solo(rig: &mut Rig, _: &Kit) {
    beside_setup(rig, true);
    beside_busy(rig);
    rig.silent(&[1]);
    beside_run(rig);
}

/// Pairs of songs that are to sound the same: in each, the second track plays nothing, plays
/// many notes, or is silenced by a solo.
#[allow(dead_code)]
pub fn beside() -> Vec<[Song; 2]> {
    let one = |name, play| song(name, Mode::Live, 2, play);
    vec![
        [one("alone", beside_alone), one("mix", beside_mix)],
        [
            one("ramp-alone", beside_ramp_alone),
            one("ramp-mix", beside_ramp_mix),
        ],
        [
            one("ramp-solo", beside_ramp_solo),
            one("ramp-mix", beside_ramp_mix),
        ],
    ]
}
