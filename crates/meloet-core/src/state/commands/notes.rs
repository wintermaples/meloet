use meloet_protocol::NotesCommand;

use super::*;

impl Model {
    pub(super) fn notes_command(
        &mut self,
        command: NotesCommand,
        can_play: bool,
        effects: &mut Vec<Effect>,
    ) {
        match command {
            NotesCommand::PlayPattern { id, track } => {
                let ms = self.audio_view().latency_ms.unwrap_or(0.0);
                let latency_us = (ms * 1000.0) as u64;
                self.play
                    .play_pattern(&id, track, can_play, latency_us, effects);
            }
            NotesCommand::AddPattern { take, id, start } => {
                if let Some(p) = crate::patterns::find(&id) {
                    self.notice = self
                        .play
                        .add_pattern(take, p, start, &self.catalog, effects);
                }
            }
            NotesCommand::SelectNotes { take, notes, mode } => {
                self.play.select_notes(take, notes, mode);
            }
            NotesCommand::SelectAllNotes => self.play.select_all_notes(),
            NotesCommand::ClearNoteSelection => self.play.clear_note_selection(),
            NotesCommand::AddNote {
                take,
                start,
                length,
                key,
                velocity,
            } => {
                let note = Note {
                    from: None,
                    start,
                    length,
                    key,
                    velocity,
                    made: meloet_model::Made::New,
                };
                self.notice = self.play.add_note(take, note, effects);
            }
            NotesCommand::MoveNotes {
                take,
                notes,
                ticks,
                keys,
                copy,
            } => {
                self.notice = self
                    .play
                    .move_notes(take, &notes, ticks, keys, copy, effects);
            }
            NotesCommand::ResizeNotes {
                take,
                notes,
                edge,
                ticks,
            } => {
                self.notice = self.play.resize_notes(take, &notes, edge, ticks, effects);
            }
            NotesCommand::DeleteNotes { take, notes } => {
                self.play.delete_notes(take, &notes, effects)
            }
            NotesCommand::ChangeVelocity { take, notes, delta } => {
                self.play.change_velocity(take, &notes, delta, effects);
            }
            NotesCommand::CopyNotes { take, notes } => self.play.copy_notes(take, &notes),
            NotesCommand::CutNotes { take, notes } => self.play.cut_notes(take, &notes, effects),
            NotesCommand::PasteNotes { at } => self.notice = self.play.paste_notes(at, effects),
            NotesCommand::AddNotes {
                take,
                start,
                length,
                keys,
                velocity,
            } => {
                self.notice = self
                    .play
                    .add_notes(take, (start, length), &keys, velocity, effects);
            }
            NotesCommand::SetGrid { division, triplet } => self.play.set_grid(division, triplet),
            NotesCommand::SetMusicalScale {
                root,
                mode,
                lock,
                highlight,
            } => {
                self.play.set_musical_scale(root, mode, lock, highlight);
            }
            NotesCommand::SetQuantize {
                division,
                triplet,
                strength,
                swing,
                align,
            } => self.play.set_quantize(QuantizeSettings {
                division,
                triplet,
                strength,
                swing,
                align,
            }),
            NotesCommand::Audition { keys, velocity } => {
                if can_play && !keys.is_empty() {
                    self.loading_said = self.play.target_loading();
                }
                self.play.audition(&keys, velocity, can_play, effects);
            }
            NotesCommand::AuditionOff => self.play.audition_off(can_play, effects),
            NotesCommand::Quantize { take, notes } => {
                if let Some(n) = self.play.quantize(take, &notes, effects) {
                    self.notice = Some(n);
                }
            }
            NotesCommand::Unquantize { take, notes } => self.play.unquantize(take, &notes, effects),
            NotesCommand::SetNotesField {
                take,
                notes,
                field,
                value,
            } => self
                .play
                .set_notes_field(take, &notes, field, value, effects),
            NotesCommand::MatchVelocity { take, notes, value } => {
                if let Some(n) = self.play.match_velocity(take, &notes, value, effects) {
                    self.notice = Some(n);
                }
            }
            NotesCommand::MatchLength { take, notes, value } => {
                if let Some(n) = self.play.match_length(take, &notes, value, effects) {
                    self.notice = Some(n);
                }
            }
            NotesCommand::SelectControls { take, points, mode } => {
                self.play.select_controls(take, points, mode);
            }
            NotesCommand::AddControl {
                take,
                tick,
                control,
                value,
            } => self.play.add_control(take, tick, control, value, effects),
            NotesCommand::MoveControls {
                take,
                points,
                ticks,
                value,
            } => self
                .play
                .move_controls(take, &points, ticks, value, effects),
            NotesCommand::DeleteControls { take, points } => {
                self.play.delete_controls(take, &points, effects);
            }
            NotesCommand::ScaleVelocity {
                take,
                notes,
                percent,
            } => {
                if let Some(n) = self.play.scale_velocity(take, &notes, percent, effects) {
                    self.notice = Some(n);
                }
            }
            NotesCommand::RampVelocity {
                take,
                notes,
                from,
                to,
            } => {
                if let Some(n) = self.play.ramp_velocity(take, &notes, from, to, effects) {
                    self.notice = Some(n);
                }
            }
            NotesCommand::RandomVelocity {
                take,
                notes,
                amount,
                seed,
            } => {
                if let Some(n) = self
                    .play
                    .random_velocity(take, &notes, amount, seed, effects)
                {
                    self.notice = Some(n);
                }
            }
            NotesCommand::ShapeNotes { take, notes, shape } => {
                self.play.shape_notes(take, &notes, shape, effects);
            }
            NotesCommand::Legato { take, notes } => {
                if let Some(n) = self.play.legato(take, &notes, effects) {
                    self.notice = Some(n);
                }
            }
            NotesCommand::AddNotesAt { take, notes } => {
                self.notice = self.play.add_notes_at(take, &notes, effects);
            }
            NotesCommand::SetStepInput { on } => self.play.set_step_input(on),
            NotesCommand::StepPlayLine { forward } => self.play.step_play_line(forward, effects),
            NotesCommand::CompareTake { clip, number } => {
                self.play.compare_take(clip, number);
            }
            NotesCommand::TakeFromTake {
                take,
                other,
                mine,
                theirs,
            } => self
                .play
                .take_from_take(take, other, &mine, &theirs, effects),
            NotesCommand::MedianTake { take, numbers } => {
                self.play.median_take(take, &numbers, effects);
            }
            NotesCommand::SetGroove { choice, velocity } => self.play.set_groove(choice, velocity),
            NotesCommand::ExtractGroove { clip } => self.play.extract_groove(clip, effects),
            NotesCommand::DeleteGroove { id } => self.play.delete_groove(id, effects),
            NotesCommand::SetGrooveParent { track } => self.play.set_groove_parent(track, effects),
            NotesCommand::SetKeepHabit { keep } => self.play.set_keep_habit(keep),
            NotesCommand::FixPedal { take, spots } => self.play.fix_pedal(take, &spots, effects),
            NotesCommand::SetEarCopy { on } => self.set_ear_copy(on),
            NotesCommand::SetEarSource { source } => self.set_ear_source(source),
            NotesCommand::SetEarSpeed { percent } => self.set_ear_speed(percent),
            NotesCommand::SetEarFocus { focus } => self.set_ear_focus(focus),
            NotesCommand::PlayEarCopy { on } => self.play_ear_copy(on, can_play),
        }
    }
}
