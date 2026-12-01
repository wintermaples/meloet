//! The voice of a vocal take as the piano roll shows it (round 13, V5): the pitch of its
//! audio, cut into blobs, and the take's fixes laid over them.
//!
//! The pitch is looked for on a thread of its own ([`listen`], asked for by
//! `Effect::ListenVoice`), once for a range of a file, and kept by [`VoiceKey`]: a file
//! never changes. Everything the screen and the song see is in frames of the file at its own
//! rate; the audio is listened to at the rate the engine runs at.

use std::io;
use std::sync::atomic::AtomicBool;

use meloet_model::BlobFix;
use meloet_protocol::{VoiceBlob, VoicePitch};
use meloet_stretch::{Blob, PitchTrack, RenderError, blobs, mean_note, track_pitch};

use crate::level::{HOP_S, HopMeter, words_of};
use crate::pcm::PcmStore;

/// The audio a voice is found in: a range of a file, in frames at the file's own rate (the
/// range of a take).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct VoiceKey {
    pub uid: [u8; 16],
    pub first_frame: u64,
    pub frames: u64,
}

/// What `Effect::ListenVoice` asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VoiceAsk {
    pub key: VoiceKey,
    /// Of the file.
    pub source_rate: u32,
    /// The rate the audio is opened at (the one the engine runs at, which the store has).
    pub sample_rate: u32,
}

/// How [`listen`] ended.
#[derive(Debug, Clone, PartialEq)]
pub enum VoiceDone {
    Found(Voice),
    /// The store does not have the audio, or it does not read.
    Unreadable,
    /// Another voice was asked for meanwhile.
    GivenUp,
}

/// The pitch of a range of a file and its blobs.
#[derive(Debug, Clone, PartialEq)]
pub struct Voice {
    /// The rate the audio was listened to at: the frames of `track` are of this rate.
    pub sample_rate: u32,
    pub source_rate: u32,
    pub track: PitchTrack,
    pub blobs: Vec<Blob>,
    // round 14 R9
    /// Where the audio was clipped ([`CLIP_RUN`] samples in a row at [`CLIP_LEVEL`] or
    /// louder), in frames of the file at its own rate, in order.
    pub clipped: Vec<u64>,
    /// The sung words (`crate::level::words_of`): where each starts and ends, in frames of
    /// the file at its own rate, in order.
    pub words: Vec<(u64, u64)>,
}

/// A sample this loud or louder is at the top of what the input takes (round 14 R9).
pub const CLIP_LEVEL: f32 = 0.999;
/// So many such samples in a row on one channel are a clipped place.
pub const CLIP_RUN: u32 = 3;

impl Voice {
    pub fn new(sample_rate: u32, source_rate: u32, track: PitchTrack) -> Voice {
        let blobs = blobs(&track);
        Voice {
            sample_rate,
            source_rate,
            track,
            blobs,
            clipped: Vec::new(),
            words: Vec::new(),
        }
    }

    /// Frames of the file at its own rate for one frame of `track`.
    pub(crate) fn to_source(&self) -> f64 {
        f64::from(self.source_rate) / f64::from(self.sample_rate.max(1))
    }

    /// The blobs as the piano roll shows them for a take with `fixes`: the blobs found, each
    /// with no move, and every fix as a blob of its own range. A found blob that a fix
    /// covers (in the middle) gives way to it, and one a fix only reaches into is cut back
    /// to the fix's edge. A fix made from a found blob has that blob's range, so it takes
    /// exactly its place.
    pub fn shown(&self, fixes: &[BlobFix]) -> Vec<VoiceBlob> {
        let r = self.to_source();
        let mut out: Vec<VoiceBlob> = Vec::with_capacity(self.blobs.len() + fixes.len());
        'found: for b in &self.blobs {
            let (from, to) = b.frames(&self.track);
            let mut from = (from.max(0) as f64 * r).round() as u64;
            let mut to = (to.max(0) as f64 * r).round() as u64;
            for f in fixes {
                if f.from >= to || f.to <= from {
                    continue;
                }
                let middle = from + (to - from) / 2;
                if f.from <= middle && middle < f.to {
                    continue 'found;
                } else if f.from <= from {
                    from = f.to;
                } else {
                    to = f.from;
                }
            }
            if from < to {
                out.push(VoiceBlob {
                    from,
                    to,
                    note: b.note,
                    cents: 0,
                    flatten: 0,
                });
            }
        }
        out.extend(fixes.iter().map(|f| VoiceBlob {
            from: f.from,
            to: f.to,
            note: mean_note(&self.track, f.from as f64 / r, f.to as f64 / r).unwrap_or(f32::NAN),
            cents: f.cents,
            flatten: f.flatten,
        }));
        out.sort_by_key(|b| b.from);
        out
    }

    /// The binary the `voice_pitch` invoke answers with, for the take `take` with `fixes`.
    pub fn encode(&self, take: u32, fixes: &[BlobFix]) -> Vec<u8> {
        let r = self.to_source();
        VoicePitch {
            take,
            first: self.track.first as f64 * r,
            hop: self.track.hop as f64 * r,
            blobs: self.shown(fixes),
            notes: self.track.notes.clone(),
        }
        .encode()
    }
}

/// Looks for the voice of `ask` in the audio `store` has. Not for the core thread: a take
/// of three minutes takes a moment.
pub fn listen(store: &dyn PcmStore, ask: &VoiceAsk, cancel: &AtomicBool) -> VoiceDone {
    let Some(mut file) = store.open(&ask.key.uid, ask.sample_rate) else {
        return VoiceDone::Unreadable;
    };
    let channels = usize::from(file.channels().clamp(1, 2));
    let r = f64::from(ask.sample_rate) / f64::from(ask.source_rate.max(1));
    let end = file.frames().min(i64::MAX as u64) as i64;
    let from = (ask.key.first_frame as f64 * r).round() as i64;
    let to = (((ask.key.first_frame + ask.key.frames) as f64 * r).round() as i64).min(end);
    let mut raw = Vec::new();
    let mut scan = Scan::new(ask.sample_rate, channels, from, to);
    let read = |start: i64, into: &mut [&mut [f32]]| -> io::Result<()> {
        crate::maker::read_frames(&mut *file, start, end, into, &mut raw)?;
        scan.take(start, into);
        Ok(())
    };
    match track_pitch(ask.sample_rate, channels, from, to, read, |_| {}, cancel) {
        Ok(track) => {
            let mut voice = Voice::new(ask.sample_rate, ask.source_rate, track);
            let to_source = voice.to_source();
            let file_frame = |f: i64| (f.max(0) as f64 * to_source).round() as u64;
            voice.clipped = scan.clipped.iter().map(|&f| file_frame(f)).collect();
            let hop = scan.hop as i64;
            voice.words = (words_of(&scan.meter.done()).into_iter())
                .map(|(a, b, _)| {
                    (
                        file_frame(from + a as i64 * hop),
                        file_frame(from + b as i64 * hop),
                    )
                })
                .collect();
            VoiceDone::Found(voice)
        }
        Err(RenderError::Cancelled) => VoiceDone::GivenUp,
        Err(e) => {
            eprintln!("meloet: the pitch of a take was not found: {e}");
            VoiceDone::Unreadable
        }
    }
}

/// What [`listen`] finds in the samples beside the pitch (round 14 R9): the clipped places and
/// the loudness every 10 ms, of the frames `from..to` only (the reads begin a little before
/// and end a little after).
struct Scan {
    from: i64,
    to: i64,
    /// Samples in a row at [`CLIP_LEVEL`] or louder, of each channel.
    runs: [u32; 2],
    /// Frames at the rate listened at.
    clipped: Vec<i64>,
    hop: usize,
    meter: HopMeter,
}

impl Scan {
    fn new(rate: u32, channels: usize, from: i64, to: i64) -> Scan {
        let hop = ((f64::from(rate) * HOP_S).round() as usize).max(1);
        Scan {
            from,
            to,
            runs: [0; 2],
            clipped: Vec::new(),
            hop,
            meter: HopMeter::new(f64::from(rate), channels, hop),
        }
    }

    /// The frames from `start` on, one slice for each channel, as a read gave them.
    fn take(&mut self, start: i64, channels: &[&mut [f32]]) {
        let len = channels.iter().map(|c| c.len()).min().unwrap_or(0) as i64;
        let (a, b) = (self.from.max(start), self.to.min(start + len));
        if a >= b {
            return;
        }
        let (i0, i1) = ((a - start) as usize, (b - start) as usize);
        for i in i0..i1 {
            for (run, channel) in self.runs.iter_mut().zip(channels) {
                if channel[i].abs() >= CLIP_LEVEL {
                    *run += 1;
                    if *run == CLIP_RUN {
                        self.clipped
                            .push(start + i as i64 + 1 - i64::from(CLIP_RUN));
                    }
                } else {
                    *run = 0;
                }
            }
        }
        let parts: Vec<&[f32]> = channels.iter().map(|c| &c[i0..i1]).collect();
        self.meter.feed(&parts);
    }
}

#[cfg(test)]
mod tests;
