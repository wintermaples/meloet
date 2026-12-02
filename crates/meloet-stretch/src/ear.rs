//! Round 14 E12, the ear-copy desk: a part of a song heard with a focus, and the notes the
//! piano roll shows of it.
//!
//! A focus keeps the low part (a bass line) or the middle (a melody) of the sound with
//! filters that do not move it in time (each one run forward and then backward). The
//! detector of [`crate::pitch`] then gives, at each point, the one pitch it hears most
//! clearly in what the focus left, or none: chords are not taken apart. Its points are cut
//! into blobs as a voice's are ([`crate::blobs`]), and a blob is cut again where a new sound
//! begins inside it ([`crate::onsets`]), so a note played twice on the same key is two.
//!
//! Numbers only; not for the audio thread.

use std::convert::Infallible;
use std::sync::atomic::AtomicBool;

use crate::blobs::{blobs, mean_note};
use crate::onsets::onsets_of;
use crate::pitch::{PitchRange, PitchTrack, track_pitch_in};
use crate::render::RenderError;

/// What of the sound is heard and looked at.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Focus {
    /// All of it.
    All,
    /// Under [`LOW_EDGE_HZ`]: a bass line.
    Low,
    /// From [`MIDDLE_FROM_HZ`] to [`MIDDLE_TO_HZ`]: a melody.
    Middle,
}

/// The low focus keeps what is under this.
pub const LOW_EDGE_HZ: f64 = 300.0;
/// The middle focus keeps what lies between these.
pub const MIDDLE_FROM_HZ: f64 = 200.0;
pub const MIDDLE_TO_HZ: f64 = 3000.0;

/// The threshold of the first dip and how unsure a point may be in a mix: more than for a
/// voice alone ([`crate::pitch::VOICE`]), since other sounds are always under what is looked
/// for. With the voice's 0.15 a melody over a bass line is often heard an octave down: its
/// own dip stays just over the threshold, and the one an octave down is lower.
const MIX_DIP: f32 = 0.25;
const MIX_UNSURE: f32 = 0.35;
/// A point this far from the median of the five around it is a slip of the detector (where
/// one sound gives way to the next), in semitones.
const SLIP: f32 = 0.5;

/// A new sound this near an end of a blob does not cut it, in seconds.
const CUT_EDGE_S: f64 = 0.06;
/// An onset this much weaker than the strongest of the audio does not cut a blob.
const CUT_STRENGTH: f32 = 0.05;

impl Focus {
    /// Where the detector looks under this focus.
    pub fn range(self) -> PitchRange {
        match self {
            Focus::All => PitchRange {
                low_hz: 40.0,
                high_hz: 1000.0,
                work_rate: 22_050.0,
                window_s: 0.03,
                dip: MIX_DIP,
                unsure: MIX_UNSURE,
            },
            // The window holds a whole period of the lowest note; what is under the focus's
            // edge needs no more than this rate.
            Focus::Low => PitchRange {
                low_hz: 30.0,
                high_hz: 400.0,
                work_rate: 8_000.0,
                window_s: 0.04,
                dip: MIX_DIP,
                unsure: MIX_UNSURE,
            },
            Focus::Middle => PitchRange {
                low_hz: 100.0,
                high_hz: 1100.0,
                work_rate: 22_050.0,
                window_s: 0.025,
                dip: MIX_DIP,
                unsure: MIX_UNSURE,
            },
        }
    }
}

/// A second-order section (Robert Bristow-Johnson's "Audio EQ Cookbook", Q of 1/√2).
#[derive(Clone, Copy, Debug)]
struct Section {
    b: [f64; 3],
    a: [f64; 2],
}

impl Section {
    fn new(rate: u32, hz: f64, high: bool) -> Section {
        let w = 2.0 * std::f64::consts::PI * hz / f64::from(rate.max(1));
        let (sin, cos) = w.sin_cos();
        let alpha = sin / std::f64::consts::SQRT_2;
        let a0 = 1.0 + alpha;
        let b = if high {
            [(1.0 + cos) / 2.0, -(1.0 + cos), (1.0 + cos) / 2.0]
        } else {
            [(1.0 - cos) / 2.0, 1.0 - cos, (1.0 - cos) / 2.0]
        };
        Section {
            b: b.map(|v| v / a0),
            a: [-2.0 * cos / a0, (1.0 - alpha) / a0],
        }
    }

    /// Over `x` from its first sample to its last (`forward`) or the other way.
    fn run(&self, x: &mut [f32], forward: bool) {
        let (mut z1, mut z2) = (0.0f64, 0.0f64);
        let mut step = |s: &mut f32| {
            let v = f64::from(*s);
            let y = self.b[0] * v + z1;
            z1 = self.b[1] * v - self.a[0] * y + z2;
            z2 = self.b[2] * v - self.a[1] * y;
            *s = if y.is_finite() { y as f32 } else { 0.0 };
        };
        if forward {
            x.iter_mut().for_each(&mut step);
        } else {
            x.iter_mut().rev().for_each(&mut step);
        }
    }
}

/// Keeps what `focus` keeps of `channel` (at `rate`), in place, without moving it in time.
/// Each section is run both ways, so its edge falls 24 dB an octave; the low focus and the
/// lower edge of the middle have two, so that what is left of the other part does not pull
/// the pitch found (a melody 20 dB under a bass line moved it by 15 cents).
pub fn focus_on(channel: &mut [f32], rate: u32, focus: Focus) {
    let sections = match focus {
        Focus::All => return,
        Focus::Low => {
            let low = Section::new(rate, LOW_EDGE_HZ, false);
            vec![low, low]
        }
        Focus::Middle => {
            let top = MIDDLE_TO_HZ.min(0.45 * f64::from(rate));
            let high = Section::new(rate, MIDDLE_FROM_HZ, true);
            vec![high, high, Section::new(rate, top, false)]
        }
    };
    for s in &sections {
        s.run(channel, true);
        s.run(channel, false);
    }
}

/// One note found: the frames `from..to` of the audio, and its mean pitch as a MIDI note
/// number with its fraction.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EarNote {
    pub from: i64,
    pub to: i64,
    pub note: f32,
}

/// The pitch of `mono` (at `rate`, already focused with [`focus_on`]) in the range of
/// `focus`, one point every 10 ms from frame 0. `None` when `cancel` was set.
pub fn ear_pitch(mono: &[f32], rate: u32, focus: Focus, cancel: &AtomicBool) -> Option<PitchTrack> {
    let read = |start: i64, channels: &mut [&mut [f32]]| -> Result<(), Infallible> {
        for channel in channels.iter_mut() {
            for (k, s) in channel.iter_mut().enumerate() {
                let at = start + k as i64;
                *s = usize::try_from(at)
                    .ok()
                    .and_then(|i| mono.get(i))
                    .copied()
                    .unwrap_or(0.0);
            }
        }
        Ok(())
    };
    let to = mono.len() as i64;
    match track_pitch_in(focus.range(), rate, 1, 0, to, read, |_| {}, cancel) {
        Ok(track) => Some(track),
        Err(RenderError::Cancelled) => None,
        Err(RenderError::Stretch(_) | RenderError::Io(_)) => None,
    }
}

/// The middle of the pitches the points of `notes` have; `None` when none has one.
fn median(notes: &[f32]) -> Option<f32> {
    let mut voiced: Vec<f32> = notes.iter().copied().filter(|n| !n.is_nan()).collect();
    if voiced.is_empty() {
        return None;
    }
    voiced.sort_by(f32::total_cmp);
    Some(voiced[(voiced.len() - 1) / 2])
}

/// Points far from those around them have no pitch: where one sound gives way to the next
/// the detector hears for a point or two what neither of them is.
fn without_slips(notes: &[f32]) -> Vec<f32> {
    (0..notes.len())
        .map(|i| {
            let n = notes[i];
            let around = &notes[i.saturating_sub(2)..(i + 3).min(notes.len())];
            match median(around) {
                Some(m) if (n - m).abs() <= SLIP => n,
                _ => f32::NAN,
            }
        })
        .collect()
}

/// The middle of the pitches the points of the file frames `from..to` have (the points as
/// [`mean_note`] counts them).
fn median_note(track: &PitchTrack, from: i64, to: i64) -> Option<f32> {
    let hop = track.hop.max(1) as i64;
    let index = |frame: i64| ((frame - track.first + hop / 2) as f64 / hop as f64).round();
    let a = (index(from).max(0.0) as usize).min(track.notes.len());
    let b = (index(to).max(0.0) as usize).min(track.notes.len());
    (a < b).then(|| median(&track.notes[a..b])).flatten()
}

/// The notes of `track` (found in `mono` at `rate`): its blobs, each cut again where a new
/// sound begins inside it, each with the middle of its pitches. In order, none over another.
pub fn ear_notes(track: &PitchTrack, mono: &[f32], rate: u32) -> Vec<EarNote> {
    let track = PitchTrack {
        notes: without_slips(&track.notes),
        ..track.clone()
    };
    let track = &track;
    let found = blobs(track);
    if found.is_empty() {
        return Vec::new();
    }
    let edge = (CUT_EDGE_S * f64::from(rate)) as i64;
    let onsets: Vec<i64> = onsets_of(mono, rate)
        .into_iter()
        .filter(|o| o.strength >= CUT_STRENGTH)
        .map(|o| o.frame)
        .collect();
    let mut out = Vec::with_capacity(found.len());
    for blob in &found {
        let (from, to) = blob.frames(track);
        let mut cuts: Vec<i64> = vec![from];
        for &at in onsets.iter().filter(|&&at| at > from && at < to) {
            if at - cuts[cuts.len() - 1] >= edge && to - at >= edge {
                cuts.push(at);
            }
        }
        cuts.push(to);
        for pair in cuts.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            let note = median_note(track, a, b)
                .or_else(|| mean_note(track, a as f64, b as f64))
                .unwrap_or(blob.note);
            out.push(EarNote {
                from: a,
                to: b,
                note,
            });
        }
    }
    out
}

#[cfg(test)]
mod tests;
