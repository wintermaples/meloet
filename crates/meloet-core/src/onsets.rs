//! The onsets of a vocal take (round 14, E3): where the sounds of its audio begin, and the
//! tempo their spacing suggests.
//!
//! They are looked for on a thread of its own ([`listen`], asked for by
//! `Effect::ListenOnsets`), once for a range of a file, and kept by [`OnsetKey`]: a file
//! never changes. Everything the screen and the song see is in frames of the file at its own
//! rate; the audio is listened to at the rate the engine runs at.
//!
//! Warp (`play/warp.rs`) puts its markers on them. Whatever else needs the hits of a file
//! (cutting it into slices, laying a loop on the song's tempo) can ask the same way.

use std::io;
use std::sync::atomic::AtomicBool;

use meloet_stretch::{RenderError, find_onsets, guess_tempo};

use crate::pcm::PcmStore;

/// The audio onsets are found in: a range of a file, in frames at the file's own rate (the
/// range of a take).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct OnsetKey {
    pub uid: [u8; 16],
    pub first_frame: u64,
    pub frames: u64,
}

/// What `Effect::ListenOnsets` asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OnsetAsk {
    pub key: OnsetKey,
    /// Of the file.
    pub source_rate: u32,
    /// The rate the audio is opened at (the one the engine runs at, which the store has).
    pub sample_rate: u32,
}

/// How [`listen`] ended.
#[derive(Debug, Clone, PartialEq)]
pub enum OnsetsDone {
    Found(Onsets),
    /// The store does not have the audio, or it does not read.
    Unreadable,
    /// Other onsets were asked for meanwhile.
    GivenUp,
}

/// The onsets of a range of a file.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Onsets {
    /// Frames of the file at its own rate, inside the range, each once, in order.
    pub frames: Vec<u64>,
    /// How strong each is beside the strongest: above 0, at most 1.
    pub strengths: Vec<f32>,
    /// `meloet_stretch::guess_tempo`: within one octave, or `None`.
    pub tempo: Option<f64>,
}

impl Onsets {
    /// From what was found at `sample_rate` in the range of `key` of a file of
    /// `source_rate`.
    pub fn new(
        key: &OnsetKey,
        sample_rate: u32,
        source_rate: u32,
        found: &[meloet_stretch::Onset],
    ) -> Onsets {
        let r = f64::from(source_rate) / f64::from(sample_rate.max(1));
        let end = key.first_frame + key.frames;
        let mut out = Onsets {
            tempo: guess_tempo(found, sample_rate),
            ..Onsets::default()
        };
        for o in found {
            let frame = (o.frame.max(0) as f64 * r).round() as u64;
            let frame = frame.clamp(key.first_frame, end);
            if out.frames.last().is_none_or(|&last| last < frame) && frame < end {
                out.frames.push(frame);
                out.strengths.push(o.strength);
            }
        }
        out
    }

    /// The onsets beside the one at `frame`: the one before and the one after, `None`
    /// where there is none. `None` when `frame` is no onset.
    pub fn beside(&self, frame: u64) -> Option<(Option<u64>, Option<u64>)> {
        let i = self.frames.binary_search(&frame).ok()?;
        Some((
            i.checked_sub(1).map(|j| self.frames[j]),
            self.frames.get(i + 1).copied(),
        ))
    }
}

/// Looks for the onsets of `ask` in the audio `store` has. Not for the core thread: a take
/// of ten minutes takes a moment.
pub fn listen(store: &dyn PcmStore, ask: &OnsetAsk, cancel: &AtomicBool) -> OnsetsDone {
    let Some(mut file) = store.open(&ask.key.uid, ask.sample_rate) else {
        return OnsetsDone::Unreadable;
    };
    let channels = usize::from(file.channels().clamp(1, 2));
    let r = f64::from(ask.sample_rate) / f64::from(ask.source_rate.max(1));
    let end = file.frames().min(i64::MAX as u64) as i64;
    let from = (ask.key.first_frame as f64 * r).round() as i64;
    let to = (((ask.key.first_frame + ask.key.frames) as f64 * r).round() as i64).min(end);
    let mut raw = Vec::new();
    let read = |start: i64, into: &mut [&mut [f32]]| -> io::Result<()> {
        crate::maker::read_frames(&mut *file, start, end, into, &mut raw)
    };
    match find_onsets(ask.sample_rate, channels, from, to, read, |_| {}, cancel) {
        Ok(found) => OnsetsDone::Found(Onsets::new(
            &ask.key,
            ask.sample_rate,
            ask.source_rate,
            &found,
        )),
        Err(RenderError::Cancelled) => OnsetsDone::GivenUp,
        Err(e) => {
            eprintln!("meloet: the onsets of a take were not found: {e}");
            OnsetsDone::Unreadable
        }
    }
}

#[cfg(test)]
mod tests;
