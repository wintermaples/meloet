//! 「クリップをつなげる」 of vocal clips (round 13, user:2026-11-29), as far as it touches the
//! song: which clips are joined, the song the export's engine renders their sound from, and
//! the one step made of the file once it is in the work place (`state/bounce.rs` runs it).

use std::sync::Arc;

use meloet_model::mixer::{Channel, Return};
use meloet_model::{AudioJoin, Doc, NewAudio, audio_join, join_audio};
use meloet_protocol::{AudioClipState, RecordFormat, StatusMessage};

use super::{ClipPick, Play};
use crate::state::Effect;
use crate::vocalrec;

/// The joined file is written in 32-bit floats, whatever 「録音の形」 is: what goes over
/// 0 dBFS (a clip turned up) is kept, and the joined clip sounds as the clips did.
pub(crate) const JOIN_BITS: RecordFormat = RecordFormat::Bits32;

impl Play {
    /// The vocal clips `clips` names, to be joined. `None` when they are not two or more
    /// neighbours of one vocal track (keys clips are joined at once, [`Play::join_clips`]);
    /// `Some(Err)` with the notice to show when a file they play is not found.
    pub fn audio_join(&self, clips: &[u32]) -> Option<Result<AudioJoin, StatusMessage>> {
        let join = audio_join(self.doc(), &Self::clip_ids(clips)).ok()?;
        let missing = (join.sources().iter())
            .any(|source| self.audio_state(source) == AudioClipState::Missing);
        Some(match missing {
            true => Err(StatusMessage::ClipWorkFailed {
                count: join.clips.len() as u32,
            }),
            false => Ok(join),
        })
    }

    /// The name the joined file is asked for: as a recording names its file, with the
    /// number the step will give it if nothing comes between.
    pub fn join_file_name(&self, join: &AudioJoin) -> String {
        let doc = self.doc();
        let track = doc.track(join.track).map_or("", |t| t.name.as_str());
        vocalrec::file_name(track, doc.next_id)
    }

    /// The file of `join` is in the work place: the step 「クリップをつなげる」, when the
    /// song still has the clips as they were, and the joined clip is selected. Returns
    /// whether the step was made.
    pub fn join_made(
        &mut self,
        join: &AudioJoin,
        audio: NewAudio,
        effects: &mut Vec<Effect>,
    ) -> bool {
        if self.busy() {
            return false;
        }
        let Ok((e, clip)) = join_audio(self.doc(), join, audio) else {
            return false;
        };
        self.apply_selecting(e, None, Some(ClipPick::one(clip)), effects);
        true
    }
}

/// The song as the clips of `join` sound by themselves: their track alone, with only those
/// clips, no inserts, the fader at 0 dB, the pan in the middle, no sends, no lanes, in no
/// folder, not muted; returns that are silent and a master with nothing on it; the audio
/// table only the files the clips play. What it renders is what the clips put into their
/// track's strip while playing.
pub fn join_doc(song: &Doc, join: &AudioJoin) -> Option<Doc> {
    let t = song.track(join.track)?;
    let mut sources = join.sources();
    sources.sort_by_key(|s| s.id);
    let alone = meloet_model::song::Track {
        muted: false,
        channel: Channel::default(),
        sends: meloet_model::NO_SENDS,
        clips: join.clips.clone(),
        automation: Vec::new(),
        voice: None,
        ..meloet_model::song::Track::clone(t)
    };
    let quiet = || {
        Arc::new(Return {
            channel: Channel::default(),
            muted: true,
        })
    };
    Some(Doc {
        markers: Arc::default(),
        mute_sets: Arc::default(),
        loop_range: None,
        tracks: vec![Arc::new(alone)],
        returns: meloet_model::Returns::new(quiet(), quiet()),
        master: Arc::new(Channel::default()),
        master_lanes: Vec::new(),
        audio: Arc::new(sources),
        folders: Vec::new(),
        ..song.clone()
    })
}

#[cfg(test)]
mod tests;
