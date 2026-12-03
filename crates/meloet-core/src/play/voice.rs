//! 「音程を直す」: the voice of the vocal clip the piano roll shows, and the
//! intent that moves its blobs. What a fix is: `meloet_model::audio::fix`; what is found in
//! the audio: `crate::voice`; how it sounds: `made::plan_take`.

use std::sync::Arc;

use meloet_model::song::Clip;
use meloet_model::{AudioTake, BlobFix, ClipId, TakeId, TrackId, fix_pitch, set_clip_pitch_method};
use meloet_protocol::{AudioClipState, PitchFix, PitchMethod, VoiceBlob, VoiceState, VoiceView};
use meloet_stretch::Tune;

use super::Play;
use crate::made::voice_usable;
use crate::state::Effect;
use crate::voice::{Voice, VoiceAsk, VoiceDone, VoiceKey};

/// How many voices are kept: going back and forth between a few clips asks for nothing,
/// and the shown clip's voice stays beside those of the lead's clips under it.
const KEPT: usize = 4 + super::voice_time::LEAD_CLIPS_MOST;

/// The voices found so far and the one being looked for.
#[derive(Debug, Default)]
pub(super) struct VoiceBook {
    /// The newest last.
    ready: Vec<(VoiceKey, Arc<Voice>)>,
    pub(super) asked: Option<VoiceKey>,
    /// The audio of this one could not be read; not asked again until the files change.
    failed: Option<VoiceKey>,
    /// 「主旋律」 (`AudioCommand::SetVoiceLead`). Not part of the song.
    pub(super) lead: Option<TrackId>,
}

impl VoiceBook {
    pub(super) fn get(&self, key: &VoiceKey) -> Option<&Arc<Voice>> {
        (self.ready.iter()).find(|(k, _)| k == key).map(|(_, v)| v)
    }

    pub(super) fn failed(&self, key: &VoiceKey) -> bool {
        self.failed == Some(*key)
    }

    /// The files of the song are found, read or lost: what could not be read may be now.
    pub(super) fn files_changed(&mut self) {
        self.failed = None;
    }

    /// The voice of `key` is the newest kept: the AI link is about to use it.
    pub(super) fn touch(&mut self, key: &VoiceKey) {
        if let Some(at) = self.ready.iter().position(|(k, _)| k == key) {
            let kept = self.ready.remove(at);
            self.ready.push(kept);
        }
    }
}

pub(super) fn key_of(take: &AudioTake) -> VoiceKey {
    VoiceKey {
        uid: take.source.uid,
        first_frame: take.first_frame,
        frames: take.frames,
    }
}

impl Play {
    /// The vocal clip the piano roll shows.
    fn voice_clip(&self) -> Option<&Arc<Clip>> {
        let (_, clip) = self.doc().clip(self.piano_roll?)?;
        clip.active_audio().map(|_| clip)
    }

    /// The piano roll opens while a vocal track is selected (E, the band's tab, the menu;
    /// spec 3): it shows the track's chosen clip, else its clip under the play line, else its
    /// first clip. The clips chosen in the arrange stay as they are; with no clip on the
    /// track, the piano roll keeps what it showed.
    pub fn show_selected_vocal(&mut self) {
        let Some(track) = self.selected_vocal().and_then(|t| self.doc().track(t)) else {
            return;
        };
        let at = self.play_line();
        let clips = &track.clips;
        let mine = |id: ClipId| clips.iter().any(|c| c.id == id);
        let pick = (self.selected.filter(|&c| mine(c)))
            .or_else(|| {
                (clips.iter())
                    .find(|c| self.clips_sel.contains(&c.id))
                    .map(|c| c.id)
            })
            .or_else(|| {
                (clips.iter())
                    .find(|c| c.start <= at && at < c.end)
                    .map(|c| c.id)
            })
            .or_else(|| clips.first().map(|c| c.id));
        if let Some(id) = pick {
            self.piano_roll = Some(id);
            self.fix_selection();
        }
    }

    /// `PianoRollView::voice`.
    pub(super) fn voice_view(&self) -> Option<VoiceView> {
        let clip = self.voice_clip()?;
        let take = &clip.active_audio()?.take;
        let key = key_of(take);
        let state = if self.voice.get(&key).is_some() {
            VoiceState::Ready
        } else if self.voice.failed == Some(key)
            || self.audio_state(&take.source) != AudioClipState::Ready
        {
            VoiceState::Unreadable
        } else {
            VoiceState::Listening
        };
        let method = clip
            .takes
            .shape()
            .map_or(PitchMethod::Psola, |s| method_view(s.method));
        Some(VoiceView {
            clip: clip.id.0,
            take: take.id.0,
            state,
            method,
            psola: voice_usable(&self.doc().timeline, clip),
            lead: self.lead_view(clip),
        })
    }

    /// After every input: asks for the voice of the shown vocal clip when it is neither
    /// here nor asked for; once that is settled, for the voices of the lead's clips under it,
    /// one at a time.
    pub fn want_voice(&mut self, effects: &mut Vec<Effect>) {
        let Some(clip) = self.voice_clip() else {
            return;
        };
        let book = &self.voice;
        // Neither here, nor asked for, nor known not to read.
        let open = |take: &AudioTake| {
            let key = key_of(take);
            book.get(&key).is_none()
                && book.asked != Some(key)
                && book.failed != Some(key)
                && self.audio_state(&take.source) == AudioClipState::Ready
        };
        let shown = clip.active_audio().map(|t| &t.take);
        let take = match shown {
            Some(take) if open(take) => take,
            // The shown clip's own voice goes first.
            Some(take) if book.asked == Some(key_of(take)) => return,
            _ if book.asked.is_some() => return,
            _ => {
                let lead = (self.lead_clips(clip).into_iter())
                    .filter_map(|c| c.active_audio().map(|t| &t.take))
                    .find(|take| open(take));
                match lead {
                    Some(take) => take,
                    None => return,
                }
            }
        };
        let key = key_of(take);
        let source_rate = take.source.sample_rate;
        let ask = VoiceAsk {
            key,
            source_rate,
            sample_rate: self.audio_rate().unwrap_or(source_rate),
        };
        self.voice.asked = Some(key);
        effects.push(Effect::ListenVoice(ask));
    }

    /// The answer to `Effect::ListenVoice`.
    pub fn voice_listened(&mut self, key: VoiceKey, done: VoiceDone) {
        let book = &mut self.voice;
        if book.asked == Some(key) {
            book.asked = None;
        }
        match done {
            VoiceDone::Found(voice) => {
                book.ready.retain(|(k, _)| *k != key);
                book.ready.push((key, Arc::new(voice)));
                if book.ready.len() > KEPT {
                    book.ready.remove(0);
                }
            }
            VoiceDone::Unreadable => book.failed = Some(key),
            VoiceDone::GivenUp => {}
        }
    }

    /// The voice binary of the take `take` of the song as it is now (`voice_pitch`); `None`
    /// for a take that is not a vocal clip's, and while its voice is not found.
    pub fn voice_pitch(&self, take: u32) -> Option<Vec<u8>> {
        let take = (self.doc().tracks.iter())
            .flat_map(|t| t.clips.iter())
            .flat_map(|c| c.takes.vocal().iter())
            .find(|t| t.take.id == TakeId(take))?;
        let voice = self.voice.get(&key_of(&take.take))?;
        Some(voice.encode(take.take.id.0, &take.take.fixes))
    }

    /// `AudioCommand::FixPitch`.
    pub fn fix_pitch(
        &mut self,
        clip: u32,
        take: u32,
        blobs: &[u64],
        change: PitchFix,
        effects: &mut Vec<Effect>,
    ) {
        if self.busy() {
            return;
        }
        let Some((_, c)) = self.doc().clip(ClipId(clip)) else {
            return;
        };
        let (Some(shown), Some(shape)) = (c.active_audio(), c.takes.shape()) else {
            return;
        };
        let Some(voice) = self.voice.get(&key_of(&shown.take)) else {
            return;
        };
        if shown.take.id != TakeId(take) {
            return;
        }
        let scale = self.song.session.roll.scale;
        let mut notes = [false; 12];
        for step in scale.mode.steps() {
            notes[usize::from((scale.root() + step) % 12)] = true;
        }
        let to_scale = Tune {
            scale: notes,
            strength: 1.0,
            transpose: f32::from(shape.semitones) + f32::from(shape.cents) / 100.0,
        };
        let transpose = f64::from(shape.semitones) + f64::from(shape.cents) / 100.0;
        let now = voice.shown(&shown.take.fixes);
        // A blob the voice does not have is an old id: nothing is done.
        if (blobs.iter()).any(|from| !now.iter().any(|b| b.from == *from)) {
            return;
        }
        let fixes: Vec<BlobFix> = (now.into_iter())
            .map(|b| match blobs.contains(&b.from) {
                true => changed(b, change, &to_scale, transpose),
                false => b,
            })
            .filter(|b| b.cents != 0 || b.flatten != 0)
            .map(|b| BlobFix {
                from: b.from,
                to: b.to,
                cents: b.cents,
                flatten: b.flatten,
            })
            .collect();
        if let Ok((e, _)) = fix_pitch(self.doc(), ClipId(clip), TakeId(take), fixes) {
            let _made = self.apply(e, effects);
        }
    }

    /// `AudioCommand::SetPitchMethod`.
    pub fn set_pitch_method(&mut self, clip: u32, method: PitchMethod, effects: &mut Vec<Effect>) {
        if self.busy() {
            return;
        }
        let method = match method {
            PitchMethod::Psola => meloet_model::PitchMethod::Psola,
            PitchMethod::Stretch => meloet_model::PitchMethod::Stretch,
        };
        if let Ok(e) = set_clip_pitch_method(self.doc(), ClipId(clip), method) {
            let _made = self.apply(e, effects);
        }
    }
}

/// `VoiceView::method`.
fn method_view(method: meloet_model::PitchMethod) -> PitchMethod {
    match method {
        meloet_model::PitchMethod::Psola => PitchMethod::Psola,
        meloet_model::PitchMethod::Stretch => PitchMethod::Stretch,
    }
}

/// The blob after `change`; `transpose` is the clip's semitones and cents.
fn changed(blob: VoiceBlob, change: PitchFix, to_scale: &Tune, transpose: f64) -> VoiceBlob {
    let most = i32::from(BlobFix::CENTS_MAX);
    let moved = |by: i32| VoiceBlob {
        cents: (i32::from(blob.cents).saturating_add(by)).clamp(-most, most) as i16,
        ..blob
    };
    match change {
        PitchFix::Move { cents } => moved(cents),
        PitchFix::Flatten { percent } => VoiceBlob {
            flatten: percent.min(BlobFix::FLATTEN_MAX),
            ..blob
        },
        // A blob with no pitch found in it has no note to bring anywhere.
        PitchFix::ToScale | PitchFix::ToKey { .. } if blob.note.is_nan() => blob,
        PitchFix::ToScale => {
            let heard = blob.note + to_scale.transpose + f32::from(blob.cents) / 100.0;
            moved((to_scale.off_by(heard) * 100.0).round() as i32)
        }
        PitchFix::ToKey { semitones } => {
            moved(cents_to_key(&blob, transpose).saturating_add(semitones.saturating_mul(100)))
        }
    }
}

/// From the pitch of `blob` as it sounds to the nearest key, in cents, the lower key when two
/// are as near. In f64 with the same steps as `centsToKey` of
/// `ui/src/features/pianoroll/voice.ts`, so that a dragged blob lands where it was drawn.
fn cents_to_key(blob: &VoiceBlob, transpose: f64) -> i32 {
    let heard = f64::from(blob.note) + transpose + f64::from(blob.cents) / 100.0;
    (((heard - 0.5).ceil() - heard) * 100.0).round() as i32
}

#[cfg(test)]
mod tests;
