use meloet_protocol::SongCommand;

use super::*;

impl Model {
    pub(super) fn song_command(&mut self, command: SongCommand, effects: &mut Vec<Effect>) {
        match command {
            SongCommand::SaveSongAs => self.save_song_as(effects),
            SongCommand::Quit => self.close_requested(effects),
            SongCommand::HistoryJump { index, step } => {
                self.commit_keyboard(effects);
                self.notice = self.play.history_jump(index, step, effects);
            }
            SongCommand::Undo => {
                self.commit_keyboard(effects);
                self.notice = self.play.undo(effects);
            }
            SongCommand::Redo => {
                self.commit_keyboard(effects);
                self.notice = self.play.redo(effects);
            }
            SongCommand::NewSong => self.new_song(effects),
            SongCommand::OpenSong => self.open_song(effects),
            SongCommand::SaveSong => self.save_song(effects),
            SongCommand::AnswerSongDialog { dialog, answer } => {
                self.answer_song_dialog(dialog, answer, effects);
            }
            SongCommand::DiscardRecovered => self.discard_recovered(effects),
            SongCommand::ShowRecoveryFile => self.show_recovery_file(effects),
            SongCommand::OpenRecent { id } => self.open_recent(id, effects),
            SongCommand::ClearRecent => self.clear_recent(effects),
            SongCommand::ImportMidi => self.import_midi(effects),
            SongCommand::AnswerMidiImport { ask, take_timeline } => {
                self.answer_midi_import(ask, take_timeline, effects);
            }
            SongCommand::CancelMidiImport => {
                self.cancel_midi_import();
            }
            SongCommand::NewSongFromTemplate { id } => self.new_song_from(id, effects),
            SongCommand::KeepMacro { steps, name } => {
                self.notice = self.play.keep_macro(&steps, &name, effects);
            }
            SongCommand::RunMacro { name } => self.run_macro(&name, effects),
            SongCommand::DeleteMacro { name } => self.delete_macro(&name, effects),
        }
    }
}
