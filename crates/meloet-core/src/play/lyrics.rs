//! The 「歌詞」 lane: the lines, and the commands that change them. Each change
//! to the song is one step, and none happens while counting in or recording. Writing, fixing
//! and moving a line select it, as a part of the step; deleting is `delete_timeline`.

use meloet_model::edit::EditError;
use meloet_model::lyrics as edits;
use meloet_model::{Doc, LyricId, MAX_TICK};
use meloet_protocol::{LyricView, StatusMessage, TimelineRef};

use super::Play;
use crate::state::Effect;

pub(super) fn views(doc: &Doc) -> Vec<LyricView> {
    (doc.lyrics.iter())
        .map(|l| LyricView {
            id: l.id.0,
            tick: l.tick,
            text: l.text.clone(),
        })
        .collect()
}

impl Play {
    /// A new line at the head of the bar `tick` is in.
    pub fn add_lyric(&mut self, tick: u64, text: &str, effects: &mut Vec<Effect>) {
        if self.busy() {
            return;
        }
        let at = self.map().meter_at(tick.min(MAX_TICK)).bar_tick;
        let Ok((e, id)) = edits::add_lyric(self.doc(), at, text) else {
            return;
        };
        if self.apply(e, effects) {
            self.select_in_step(TimelineRef::Lyric { id: id.0 }, true);
        }
    }

    pub fn set_lyric(&mut self, id: u32, text: &str, effects: &mut Vec<Effect>) {
        if self.busy() {
            return;
        }
        let edited = edits::set_lyric(self.doc(), LyricId(id), text);
        self.timeline_step(edited, TimelineRef::Lyric { id }, effects);
    }

    /// `tick` as the screen snapped it to the grid.
    pub fn move_lyric(&mut self, id: u32, tick: u64, effects: &mut Vec<Effect>) {
        if self.busy() {
            return;
        }
        let edited = edits::move_lyric(self.doc(), LyricId(id), tick.min(MAX_TICK));
        self.timeline_step(edited, TimelineRef::Lyric { id }, effects);
    }

    /// 「歌詞を貼る…」. Returns the notice to show.
    pub fn paste_lyrics(
        &mut self,
        tick: u64,
        text: &str,
        effects: &mut Vec<Effect>,
    ) -> Option<StatusMessage> {
        if self.busy() {
            return None;
        }
        match edits::paste_lyrics(self.doc(), tick, text) {
            Ok((e, _)) => {
                let _made = self.apply(e, effects);
                None
            }
            Err(EditError::OffTheSong) => Some(StatusMessage::SongTooLong),
            Err(_) => None,
        }
    }
}

#[cfg(test)]
mod tests;
