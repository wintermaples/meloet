use meloet_protocol::TransportCommand;

use super::*;

impl Model {
    pub(super) fn transport_command(
        &mut self,
        command: TransportCommand,
        can_play: bool,
        effects: &mut Vec<Effect>,
    ) {
        match command {
            TransportCommand::KeepPlayed => self.notice = self.play.keep_played(effects),
            TransportCommand::PlayStop => self.play.play_stop(can_play, effects),
            TransportCommand::Record => {
                self.commit_keyboard(effects);
                let input = self.open_input();
                let setup = input.map(|i| (i, self.sound.record_format, self.latency_x_us()));
                self.notice = self.play.record(can_play, setup, effects);
            }
            TransportCommand::GoToStart => self.play.go_to_start(effects),
            TransportCommand::Locate { tick } => self.play.locate(tick, effects),
            TransportCommand::SetCountIn { bars } => {
                if self.play.set_count_in(bars) {
                    effects.push(Effect::SaveSettings(self.settings()));
                }
            }
            TransportCommand::ToggleMetronome => {
                self.play.toggle_metronome(effects);
                effects.push(Effect::SaveSettings(self.settings()));
            }
            TransportCommand::ToggleLoop => self.play.toggle_loop(effects),
            TransportCommand::TogglePunch => self.play.toggle_punch(),
            TransportCommand::SetPunchRange { start, end } => self.play.set_punch_range(start, end),
            TransportCommand::SetLoop { from_bar, to_bar } => {
                self.play.set_loop(from_bar, to_bar, effects)
            }
            TransportCommand::SetOverdub { on } => {
                if self.play.overdub() != on {
                    self.play.set_overdub(on);
                    effects.push(Effect::SaveSettings(self.settings()));
                }
            }
            TransportCommand::SetClick {
                volume_db,
                sound,
                when,
                commit,
            } => {
                if self.play.set_click(volume_db, sound, when, commit, effects) {
                    effects.push(Effect::SaveSettings(self.settings()));
                }
            }
            TransportCommand::SetReplay { on } => {
                if self.play.replay() != on && self.play.set_replay(on) {
                    effects.push(Effect::SaveSettings(self.settings()));
                }
            }
            TransportCommand::ReplayPlayed => self.notice = self.play.replay_played(effects),
        }
    }
}
