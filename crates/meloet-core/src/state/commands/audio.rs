use meloet_protocol::AudioCommand;

use super::*;

impl Model {
    pub(super) fn audio_command(
        &mut self,
        command: AudioCommand,
        can_play: bool,
        effects: &mut Vec<Effect>,
    ) {
        match command {
            AudioCommand::DropAudio {
                drop,
                track,
                tick,
                mode,
            } => self.drop_audio(drop, track, tick, mode, effects),
            AudioCommand::SetClipField { clip, field, value } => {
                if let Some(n) = self.play.set_clip_field(clip, field, value, effects) {
                    self.notice = Some(n);
                }
            }
            AudioCommand::ShiftClipGains { clips, by_db } => {
                (self.play).set_clip_gains(&clips, ClipGains::By(by_db), effects);
            }
            AudioCommand::SetClipGains { clips, db } => {
                (self.play).set_clip_gains(&clips, ClipGains::To(db), effects);
            }
            AudioCommand::SetClipsStretch { clips, change } => {
                self.play.set_clips_stretch(&clips, change, effects);
            }
            AudioCommand::ImportAudio { track } => self.import_audio(track, effects),
            AudioCommand::FindAudio { audio } => self.find_audio(audio, effects),
            AudioCommand::SetClipStretch { clip, change } => {
                self.play.set_clip_stretch(clip, change, effects);
            }
            AudioCommand::FindSourceTempo { clip } => {
                if let Some(n) = self.play.find_source_tempo(clip, effects) {
                    self.notice = Some(n);
                }
            }
            AudioCommand::NormalizeClips { clips } => self.ask_clip_work(&clips, false, effects),
            AudioCommand::ReverseClips { clips } => self.ask_clip_work(&clips, true, effects),
            AudioCommand::BounceToAudio { clips } => self.bounce_clips(&clips, effects),
            AudioCommand::BounceTrack { track } => self.bounce_whole_track(track, effects),
            AudioCommand::CancelBounce => self.cancel_bounce(effects),
            AudioCommand::SetComp { clip, span, pieces } => {
                self.play.set_comp(clip, span, &pieces, effects);
            }
            AudioCommand::ClearComp { clip } => self.play.clear_comp(clip, effects),
            AudioCommand::FixPitch {
                clip,
                take,
                blobs,
                change,
            } => self.play.fix_pitch(clip, take, &blobs, change, effects),
            AudioCommand::SetPitchMethod { clip, method } => {
                self.play.set_pitch_method(clip, method, effects)
            }
            AudioCommand::ShowWarp { on } => self.play.show_warp(on),
            AudioCommand::MoveWarpMarker {
                clip,
                take,
                onset,
                tick,
            } => self.play.move_warp_marker(clip, take, onset, tick, effects),
            AudioCommand::SnapOnsets { clip, take, grid } => {
                self.play.snap_onsets(clip, take, grid, effects)
            }
            AudioCommand::ClearWarp { clip, take } => self.play.clear_warp(clip, take, effects),
            AudioCommand::MoveVoiceBlobs {
                clip,
                take,
                blobs,
                part,
                anchor,
                tick,
            } => (self.play).move_voice_blobs(clip, take, &blobs, part, anchor, tick, effects),
            AudioCommand::SnapVoiceBlobs {
                clip,
                take,
                blobs,
                grid,
            } => (self.play).snap_voice_blobs(clip, take, &blobs, grid, effects),
            AudioCommand::AlignVoiceBlobs { clip, take, blobs } => {
                self.play.align_voice_blobs(clip, take, &blobs, effects)
            }
            AudioCommand::SetVoiceLead { track } => self.play.set_voice_lead(track),
            AudioCommand::AddLevelPoint { clip, tick, db } => {
                self.play.add_level_point(clip, tick, db, effects);
            }
            AudioCommand::MoveLevelPoint {
                clip,
                from,
                tick,
                db,
            } => self.play.move_level_point(clip, from, tick, db, effects),
            AudioCommand::DeleteLevelPoint { clip, tick } => {
                self.play.delete_level_point(clip, tick, effects);
            }
            AudioCommand::ClearLevel { clip } => self.play.clear_level(clip, effects),
            AudioCommand::EvenLevel { clip, ask } => self.even_level(clip, ask, effects),
            AudioCommand::MakeHarmony { clip, take, kind } => {
                self.say(|p| p.make_harmony(clip, take, kind, effects));
            }
            AudioCommand::SetSingGuide { guide } => self.play.set_sing_guide(guide),
            AudioCommand::OpenRetakeList { track } => self.play.open_retake_list(track),
            AudioCommand::CloseRetakeList => self.play.close_retake_list(),
            AudioCommand::RetakeLine { line, record } => {
                self.retake_line(line, record, can_play, effects)
            }
        }
    }
}
