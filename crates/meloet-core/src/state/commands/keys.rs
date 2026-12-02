use meloet_protocol::KeysCommand;

use super::*;

impl Model {
    pub(super) fn keys_command(&mut self, command: KeysCommand, effects: &mut Vec<Effect>) {
        match command {
            KeysCommand::TypedKeys { on } => self.set_typed_keys(on),
            // Played by the service before it comes here (`service/typed.rs`).
            KeysCommand::TypedKey { .. } => {}
            KeysCommand::ToggleKeysArm { track } => self.notice = self.play.toggle_keys_arm(track),
            KeysCommand::SetKeysFrom { track, keyboard } => {
                self.play.set_keys_from(track, keyboard)
            }
            KeysCommand::SetVelocityFixed { on, value } => {
                let fixed = VelocityFixed {
                    on,
                    value: value.clamp(1, 127),
                };
                if fixed != self.velocity_fixed {
                    self.velocity_fixed = fixed;
                    effects.push(Effect::SaveSettings(self.settings()));
                }
            }
            KeysCommand::SetArp { track, arp } => self.play.set_arp(track, arp, effects),
            KeysCommand::LearnKnob { target } => self.learn_knob(target, effects),
            KeysCommand::CancelKnobLearn => self.cancel_knob_learn(),
            KeysCommand::RemoveKnobTie { channel, cc } => {
                self.play.remove_knob_tie(channel, cc, effects);
            }
            KeysCommand::SetOutside {
                track,
                channel,
                early_ms,
            } => self.play.set_outside(track, channel, early_ms, effects),
            KeysCommand::SetMidiClock { port } => self.set_midi_clock(port, effects),
            KeysCommand::PrepareOutsideRecording { track } => {
                if let Some(said) = self.play.prepare_outside_recording(track, effects) {
                    self.notice = Some(said);
                }
            }
        }
    }
}
