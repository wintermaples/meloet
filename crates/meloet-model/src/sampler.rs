//! Sounds made of the song's own audio (round 14, E4): a piece of an audio file played on
//! every key at the pitch of the key ([`KeysForm`]), or cut at its onsets or beats into
//! slices, one on each key from [`FIRST_SLICE_KEY`] up ([`SlicesForm`]), which a drum piano
//! roll shows as its rows.
//!
//! The audio is a file of the song's audio table, so it is kept where the song keeps the
//! audio of its clips. Tracks with the same [`SamplerId`] play one sound: a change of it
//! ([`set_sampler`]) changes every one of them.

use std::sync::Arc;

use crate::audio::AudioSource;
use crate::edit::{Edit, EditError, add_track};
use crate::history::StepKind;
use crate::instrument::{InstrumentGroup, InstrumentRef, Kept};
use crate::song::{Doc, Track};
use crate::{Language, TrackId};

/// At most this much of a file becomes a sound; the rest is left out.
pub const SAMPLER_MAX_SECONDS: u64 = 60;
/// At most this many slices.
pub const MAX_SLICES: usize = 64;
/// The key of the first slice (C1, the kick of General MIDI); the others go up from it.
pub const FIRST_SLICE_KEY: u8 = 36;
/// The shortest loop and the shortest piece a key plays: the player reads a frame before
/// and two after where it is.
pub const MIN_FRAMES: u64 = 64;
/// Onsets nearer than this to the one before are no cut of their own.
pub const MIN_SLICE_MS: u64 = 30;
/// The longest attack, decay and release.
pub const MAX_ENVELOPE_MS: u32 = 10_000;
/// The key a new sound plays as it is (C4).
pub const DEFAULT_ROOT: u8 = 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SamplerId(pub u32);

/// A sound of the song made of a piece of one of its audio files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SamplerRef {
    pub id: SamplerId,
    /// What the shelf and a new track call it: the clip's or the file's name.
    pub name: Arc<str>,
    pub audio: Arc<AudioSource>,
    /// The piece of the file, in frames of the file at its own rate.
    pub first_frame: u64,
    pub frames: u64,
    pub form: SamplerForm,
    pub kept: Kept,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SamplerForm {
    Keys(KeysForm),
    Slices(SlicesForm),
}

/// One sound on every key. Frames from the start of the piece.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeysForm {
    /// What a key plays: `start..end`.
    pub start: u64,
    pub end: u64,
    /// Played over and over while the key is held, inside `start..end`.
    pub looped: Option<(u64, u64)>,
    /// The key that plays the sound at its own pitch.
    pub root: u8,
    pub attack_ms: u32,
    /// The time from the top to the sustain level.
    pub decay_ms: u32,
    /// The level held while the key is down, in percent of the top.
    pub sustain: u8,
    /// The time from the sustain level to silence once the key is let go.
    pub release_ms: u32,
}

/// The piece cut into slices: each plays from its cut to the next one (the last to the end
/// of the piece) whole, whatever the key does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlicesForm {
    pub by: SliceBy,
    /// Frames from the start of the piece, rising, each under `frames`; 1 to [`MAX_SLICES`].
    pub cuts: Arc<[u64]>,
}

/// Where the cuts were put.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SliceBy {
    /// At the onsets of the audio.
    Onsets,
    /// Every beat of the audio's tempo.
    Beats,
}

impl KeysForm {
    /// The whole piece, at its own pitch on C4, with no loop.
    pub fn new(frames: u64) -> KeysForm {
        KeysForm {
            start: 0,
            end: frames,
            looped: None,
            root: DEFAULT_ROOT,
            attack_ms: 2,
            decay_ms: 300,
            sustain: 100,
            release_ms: 300,
        }
    }

    /// Each value brought into what the piece allows: the start before the end, the loop
    /// inside them, each at least [`MIN_FRAMES`] long (`frames` is at least that).
    pub fn tidied(self, frames: u64) -> KeysForm {
        let start = self.start.min(frames - MIN_FRAMES);
        let end = self.end.clamp(start + MIN_FRAMES, frames);
        let looped = self.looped.map(|(a, b)| {
            let a = a.clamp(start, end - MIN_FRAMES);
            (a, b.clamp(a + MIN_FRAMES, end))
        });
        KeysForm {
            start,
            end,
            looped,
            root: self.root.min(127),
            attack_ms: self.attack_ms.min(MAX_ENVELOPE_MS),
            decay_ms: self.decay_ms.min(MAX_ENVELOPE_MS),
            sustain: self.sustain.min(100),
            release_ms: self.release_ms.min(MAX_ENVELOPE_MS),
        }
    }
}

impl SlicesForm {
    /// The keys of the slices, lowest first.
    pub fn keys(&self) -> impl DoubleEndedIterator<Item = u8> + '_ {
        (0..self.cuts.len()).map(|i| FIRST_SLICE_KEY + i as u8)
    }

    /// The frames of slice `i`: from its cut to the next, the last to `frames`.
    pub fn slice(&self, i: usize, frames: u64) -> Option<(u64, u64)> {
        let start = *self.cuts.get(i)?;
        Some((start, self.cuts.get(i + 1).copied().unwrap_or(frames)))
    }
}

impl SamplerRef {
    /// The frames a sound can be made of at most: [`SAMPLER_MAX_SECONDS`] of the file.
    pub fn most_frames(sample_rate: u32) -> u64 {
        u64::from(sample_rate) * SAMPLER_MAX_SECONDS
    }

    /// Drums when cut into slices; otherwise a synth, as a plugin.
    pub fn group(&self) -> InstrumentGroup {
        match self.form {
            SamplerForm::Keys(_) => InstrumentGroup::Synth,
            SamplerForm::Slices(_) => InstrumentGroup::Drums,
        }
    }

    /// The rows of a drum piano roll for the slices, top row first (the highest key); `None`
    /// for a sound on every key.
    pub fn drum_rows(&self) -> Option<Vec<u8>> {
        match &self.form {
            SamplerForm::Keys(_) => None,
            SamplerForm::Slices(s) => Some(s.keys().rev().collect()),
        }
    }

    pub fn with_form(&self, form: SamplerForm) -> SamplerRef {
        SamplerRef {
            form,
            ..self.clone()
        }
    }

    /// Whether every value is one the player can play: the piece inside the file and no
    /// longer than [`SamplerRef::most_frames`], and a form that fits it.
    pub fn is_valid(&self) -> bool {
        let a = &self.audio;
        let end = self.first_frame.checked_add(self.frames);
        let piece = self.frames >= MIN_FRAMES
            && end.is_some_and(|e| e <= a.frames)
            && self.frames <= Self::most_frames(a.sample_rate);
        piece
            && match &self.form {
                SamplerForm::Keys(k) => k.tidied(self.frames) == *k,
                SamplerForm::Slices(s) => {
                    (1..=MAX_SLICES).contains(&s.cuts.len())
                        && s.cuts.windows(2).all(|w| w[0] < w[1])
                        && s.cuts.last().is_some_and(|&c| c < self.frames)
                }
            }
    }
}

/// The cuts at onsets of a piece of `frames` at `sample_rate`: `onsets` are frames from the
/// start of the piece with their strengths, in order. The first slice starts at the piece's
/// start when the first onset is less than [`MIN_SLICE_MS`] after it, else at that onset (what
/// is before it is left out). An onset nearer than that to the cut before is passed by; of
/// more than [`MAX_SLICES`], the strongest are kept. With no onset, one slice of the whole.
pub fn cuts_at_onsets(onsets: &[(u64, f32)], frames: u64, sample_rate: u32) -> Vec<u64> {
    let gap = u64::from(sample_rate) * MIN_SLICE_MS / 1000;
    let mut cuts: Vec<(u64, f32)> = Vec::new();
    for &(at, strength) in onsets.iter().filter(|(at, _)| *at < frames) {
        match cuts.last() {
            None if at < gap => cuts.push((0, f32::INFINITY)),
            None => cuts.push((at, strength)),
            Some(&(before, _)) if at >= before + gap => cuts.push((at, strength)),
            Some(_) => {}
        }
    }
    if cuts.is_empty() {
        return vec![0];
    }
    if cuts.len() > MAX_SLICES {
        let first = cuts[0].0;
        let mut strongest = cuts[1..].to_vec();
        strongest.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
        strongest.truncate(MAX_SLICES - 1);
        strongest.sort_by_key(|c| c.0);
        return std::iter::once(first)
            .chain(strongest.into_iter().map(|c| c.0))
            .collect();
    }
    cuts.into_iter().map(|c| c.0).collect()
}

/// The cuts every `beat` frames from `first` (the first cut at onsets) to the end of the
/// piece, at most [`MAX_SLICES`]; none closer than [`MIN_SLICE_MS`] to the end.
pub fn cuts_at_beats(first: u64, beat: f64, frames: u64, sample_rate: u32) -> Vec<u64> {
    let gap = u64::from(sample_rate) * MIN_SLICE_MS / 1000;
    let mut cuts = vec![first.min(frames.saturating_sub(1))];
    if beat >= 1.0 {
        for n in 1..MAX_SLICES {
            let at = (first as f64 + beat * n as f64).round() as u64;
            if at + gap > frames {
                break;
            }
            cuts.push(at);
        }
    }
    cuts
}

/// 「音色にする」: a new keys track right below `below` (at the end with `None`) that plays
/// `sampler`, which gets a new id. Its name is the sound's. `BadSampler` for a sound whose
/// piece or form cannot be played.
pub fn make_sampler(
    doc: &Doc,
    below: Option<TrackId>,
    sampler: SamplerRef,
    language: Language,
) -> Result<(Edit, TrackId), EditError> {
    if !sampler.is_valid() || doc.audio(sampler.audio.id).is_none() {
        return Err(EditError::BadSampler);
    }
    let mut with_id = doc.clone();
    let id = with_id.next_id;
    with_id.next_id = id.checked_add(1).ok_or(EditError::OutOfIds)?;
    let instrument = InstrumentRef::Sampler(Arc::new(SamplerRef {
        id: SamplerId(id),
        ..sampler
    }));
    let (edit, track) = add_track(&with_id, below, instrument, language)?;
    Ok((
        Edit {
            doc: edit.doc,
            step: StepKind::MakeSampler { track },
        },
        track,
    ))
}

/// A file brought in for a sound goes into the audio table (no clip plays it): the `Doc`
/// with it, and the source with its id, for [`make_sampler`] to make the step of both.
pub fn add_audio_source(
    doc: &Doc,
    file: crate::audio::clips::ImportedAudio,
) -> Result<(Doc, Arc<AudioSource>), EditError> {
    let a = file.audio;
    if a.frames == 0 || a.sample_rate == 0 || !(1..=2).contains(&a.channels) || a.file.is_empty() {
        return Err(EditError::BadSampler);
    }
    let mut new = doc.clone();
    let id = new.next_id;
    new.next_id = id.checked_add(1).ok_or(EditError::OutOfIds)?;
    let source = Arc::new(AudioSource {
        id: crate::AudioId(id),
        uid: a.uid,
        file: a.file,
        frames: a.frames,
        sample_rate: a.sample_rate,
        channels: a.channels,
        bits: a.bits,
        sha256: Some(file.sha256),
    });
    let mut table = new.audio.as_ref().clone();
    table.push(source.clone());
    new.audio = Arc::new(table);
    Ok((new, source))
}

/// The sound of `track` with `form`: every track that plays the same sound gets it.
/// `NoSuchTrack` for a track that plays no sound of the song's audio, `BadSampler` for a form
/// that does not fit its piece.
pub fn set_sampler(doc: &Doc, track: TrackId, form: SamplerForm) -> Result<Edit, EditError> {
    let Some(InstrumentRef::Sampler(now)) = doc.track(track).map(|t| &t.instrument) else {
        return Err(EditError::NoSuchTrack(track));
    };
    if now.form == form {
        return Err(EditError::Unchanged);
    }
    let made = Arc::new(now.with_form(form));
    if !made.is_valid() {
        return Err(EditError::BadSampler);
    }
    let id = now.id;
    let mut new = doc.clone();
    for t in &mut new.tracks {
        if matches!(&t.instrument, InstrumentRef::Sampler(s) if s.id == id) {
            *t = Arc::new(Track {
                instrument: InstrumentRef::Sampler(made.clone()),
                ..Track::clone(t)
            });
        }
    }
    Ok(Edit {
        doc: new,
        step: StepKind::SetSampler { track },
    })
}

/// The sounds of the song's own audio, each once (by id), in the order of the tracks.
pub fn samplers(doc: &Doc) -> Vec<Arc<SamplerRef>> {
    let mut out: Vec<Arc<SamplerRef>> = Vec::new();
    for t in &doc.tracks {
        if let InstrumentRef::Sampler(s) = &t.instrument
            && !out.iter().any(|o| o.id == s.id)
        {
            out.push(s.clone());
        }
    }
    out
}

#[cfg(test)]
mod tests;
