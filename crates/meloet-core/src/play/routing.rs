//! Sends and buses (spec 3): the intents that add and take away returns, put a
//! send before or after the fader, and choose where a track or a folder's bus goes; and what
//! the screen is shown of them. Each is one step. A send's place is changed at any time, as
//! its level is; returns and outputs are not changed while counting in or recording.

use meloet_model::edit::EditError;
use meloet_model::{FolderId, OutTo, TrackId, mixer};
use meloet_protocol::{OutputRef, SendBus, StatusMessage};

use super::Play;
use super::mixer::bus_of;
use crate::state::Effect;

pub(super) fn out_to(to: OutputRef) -> OutTo {
    match to {
        OutputRef::Master => OutTo::Master,
        OutputRef::Folder { id } => OutTo::Folder(FolderId(id)),
    }
}

pub(crate) fn output_ref(to: OutTo) -> OutputRef {
    match to {
        OutTo::Master => OutputRef::Master,
        OutTo::Folder(id) => OutputRef::Folder { id: id.0 },
    }
}

impl Play {
    /// 「リターンを足す」. Returns what the status line says when it cannot be.
    pub fn add_return(&mut self, effects: &mut Vec<Effect>) -> Option<StatusMessage> {
        if self.busy() {
            return None;
        }
        match mixer::add_return(self.doc()) {
            Ok((e, _)) => {
                let _made = self.apply(e, effects);
                None
            }
            Err(EditError::TooManyReturns) => Some(StatusMessage::TooManyReturns),
            Err(_) => None,
        }
    }

    /// 「リターンを消す」.
    pub fn remove_return(&mut self, bus: SendBus, effects: &mut Vec<Effect>) {
        if self.busy() {
            return;
        }
        if let Ok(e) = mixer::remove_return(self.doc(), bus_of(bus)) {
            let _made = self.apply(e, effects);
        }
    }

    /// 「フェーダーの前から送る」「フェーダーの後から送る」.
    pub fn set_send_pre(&mut self, track: u32, bus: SendBus, pre: bool, effects: &mut Vec<Effect>) {
        if let Ok(e) = mixer::set_send_pre(self.doc(), TrackId(track), bus_of(bus), pre) {
            let _made = self.apply(e, effects);
        }
    }

    /// 「出し先」 of a track.
    pub fn set_track_output(&mut self, track: u32, to: OutputRef, effects: &mut Vec<Effect>) {
        if self.busy() {
            return;
        }
        if let Ok(e) = mixer::set_track_output(self.doc(), TrackId(track), out_to(to)) {
            let _made = self.apply(e, effects);
        }
    }

    /// 「出し先」 of a folder's bus. Returns what the status line says when the bus would get
    /// its own sound back.
    pub fn set_folder_output(
        &mut self,
        folder: u32,
        to: OutputRef,
        effects: &mut Vec<Effect>,
    ) -> Option<StatusMessage> {
        if self.busy() {
            return None;
        }
        match mixer::set_folder_output(self.doc(), FolderId(folder), out_to(to)) {
            Ok(e) => {
                let _made = self.apply(e, effects);
                None
            }
            Err(EditError::OutputLoop) => Some(StatusMessage::OutputLoop),
            Err(_) => None,
        }
    }

    /// Where the track goes, as the screen shows it.
    pub(crate) fn track_output_view(&self, track: TrackId) -> OutputRef {
        mixer::track_output(self.doc(), track).map_or(OutputRef::Master, output_ref)
    }

    pub(super) fn folder_output_view(&self, folder: FolderId) -> OutputRef {
        mixer::folder_output(self.doc(), folder).map_or(OutputRef::Master, output_ref)
    }

    /// The folders the bus of `folder` cannot go to.
    pub(super) fn folder_output_blocked(&self, folder: FolderId) -> Vec<u32> {
        let doc = self.doc();
        (doc.folders.iter())
            .filter(|f| !mixer::folder_can_go_to(doc, folder, OutTo::Folder(f.id)))
            .map(|f| f.id.0)
            .collect()
    }
}

#[cfg(test)]
mod tests;
