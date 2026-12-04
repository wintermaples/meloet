//! 「声の音 ▾」 of a vocal track's strip (`meloet_model::voice`). Choosing is one
//! step; a drag of 「強さ」 is heard as previews of the chain's parameters (`Preview::Param`, so
//! `mixsync.rs` sends them as any drag's) and is one step on release.

use meloet_model::voice::{self, STRENGTH_MAX, VoicePreset};
use meloet_model::{EditError, INSERT_SLOTS, StripId, Track, TrackId};
use meloet_protocol::{StatusMessage, VOICE_STRENGTH_DEFAULT, VoicePresetId, VoicePresetView};

use super::Play;
use super::mixer::Preview;
use crate::state::Effect;

pub(crate) fn preset_id(preset: VoicePreset) -> VoicePresetId {
    match preset {
        VoicePreset::Clear => VoicePresetId::Clear,
        VoicePreset::Gentle => VoicePresetId::Gentle,
        VoicePreset::Radio => VoicePresetId::Radio,
        VoicePreset::Hall => VoicePresetId::Hall,
        VoicePreset::Rap => VoicePresetId::Rap,
    }
}

fn model_preset(preset: VoicePresetId) -> VoicePreset {
    match preset {
        VoicePresetId::Clear => VoicePreset::Clear,
        VoicePresetId::Gentle => VoicePreset::Gentle,
        VoicePresetId::Radio => VoicePreset::Radio,
        VoicePresetId::Hall => VoicePreset::Hall,
        VoicePresetId::Rap => VoicePreset::Rap,
    }
}

/// `TrackView::voice`: `None` for a keys track.
pub(crate) fn voice_view(track: &Track) -> Option<VoicePresetView> {
    track.kind.is_vocal().then(|| VoicePresetView {
        preset: track.voice.map(|c| preset_id(c.preset)),
        strength: track.voice.map_or(VOICE_STRENGTH_DEFAULT, |c| c.strength),
        changed: voice::changed(track),
    })
}

impl Play {
    /// `SetVoicePreset`. What the status line says when there is no room.
    pub fn set_voice_preset(
        &mut self,
        track: u32,
        preset: Option<VoicePresetId>,
        effects: &mut Vec<Effect>,
    ) -> Option<StatusMessage> {
        if self.busy() {
            return None;
        }
        let track = TrackId(track);
        let preset = preset.map(model_preset);
        match voice::set_voice_preset(self.doc(), track, preset) {
            Ok(e) => {
                let _made = self.apply(e, effects);
                None
            }
            Err(EditError::SlotTaken) => {
                let t = self.doc().track(track)?;
                let own = (t.channel.inserts.iter().flatten())
                    .filter(|i| !i.voice)
                    .count();
                let chain = preset.map_or(0, |p| p.chain().len());
                let free = (chain + own).saturating_sub(INSERT_SLOTS);
                Some(StatusMessage::VoiceNoRoom { free: free as u8 })
            }
            Err(_) => None,
        }
    }

    /// `SetVoiceStrength`: while dragging, the values the chain's inserts would take sound in
    /// place of the song's; on release, one step.
    pub fn set_voice_strength(
        &mut self,
        track: u32,
        strength: u8,
        commit: bool,
        effects: &mut Vec<Effect>,
    ) {
        let track = TrackId(track);
        self.drop_voice_previews(track);
        if self.busy() || self.doc().track(track).is_none_or(|t| t.voice.is_none()) {
            return;
        }
        let strength = strength.min(STRENGTH_MAX);
        if !commit {
            let strip = StripId::Track(track);
            let moves = (self.doc().track(track)).map(|t| voice::strength_moves(t, strength));
            let previews = (moves.into_iter().flatten()).map(|m| Preview::Param {
                strip,
                slot: m.slot,
                kind: m.kind,
                param: m.param,
                value: m.value,
            });
            self.mixer.previews_mut().extend(previews);
            return;
        }
        if let Ok(e) = voice::set_voice_strength(self.doc(), track, strength) {
            let _made = self.apply(e, effects);
        }
    }

    /// Lets go of what a drag of 「強さ」 of `track` previews: the values of the inserts a voice
    /// preset put.
    fn drop_voice_previews(&mut self, track: TrackId) {
        let strip = StripId::Track(track);
        let Some(t) = self.doc().track(track) else {
            return;
        };
        let marked: Vec<usize> = (t.channel.inserts.iter().enumerate())
            .filter(|(_, slot)| slot.as_ref().is_some_and(|i| i.voice))
            .map(|(at, _)| at)
            .collect();
        self.mixer.previews_mut().retain(|p| {
            !matches!(*p, Preview::Param { strip: s, slot, .. } if s == strip && marked.contains(&slot))
        });
    }
}

#[cfg(test)]
mod tests;
