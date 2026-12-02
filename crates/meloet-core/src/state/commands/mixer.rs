use meloet_protocol::MixerCommand;

use super::*;

impl Model {
    pub(super) fn mixer_command(&mut self, command: MixerCommand, effects: &mut Vec<Effect>) {
        match command {
            MixerCommand::LowerAllTracks { db } => {
                if !self.play.busy() {
                    self.play.lower_all_tracks(db, effects);
                    self.too_loud = None;
                }
            }
            MixerCommand::DismissTooLoud => self.too_loud = None,
            MixerCommand::SetGain { strip, db, commit } => {
                self.play.set_gain(strip, db, commit, effects);
            }
            MixerCommand::SetPan { strip, pan, commit } => {
                self.play.set_pan(strip, pan, commit, effects);
            }
            MixerCommand::SetSend {
                track,
                bus,
                db,
                commit,
            } => self.play.set_send(track, bus, db, commit, effects),
            MixerCommand::CancelMixPreview => self.play.cancel_mix_preview(effects),
            MixerCommand::ToggleReturnMute { bus } => self.play.toggle_return_mute(bus, effects),
            MixerCommand::ToggleMute { track } => self.play.toggle_mute(track, effects),
            MixerCommand::ToggleSolo { track } => self.play.toggle_solo(track),
            MixerCommand::SaveMuteSet { name, overwrite } => {
                self.play.save_mute_set(&name, overwrite, effects)
            }
            MixerCommand::RecallMuteSet { name } => self.play.recall_mute_set(&name, effects),
            MixerCommand::DeleteMuteSet { name } => self.play.delete_mute_set(&name, effects),
            MixerCommand::RenameMuteSet { name, to } => {
                self.play.rename_mute_set(&name, &to, effects)
            }
            MixerCommand::ChooseReference => self.choose_reference(effects),
            MixerCommand::RemoveReference => self.remove_reference(),
            MixerCommand::SetReference { on } => self.set_reference_on(on),
            MixerCommand::SetVoicePreset { track, preset } => {
                self.say(|p| p.set_voice_preset(track, preset, effects));
            }
            MixerCommand::SetVoiceStrength {
                track,
                strength,
                commit,
            } => self
                .play
                .set_voice_strength(track, strength, commit, effects),
            MixerCommand::SaveMixSnapshot { name, overwrite } => {
                self.play.save_mix_snapshot(&name, overwrite, effects);
            }
            MixerCommand::DeleteMixSnapshot { name } => {
                self.play.delete_mix_snapshot(&name, effects)
            }
            MixerCommand::RenameMixSnapshot { name, to } => {
                self.play.rename_mix_snapshot(&name, &to, effects);
            }
            MixerCommand::ListenMix { from } => {
                self.play.listen_mix(from);
            }
            MixerCommand::SetListenMixThen { then } => self.play.set_listen_mix_then(then),
            MixerCommand::EndListenMix => {
                self.play.end_listen_mix();
            }
            MixerCommand::ApplyMix { from, strip } => self.play.apply_mix(from, strip, effects),
            MixerCommand::SetListenMixMatch { on } => self.play.set_listen_mix_match(on),
            MixerCommand::MeasureListenMix { over } => self.play.measure_listen_mix(over),
            MixerCommand::AddReturn => self.say(|p| p.add_return(effects)),
            MixerCommand::RemoveReturn { bus } => self.play.remove_return(bus, effects),
            MixerCommand::SetSendPre { track, bus, pre } => {
                self.play.set_send_pre(track, bus, pre, effects);
            }
            MixerCommand::SetTrackOutput { track, to } => {
                self.play.set_track_output(track, to, effects);
            }
            MixerCommand::SetFolderOutput { folder, to } => {
                self.say(|p| p.set_folder_output(folder, to, effects));
            }
            MixerCommand::ShowClash { track } => self.show_clash(track, effects),
            MixerCommand::CloseClash => self.close_clash(effects),
            MixerCommand::FixClash { partner, band, fix } => {
                self.fix_clash(partner, band, fix, effects);
            }
        }
    }
}
