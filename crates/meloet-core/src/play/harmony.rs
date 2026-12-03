//! 「ハモリを作る」: the intent that makes a second voice of the shown vocal
//! clip on a new vocal track. The rules: `meloet_model::audio::harmony`; the blobs:
//! `crate::voice`; how it sounds: `made::plan_take`, as any fixed take.

use meloet_model::{ClipId, SongKey, SungBlob, TakeId, make_harmony};
use meloet_protocol::{HarmonyKind, StatusMessage};

use super::voice::key_of;
use super::{MAX_TRACKS, Play};
use crate::state::Effect;

impl Play {
    /// `AudioCommand::MakeHarmony`. Returns the notice to show.
    pub fn make_harmony(
        &mut self,
        clip: u32,
        take: u32,
        kind: HarmonyKind,
        effects: &mut Vec<Effect>,
    ) -> Option<StatusMessage> {
        if self.busy() {
            return None;
        }
        let (_, c) = self.doc().clip(ClipId(clip))?;
        let shown = &c.active_audio()?.take;
        if shown.id != TakeId(take) {
            return None;
        }
        let voice = self.voice.get(&key_of(shown))?;
        let blobs: Vec<SungBlob> = (voice.shown(&shown.fixes).into_iter())
            .map(|b| SungBlob {
                from: b.from,
                to: b.to,
                note: b.note,
                cents: b.cents,
                flatten: b.flatten,
            })
            .collect();
        if self.doc().tracks.len() >= MAX_TRACKS {
            return Some(StatusMessage::TooManyTracks);
        }
        // Where the chord lane has no key: the piano roll's scale, as 「スケールに寄せる」.
        let roll = self.song.session.roll.scale;
        let scale = SongKey::new(roll.root(), roll.mode)?;
        let kind = match kind {
            HarmonyKind::ThirdAbove => meloet_model::HarmonyKind::ThirdAbove,
            HarmonyKind::ThirdBelow => meloet_model::HarmonyKind::ThirdBelow,
            HarmonyKind::OctaveAbove => meloet_model::HarmonyKind::OctaveAbove,
            HarmonyKind::OctaveBelow => meloet_model::HarmonyKind::OctaveBelow,
        };
        let (clip, take) = (ClipId(clip), TakeId(take));
        let made = make_harmony(self.doc(), clip, take, &blobs, kind, scale, self.names).ok()?;
        let _made = self.apply(made.edit, effects);
        None
    }
}

#[cfg(test)]
mod tests;
