//! A keys track whose sound is an outside device (architecture 27-28).

use meloet_model::{TrackId, add_outside_return, set_outside};
use meloet_protocol::StatusMessage;

use super::Play;
use crate::state::Effect;

impl Play {
    /// `KeysCommand::SetOutside`: one step, nothing while counting in or recording.
    pub fn set_outside(
        &mut self,
        track: u32,
        channel: u8,
        early_ms: u16,
        effects: &mut Vec<Effect>,
    ) {
        if self.busy() {
            return;
        }
        if let Ok(e) = set_outside(self.doc(), TrackId(track), channel, early_ms) {
            let _made = self.apply(e, effects);
        }
    }

    /// `KeysCommand::PrepareOutsideRecording`: the vocal track that records the device's sound
    /// back, with its ● lit. The selection stays, so the keys still play the device. Returns
    /// what the status line says.
    pub fn prepare_outside_recording(
        &mut self,
        track: u32,
        effects: &mut Vec<Effect>,
    ) -> Option<StatusMessage> {
        if self.busy() {
            return None;
        }
        if self.doc().tracks.len() >= super::MAX_TRACKS {
            return Some(StatusMessage::TooManyTracks);
        }
        let (e, id) = add_outside_return(self.doc(), TrackId(track), self.names).ok()?;
        if !self.apply(e, effects) {
            return None;
        }
        self.song.session.armed_vocals.insert(id);
        Some(StatusMessage::OutsideRecordingReady {
            track: self.track_ref(id)?,
        })
    }
}

#[cfg(test)]
mod tests;
