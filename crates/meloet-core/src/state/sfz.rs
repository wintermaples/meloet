//! SFZ files as the rules see them (docs/architecture.md 27-25): the PC's
//! window, the copy into meloet, and a file whose samples do not read.

use meloet_protocol::{ShelfMode, StatusMessage};
use meloet_soundfiles::sfzstore::SfzInfo;

use super::{Effect, Input, Model};
use crate::layout::SidePanel;

impl Model {
    pub(super) fn sfz_input(&mut self, input: Input, effects: &mut Vec<Effect>) {
        match input {
            Input::SfzPicked(Some(path)) if meloet_soundfiles::looks_like_kontakt(&path) => {
                self.notice = Some(StatusMessage::KontaktInstrument);
            }
            Input::SfzPicked(Some(path)) => {
                self.unadd.adding(1);
                effects.push(Effect::AddSfz(path));
            }
            Input::SfzAdded(info) => {
                self.unadd.answered();
                self.sfz_added(*info, effects);
            }
            Input::SfzNotAdded { file, problem } => {
                self.unadd.answered();
                self.notice = Some(StatusMessage::SfzNotAdded { file, problem });
            }
            Input::SfzUnplayable { key, problem } => {
                self.catalog.sfz_unreadable(&key.file);
                self.play.sf2_unreadable(&key, effects);
                self.notice = Some(StatusMessage::SfzUnplayable {
                    file: key.file.to_string(),
                    problem,
                });
            }
            _ => {}
        }
    }

    /// The copy is in meloet's folder: the shelf opens on its instruments with the heading
    /// 「SFZ」 unfolded, and the tracks that name the file sound with it.
    fn sfz_added(&mut self, info: SfzInfo, effects: &mut Vec<Effect>) {
        self.notice = Some(StatusMessage::SfzAdded {
            file: info.file.clone(),
            regions: info.regions,
            skipped: info.skipped.len() as u32,
        });
        self.play.sfz_added(&info.file, effects);
        self.catalog.sfz_added(info);
        let lists_instruments = self.bands.side_is_open(SidePanel::Shelf)
            && !matches!(
                self.shelf_view(&self.library_view()).mode,
                ShelfMode::InsertEffect { .. } | ShelfMode::ReplaceEffect { .. }
            );
        if !lists_instruments && self.play.open_shelf(ShelfMode::NewTrack, effects) {
            self.bands.show_side(SidePanel::Shelf);
        }
    }
}
