//! Where every intent is done: what comes before any of them, then one arm for each.

use meloet_protocol::{KeysCommand, NotesCommand, WorkspaceCommand};

use super::*;

mod ai;
mod arrange;
mod audio;
mod automation;
mod effects;
mod keys;
mod mixer;
mod notes;
mod plugins;
mod shelf;
mod song;
mod timeline;
mod tracks;
mod transport;
mod workspace;

impl Model {
    /// What every intent does first, whatever it is, in this order.
    fn before_command(&mut self, command: &Command) {
        // A resize is not something the user does to answer a notice, and neither is the sound
        // of the write tool, which comes and goes around the write that may give a notice, nor a
        // key of the PC keyboard, which is played as a keyboard's.
        if !matches!(
            command,
            Command::Workspace(WorkspaceCommand::SetViewport { .. })
                | Command::Notes(NotesCommand::Audition { .. })
                | Command::Notes(NotesCommand::AuditionOff)
                | Command::Keys(KeysCommand::TypedKey { .. })
        ) {
            self.notice = None;
            self.new_song_unsaid = false;
        }
        self.audio_saw_command(command);
        self.export.saw_command(command);
    }

    /// Returns the node a test tone was asked on. Every intent comes through
    /// `Model::command` (`state/macros.rs`), which notes the step it makes.
    pub(super) fn command_now(
        &mut self,
        command: Command,
        effects: &mut Vec<Effect>,
    ) -> Option<String> {
        self.before_command(&command);
        let can_play = self.open.is_some() && !self.measuring();
        match command {
            Command::Export(c) => self.export_command(c, effects),
            Command::Automation(c) => self.automation_command(c, effects),
            Command::Timeline(c) => self.timeline_command(c, can_play, effects),
            Command::Mixer(c) => self.mixer_command(c, effects),
            Command::Effects(c) => self.effects_command(c, effects),
            Command::Plugins(c) => self.plugins_command(c, effects),
            Command::Transport(c) => self.transport_command(c, can_play, effects),
            Command::Keys(c) => self.keys_command(c, effects),
            Command::Ai(c) => self.ai_command(c, effects),
            Command::Song(c) => self.song_command(c, effects),
            Command::Tracks(c) => self.tracks_command(c, effects),
            Command::Arrange(c) => self.arrange_command(c, can_play, effects),
            Command::Audio(c) => self.audio_command(c, can_play, effects),
            Command::Notes(c) => self.notes_command(c, can_play, effects),
            Command::Shelf(c) => self.shelf_command(c, can_play, effects),
            Command::Workspace(c) => return self.workspace_command(c, effects),
        }
        None
    }
}
