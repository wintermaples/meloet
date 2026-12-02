//! Removing sounds added later, as the rules see it (docs/architecture.md 27-26).
//! An added file is a setting of the PC: removing it is no step, and the song is not
//! changed. A song that uses it goes on as one whose file is not found.
//!
//! Every kind of added file (SF2, SFZ) is one arm of `AddedFileRef`; the matches below are
//! the places another kind plugs in.

use meloet_model::{InstrumentRef, TrackId};
use meloet_protocol::{AddedFileRef, StatusMessage, UnaddAskView, UnaddView};

use super::{Effect, Model};

#[derive(Debug, Default)]
pub(super) struct UnaddSide {
    /// The file the dialog asks about.
    asking: Option<AddedFileRef>,
    /// SF2 and SFZ files sent to be added and not answered yet.
    adding: usize,
}

impl UnaddSide {
    pub(super) fn adding(&mut self, files: usize) {
        self.adding += files;
    }

    pub(super) fn answered(&mut self) {
        self.adding = self.adding.saturating_sub(1);
    }
}

impl Model {
    /// The added files the shelf has, in its order.
    fn added_files(&self) -> Vec<AddedFileRef> {
        let sf2 = (self.catalog.sf2_files()).map(|file| AddedFileRef::Sf2 { file: file.into() });
        let sfz = (self.catalog.sfz_files()).map(|file| AddedFileRef::Sfz { file: file.into() });
        sf2.chain(sfz).collect()
    }

    fn has_added(&self, file: &AddedFileRef) -> bool {
        match file {
            AddedFileRef::Sf2 { file } => self.catalog.sf2_files().any(|f| f == file),
            AddedFileRef::Sfz { file } => self.catalog.sfz(file).is_some(),
        }
    }

    /// 「外す」 cannot be used for the file now.
    fn not_now(&self, file: &AddedFileRef) -> bool {
        self.play.busy()
            || self.unadd.adding > 0
            || match file {
                AddedFileRef::Sf2 { file } | AddedFileRef::Sfz { file } => {
                    self.play.sf2_reading(file)
                }
            }
    }

    /// The tracks of the open song that use the file, in their order.
    fn users(&self, file: &AddedFileRef) -> Vec<TrackId> {
        let uses = |i: &InstrumentRef| match (file, i) {
            (AddedFileRef::Sf2 { file }, InstrumentRef::Sf2(s)) => *s.file == **file,
            (AddedFileRef::Sfz { file }, InstrumentRef::Sfz(s)) => *s.file == **file,
            _ => false,
        };
        (self.play.song().doc.tracks.iter())
            .filter(|t| uses(&t.instrument))
            .map(|t| t.id)
            .collect()
    }

    pub(super) fn unadd_view(&self) -> UnaddView {
        UnaddView {
            not_now: (self.added_files().into_iter())
                .filter(|f| self.not_now(f))
                .collect(),
            ask: self.unadd.asking.clone().map(|file| UnaddAskView {
                tracks: self.users(&file).into_iter().map(|t| t.0).collect(),
                file,
            }),
        }
    }

    /// `ShelfCommand::RemoveAddedFile`.
    pub(super) fn remove_added(&mut self, file: AddedFileRef, effects: &mut Vec<Effect>) {
        if !self.has_added(&file) || self.not_now(&file) {
            return;
        }
        if self.users(&file).is_empty() {
            self.unadd.asking = None;
            self.removed(file, effects);
        } else {
            self.unadd.asking = Some(file);
        }
    }

    /// `ShelfCommand::ConfirmRemoveAddedFile`.
    pub(super) fn confirm_remove_added(&mut self, file: AddedFileRef, effects: &mut Vec<Effect>) {
        if self.unadd.asking.as_ref() != Some(&file) || self.not_now(&file) {
            return;
        }
        self.unadd.asking = None;
        if self.has_added(&file) {
            self.removed(file, effects);
        }
    }

    /// `ShelfCommand::CancelRemoveAddedFile`, and the first turn of `Back`. Whether the dialog
    /// was up.
    pub(super) fn cancel_remove_added(&mut self) -> bool {
        self.unadd.asking.take().is_some()
    }

    fn removed(&mut self, file: AddedFileRef, effects: &mut Vec<Effect>) {
        let tracks = self.users(&file).len() as u32;
        match &file {
            AddedFileRef::Sf2 { file } => {
                // First, so that the seats made anew below find no samples of it.
                effects.push(Effect::RemoveSf2(file.clone()));
                if self.catalog.sf2_removed(file) {
                    effects.push(Effect::SaveSettings(self.settings()));
                }
                self.play.sf2_removed(file, effects);
            }
            AddedFileRef::Sfz { file } => {
                // The store removes SFZ copies too; first, as for SF2.
                effects.push(Effect::RemoveSf2(file.clone()));
                if self.catalog.sfz_removed(file) {
                    effects.push(Effect::SaveSettings(self.settings()));
                }
                self.play.sfz_removed(file, effects);
            }
        }
        self.notice = Some(StatusMessage::AddedFileRemoved {
            name: file.name().to_owned(),
            tracks,
        });
    }
}
