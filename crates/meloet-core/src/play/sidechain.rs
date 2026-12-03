//! 「何の音で下げるか」 (spec 3): what the compressor or the gate of a track hears
//! to know how far to bring its sound down. The rules are in `meloet_model::mixer::keys`;
//! the engine hears of it in `mixsync.rs`, and of the tracks only the keys hear in `mix.rs`.

use meloet_model::{StripId, TrackId, mixer};
use meloet_protocol::{InsertRef, KeyChoice};

use super::Play;
use super::mixer::strip_id;
use crate::state::Effect;

impl Play {
    /// `EffectsCommand::SetKey`: one step, not while counting in or recording.
    pub fn set_key(&mut self, insert: InsertRef, source: Option<u32>, effects: &mut Vec<Effect>) {
        if self.busy() {
            return;
        }
        let StripId::Track(track) = strip_id(insert.strip) else {
            return;
        };
        let slot = usize::from(insert.slot);
        if let Ok(e) = mixer::set_key(self.doc(), track, slot, source.map(TrackId)) {
            let _made = self.apply(e, effects);
        }
    }

    /// The rows of 「何の音で下げるか」 for the insert in `slot` of `strip`; `None` when it
    /// has no such row.
    pub(super) fn key_choices(&self, strip: StripId, slot: usize) -> Option<Vec<KeyChoice>> {
        let StripId::Track(track) = strip else {
            return None;
        };
        let doc = self.doc();
        doc.insert(strip, slot)?.kind().filter(|k| k.takes_key())?;
        let others = doc.tracks.iter().filter(|t| t.id != track);
        Some(
            others
                .map(|t| KeyChoice {
                    track: t.id.0,
                    usable: mixer::can_listen(doc, track, t.id),
                })
                .collect(),
        )
    }
}

#[cfg(test)]
mod tests;
