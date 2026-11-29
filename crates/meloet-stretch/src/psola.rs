//! The pitch of one voice moved period by period: pitch-synchronous overlap-add in the time
//! domain (the idea of Moulines and Charpentier, "Pitch-synchronous waveform processing
//! techniques for text-to-speech synthesis using diphones", Speech Communication 9, 1990),
//! written here from the paper's idea. Safe Rust, no FFI.
//!
//! The voiced stretches of the file (where [`PitchTrack`] has a pitch) are cut into grains of
//! two periods around marks one period apart; the grains are laid down again closer together or
//! further apart. Each grain keeps its own shape, so the character of the voice (its formants),
//! its breath and its phase stay as they were sung. What is kept as the rule of this file:
//!
//! - the length never changes: a grain is laid within half a period of where it was taken
//!   (within one period by [`VoiceWay::Matched`]);
//! - a period is what the wave itself takes to come again, which is two of the periods the
//!   detector heard where it heard the voice an octave up ([`hears_twice`]);
//! - where nothing moves the samples of the file are the answer, bit for bit: everything without
//!   a pitch, and every period between two marks that stayed where they were;
//! - a stretch that moves starts on a mark that stays (it is "locked"), and comes back to one
//!   when the move ends inside the same voiced stretch, by a small change of the periods where
//!   the move is changing anyway; when that would bend the pitch by more than [`LOCK_LIMIT`] it
//!   runs on beside the file (the same voice less than half a period early or late) and is
//!   faded into the file over the last periods of the voiced stretch;
//! - the marks are followed past the points with a pitch as long as the wave still comes
//!   again (the start and the end of a note, where the detector is not sure yet), so a note
//!   moves whole and its move ends where the curve is back at nothing.
//!
//! Not for the audio thread.

mod matched;

use crate::pitch::PitchTrack;
use std::sync::atomic::{AtomicBool, Ordering};

/// Goes into the key of made sounds: another number when the same audio, points and curve may
/// give other samples.
pub const PSOLA_VERSION: u32 = 2;

/// How the engine sets its marks and lays its grains. The product makes with
/// [`VoiceWay::PRODUCT`]; the others are kept to be heard side by side
/// (`examples/voice_ab.rs`, docs/architecture.md 26-16).
///
/// What all but [`VoiceWay::First`] set right: the detector now and then hears a voice an
/// octave up (a vowel whose second partial is the strongest: the wave nearly comes again
/// after half a period). With marks half a period apart the two halves of each period keep
/// taking turns at the pace of the file while the grains are laid at the new one, so only
/// what the halves have in common moves; the note's own partial stays where it was sung,
/// and the two beat against each other (23 times a second for a semitone at 196 Hz).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VoiceWay {
    /// As `PSOLA_VERSION` 1 made it: marks one detected period apart, the nearest period
    /// laid. Kept to be heard beside the others.
    First,
    /// The marks follow the period the wave itself has: where it comes again clearly better
    /// two detected periods on than one, a mark is set every two.
    TruePeriod,
    /// The marks as [`VoiceWay::TruePeriod`]; a period follows the one before it as in the
    /// file, and where periods must be repeated or dropped it is done at the grain nearby
    /// where the wave changes least, as many periods at once as it takes to come again.
    Matched,
    /// The marks as [`VoiceWay::TruePeriod`]; no period is repeated or dropped whole: each
    /// laid grain is a blend of the two periods it lies between.
    Blended,
    /// The marks as [`VoiceWay::TruePeriod`], moved onto the middle of each period's
    /// energy; the windows reach from one laid grain to the next.
    Centred,
    /// [`VoiceWay::Centred`] with the grains blended as [`VoiceWay::Blended`] does.
    CentredBlended,
}

impl VoiceWay {
    /// What the product makes with.
    pub const PRODUCT: VoiceWay = VoiceWay::Centred;

    /// Every way, the product's among them.
    pub const ALL: [VoiceWay; 6] = [
        VoiceWay::First,
        VoiceWay::TruePeriod,
        VoiceWay::Matched,
        VoiceWay::Blended,
        VoiceWay::Centred,
        VoiceWay::CentredBlended,
    ];

    fn how(self) -> How {
        let plain = How {
            true_period: false,
            centred: false,
            matched: false,
            blended: false,
            reaching: false,
        };
        match self {
            VoiceWay::First => plain,
            VoiceWay::TruePeriod => How {
                true_period: true,
                ..plain
            },
            VoiceWay::Matched => How {
                true_period: true,
                matched: true,
                ..plain
            },
            VoiceWay::Blended => How {
                true_period: true,
                blended: true,
                ..plain
            },
            VoiceWay::Centred => How {
                true_period: true,
                centred: true,
                reaching: true,
                ..plain
            },
            VoiceWay::CentredBlended => How {
                true_period: true,
                centred: true,
                blended: true,
                reaching: true,
                ..plain
            },
        }
    }
}

/// The parts a [`VoiceWay`] is made of.
#[derive(Clone, Copy, Debug)]
struct How {
    /// A mark is set every two detected periods where the wave comes again clearly better
    /// that far on.
    true_period: bool,
    /// The marks are moved onto the middle of each period's energy.
    centred: bool,
    /// Periods are repeated and dropped as many at once as makes the wave most alike.
    matched: bool,
    /// A laid grain is a blend of the two periods it lies between.
    blended: bool,
    /// The window of a grain that moved reaches to the grains laid beside it and no
    /// further, so the windows of grains nearer than a period sum to one.
    reaching: bool,
}

/// The next mark is looked for this far around one period (as the detector heard it) ahead.
const SEARCH_LOW: f64 = 0.87;
const SEARCH_HIGH: f64 = 1.15;
/// Under this likeness of two periods the detector's period is taken as it is.
const WEAK: f32 = 0.5;
/// A step near the last one is tried beside one near the detector's period when the two are
/// further apart than this (as a logarithm: 13 %), and taken when it is more alike by this
/// much.
const OTHER_PERIOD: f64 = 0.12;
const CLEARLY: f32 = 0.1;
/// Outside the runs a period may be this much shorter or longer than any the detector heard.
const OUTSIDE_LOW: f64 = 0.8;
const OUTSIDE_HIGH: f64 = 1.2;
/// Two periods on is looked for this far around twice the step.
const TWICE_LOW: f64 = 0.94;
const TWICE_HIGH: f64 = 1.06;
/// The wave has two detected periods to its own where it is this many times less unlike two
/// periods on than one, and by [`TWICE_FLOOR`] more: under that the wave one period on is
/// the same wave, whatever it is two periods on (two pulses that are not quite alike take
/// turns and each is a period, not one pulse and what rings after it).
const TWICE_CLEARLY: f32 = 3.0;
const TWICE_FLOOR: f32 = 0.03;
/// What it costs when the period at a point is not near the one at the point before it, in
/// the measure of how unlike two waves are; and how far apart two periods are then, as a
/// logarithm (1.5 times).
const TWICE_JUMP: f32 = 0.075;
const TWICE_JUMP_LN: f64 = 0.4;
/// The middle of a period's energy is taken over this many marks each way.
const CENTRE_MARKS: usize = 4;
/// Under this much of the energy pointing one way there is no middle to speak of.
const CENTRE_CLEAR: f64 = 0.05;
/// From one mark to the next the middle moves by at most this part of a period.
const CENTRE_STEP: f64 = 0.01;
/// Runs of pitch with at most this much between them are tried as one voice.
const GAP_SECONDS: f64 = 0.06;
/// A row of runs that is tried as one voice is cut after this long, at a gap.
const CHAIN_SECONDS: f64 = 20.0;
/// The marks go at most this far past the first and the last point with a pitch.
const REACH_SECONDS: f64 = 0.1;
/// The most a period is changed to come back onto a mark of the file (3 %: 51 cents, and only
/// where the curve is on its way from one value to another).
const LOCK_LIMIT: f64 = 0.03;
/// What a period where the curve stands still takes of that change, as if the curve moved
/// this many semitones over it.
const LOCK_FLOOR: f64 = 0.001;
/// The most a period where the curve stands still is changed for it (1 cent).
const STILL_LIMIT: f64 = 0.0006;
/// No period is made shorter or longer than by this factor.
const MOST_RATIO: f64 = 4.0;
/// The sums that compare two periods use about this many samples.
const COMPARE_SAMPLES: usize = 96;
/// Marks stay this far from the ends of the audio: 3.5 periods of the lowest pitch and the
/// taps of the interpolation.
const GUARD_PERIODS: f64 = 3.5;

/// Grains laid at another distance than they were taken at do not sum as well as they did:
/// a moved note comes out this much quieter (0.8 dB, measured on sung and spoken voices) once
/// the move is a semitone or more, and is made louder by as much.
const LOSS: f64 = 0.1;
/// Taps and steps between two samples of the windowed sinc that lays a grain between samples.
const TAPS: usize = 24;
const PHASES: usize = 64;

/// How many frames before and after the frames that matter [`shift_voice`] wants to see.
pub(crate) fn margin(sample_rate: u32) -> usize {
    (5.0 * f64::from(sample_rate) / crate::pitch::PITCH_MIN_HZ).ceil() as usize + 2 * TAPS
}

/// A grain to lay down: the one around mark `src` of the file, its middle at `at`.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Syn {
    at: f64,
    src: usize,
    /// `at` is the mark itself: the grain is where it was.
    stays: bool,
    /// Where `at` is among the marks: mark `place.floor()`, and that part of the period
    /// after it.
    place: f64,
}

impl Syn {
    /// The grain of mark `src`, where it was.
    fn stayed(at: f64, src: usize) -> Syn {
        Syn {
            at,
            src,
            stays: true,
            place: src as f64,
        }
    }
}

/// The channels as one wave.
struct Mix<'a>(&'a [Vec<f32>]);

impl Mix<'_> {
    fn len(&self) -> usize {
        self.0.first().map_or(0, Vec::len)
    }

    fn at(&self, k: usize) -> f32 {
        let v: f32 = self.0.iter().map(|c| c[k]).sum();
        if v.is_finite() { v } else { 0.0 }
    }

    /// [`unlike`] of this wave around the frames `a` and `b`.
    fn unlike(&self, a: usize, b: usize, half: usize) -> Option<f32> {
        unlike(&|k| self.at(k), self.len(), a, b, half)
    }
}

/// How unlike the wave (`len` frames of it) is around frame `a` and around frame `b`, over
/// `half` frames each way: 0.0 the same wave at whatever level, 1.0 nothing in common, 2.0
/// the same wave upside down. `None` where the wave ends, and for silence.
fn unlike(
    wave: &impl Fn(usize) -> f32,
    len: usize,
    a: usize,
    b: usize,
    half: usize,
) -> Option<f32> {
    if a.min(b) < half || a.max(b) + half >= len {
        return None;
    }
    let stride = (2 * half / COMPARE_SAMPLES).max(1);
    let (mut xx, mut xy, mut yy) = (0.0f32, 0.0f32, 0.0f32);
    for (k, j) in (a - half..=a + half)
        .zip(b - half..=b + half)
        .step_by(stride)
    {
        let (x, y) = (wave(k), wave(j));
        xx += x * x;
        xy += x * y;
        yy += y * y;
    }
    let scale = (xx * yy).sqrt();
    (scale > 0.0).then(|| 1.0 - xy / scale)
}

/// Samples to put over the audio from frame `at` on.
struct Patch {
    at: usize,
    channels: Vec<Vec<f32>>,
}

/// A row of points with a pitch, as buffer positions.
struct Run {
    from: f64,
    to: f64,
    /// Its first and last point.
    first: usize,
    last: usize,
}

/// What the marks are found from.
struct Heard<'a> {
    audio: &'a [Vec<f32>],
    /// The period at each point of the track, in frames.
    periods: &'a [f64],
    /// The buffer position of point 0, and frames from one point to the next.
    origin: f64,
    hop: f64,
    /// How far past the voice the marks may go, in frames.
    reach: f64,
}

impl Heard<'_> {
    /// The period the detector heard at `x`, a position inside `run`.
    fn period(&self, run: &Run, x: f64) -> f64 {
        let f = ((x - self.origin) / self.hop).clamp(run.first as f64, run.last as f64);
        let k = (f.floor() as usize).min(run.last);
        let part = f - k as f64;
        self.periods[k] + (self.periods[(k + 1).min(run.last)] - self.periods[k]) * part
    }
}

/// Moves the pitch of the voiced parts of `audio` in place, by `move_at(frame)` semitones at
/// each frame; the length stays. `audio[c][k]` is file frame `first + k`, and `track` is the
/// pitch of the file. Parts without a pitch, and parts whose move is 0.0, keep their samples
/// exactly. The outermost [`margin`] frames are only read.
///
/// `progress(part)`: 0.0..=1.0, now and then. Returns `false` when `cancel` was set (then
/// `audio` is as it was).
pub fn shift_voice(
    audio: &mut [Vec<f32>],
    first: i64,
    sample_rate: u32,
    track: &PitchTrack,
    move_at: impl Fn(f64) -> f32,
    progress: impl FnMut(f64),
    cancel: &AtomicBool,
) -> bool {
    let way = VoiceWay::PRODUCT;
    shift_voice_as(
        way,
        audio,
        first,
        sample_rate,
        track,
        move_at,
        progress,
        cancel,
    )
}

/// [`shift_voice`] made another way than the product's.
#[allow(clippy::too_many_arguments)]
pub fn shift_voice_as(
    way: VoiceWay,
    audio: &mut [Vec<f32>],
    first: i64,
    sample_rate: u32,
    track: &PitchTrack,
    move_at: impl Fn(f64) -> f32,
    mut progress: impl FnMut(f64),
    cancel: &AtomicBool,
) -> bool {
    let how = way.how();
    let len = audio.first().map_or(0, Vec::len);
    let rate = f64::from(sample_rate);
    let guard = (GUARD_PERIODS * rate / crate::pitch::PITCH_MIN_HZ).ceil() as usize + 2 * TAPS;
    if len <= 2 * guard || track.hop == 0 {
        return true;
    }
    // Buffer positions from here on: frame `first + x` of the file is `x`.
    let periods: Vec<f64> = (track.notes.iter())
        .map(|&n| rate / (440.0 * 2f64.powf((f64::from(n) - 69.0) / 12.0)))
        .collect();
    let hop = track.hop as f64;
    let origin = (track.first - first) as f64;
    let moved = |x: f64| {
        let m = f64::from(move_at(x + first as f64));
        if m.is_finite() { m } else { 0.0 }
    };
    let (low, high) = (guard as f64, (len - guard) as f64);
    let mut runs: Vec<Run> = Vec::new();
    let mut i = 0;
    while i < track.notes.len() {
        if track.notes[i].is_nan() {
            i += 1;
            continue;
        }
        let i0 = i;
        while i < track.notes.len() && !track.notes[i].is_nan() {
            i += 1;
        }
        let from = (origin + (i0 as f64 - 0.5) * hop).max(low);
        let to = (origin + (i as f64 - 0.5) * hop).min(high);
        if to > from {
            runs.push(Run {
                from,
                to,
                first: i0,
                last: i - 1,
            });
        }
    }
    let heard = Heard {
        audio,
        periods: &periods,
        origin,
        hop,
        reach: REACH_SECONDS * rate,
    };
    let sinc = Sinc::new();
    let mut patches: Vec<Patch> = Vec::new();
    // The last mark so far: nothing after it is made yet.
    let mut floor = low;

    let mut g = 0;
    while g < runs.len() {
        if cancel.load(Ordering::Relaxed) {
            return false;
        }
        // Runs with a short gap between them may be one voice all along.
        let mut end = g + 1;
        while end < runs.len()
            && runs[end].from - runs[end - 1].to <= GAP_SECONDS * rate
            && runs[end].to - runs[g].from <= CHAIN_SECONDS * rate
        {
            end += 1;
        }
        let chain = &runs[g..end];
        let ceiling = runs.get(end).map_or(high, |next| next.from);
        let lo = (chain[0].from - heard.reach).max(floor);
        let hi = (chain[chain.len() - 1].to + heard.reach).min(ceiling);
        let moving = Moving::new(lo, hi, (rate / 400.0).max(1.0), &moved);
        if moving.any(lo, hi) {
            for marks in find_marks(&heard, chain, lo, hi, &moving, &how) {
                floor = floor.max(marks[marks.len() - 1]);
                if marks.len() >= 4 {
                    let (mut syn, free) = lay_out(&marks, &moved);
                    if how.matched {
                        matched::match_sources(&Mix(heard.audio), &marks, &mut syn);
                    }
                    let made = overlap_add(heard.audio, &marks, &syn, free, &sinc, &how);
                    patches.extend(made);
                }
            }
        }
        progress((hi / len as f64).min(1.0));
        g = end;
    }
    for patch in patches {
        for (c, samples) in audio.iter_mut().zip(&patch.channels) {
            c[patch.at..patch.at + samples.len()].copy_from_slice(samples);
        }
    }
    progress(1.0);
    true
}

/// Where the curve is not nothing, between two positions.
struct Moving {
    lo: f64,
    /// The curve is straight between points 10 ms apart: a part that moves is longer than
    /// this step.
    step: f64,
    /// `counts[k]`: how many of the first `k` steps move.
    counts: Vec<u32>,
}

impl Moving {
    fn new(lo: f64, hi: f64, step: f64, moved: &dyn Fn(f64) -> f64) -> Self {
        let steps = ((hi - lo) / step).ceil().max(0.0) as usize + 1;
        let mut counts = Vec::with_capacity(steps + 1);
        counts.push(0);
        for k in 0..steps {
            let moves = moved((lo + k as f64 * step).min(hi)) != 0.0;
            counts.push(counts[k] + u32::from(moves));
        }
        Moving { lo, step, counts }
    }

    /// Whether anything moves from `from` to `to`.
    fn any(&self, from: f64, to: f64) -> bool {
        let last = self.counts.len() - 1;
        let a = (((from - self.lo) / self.step).floor().max(0.0) as usize).min(last);
        let b = ((((to - self.lo) / self.step).ceil().max(0.0) as usize) + 1).min(last);
        b > a && self.counts[b] > self.counts[a]
    }
}

/// The marks of the voice of `chain` between `lo` and `hi`: for each piece of it that moves, a
/// row of marks one period apart, in order (the first is one period before the piece's first;
/// only its right half is ever used). The rows do not reach into each other.
///
/// A piece starts in the first run with something that moves near it. The loudest sample of
/// that run is the first mark. From it the next mark each way is where the wave around the
/// mark comes again most alike, near one period away: marks follow the same place of every
/// period, which matters more than which place it is. Inside a run, where the wave does not
/// come again clearly the period the detector heard is taken as it is. Outside the runs (the
/// start and the end of a note, where the detector was not sure, and the gaps) the marks go
/// on only as long as the wave does come again, and only to a little after the last thing
/// that moves; the runs after such an end are another piece.
fn find_marks(
    heard: &Heard,
    chain: &[Run],
    lo: f64,
    hi: f64,
    moving: &Moving,
    how: &How,
) -> Vec<Vec<f64>> {
    let audio = heard.audio;
    let points = chain.iter().flat_map(|r| &heard.periods[r.first..=r.last]);
    let (shortest, longest) = points.fold((f64::MAX, 0.0f64), |(a, b), &p| (a.min(p), b.max(p)));
    let (shortest, longest) = (shortest * OUTSIDE_LOW, longest * OUTSIDE_HIGH);
    let pad = ((0.5 + SEARCH_HIGH) * longest).ceil() as usize + 8;
    let (s, e) = (lo.ceil() as usize, hi.floor() as usize);
    let Some(m0) = s.checked_sub(pad) else {
        return Vec::new();
    };
    let m1 = e + pad;
    if e <= s || m1 > audio[0].len() {
        return Vec::new();
    }
    // Room to look some periods further, as far as there is audio.
    let more = if how.true_period { 3 * pad } else { 0 };
    let (m0, m1) = (m0.saturating_sub(more), (m1 + more).min(audio[0].len()));
    let gain = 1.0 / audio.len() as f32;
    let mono: Vec<f32> = (m0..m1)
        .map(|k| {
            let v = audio.iter().map(|c| c[k]).sum::<f32>() * gain;
            if v.is_finite() { v } else { 0.0 }
        })
        .collect();
    let run_at = |x: f64| {
        let k = chain.partition_point(|r| r.to < x);
        (k < chain.len() && chain[k].from <= x).then_some(k)
    };
    let twice = match how.true_period {
        true => hears_twice(&mono, m0, heard, chain),
        false => Vec::new(),
    };
    // The period of the wave itself at `x`, a position inside run `k`: the one the detector
    // heard, or two of them where the wave takes two to come again.
    let period_at = |k: usize, x: f64| {
        let run = &chain[k];
        let point = ((x - heard.origin) / heard.hop).round();
        let point = (point.max(run.first as f64) as usize).min(run.last);
        let both = twice.get(point - chain[0].first) == Some(&true);
        heard.period(run, x) * if both { 2.0 } else { 1.0 }
    };
    let longest = if twice.contains(&true) {
        2.0 * longest
    } else {
        longest
    };

    // How far the wave around `a` comes again near `period` away, `forward` or back, and
    // how alike it is there (1.0: the same wave).
    let step = |a: f64, period: f64, forward: bool| -> (f64, f32) {
        let c = a.round() as usize - m0;
        let half = (period / 2.0).ceil() as usize;
        let low = ((period * SEARCH_LOW).floor() as usize).max(2);
        let high = ((period * SEARCH_HIGH).ceil() as usize).max(low + 2);
        // Only a step of two periods can ask for more than was mixed: then there is none.
        let room = match forward {
            true => mono.len().saturating_sub(c + half + 1),
            false => c.saturating_sub(half),
        };
        if c < half || c + half >= mono.len() || room < high {
            return (period, 0.0);
        }
        let stride = (2 * half / COMPARE_SAMPLES).max(1);
        let own: f32 = (c - half..=c + half)
            .step_by(stride)
            .map(|k| mono[k] * mono[k])
            .sum();
        let alike = |d: usize| -> f32 {
            let o = if forward { c + d } else { c - d };
            let (mut xy, mut yy) = (0.0f32, 0.0f32);
            for (k, j) in (c - half..=c + half)
                .zip(o - half..=o + half)
                .step_by(stride)
            {
                xy += mono[k] * mono[j];
                yy += mono[j] * mono[j];
            }
            let scale = (own * yy).sqrt();
            if scale > 0.0 { xy / scale } else { 0.0 }
        };
        let values: Vec<f32> = (low..=high).map(alike).collect();
        let mut best = 0;
        for (k, v) in values.iter().enumerate() {
            if *v > values[best] {
                best = k;
            }
        }
        let mut lag = (low + best) as f64;
        if best > 0 && best + 1 < values.len() {
            let (p, q, r) = (values[best - 1], values[best], values[best + 1]);
            let bend = p - 2.0 * q + r;
            if bend < 0.0 {
                lag += f64::from((0.5 * (p - r) / bend).clamp(-0.5, 0.5));
            }
        }
        (lag, values[best])
    };
    // The next mark from `a`, whose last step was `last`; `None` where the voice ends.
    //
    // Inside a run the step is looked for near the period the detector heard. Where the last
    // step was quite another one, a step near that one is tried too, and taken when it is
    // clearly more alike: the voice slides faster than the detector follows, or the detector
    // is an octave up for a moment.
    let next = |a: f64, last: f64, forward: bool| -> Option<f64> {
        let last = last.clamp(shortest, longest);
        let Some(period) = run_at(a).map(|k| period_at(k, a)) else {
            let (lag, alike) = step(a, last, forward);
            return (alike >= WEAK).then_some(lag);
        };
        let mut found = step(a, period, forward);
        if (period / last).ln().abs() > OTHER_PERIOD {
            let other = step(a, last, forward);
            if other.1 > found.1 + CLEARLY {
                found = other;
            }
        }
        Some(if found.1 >= WEAK { found.0 } else { period })
    };

    // Outside the runs a piece ends a little after the last thing that moves (inside a run
    // it goes on: something later in the same run may move).
    let still = |a: f64, from: f64, to: f64| run_at(a).is_none() && !moving.any(from, to);
    let mut pieces = Vec::new();
    // Nothing before this is free for a mark, and the runs before `seed` are done.
    let mut lo = lo;
    let mut seed = 0;
    while seed < chain.len() {
        let run = &chain[seed];
        let (from, to) = (
            run.from.max(lo).ceil() as usize,
            run.to.min(hi).floor() as usize,
        );
        if to <= from || !moving.any(run.from - 2.0 * heard.reach, run.to + 2.0 * heard.reach) {
            seed += 1;
            continue;
        }
        let mut anchor = from;
        for k in from..to {
            if mono[k - m0].abs() > mono[anchor - m0].abs() {
                anchor = k;
            }
        }
        let anchor = anchor as f64;
        let heard_here = period_at(seed, anchor);
        let mut back = Vec::new();
        let (mut a, mut lag) = (anchor, heard_here);
        while let Some(d) = next(a, lag, false) {
            // Room for one more period before it, for the mark that is made up.
            if a - 2.0 * d < lo || still(a, a - 2.0 * heard.reach, a + heard.reach / 2.0) {
                break;
            }
            (a, lag) = (a - d, d);
            back.push(a);
        }
        let mut marks: Vec<f64> = back.into_iter().rev().collect();
        marks.push(anchor);
        let (mut a, mut lag) = (anchor, heard_here);
        while let Some(d) = next(a, lag, true) {
            if a + d > hi || still(a, a - heard.reach / 2.0, a + 2.0 * heard.reach) {
                break;
            }
            (a, lag) = (a + d, d);
            marks.push(a);
            seed = seed.max(run_at(a).unwrap_or(seed));
        }
        if how.centred {
            centre(&mono, m0, &mut marks, lo, hi);
        }
        let before = if marks.len() >= 2 {
            marks[1] - marks[0]
        } else {
            lag
        };
        if marks[0] - before >= lo {
            marks.insert(0, marks[0] - before);
        }
        lo = marks[marks.len() - 1];
        seed += 1;
        pieces.push(marks);
    }
    pieces
}

/// For each point of `chain` (from its first run's first point on): whether the wave takes
/// two of the periods the detector heard there to come again ([`How::true_period`]).
/// `mono[k - m0]` is the wave at frame `k`.
///
/// The detector takes the first lag at which the wave comes again well enough. A vowel whose
/// second partial is the strongest nearly comes again after half its period (one pulse, and
/// what rings after it), and is heard an octave up, for a point or for a whole note. What
/// tells the two apart is how unlike the wave is one detected period on and two: a voice at
/// the pitch that was heard is as alike two periods on as one; this one is clearly more
/// alike two periods on. The wave is looked at without its top (under about 3 kHz, at a
/// quarter of the rate), over three periods, on both sides of the point.
///
/// The answer for all the points is the row of ones and twos that costs the least: a point
/// costs how unlike the wave is one period on, or [`TWICE_CLEARLY`] times how unlike it is
/// two periods on and [`TWICE_FLOOR`]; a period that jumps from one point to the next costs
/// [`TWICE_JUMP`]. So a point or two heard an octave away from their neighbours are brought
/// back also where the wave is changing, and one doubtful point changes nothing.
fn hears_twice(mono: &[f32], m0: usize, heard: &Heard, chain: &[Run]) -> Vec<bool> {
    const BY: usize = 4;
    const LOW_PASS: [f32; 8] = [1.0, 2.0, 3.0, 4.0, 4.0, 3.0, 2.0, 1.0];
    let low: Vec<f32> = (0..mono.len().saturating_sub(LOW_PASS.len()) / BY)
        .map(|k| {
            (LOW_PASS.iter().zip(&mono[k * BY..]))
                .map(|(t, v)| t * v)
                .sum()
        })
        .collect();
    let wave = |k: usize| low[k];
    // How unlike the wave around `c` is the wave near `lag` on or back: the least over the
    // lags from `from` to `to`, and between two lags where the three around it say so.
    let least = |c: usize, half: usize, from: usize, to: usize, forward: bool| -> Option<f32> {
        let at = |d: usize| {
            let other = if forward { c + d } else { c.checked_sub(d)? };
            unlike(&wave, low.len(), c, other, half)
        };
        let values: Vec<f32> = (from.max(1) - 1..=to + 1).map(at).collect::<Option<_>>()?;
        let best = (1..values.len() - 1).min_by(|a, b| values[*a].total_cmp(&values[*b]))?;
        let (p, q, r) = (values[best - 1], values[best], values[best + 1]);
        let bend = p - 2.0 * q + r;
        let dip = if bend > 0.0 && q <= p && q <= r {
            q - (p - r) * (p - r) / (8.0 * bend)
        } else {
            q
        };
        Some(dip.max(0.0))
    };
    // How unlike the wave around a point is one period on and two, the mean of both sides.
    let unlikes = |point: usize| -> Option<[f32; 2]> {
        let lag = heard.periods[point] / BY as f64;
        let frame = heard.origin + point as f64 * heard.hop;
        let c = ((frame - m0 as f64) / BY as f64).round().max(0.0) as usize;
        let half = (1.5 * lag).round() as usize;
        let near = lag.round() as usize;
        let far = (
            (2.0 * lag * TWICE_LOW).floor() as usize,
            (2.0 * lag * TWICE_HIGH).ceil() as usize,
        );
        let mut sums = [0.0f32; 2];
        let mut sides = 0;
        for forward in [false, true] {
            let once = least(c, half, near.saturating_sub(1), near + 1, forward);
            let again = least(c, half, far.0, far.1, forward);
            if let (Some(once), Some(again)) = (once, again) {
                sums[0] += once;
                sums[1] += again;
                sides += 1;
            }
        }
        (sides > 0).then(|| sums.map(|sum| sum / sides as f32))
    };
    let (first, last) = (chain[0].first, chain[chain.len() - 1].last);
    let points: Vec<usize> = (chain.iter())
        .flat_map(|run| run.first..=run.last)
        .collect();
    // What the row costs up to each point when it ends there on one period and on two, and
    // for each point which of the two came before it on the cheapest way.
    let mut cost = [0.0f32, TWICE_JUMP];
    let mut came: Vec<[bool; 2]> = Vec::with_capacity(points.len());
    let mut before: Option<f64> = None;
    for &point in &points {
        let period = heard.periods[point];
        let here = match unlikes(point) {
            Some([once, again]) => [once, TWICE_CLEARLY * again + TWICE_FLOOR],
            None => [0.0, f32::INFINITY],
        };
        let mut now = [0.0f32; 2];
        let mut from = [false; 2];
        for to in 0..2 {
            let way = |was: usize| {
                let ratio =
                    before.map_or(1.0, |b| period * (to + 1) as f64 / (b * (was + 1) as f64));
                let jump = ratio.ln().abs() > TWICE_JUMP_LN;
                cost[was] + if jump { TWICE_JUMP } else { 0.0 }
            };
            let (one, two) = (way(0), way(1));
            from[to] = two < one;
            now[to] = one.min(two) + here[to];
        }
        cost = now;
        came.push(from);
        before = Some(period);
    }
    let mut twice = vec![false; last - first + 1];
    let mut both = cost[1] < cost[0];
    for (k, &point) in points.iter().enumerate().rev() {
        twice[point - first] = both;
        both = came[k][usize::from(both)];
    }
    twice
}

/// Moves the marks of one piece onto the middle of each period's energy, each nearly as far
/// as its neighbours ([`How::centred`]). `mono[k - m0]` is the wave at frame `k`, a period
/// and more beyond `lo..=hi`; the marks stay inside `lo..=hi`.
///
/// A grain around the middle holds the most of its period whole: what lies at the ends of a
/// window is shared out between two grains, and those two halves do not meet again as they
/// parted once the grains are laid at another distance. The middle of a period is the
/// direction of the mean of its energy laid around a circle, one period a turn. The marks
/// start as far from where they were as the middles of the whole piece say, and then follow
/// the middles of [`CENTRE_MARKS`] marks each way, by at most [`CENTRE_STEP`] from mark to
/// mark, so they still follow the same place of every period.
fn centre(mono: &[f32], m0: usize, marks: &mut Vec<f64>, lo: f64, hi: f64) {
    let n = marks.len();
    if n < 3 {
        return;
    }
    let period = |k: usize| match k {
        0 => marks[1] - marks[0],
        k if k + 1 == n => marks[k] - marks[k - 1],
        k => (marks[k + 1] - marks[k - 1]) / 2.0,
    };
    // For each mark: how many frames after it the middle of its period is, and how much of
    // the period's energy points that way (none where it points no way clearly). Frames,
    // not a part of the period: a pulse is as far from its mark where a mark is set every
    // two detected periods.
    let middles: Vec<(f64, f64)> = (0..n)
        .map(|k| {
            let (at, period) = (marks[k], period(k));
            let first = (at - period / 2.0).ceil().max(m0 as f64) as usize;
            let (mut re, mut im, mut all) = (0.0f64, 0.0f64, 0.0f64);
            for t in first..first + period.floor() as usize {
                let Some(&v) = mono.get(t - m0) else { break };
                let energy = f64::from(v) * f64::from(v);
                let angle = std::f64::consts::TAU * (t as f64 - at) / period;
                re += energy * angle.cos();
                im += energy * angle.sin();
                all += energy;
            }
            let clear = re.hypot(im);
            match clear > CENTRE_CLEAR * all {
                true => (im.atan2(re) / std::f64::consts::TAU * period, clear),
                false => (0.0, 0.0),
            }
        })
        .collect();
    // How far the middles of the marks `from..to` are from `after`, each the nearest way
    // round its period: their mean, the clearer ones counting more.
    let off = |from: usize, to: usize, after: f64| -> Option<f64> {
        let (mut sum, mut all) = (0.0f64, 0.0f64);
        for (k, (middle, clear)) in middles.iter().enumerate().take(to).skip(from) {
            let step = middle - after;
            sum += clear * (step - (step / period(k)).round() * period(k));
            all += clear;
        }
        (all > 0.0).then(|| sum / all)
    };
    // From the clearest middle to the mean of all. It may be past half a period where the
    // marks were drifting.
    let clearest = (middles.iter()).fold((0.0f64, 0.0f64), |a, b| if b.1 > a.1 { *b } else { a });
    let mut after = clearest.0;
    after += off(0, n, after).unwrap_or(0.0);
    let mut kept: Vec<f64> = Vec::with_capacity(n);
    for (k, mark) in marks.iter().enumerate() {
        let most = CENTRE_STEP * period(k);
        let near = (
            k.saturating_sub(CENTRE_MARKS),
            (k + CENTRE_MARKS + 1).min(n),
        );
        if let Some(step) = off(near.0, near.1, after) {
            after += step.clamp(-most, most);
        }
        let at = mark + after;
        if at >= lo && at <= hi && kept.last().is_none_or(|last| at > last + 1.0) {
            kept.push(at);
        }
    }
    if kept.len() >= 2 {
        *marks = kept;
    }
}

/// Where each grain goes. `marks[k]..marks[k + 1]` is one period of the file; over it the voice
/// is to make `2^(move / 12)` periods. Also: whether the last grains run beside the file up to
/// the last mark (the stretch does not end locked).
fn lay_out(marks: &[f64], moved: &dyn Fn(f64) -> f64) -> (Vec<Syn>, bool) {
    let n = marks.len() - 1;
    let at_mark: Vec<f64> = marks.iter().map(|&a| moved(a)).collect();
    let mut stays = vec![false; n];
    let mut ratio = vec![1.0f64; n];
    let mut weight = vec![LOCK_FLOOR; n];
    // The period before the first mark of the voice is never moved: every stretch starts locked.
    stays[0] = true;
    for k in 1..n {
        let mid = moved((marks[k] + marks[k + 1]) / 2.0);
        stays[k] = at_mark[k] == 0.0 && mid == 0.0 && at_mark[k + 1] == 0.0;
        if !stays[k] {
            let mean = (at_mark[k] + 4.0 * mid + at_mark[k + 1]) / 6.0;
            ratio[k] = 2f64.powf(mean / 12.0).clamp(1.0 / MOST_RATIO, MOST_RATIO);
            weight[k] = (LOCK_FLOOR + (at_mark[k + 1] - at_mark[k]).abs()) * ratio[k];
        }
    }

    let mut syn = vec![Syn::stayed(marks[0], 0)];
    let mut free = false;
    let mut k = 0;
    while k < n {
        if stays[k] {
            syn.push(Syn::stayed(marks[k + 1], k + 1));
            k += 1;
            continue;
        }
        // A run of periods that move, from the locked mark `k`. It ends on the first mark with
        // a period that stays after it where the whole number of periods nearest to what the
        // curve asks for can be had within the limit.
        let (mut phase, mut total, mut worst) = (0.0f64, 0.0f64, 0.0f64);
        let mut lock: Option<(usize, usize, f64, f64)> = None;
        for j in k..n {
            phase += ratio[j];
            total += weight[j];
            worst = worst.max(weight[j] / ratio[j]);
            if j + 1 < n && stays[j + 1] {
                let count = phase.round().max(1.0);
                let extra = count - phase;
                let part = extra.abs() / total;
                if part * worst <= LOCK_LIMIT && part * LOCK_FLOOR <= STILL_LIMIT {
                    lock = Some((j + 1, count as usize, extra, total));
                    break;
                }
            }
        }
        let (end, count, extra, total) = lock.unwrap_or((n, usize::MAX, 0.0, 1.0));
        let (mut done, mut next) = (0.0f64, 1usize);
        let mut last = (1.0, 1.0);
        for i in k..end {
            let made = ratio[i] + extra * weight[i] / total;
            let len = marks[i + 1] - marks[i];
            while next as f64 <= done + made && next < count {
                let part = (next as f64 - done) / made;
                syn.push(Syn {
                    at: marks[i] + part * len,
                    src: if part < 0.5 { i } else { i + 1 },
                    stays: false,
                    place: i as f64 + part,
                });
                next += 1;
            }
            done += made;
            last = (made, len);
        }
        if lock.is_some() {
            syn.push(Syn::stayed(marks[end], end));
        } else {
            // One more at or after the last mark, so the grains are whole up to it.
            let past = (next as f64 - done) / last.0;
            syn.push(Syn {
                at: marks[n] + past * last.1,
                src: n,
                stays: false,
                place: n as f64 + past,
            });
            free = true;
        }
        k = end;
    }
    (syn, free)
}

/// Lays the grains down and returns the samples of every period that is not the file's own.
///
/// A grain is the file under a window that rises over the period before its mark and falls over
/// the period after it (half a raised cosine each), so two neighbours that stayed sum to the
/// file. A grain that moved is scaled by the root of how much its period changed (and by
/// [`LOSS`]): the note is as loud as it was sung, whatever its pitch.
fn overlap_add(
    audio: &[Vec<f32>],
    marks: &[f64],
    syn: &[Syn],
    free: bool,
    sinc: &Sinc,
    how: &How,
) -> Vec<Patch> {
    let n = marks.len() - 1;
    let len = audio[0].len();
    let before = |j: usize| {
        if j == 0 {
            marks[1] - marks[0]
        } else {
            marks[j] - marks[j - 1]
        }
    };
    let after = |j: usize| {
        if j == n {
            marks[n] - marks[n - 1]
        } else {
            marks[j + 1] - marks[j]
        }
    };
    // How far the window of grain `i`, taken around mark `src`, goes each way: over the
    // period before the mark and the one after it. With `how.reaching`, on a side where the
    // grain or the one beside it moved, it goes to that grain and no further: where grains
    // are laid nearer than a period their windows sum to one, and where they are laid
    // further apart each is as it was.
    let sides = |i: usize, src: usize| -> (f64, f64) {
        let grain = &syn[i];
        let (mut rise, mut fall) = (before(src), after(src));
        if how.reaching {
            let moved = |other: &&Syn| !(other.stays && grain.stays);
            if let Some(prev) = i.checked_sub(1).map(|p| &syn[p]).filter(moved) {
                rise = rise.min(grain.at - prev.at);
            }
            if let Some(next) = syn.get(i + 1).filter(moved) {
                fall = fall.min(next.at - grain.at);
            }
        }
        (rise.max(f64::MIN_POSITIVE), fall.max(f64::MIN_POSITIVE))
    };
    let lo = marks[0].floor().max(0.0) as usize;
    let last = syn[syn.len() - 1];
    let hi = ((last.at + after(last.src)).ceil() as usize + 1).min(len);
    let mut sum: Vec<Vec<f32>> = vec![vec![0.0; hi - lo]; audio.len()];
    let mut stayed = vec![false; n + 1];
    let mut touched = vec![false; n];

    for (i, grain) in syn.iter().enumerate() {
        if grain.stays {
            stayed[grain.src] = true;
        }
        let gain = if grain.stays {
            1.0
        } else {
            let prev = syn[i.saturating_sub(1)].at;
            let next = syn[(i + 1).min(syn.len() - 1)].at;
            let spans = if i == 0 || i + 1 == syn.len() {
                1.0
            } else {
                2.0
            };
            let period = (before(grain.src) + after(grain.src)) / 2.0;
            let ratio = (next - prev) / spans / period;
            let ratio = ratio.clamp(1.0 / MOST_RATIO, MOST_RATIO);
            ratio.sqrt() * (1.0 + LOSS * (1.0 - 2f64.powf(-12.0 * ratio.log2().abs())))
        };
        // What is laid at `grain.at`: the period around one mark, or (`how.blended`) the two
        // periods the place lies between, each as much as the place is near it.
        let part = grain.place - grain.place.floor();
        let laid = match how.blended && !grain.stays && grain.place < n as f64 {
            true => [
                (grain.place as usize, 1.0 - part),
                (grain.place as usize + 1, part),
            ],
            false => [(grain.src, 1.0), (grain.src, 0.0)],
        };
        for (src, share) in laid {
            if share <= 0.0 {
                continue;
            }
            let (rise, fall) = sides(i, src);
            let (start, end) = (grain.at - rise, grain.at + fall);
            let t0 = (start.floor() as i64 + 1).max(lo as i64) as usize;
            let t1 = (end.ceil() as usize).min(hi);
            if !grain.stays {
                let a = marks.partition_point(|&m| m <= start).saturating_sub(1);
                let b = marks.partition_point(|&m| m < end).min(n);
                touched[a.min(n)..b].fill(true);
            }
            // Output frame `t` holds the file's frame `t + shift`.
            let shift = marks[src] - grain.at;
            let whole = shift.floor();
            let mut phase = ((shift - whole) * PHASES as f64).round() as usize;
            let mut offset = whole as i64;
            if phase == PHASES {
                phase = 0;
                offset += 1;
            }
            let taps = &sinc.taps[phase];
            for t in t0..t1 {
                let u = t as f64 - grain.at;
                let over = if u < 0.0 { rise } else { fall };
                let window = (0.5 + 0.5 * (std::f64::consts::PI * u / over).cos()) * gain * share;
                let window = window as f32;
                let k = t as i64 + offset;
                for (c, out) in audio.iter().zip(sum.iter_mut()) {
                    let v = if grain.stays || phase == 0 {
                        usize::try_from(k).ok().and_then(|k| c.get(k)).copied()
                    } else {
                        Some(sinc.at(c, k, taps))
                    };
                    out[t - lo] += window * v.unwrap_or(0.0);
                }
            }
        }
    }

    // The periods that are the file's own are left alone; the others are taken from the sum.
    let own = |k: usize| stayed[k] && stayed[k + 1] && !touched[k];
    let edge = |k: usize| (marks[k].ceil() as usize).clamp(lo, hi);
    let mut patches = Vec::new();
    let mut k = 0;
    while k < n {
        if own(k) {
            k += 1;
            continue;
        }
        let k0 = k;
        while k < n && !own(k) {
            k += 1;
        }
        let (from, to) = (edge(k0), edge(k));
        let mut channels: Vec<Vec<f32>> = (sum.iter())
            .map(|c| c[from - lo..to - lo].to_vec())
            .collect();
        if free && k == n {
            // The grains run beside the file here: back to the file over the last two periods.
            let start = edge(n.saturating_sub(2).max(k0));
            let span = (to - start).max(1) as f64;
            for (c, out) in audio.iter().zip(channels.iter_mut()) {
                for t in start..to {
                    let part = (t - start) as f64 / span;
                    let file = (0.5 - 0.5 * (std::f64::consts::PI * part).cos()) as f32;
                    out[t - from] += (c[t] - out[t - from]) * file;
                }
            }
        }
        patches.push(Patch { at: from, channels });
    }
    patches
}

/// A sinc under a Blackman window, for reading a channel between two samples.
struct Sinc {
    /// `taps[p]`: the weights for the place `p / PHASES` of the way from one sample to the
    /// next; they sum to 1. `taps[0]` is the sample itself.
    taps: Vec<[f32; TAPS]>,
}

impl Sinc {
    fn new() -> Self {
        use std::f64::consts::PI;
        let half = (TAPS / 2) as f64;
        let taps = (0..PHASES)
            .map(|p| {
                let mut w = [0.0f64; TAPS];
                if p == 0 {
                    w[TAPS / 2 - 1] = 1.0;
                } else {
                    let part = p as f64 / PHASES as f64;
                    for (i, v) in w.iter_mut().enumerate() {
                        let x = i as f64 - (half - 1.0) - part;
                        let window =
                            0.42 + 0.5 * (PI * x / half).cos() + 0.08 * (2.0 * PI * x / half).cos();
                        *v = (PI * x).sin() / (PI * x) * window;
                    }
                    let sum: f64 = w.iter().sum();
                    w.iter_mut().for_each(|v| *v /= sum);
                }
                w.map(|v| v as f32)
            })
            .collect();
        Sinc { taps }
    }

    /// The channel at frame `k` plus the part the taps are for; zeros outside the channel.
    fn at(&self, channel: &[f32], k: i64, taps: &[f32; TAPS]) -> f32 {
        let first = k - (TAPS as i64 / 2 - 1);
        if first >= 0 && first as usize + TAPS <= channel.len() {
            let x = &channel[first as usize..first as usize + TAPS];
            return x.iter().zip(taps).map(|(a, b)| a * b).sum();
        }
        (taps.iter().enumerate())
            .map(|(i, tap)| {
                let at = first + i as i64;
                let x = usize::try_from(at).ok().and_then(|at| channel.get(at));
                x.copied().unwrap_or(0.0) * tap
            })
            .sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Marks every `period` frames from 1000 on, the first one the made-up one.
    fn marks(period: f64, count: usize) -> Vec<f64> {
        (0..count).map(|k| 1000.0 + k as f64 * period).collect()
    }

    fn wave(len: usize) -> Vec<Vec<f32>> {
        let one = (0..len)
            .map(|i| {
                let t = i as f64 / 48_000.0;
                ((t * 220.0 * std::f64::consts::TAU).sin() * 0.4
                    + (t * 1870.0 * std::f64::consts::TAU).sin() * 0.2) as f32
            })
            .collect();
        vec![one]
    }

    #[test]
    fn nothing_moved_lays_every_grain_where_it_was() {
        let m = marks(218.2, 40);
        let (syn, free) = lay_out(&m, &|_| 0.0);
        assert!(!free);
        assert_eq!(syn.len(), m.len());
        for (k, s) in syn.iter().enumerate() {
            assert_eq!((s.at, s.src, s.stays), (m[k], k, true));
        }
    }

    #[test]
    fn grains_that_stayed_sum_to_the_file() {
        let audio = wave(12_000);
        // Periods of unequal length: the two halves of a window are not alike.
        let m: Vec<f64> = (0..40)
            .map(|k| 1000.0 + k as f64 * 218.2 + (k % 3) as f64 * 7.3)
            .collect();
        let (mut syn, _) = lay_out(&m, &|_| 0.0);
        // Not marked as staying, so the sum is asked for.
        syn.iter_mut().skip(1).for_each(|s| s.stays = false);
        let how = VoiceWay::First.how();
        let patches = overlap_add(&audio, &m, &syn, false, &Sinc::new(), &how);
        assert_eq!(patches.len(), 1);
        let p = &patches[0];
        // Whole from the second mark to the last.
        let (from, to) = (m[1].ceil() as usize, m[39].floor() as usize);
        let mut worst = 0.0f32;
        for t in from..to {
            worst = worst.max((p.channels[0][t - p.at] - audio[0][t]).abs());
        }
        assert!(worst < 2e-6, "off by {worst}");
    }

    /// The curve is `semitones` between the frames `from` and `to`, with straight slopes of
    /// 2400 frames (50 ms) inside the ends, and nothing outside.
    fn bump(from: f64, to: f64, semitones: f64) -> impl Fn(f64) -> f64 {
        move |x| {
            let rise = ((x - from) / 2400.0).clamp(0.0, 1.0);
            let fall = ((to - x) / 2400.0).clamp(0.0, 1.0);
            semitones * rise.min(fall)
        }
    }

    #[test]
    fn a_move_inside_a_voice_ends_on_a_mark_of_the_file() {
        for semitones in [1.0, -1.0, 2.0, -5.0, -12.0, 0.37] {
            let m = marks(218.2, 200);
            let curve = bump(m[40], m[120], semitones);
            let (syn, free) = lay_out(&m, &curve);
            assert!(!free, "{semitones}");
            // Before and after, every grain is where it was.
            for s in syn.iter().filter(|s| s.at <= m[40] || s.at >= m[121]) {
                assert!(s.stays && s.at == m[s.src], "{semitones}: {s:?}");
            }
            // In the middle of the move the periods are the asked ones to a tenth of a cent.
            let want = 218.2 / 2f64.powf(semitones / 12.0);
            let middle: Vec<&Syn> = (syn.iter())
                .filter(|s| s.at > m[60] && s.at < m[100])
                .collect();
            for pair in middle.windows(2) {
                let got = pair[1].at - pair[0].at;
                let cents = 1200.0 * (want / got).log2();
                assert!(cents.abs() < 2.5, "{semitones}: {cents} cents");
            }
            // Nowhere is a period bent by more than the limit from what the curve asks.
            for pair in syn.windows(2) {
                let mid = (pair[0].at + pair[1].at) / 2.0;
                let asked = 218.2 / 2f64.powf(curve(mid) / 12.0);
                let got = pair[1].at - pair[0].at;
                // The curve is read period by period of the file, so a slope adds a little.
                assert!(
                    (got / asked - 1.0).abs() < LOCK_LIMIT + 0.03,
                    "{semitones}: {got} for {asked}"
                );
            }
        }
    }

    #[test]
    fn a_move_too_short_to_come_back_runs_free_to_the_end() {
        let m = marks(218.2, 60);
        // Three periods, a quarter tone up: 3.09 periods, and 0.09 cannot be hidden in three.
        let curve = |x: f64| if x > m[20] && x < m[23] { 0.5 } else { 0.0 };
        let (syn, free) = lay_out(&m, &curve);
        assert!(free);
        assert!(syn.last().unwrap().at >= m[59]);
        for pair in syn.windows(2) {
            assert!(pair[1].at > pair[0].at);
        }
    }

    #[test]
    fn a_grain_is_never_laid_further_than_half_a_period_from_its_place() {
        let m = marks(150.0, 300);
        let curve = bump(m[30], m[250], -7.0);
        let (syn, _) = lay_out(&m, &curve);
        for s in &syn {
            assert!((s.at - m[s.src]).abs() <= 75.0 + 1e-6, "{s:?}");
        }
    }

    #[test]
    fn the_sinc_reads_between_samples() {
        let sinc = Sinc::new();
        let x: Vec<f32> = (0..400)
            .map(|i| (i as f64 * 0.31).sin() as f32 + (i as f64 * 1.9).cos() as f32 * 0.3)
            .collect();
        for p in [0usize, 1, 17, 32, 63] {
            let part = p as f64 / PHASES as f64;
            let at = 200.0 + part;
            let want = (at * 0.31).sin() + (at * 1.9).cos() * 0.3;
            let got = sinc.at(&x, 200, &sinc.taps[p]);
            assert!(
                (f64::from(got) - want).abs() < 2e-3,
                "{p}: {got} for {want}"
            );
        }
        assert_eq!(sinc.at(&x, 200, &sinc.taps[0]), x[200]);
    }

    /// Pulses every `period` frames from frame 1000 on, each ringing at `ring` frames a
    /// turn and, shorter, at 30 frames a turn. `turns(k)`: how loud pulse `k` is.
    fn pulses(len: usize, period: f64, ring: f64, turns: impl Fn(usize) -> f64) -> Vec<f32> {
        let mut x = vec![0.0f64; len];
        let mut k = 0;
        while 1000.0 + k as f64 * period < len as f64 {
            let at = 1000.0 + k as f64 * period;
            for (t, v) in x.iter_mut().enumerate().skip(at.ceil() as usize) {
                let after = t as f64 - at;
                if after > 12.0 * ring {
                    break;
                }
                *v += turns(k)
                    * ((-after / 100.0).exp() * (std::f64::consts::TAU * after / ring).sin()
                        + 0.6
                            * (-after / 20.0).exp()
                            * (std::f64::consts::TAU * after / 30.0).sin());
            }
            k += 1;
        }
        x.into_iter().map(|v| (v * 0.3) as f32).collect()
    }

    /// Whether each point of a voice from frame 4800 to frame 52800 has two of the periods
    /// `heard(point)` to its own.
    fn twice_of(mono: &[f32], heard: impl Fn(usize) -> f64) -> Vec<bool> {
        let periods: Vec<f64> = (0..120).map(heard).collect();
        let audio = [mono.to_vec()];
        let run = Run {
            from: 4800.0,
            to: 52_800.0,
            first: 10,
            last: 110,
        };
        let heard = Heard {
            audio: &audio,
            periods: &periods,
            origin: 0.0,
            hop: 480.0,
            reach: 4800.0,
        };
        hears_twice(mono, 0, &heard, &[run])
    }

    #[test]
    fn a_pulse_and_its_ring_heard_as_two_periods_are_one() {
        // One pulse every 146 frames that rings 73 frames a turn: the wave nearly comes
        // again after 73 frames, and that is what the detector hears.
        let mono = pulses(60_000, 146.0, 73.0, |_| 1.0);
        assert!(twice_of(&mono, |_| 73.0).iter().all(|twice| *twice));
        // Heard as it is, it is as it was heard.
        assert!(twice_of(&mono, |_| 146.0).iter().all(|twice| !*twice));
        // Two points heard an octave up among points heard right: only those two.
        let twice = twice_of(&mono, |point| {
            if point == 50 || point == 51 {
                73.0
            } else {
                146.0
            }
        });
        for (i, twice) in twice.iter().enumerate() {
            assert_eq!(*twice, i == 40 || i == 41, "point {}", i + 10);
        }
    }

    #[test]
    fn two_pulses_that_are_not_quite_alike_stay_two_periods() {
        // Every second pulse a tenth quieter: each is a period still.
        let mono = pulses(60_000, 146.0, 41.0, |k| if k % 2 == 0 { 1.0 } else { 0.9 });
        assert!(twice_of(&mono, |_| 146.0).iter().all(|twice| !*twice));
    }

    #[test]
    fn marks_are_moved_onto_the_middle_of_the_energy() {
        let mono = pulses(30_000, 200.0, 20.0, |_| 1.0);
        // The energy of a pulse dies away: its middle is a little after the pulse, where the
        // mean of the energy points when one period (from the pulse at 5000 on) is a turn.
        let (mut re, mut im) = (0.0f64, 0.0f64);
        for t in 0..200 {
            let energy = f64::from(mono[5000 + t]).powi(2);
            let angle = std::f64::consts::TAU * t as f64 / 200.0;
            (re, im) = (re + energy * angle.cos(), im + energy * angle.sin());
        }
        let after = im.atan2(re) / std::f64::consts::TAU * 200.0;
        assert!(after > 5.0 && after < 60.0, "{after}");
        let mut marks: Vec<f64> = (5..120).map(|k| 1000.0 + k as f64 * 200.0 + 60.0).collect();
        let before = marks.clone();
        centre(&mono, 0, &mut marks, 0.0, 30_000.0);
        assert_eq!(marks.len(), before.len());
        for (k, (now, was)) in marks.iter().zip(&before).enumerate() {
            let middle = was - 60.0 + after;
            assert!((now - middle).abs() < 1.5, "mark {k}: {now} for {middle}");
        }
        // Marks that are there stay there, and marks that would leave the piece are left out.
        let there = marks.clone();
        centre(&mono, 0, &mut marks, 0.0, 30_000.0);
        for (now, was) in marks.iter().zip(&there) {
            assert!((now - was).abs() < 1.0, "{now} {was}");
        }
        let mut late = before.clone();
        centre(&mono, 0, &mut late, before[0] - 20.0, 30_000.0);
        assert_eq!(late.len(), before.len() - 1);
        assert!(late.windows(2).all(|pair| pair[1] > pair[0]));
    }

    #[test]
    fn marks_move_as_far_where_every_second_pulse_is_marked() {
        // Short pulses 200 frames apart, every second one lower. First every pulse has a
        // mark, then every loud one (as where the wave takes two detected periods to come
        // again): the pulse is as far from its mark in both.
        let pulse = |k: usize| 1000.0 + k as f64 * 200.0;
        let mut mono = vec![0.0f32; 40_000];
        for k in 0..190 {
            let loud = if k % 2 == 0 { 1.0 } else { 0.6 };
            for t in 0..80 {
                let ring = (-(t as f64) / 12.0).exp() * (t as f64 * 0.3).sin();
                mono[pulse(k) as usize + t] += (loud * ring) as f32;
            }
        }
        let before: Vec<f64> = (10..60)
            .map(pulse)
            .chain((30..90).map(|k| pulse(2 * k)))
            .map(|at| at + 60.0)
            .collect();
        let mut marks = before.clone();
        centre(&mono, 0, &mut marks, 0.0, 40_000.0);
        assert_eq!(marks.len(), before.len());
        let moved: Vec<f64> = marks
            .iter()
            .zip(&before)
            .map(|(now, was)| now - was)
            .collect();
        let (least, most) =
            (moved.iter()).fold((f64::MAX, f64::MIN), |(a, b), m| (a.min(*m), b.max(*m)));
        assert!(
            most - least < 3.0 && (most + 54.0).abs() < 4.0,
            "{least} {most}"
        );
    }

    /// A wave of ones with a move of `semitones` in its middle, laid `how`: the least and
    /// the most of what is laid where the move stands still.
    fn laid_ones(semitones: f64, how: &How) -> (f32, f32) {
        let audio = vec![vec![1.0f32; 60_000]];
        let m = marks(218.2, 200);
        let (syn, free) = lay_out(&m, &bump(m[40], m[120], semitones));
        let patches = overlap_add(&audio, &m, &syn, free, &Sinc::new(), how);
        assert_eq!(patches.len(), 1);
        let p = &patches[0];
        let steady = &p.channels[0][m[60] as usize - p.at..m[100] as usize - p.at];
        let least = steady.iter().copied().fold(f32::MAX, f32::min);
        let most = steady.iter().copied().fold(f32::MIN, f32::max);
        (least, most)
    }

    #[test]
    fn windows_that_reach_to_their_neighbours_sum_to_one() {
        // Laid nearer than they were taken, the windows of the first engine sum to more
        // between two grains than on them.
        for semitones in [1.0, 2.0] {
            let (least, most) = laid_ones(semitones, &VoiceWay::First.how());
            assert!(most > least * 1.01, "{semitones}: {least} {most}");
        }
        for semitones in [0.5, 1.0, 2.0, 4.0, 7.0] {
            let (least, most) = laid_ones(semitones, &VoiceWay::Centred.how());
            assert!(most < least * 1.0001, "{semitones}: {least} {most}");
        }
        // Laid further apart, each window is as it was.
        let first = laid_ones(-3.0, &VoiceWay::First.how());
        assert_eq!(laid_ones(-3.0, &VoiceWay::Centred.how()), first);
    }

    /// 220 Hz and two of its partials: the same wave every 48000 / 220 frames.
    fn steady(len: usize) -> Vec<Vec<f32>> {
        let one = (0..len)
            .map(|i| {
                let turn = i as f64 / 48_000.0 * 220.0 * std::f64::consts::TAU;
                (turn.sin() * 0.4 + (3.0 * turn).sin() * 0.2 + (9.0 * turn).sin() * 0.1) as f32
            })
            .collect();
        vec![one]
    }

    #[test]
    fn a_blend_of_two_periods_that_are_the_same_is_that_period() {
        let audio = steady(60_000);
        let m = marks(48_000.0 / 220.0, 200);
        for semitones in [1.0, -2.0] {
            let (syn, free) = lay_out(&m, &bump(m[40], m[120], semitones));
            let lay = |way: VoiceWay| {
                let patches = overlap_add(&audio, &m, &syn, free, &Sinc::new(), &way.how());
                assert_eq!(patches.len(), 1);
                patches.into_iter().next().unwrap()
            };
            let (plain, blended) = (lay(VoiceWay::TruePeriod), lay(VoiceWay::Blended));
            assert_eq!(plain.at, blended.at);
            let worst = (plain.channels[0].iter().zip(&blended.channels[0]))
                .map(|(a, b)| (a - b).abs())
                .fold(0.0, f32::max);
            assert!(worst < 5e-3, "{semitones}: {worst}");
        }
    }
}
