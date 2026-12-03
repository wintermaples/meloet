use meloet_protocol::ArrangeCommand;

use super::*;

impl Model {
    pub(super) fn arrange_command(
        &mut self,
        command: ArrangeCommand,
        can_play: bool,
        effects: &mut Vec<Effect>,
    ) {
        match command {
            ArrangeCommand::RepeatClips { clips, count } => {
                if let Some(n) = self.play.repeat_clips(&clips, count, effects) {
                    self.notice = Some(n);
                }
            }
            ArrangeCommand::SelectClip { clip } => {
                let before = self.play.selected_vocal();
                self.play.select_clip(clip);
                self.no_input_if_vocal_selected(before);
            }
            ArrangeCommand::SetTallTrack { track } => {
                let serial = self.play.serial();
                let vocal = |id: u32| {
                    (self.play.song().doc.track(meloet_model::TrackId(id)))
                        .is_some_and(|t| t.kind.is_vocal())
                };
                self.tall_track = track
                    .filter(|&id| vocal(id) && self.tall_track != Some((serial, id)))
                    .map(|id| (serial, id));
            }
            ArrangeCommand::SplitClips => self.split_clips(effects),
            ArrangeCommand::SplitClipAt { clip, tick } => {
                self.say(|p| p.split_clip_at(clip, tick, effects));
            }
            ArrangeCommand::JoinClips { clips } => self.join_clips(&clips, effects),
            ArrangeCommand::RenameClip { clip, name } => {
                self.play.rename_clip(clip, &name, effects)
            }
            ArrangeCommand::CreateClip { track, tick } => {
                if self.play.create_clip(track, tick, effects)
                    && !self.bands.bottom_is_open(BottomBand::PianoRoll)
                {
                    self.toggle_band(Band::PianoRoll);
                }
            }
            ArrangeCommand::OpenPianoRoll { track } => {
                if self.play.open_piano_roll(track)
                    && !self.bands.bottom_is_open(BottomBand::PianoRoll)
                {
                    self.toggle_band(Band::PianoRoll);
                }
            }
            ArrangeCommand::SelectClips { clips, mode } => {
                let before = self.play.selected_vocal();
                self.play.select_clips(clips, mode);
                self.no_input_if_vocal_selected(before);
            }
            ArrangeCommand::SelectAllClips => self.play.select_all_clips(),
            ArrangeCommand::CopyClips { clips } => self.play.copy_clips(&clips),
            ArrangeCommand::CutClips { clips } => self.play.cut_clips(&clips, effects),
            ArrangeCommand::PasteClips { to } => {
                if let Some(n) = self.play.paste_clips(to, effects) {
                    self.notice = Some(n);
                }
            }
            ArrangeCommand::DeleteSelected => self.play.delete_selected(effects),
            ArrangeCommand::StepTake { delta, clip } => {
                self.notice = self.play.step_take_of(clip, delta, effects);
            }
            ArrangeCommand::DeleteTake { clip } => self.play.delete_take(clip, effects),
            ArrangeCommand::DeleteOtherTakes { clip } => {
                self.play.delete_other_takes(clip, effects)
            }
            ArrangeCommand::MoveClips {
                clips,
                ticks,
                tracks,
                copy,
            } => {
                if let Some(n) = self.play.move_clips(&clips, ticks, tracks, copy, effects) {
                    self.notice = Some(n);
                }
            }
            ArrangeCommand::DuplicateClips { clips } => {
                if let Some(n) = self.play.duplicate_clips(&clips, effects) {
                    self.notice = Some(n);
                }
            }
            ArrangeCommand::TrimClip { clip, edge, ticks } => {
                self.play.trim_clip(clip, edge, ticks, effects);
            }
            ArrangeCommand::OpenTakeTable { clip } => self.play.open_take_table(clip),
            ArrangeCommand::CloseTakeTable => {
                self.play.close_take_table(effects);
            }
            ArrangeCommand::HearTakeLine { clip, from, take } => {
                self.play
                    .hear_take_line(clip, from, take, can_play, effects);
            }
        }
    }
}
