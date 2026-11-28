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
}

impl Voice {
    pub fn new(sample_rate: u32, source_rate: u32, track: PitchTrack) -> Voice {
        let blobs = blobs(&track);
        Voice {
            sample_rate,
            source_rate,
            track,
            blobs,
        }
    }

    /// Frames of the file at its own rate for one frame of `track`.
    fn to_source(&self) -> f64 {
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
    let read = |start: i64, into: &mut [&mut [f32]]| -> io::Result<()> {
        crate::maker::read_frames(&mut *file, start, end, into, &mut raw)
    };
    match track_pitch(ask.sample_rate, channels, from, to, read, |_| {}, cancel) {
        Ok(track) => VoiceDone::Found(Voice::new(ask.sample_rate, ask.source_rate, track)),
        Err(RenderError::Cancelled) => VoiceDone::GivenUp,
        Err(e) => {
            eprintln!("meloet: the pitch of a take was not found: {e}");
            VoiceDone::Unreadable
        }
    }
}

#[cfg(test)]
mod tests;
