use meloet_protocol::TracksCommand;

use super::*;

impl Model {
    /// Always `None`, which `command_now` returns: `RemoveMissing` of an audio file ends early.
    pub(super) fn tracks_command(
        &mut self,
        command: TracksCommand,
        effects: &mut Vec<Effect>,
    ) -> Option<String> {
        match command {
            TracksCommand::SelectTrack { track, from_arm } => {
                if let Some(n) = self.play.select_track(track, from_arm) {
                    self.notice = Some(n);
                }
                if self.play.selected_vocal().is_some() && !self.has_input() {
                    self.notice = Some(StatusMessage::NoInput);
                }
            }
            TracksCommand::DeleteTrack { track } => {
                if let Some(n) = self.play.delete_track(track, effects) {
                    self.notice = Some(n);
                }
            }
            TracksCommand::RenameTrack { track, name } => {
                self.play.rename_track(track, &name, effects)
            }
            TracksCommand::MoveTrack { track, to } => self.play.move_track(track, to, effects),
            TracksCommand::SetTrackColor { track, color } => {
                self.play.set_track_color(track, color, effects);
            }
            // Vocal tracks, the input and the latency (`state/vocal.rs`).
            TracksCommand::AddVocalTrack => {
                let has_input = self.has_input();
                self.notice = self.play.add_vocal_track(has_input, effects);
            }
            TracksCommand::SetVocalInput { track, input } => {
                self.play
                    .set_vocal_input(track, super::model_vocal_input(input), effects);
            }
            TracksCommand::ToggleVocalArm { track } => {
                let has_input = self.has_input();
                self.notice = self.play.toggle_vocal_arm(track, has_input);
            }
            TracksCommand::SetMonitorEffects {
                track,
                effects,
                commit,
            } => self.play.set_monitor_effects(track, effects, commit),
            TracksCommand::ToggleMonitor { track } => self.toggle_monitor(track),
            TracksCommand::RemoveMissing { missing } => {
                // Only what a notice names: what this PC has is taken out in the usual ways.
                let doc = &self.play.song().doc;
                let notices = added::missing(doc, &self.library_view(), self.plugins.home());
                let named = notices.iter().any(|notice| match (notice, &missing) {
                    (MissingView::Sf2 { file, .. }, MissingRef::Sf2 { file: f }) => file == f,
                    (MissingView::Plugin { key, .. }, MissingRef::Plugin { key: k }) => key == k,
                    (MissingView::Sfz { file, .. }, MissingRef::Sfz { file: f }) => file == f,
                    _ => false,
                });
                let missing = match &missing {
                    MissingRef::Sf2 { file } => Missing::Sf2(file),
                    MissingRef::Sfz { file } => Missing::Sfz(file),
                    MissingRef::Plugin { key } => Missing::Plugin(key),
                    MissingRef::Audio { audio } => {
                        self.remove_missing_audio(*audio, effects);
                        return None;
                    }
                };
                if named {
                    self.play.remove_missing(missing, effects);
                }
            }
            TracksCommand::DuplicateTrack { track } => {
                if let Some(n) = self.play.duplicate_track(track, effects) {
                    self.notice = Some(n);
                }
            }
            TracksCommand::GroupTracks { tracks } => self.play.group_tracks(&tracks, effects),
            TracksCommand::UngroupFolder { folder } => self.play.ungroup_folder(folder, effects),
            TracksCommand::PlaceTrack { track, to, folder } => {
                self.play.place_track(track, to, folder, effects);
            }
            TracksCommand::RenameFolder { folder, name } => {
                self.play.rename_folder(folder, &name, effects);
            }
            TracksCommand::FoldFolder { folder, folded } => self.play.fold_folder(folder, folded),
            TracksCommand::ToggleFolderMute { folder } => {
                self.play.toggle_folder_mute(folder, effects)
            }
            TracksCommand::ToggleFolderSolo { folder } => self.play.toggle_folder_solo(folder),
            TracksCommand::SetFrozen { track, on } => self.set_frozen(track, on, effects),
            TracksCommand::EndStandIn { track } => self.play.end_stand_in(track),
            TracksCommand::KeepTemplate { from, name } => {
                self.say(|p| p.keep_template(from, &name, effects));
            }
            TracksCommand::AddTrackFromTemplate { id } => {
                self.say(|p| p.add_track_from(id, effects))
            }
            TracksCommand::PutEffectChain { id, strip } => {
                self.say(|p| p.put_effect_chain(id, strip, effects));
            }
            TracksCommand::DeleteTemplate { id } => self.play.delete_template(id, effects),
        }
        None
    }
}
