use meloet_protocol::TimelineCommand;

use super::*;

impl Model {
    pub(super) fn timeline_command(
        &mut self,
        command: TimelineCommand,
        can_play: bool,
        effects: &mut Vec<Effect>,
    ) {
        match command {
            TimelineCommand::SetTempo { bpm } => self.say(|p| p.set_tempo(bpm, effects)),
            TimelineCommand::SetMeter { num, den } => self.say(|p| p.set_meter(num, den, effects)),
            TimelineCommand::SetTimelineOpen { open } => self.play.set_timeline_open(open),
            TimelineCommand::AddTempoPoint { tick, bpm } => {
                self.say(|p| p.add_tempo_point(tick, bpm, effects));
            }
            TimelineCommand::MoveTempoPoint { tick, to_tick, bpm } => {
                self.say(|p| p.move_tempo_point(tick, to_tick, bpm, effects));
            }
            TimelineCommand::SetTempoRamp { tick, on } => {
                self.play.set_tempo_ramp(tick, on, effects)
            }
            TimelineCommand::AddMeterChange { bar, num, den } => {
                self.say(|p| p.add_meter_change(bar, num, den, effects));
            }
            TimelineCommand::MoveMeterChange { bar, to_bar } => {
                self.say(|p| p.move_meter_change(bar, to_bar, effects));
            }
            TimelineCommand::SetMeterChange { bar, num, den } => {
                self.say(|p| p.set_meter_change(bar, num, den, effects));
            }
            TimelineCommand::SelectTimeline { target } => self.say(|p| p.select_timeline(target)),
            TimelineCommand::DeleteTimeline { target } => {
                self.play.delete_timeline(target, effects)
            }
            TimelineCommand::AddMarker { name, tick } => {
                self.say(|p| p.add_marker(&name, tick, effects));
            }
            TimelineCommand::OpenMarkerName { id } => self.play.open_marker_name(id),
            TimelineCommand::RenameMarker { id, name } => {
                self.play.rename_marker(id, &name, effects)
            }
            TimelineCommand::CloseMarkerName => self.play.close_marker_name(),
            TimelineCommand::MoveMarker { id, tick } => self.play.move_marker(id, tick, effects),
            TimelineCommand::GoToMarker { id } => self.play.go_to_marker(id, effects),
            TimelineCommand::StepMarker { forward } => self.play.step_marker(forward, effects),
            TimelineCommand::LoopFromMarker { id } => self.play.loop_from_marker(id, effects),
            TimelineCommand::DuplicateSection { marker } => {
                self.say(|p| p.duplicate_section(marker, effects));
            }
            TimelineCommand::DeleteSection { marker } => {
                self.say(|p| p.delete_section(marker, effects));
            }
            TimelineCommand::InsertSpace { marker, bars } => {
                self.say(|p| p.insert_space(marker, bars, effects));
            }
            TimelineCommand::MoveSection {
                marker,
                before,
                copy,
            } => self.say(|p| p.move_section(marker, before, copy, effects)),
            TimelineCommand::ReorderSections { order } => {
                self.say(|p| p.reorder_sections(&order, effects));
            }
            TimelineCommand::SetSectionColor { marker, color } => {
                self.play.set_section_color(marker, color, effects);
            }
            TimelineCommand::JumpToSection { marker } => self.play.jump_to_section(marker, effects),
            TimelineCommand::HearSections { order, from } => {
                self.say(|p| p.hear_sections(&order, from, can_play, effects));
            }
            TimelineCommand::EndHearSections => self.play.end_hear_sections(effects),
            TimelineCommand::AddLyric { tick, text } => self.play.add_lyric(tick, &text, effects),
            TimelineCommand::SetLyric { id, text } => self.play.set_lyric(id, &text, effects),
            TimelineCommand::MoveLyric { id, tick } => self.play.move_lyric(id, tick, effects),
            TimelineCommand::PasteLyrics { tick, text } => {
                self.say(|p| p.paste_lyrics(tick, &text, effects));
            }
            TimelineCommand::AddChord { tick, chord } => self.play.add_chord(tick, chord, effects),
            TimelineCommand::SetChord { id, chord } => self.play.set_chord(id, chord, effects),
            TimelineCommand::MoveChord { id, tick } => self.play.move_chord(id, tick, effects),
            TimelineCommand::AddKeyChange { tick, key } => {
                self.play.add_key_change(tick, key, effects)
            }
            TimelineCommand::SetKeyChange { id, key } => self.play.set_key_change(id, key, effects),
            TimelineCommand::MoveKeyChange { id, tick } => {
                self.play.move_key_change(id, tick, effects)
            }
            TimelineCommand::ReadChords { track } => self.say(|p| p.read_chords(track, effects)),
            TimelineCommand::PlaceProgression {
                take,
                notes,
                chords,
            } => self.say(|p| p.place_progression(take, &notes, &chords, effects)),
            TimelineCommand::SetFollowChords { track, on } => {
                self.play.set_follow_chords(track, on, effects);
            }
        }
    }
}
