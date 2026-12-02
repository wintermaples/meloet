use meloet_protocol::EffectsCommand;

use super::*;

impl Model {
    pub(super) fn effects_command(&mut self, command: EffectsCommand, effects: &mut Vec<Effect>) {
        match command {
            EffectsCommand::ApplyPreset { insert, preset } => {
                self.notice = self.play.apply_preset(insert, &preset, effects);
            }
            EffectsCommand::SavePreset { insert, name } => {
                self.notice = self.play.save_preset(insert, &name, effects);
            }
            EffectsCommand::DeletePreset { effect, name } => {
                self.play.delete_preset(effect, &name, effects);
            }
            EffectsCommand::SetParam {
                insert,
                effect,
                param,
                value,
                commit,
            } => self
                .play
                .set_param(insert, effect, param, value, commit, effects),
            EffectsCommand::RemoveEffect { insert } => {
                self.notice = self.play.remove_effect(insert, effects);
            }
            EffectsCommand::ToggleBypass { insert } => {
                self.notice = self.play.toggle_bypass(insert, effects);
            }
            EffectsCommand::MoveInsert { insert, to } => {
                self.notice = self.play.move_insert(insert, to, effects);
            }
            EffectsCommand::TypeParam { param, text } => {
                self.notice = self.play.type_param(param, &text, effects);
            }
            EffectsCommand::SelectInsert { insert } => {
                let selecting = self.play.select_insert(insert);
                self.selected(selecting, effects);
            }
            EffectsCommand::SelectInstrument { track } => {
                let selecting = self.play.select_instrument(track);
                self.selected(selecting, effects);
            }
            EffectsCommand::SelectParam { param } => self.play.select_param(param),
            EffectsCommand::SetPluginParam {
                slot,
                table,
                param,
                value,
                commit,
            } => self
                .play
                .set_plugin_param(slot, table, param, value, commit, effects),
            EffectsCommand::SetSoundKnob {
                track,
                instrument,
                knob,
                value,
                commit,
            } => (self.play).set_sound_knob(track, instrument, knob, value, commit, effects),
            EffectsCommand::SetKey { insert, source } => self.play.set_key(insert, source, effects),
            EffectsCommand::CompareInsert { insert } => {
                self.play.compare_insert(insert);
            }
            EffectsCommand::SetCompareIn { heard_in } => self.play.set_compare_in(heard_in),
            EffectsCommand::SetCompareMatch { on } => self.play.set_compare_match(on),
            EffectsCommand::EndCompare => {
                self.play.end_compare();
            }
            EffectsCommand::SetEqBand {
                insert,
                band,
                freq,
                gain,
                width,
                commit,
            } => {
                let at = meloet_model::mixer::eq::EqBandAt { freq, gain, width };
                self.play.set_eq_band(insert, band, at, commit, effects);
            }
            EffectsCommand::AddEqBand { insert, at } => self.play.add_eq_band(insert, at, effects),
            EffectsCommand::RemoveEqBand { insert, band } => {
                self.play.remove_eq_band(insert, band, effects);
            }
        }
    }
}
