//! Sounds of the song's own audio, as the rules make and change them
//! (docs/architecture.md 27-12). A sound is made once its piece is read (the step needs the
//! onsets to cut it, and a piece that does not read makes no sound): what is asked waits in
//! [`SamplerSide::making`], whose pieces `sync_sounds` asks for.

use std::sync::Arc;

use meloet_model::audio::clips::ImportedAudio;
use meloet_model::sampler::{
    MIN_FRAMES, add_audio_source, cuts_at_beats, cuts_at_onsets, make_sampler, set_sampler,
};
use meloet_model::{
    AudioSource, ClipId, InstrumentRef, Kept, KeysForm, SamplerForm, SamplerId, SamplerRef,
    SliceBy, SlicesForm, TrackId, played_frames,
};
use meloet_protocol::{SamplerKeysView, SamplerLayout, StatusMessage};

use super::{MAX_TRACKS, Play};
use crate::samplerstore::{PieceFacts, PieceKey};
use crate::state::Effect;

/// Where the audio of a sound being made is.
#[derive(Debug, Clone)]
enum From {
    /// A file of the audio table (a vocal clip's).
    Table(Arc<AudioSource>),
    /// A file brought in for the sound: it goes into the table with the step.
    File(ImportedAudio),
}

#[derive(Debug, Clone)]
pub(crate) struct Making {
    pub(crate) key: PieceKey,
    layout: SamplerLayout,
    name: String,
    from: From,
    /// The new track goes right below this one; at the end with `None`.
    below: Option<TrackId>,
    /// `Play::serial` of the song it goes into.
    serial: u32,
}

#[derive(Debug, Default)]
pub(crate) struct SamplerSide {
    pub(crate) making: Vec<Making>,
}

/// What a sound made now has: the form of `layout` over a piece of `frames` with `facts`.
/// `bpm`: the song's tempo, which of "twice as fast" and "half as fast" a beat is nearer to.
/// The notice says that no beat was found, and the cuts are at the onsets.
fn form_of(
    layout: SamplerLayout,
    facts: &PieceFacts,
    frames: u64,
    bpm: f64,
) -> (SamplerForm, Option<StatusMessage>) {
    let rate = facts.sample_rate;
    let onsets: Vec<(u64, f32)> = (facts.onsets.iter().copied())
        .filter(|(at, _)| *at < frames)
        .collect();
    let at_onsets = cuts_at_onsets(&onsets, frames, rate);
    let slices = |by, cuts: Vec<u64>| {
        SamplerForm::Slices(SlicesForm {
            by,
            cuts: cuts.into(),
        })
    };
    match layout {
        SamplerLayout::Keys => (SamplerForm::Keys(KeysForm::new(frames)), None),
        SamplerLayout::Onsets => (slices(SliceBy::Onsets, at_onsets), None),
        SamplerLayout::Beats => match facts.tempo {
            Some(guess) if guess > 0.0 => {
                let tempo = if (guess * 2.0 - bpm).abs() < (guess - bpm).abs() {
                    guess * 2.0
                } else {
                    guess
                };
                let beat = f64::from(rate) * 60.0 / tempo;
                let cuts = cuts_at_beats(at_onsets[0], beat, frames, rate);
                (slices(SliceBy::Beats, cuts), None)
            }
            _ => (
                slices(SliceBy::Onsets, at_onsets),
                Some(StatusMessage::SamplerNoBeat),
            ),
        },
    }
}

fn keys_of(view: &SamplerKeysView) -> KeysForm {
    KeysForm {
        start: view.start,
        end: view.end,
        looped: view.looped.map(|[a, b]| (a, b)),
        root: view.root,
        attack_ms: view.attack_ms,
        decay_ms: view.decay_ms,
        sustain: view.sustain,
        release_ms: view.release_ms,
    }
}

/// What `MakeSampler` and a file brought in for a sound answer: the notice to show and the
/// last track made, when one was made at once.
pub(crate) type Made = (Option<StatusMessage>, Option<TrackId>);

impl Play {
    /// A sound waits for its piece: made at once when the piece is in memory (another sound
    /// of the same audio), else when it is read. A piece that did not read is tried again.
    fn ask_sampler(&mut self, making: Making, effects: &mut Vec<Effect>) -> Made {
        let key = making.key.clone();
        self.sounds.piece_unreadable.retain(|k| *k != key);
        self.sampler.making.push(making);
        if self.sounds.piece_facts(&key).is_some() {
            return self.made_when_read(&key, effects);
        }
        (None, None)
    }

    /// `MakeSampler`: the sound of what the vocal clip sounds, made once its piece is read.
    pub fn make_sampler_of_clip(
        &mut self,
        clip: u32,
        layout: SamplerLayout,
        effects: &mut Vec<Effect>,
    ) -> Made {
        if self.busy() {
            return (None, None);
        }
        let Some(played) = played_frames(self.doc(), ClipId(clip)) else {
            return (None, None);
        };
        let Some((track, c)) = self.doc().clip(ClipId(clip)) else {
            return (None, None);
        };
        let range = played.sounding();
        let source = played.source.clone();
        let frames = (range.end - range.start).min(SamplerRef::most_frames(source.sample_rate));
        if frames < MIN_FRAMES {
            return (None, None);
        }
        let name = if c.name.is_empty() {
            track.name.clone()
        } else {
            c.name.clone()
        };
        let making = Making {
            key: PieceKey {
                uid: source.uid,
                file: source.file.as_str().into(),
                first_frame: range.start,
                frames,
            },
            layout,
            name,
            from: From::Table(source),
            below: Some(track.id),
            serial: self.serial(),
        };
        self.ask_sampler(making, effects)
    }

    /// `MakeSamplerFromFile`, once the file is brought in: the sound of its first minute.
    pub fn make_sampler_of_file(
        &mut self,
        file: ImportedAudio,
        layout: SamplerLayout,
        effects: &mut Vec<Effect>,
    ) -> Made {
        let a = &file.audio;
        let frames = a.frames.min(SamplerRef::most_frames(a.sample_rate));
        if frames < MIN_FRAMES {
            return (None, None);
        }
        let making = Making {
            key: PieceKey {
                uid: a.uid,
                file: a.file.as_str().into(),
                first_frame: 0,
                frames,
            },
            layout,
            name: file.name.clone(),
            from: From::File(file),
            below: self.doc().tracks.last().map(|t| t.id),
            serial: self.serial(),
        };
        self.ask_sampler(making, effects)
    }

    /// The sounds waiting for the piece `key` are made, one step each. Returns the notice
    /// to show and the last track made.
    pub(super) fn made_when_read(&mut self, key: &PieceKey, effects: &mut Vec<Effect>) -> Made {
        let (now, later): (Vec<Making>, Vec<Making>) = std::mem::take(&mut self.sampler.making)
            .into_iter()
            .partition(|m| m.key == *key);
        self.sampler.making = later;
        let Some(facts) = self.sounds.piece_facts(key).cloned() else {
            return (None, None);
        };
        let (mut notice, mut made) = (None, None);
        for m in now {
            if m.serial != self.serial() {
                continue;
            }
            if self.busy() {
                // Made when the recording is over (`Play::sampler_follow`).
                self.sampler.making.push(m);
                continue;
            }
            if self.doc().tracks.len() >= MAX_TRACKS {
                notice = Some(StatusMessage::TooManyTracks);
                continue;
            }
            let bpm = self.doc().timeline.tempo.centi() as f64 / 100.0;
            let frames = m.key.frames.min(facts.frames);
            let (form, said) = form_of(m.layout, &facts, frames, bpm);
            let (doc, source) = match m.from {
                From::Table(source) => (self.doc().clone(), source),
                From::File(file) => match add_audio_source(self.doc(), file) {
                    Ok(added) => added,
                    Err(_) => continue,
                },
            };
            let sound = SamplerRef {
                id: SamplerId(0),
                name: m.name.as_str().into(),
                audio: source,
                first_frame: m.key.first_frame,
                frames,
                form,
                kept: Kept::NONE,
            };
            let below = m.below.filter(|b| doc.track(*b).is_some());
            let Ok((e, track)) = make_sampler(&doc, below, sound, self.names) else {
                continue;
            };
            if !self.apply(e, effects) {
                continue;
            }
            let before = self.song.session.play_target.replace(track);
            self.selected_track_changed(before);
            self.sync_target(effects);
            notice = said.or(notice);
            made = Some(track);
        }
        (notice, made)
    }

    /// After every input the song may change at: the sounds whose piece was read while a
    /// recording ran are made.
    pub fn sampler_follow(&mut self, effects: &mut Vec<Effect>) -> Made {
        if self.sampler.making.is_empty() || self.busy() {
            return (None, None);
        }
        let mut keys: Vec<PieceKey> = Vec::new();
        for m in &self.sampler.making {
            if !keys.contains(&m.key) && self.sounds.piece_facts(&m.key).is_some() {
                keys.push(m.key.clone());
            }
        }
        let (mut notice, mut made) = (None, None);
        for key in keys {
            let (said, track) = self.made_when_read(&key, effects);
            notice = said.or(notice);
            made = track.or(made);
        }
        (notice, made)
    }

    /// The piece `key` does not read: the sounds waiting for it are not made.
    pub(super) fn unmade_unreadable(&mut self, key: &PieceKey) -> Option<StatusMessage> {
        let serial = self.serial();
        let (gone, later): (Vec<Making>, Vec<Making>) = std::mem::take(&mut self.sampler.making)
            .into_iter()
            .partition(|m| m.key == *key);
        self.sampler.making = later;
        (gone.into_iter().find(|m| m.serial == serial))
            .map(|m| StatusMessage::SamplerUnreadable { name: m.name })
    }

    fn sampler_of(&self, track: u32) -> Option<Arc<SamplerRef>> {
        match &self.doc().track(TrackId(track))?.instrument {
            InstrumentRef::Sampler(s) => Some(s.clone()),
            _ => None,
        }
    }

    /// `SetSamplerLayout`: the sound laid out anew from its piece in memory, one step. Nothing
    /// while the piece is still being read.
    pub fn set_sampler_layout(
        &mut self,
        track: u32,
        layout: SamplerLayout,
        effects: &mut Vec<Effect>,
    ) -> Option<StatusMessage> {
        if self.busy() {
            return None;
        }
        let sound = self.sampler_of(track)?;
        let facts = self.sounds.piece_facts(&PieceKey::of(&sound))?.clone();
        let bpm = self.doc().timeline.tempo.centi() as f64 / 100.0;
        let frames = sound.frames.min(facts.frames);
        let (form, notice) = form_of(layout, &facts, frames, bpm);
        let e = set_sampler(self.doc(), TrackId(track), form).ok()?;
        if !self.apply(e, effects) {
            return None;
        }
        notice
    }

    /// `SetSamplerKeys`: values of a sound on every key, brought into its piece; one step.
    pub fn set_sampler_keys(
        &mut self,
        track: u32,
        keys: &SamplerKeysView,
        effects: &mut Vec<Effect>,
    ) {
        if self.busy() {
            return;
        }
        let Some(sound) = self.sampler_of(track) else {
            return;
        };
        if !matches!(sound.form, SamplerForm::Keys(_)) {
            return;
        }
        let form = SamplerForm::Keys(keys_of(keys).tidied(sound.frames));
        if let Ok(e) = set_sampler(self.doc(), TrackId(track), form) {
            let _made = self.apply(e, effects);
        }
    }

    /// The sounds of the song's audio, each once, in the order of the tracks: the shelf's
    /// 「この曲の音色」.
    pub fn samplers_view(&self) -> Vec<meloet_protocol::SamplerView> {
        (meloet_model::sampler::samplers(self.doc()).iter())
            .map(|s| crate::added::sampler_view(s))
            .collect()
    }

    /// The sound of the song with this id (`SoundRef::Sampler`).
    pub fn sampler_by_id(&self, id: u32) -> Option<InstrumentRef> {
        (meloet_model::sampler::samplers(self.doc()).into_iter())
            .find(|s| s.id.0 == id)
            .map(InstrumentRef::Sampler)
    }
}

#[cfg(test)]
mod tests;
