//! Folders (spec 3): the intents, what the screen is shown of them, and which bus
//! of the engine each folder has. Every change of the song here is one step and none happens
//! while counting in or recording, but for the M of a folder's strip (as a return's) and what
//! is no step (folding, solo).

use meloet_model::folders::{self, MAX_FOLDERS};
use meloet_model::{FolderId, TrackId};
use meloet_protocol::FolderView;

use super::Play;
use crate::state::Effect;

impl Play {
    /// 「フォルダにまとめる」.
    pub fn group_tracks(&mut self, tracks: &[u32], effects: &mut Vec<Effect>) {
        if self.busy() {
            return;
        }
        let tracks: Vec<TrackId> = tracks.iter().map(|&t| TrackId(t)).collect();
        if let Ok((e, _)) = folders::group_tracks(self.doc(), &tracks, self.names) {
            let _made = self.apply(e, effects);
        }
    }

    /// 「フォルダをほどく」.
    pub fn ungroup_folder(&mut self, folder: u32, effects: &mut Vec<Effect>) {
        if self.busy() {
            return;
        }
        if let Ok(e) = folders::ungroup(self.doc(), FolderId(folder))
            && self.apply(e, effects)
        {
            self.song.session.folded_folders.remove(&FolderId(folder));
        }
    }

    /// The end of a drag of a track's head (`TracksCommand::PlaceTrack`).
    pub fn place_track(
        &mut self,
        track: u32,
        to: u32,
        folder: Option<u32>,
        effects: &mut Vec<Effect>,
    ) {
        if self.busy() {
            return;
        }
        let folder = folder.map(FolderId);
        if let Ok(e) = folders::place_track(self.doc(), TrackId(track), to as usize, folder) {
            let _made = self.apply(e, effects);
        }
    }

    pub fn rename_folder(&mut self, folder: u32, name: &str, effects: &mut Vec<Effect>) {
        if self.busy() {
            return;
        }
        if let Ok(e) = folders::rename_folder(self.doc(), FolderId(folder), name) {
            let _made = self.apply(e, effects);
        }
    }

    /// ▾ / ▸: not a step.
    pub fn fold_folder(&mut self, folder: u32, folded: bool) {
        let id = FolderId(folder);
        if self.doc().folder(id).is_none() {
            return;
        }
        let set = &mut self.song.session.folded_folders;
        if folded {
            set.insert(id);
        } else {
            set.remove(&id);
        }
    }

    /// The M of a folder's strip: one step, also while counting in or recording, as the M of a
    /// return.
    pub fn toggle_folder_mute(&mut self, folder: u32, effects: &mut Vec<Effect>) {
        if let Ok(e) = folders::toggle_folder_mute(self.doc(), FolderId(folder)) {
            let _made = self.apply(e, effects);
        }
    }

    /// The S of a folder's strip: every track of it soloed, or none when every one is. Not a
    /// step, as the S of a track.
    pub fn toggle_folder_solo(&mut self, folder: u32) {
        let Some(f) = self.doc().folder(FolderId(folder)).cloned() else {
            return;
        };
        let soloed = &mut self.song.session.soloed;
        if f.tracks.iter().all(|t| soloed.contains(t)) {
            for t in &f.tracks {
                soloed.remove(t);
            }
        } else {
            soloed.extend(f.tracks.iter().copied());
        }
    }

    /// Whether a folder of `track` is muted: the track then does not play.
    pub(super) fn folder_muted(&self, track: TrackId) -> bool {
        self.doc().folder_of(track).is_some_and(|f| f.muted)
    }

    /// 「フォルダにまとめる」 can be chosen: fewer than the most folders.
    pub fn folders_full(&self) -> bool {
        self.doc().folders.len() >= MAX_FOLDERS
    }

    pub(crate) fn folder_views(&self) -> Vec<FolderView> {
        let session = &self.song.session;
        (self.doc().folders.iter())
            .map(|f| FolderView {
                id: f.id.0,
                name: f.name.clone(),
                tracks: f.tracks.iter().map(|t| t.0).collect(),
                folded: session.folded_folders.contains(&f.id),
                muted: f.muted,
                soloed: f.tracks.iter().all(|t| session.soloed.contains(t)),
                gain_db: super::mixer::gain_view(f.channel.gain),
                pan: f.channel.pan.get(),
                slots: self.slots_of(meloet_model::StripId::Folder(f.id), &f.channel.inserts),
                output: self.folder_output_view(f.id),
                output_blocked: self.folder_output_blocked(f.id),
            })
            .collect()
    }

    /// The engine's bus of each folder, in the order of the folders: the meters go to the
    /// screen in that order.
    pub fn folder_seats(&self) -> Vec<Option<usize>> {
        (self.doc().folders.iter())
            .map(|f| self.mix_told.folder_seat(f.id))
            .collect()
    }
}

#[cfg(test)]
mod tests;
