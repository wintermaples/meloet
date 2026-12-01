//! 「AI の手伝いの記録」 and the note beside an export (round 14 N7; docs/architecture.md
//! 27-40). Neither is part of the song: the record's box is open or not, and the switch of
//! the export dialog is kept while meloet runs.

use meloet_protocol::AiHelpView;

use super::{Effect, Model};

#[derive(Debug, Default)]
pub(super) struct AiHelpSide {
    open: bool,
    note_on_export: bool,
}

impl Model {
    pub(super) fn open_ai_record(&mut self) {
        self.ai_help.open = true;
    }

    pub(super) fn close_ai_record(&mut self) {
        self.ai_help.open = false;
    }

    pub(super) fn set_ai_note_on_export(&mut self, on: bool) {
        self.ai_help.note_on_export = on;
    }

    pub(super) fn ai_help_view(&self) -> AiHelpView {
        let names = crate::language::names(self.language());
        AiHelpView {
            record: (self.ai_help.open)
                .then(|| crate::aihelp::record_view(&self.play.song().doc, names)),
            note_on_export: self.ai_help.note_on_export,
        }
    }

    /// After the export was told news: when a run of the dialog has just ended well and the
    /// switch is on, the note is written beside what the run wrote. `was_done`: a run was
    /// done before the news. The note tells of the song as it is now.
    pub(super) fn ai_note_beside_export(&mut self, was_done: bool, effects: &mut Vec<Effect>) {
        if was_done || !self.ai_help.note_on_export {
            return;
        }
        let Some((shown, several)) = self.export.note_place() else {
            return;
        };
        let language = crate::language::names(self.language());
        let text = crate::aihelp::record_view(&self.play.song().doc, language).text;
        effects.push(Effect::WriteAiNote {
            shown,
            several,
            language,
            text,
        });
    }
}

#[cfg(test)]
mod tests;
