//! 「1 音ずつ」 (step input): while it is on and the song stands still, each key pressed on
//! a keyboard writes a note at the play line, one grid step long, at the velocity played. The
//! keys held together are one chord and one step 「ノートを書く」: the first key makes the step,
//! the next ones amend it. When all are let go, the play line moves one step on.
//!
//! The keys come from where they are played (`Input::StepKey`), not from the engine, so they
//! are the keys pressed even while an arpeggio plays them, and they come with no output too.

use meloet_model::notes::{self, WriteAt};
use meloet_model::{ClipId, EditError, InstrumentGroup, Note, StepKind};
use meloet_protocol::StatusMessage;

use super::{ClipPick, Play, scale_mode};
use crate::state::Effect;

#[derive(Debug, Default)]
pub(super) struct StepInput {
    on: bool,
    /// The song it was turned on in ([`Play::serial`]).
    serial: u32,
    /// The keys pressed while it was on and not let go since, one bit each.
    down: u128,
    chord: Option<Chord>,
}

#[derive(Debug)]
struct Chord {
    start: u64,
    /// Where the play line goes when all are let go.
    end: u64,
    /// The keys written, one bit each.
    keys: u128,
    written: Option<Written>,
}

/// The step a chord made.
#[derive(Debug, Clone, Copy)]
struct Written {
    clip: ClipId,
    clip_made: bool,
    count: usize,
    /// The song and its version just after the step ([`Play::song_place`]).
    place: (u32, u64),
}

impl Play {
    pub fn step_input_on(&self) -> bool {
        self.step.on
    }

    /// `NotesCommand::SetStepInput`. Not a step; taken only while the song stands still.
    pub fn set_step_input(&mut self, on: bool) {
        if on && (self.is_moving() || self.busy()) {
            return;
        }
        self.step = StepInput {
            on,
            serial: self.serial,
            ..StepInput::default()
        };
    }

    /// After every input: it goes off when the song moves, the piano roll closes or another
    /// song comes.
    pub fn step_follow(&mut self, piano_roll_open: bool) {
        if self.step.on && (self.is_moving() || !piano_roll_open || self.step.serial != self.serial)
        {
            self.step = StepInput::default();
        }
    }

    /// The keys were let go without their releases being said (`Effect::AllNotesOff`, a
    /// keyboard gone): the chord ends where it is, and the play line stays.
    pub fn step_keys_lost(&mut self) {
        self.step.down = 0;
        self.step.chord = None;
    }

    /// `NotesCommand::StepPlayLine`: ← and → move the play line to the grid line before or after
    /// it.
    pub fn step_play_line(&mut self, forward: bool, effects: &mut Vec<Effect>) {
        if !self.step.on || self.is_moving() {
            return;
        }
        let map = self.map();
        let grid = self.song.session.roll.grid;
        let line = self.play_line();
        let to = if forward {
            grid.line_after(line, &map)
        } else {
            grid.line_before(line, &map)
        };
        if to != line {
            self.locate(to, effects);
        }
    }

    /// A key pressed (`down`) or let go on a keyboard, as it sounded. Returns the notice to
    /// show.
    pub fn step_key(
        &mut self,
        key: u8,
        velocity: u8,
        down: bool,
        effects: &mut Vec<Effect>,
    ) -> Option<StatusMessage> {
        let bit = 1u128.checked_shl(u32::from(key))?;
        if !self.step.on {
            return None;
        }
        if !down || velocity == 0 {
            if self.step.down & bit != 0 {
                self.step.down &= !bit;
                if self.step.down == 0 {
                    self.chord_let_go(effects);
                }
            }
            return None;
        }
        if self.is_moving() || self.busy() || self.auditioning() {
            return None;
        }
        if self.step.down & bit != 0 {
            return None;
        }
        self.step.down |= bit;
        self.step_write(key, velocity.clamp(1, 127), effects)
    }

    fn step_write(
        &mut self,
        key: u8,
        velocity: u8,
        effects: &mut Vec<Effect>,
    ) -> Option<StatusMessage> {
        let mut chord = match self.step.chord.take() {
            Some(chord) => chord,
            None => {
                let start = self.play_line();
                let end = self.song.session.roll.grid.step_end(start, &self.map());
                Chord {
                    start,
                    end,
                    keys: 0,
                    written: None,
                }
            }
        };
        let said = if chord.keys & (1 << key) != 0 {
            None
        } else {
            self.chord_add(&mut chord, key, velocity, effects)
        };
        self.step.chord = Some(chord);
        said
    }

    fn chord_add(
        &mut self,
        chord: &mut Chord,
        key: u8,
        velocity: u8,
        effects: &mut Vec<Effect>,
    ) -> Option<StatusMessage> {
        let amend = chord.written.filter(|w| w.place == self.song_place());
        let at = match amend {
            Some(w) => WriteAt::Clip(w.clip),
            None => self.step_target()?,
        };
        if let Some(out) = self.step_out_of_scale(at, key) {
            return Some(out);
        }
        let note = Note {
            from: None,
            start: chord.start,
            length: chord.end.saturating_sub(chord.start).max(1),
            key,
            velocity,
            made: meloet_model::Made::New,
        };
        let mut w = match notes::write_notes(self.doc(), at, &[note]) {
            Ok(w) => w,
            Err(EditError::Overlap) => return Some(StatusMessage::NotesNotWritten),
            Err(_) => return None,
        };
        let made = matches!(
            w.edit.step,
            StepKind::WriteNote {
                clip_made: true,
                ..
            }
        );
        match amend {
            Some(before) => {
                let count = before.count + 1;
                w.edit.step = StepKind::WriteNote {
                    clip: before.clip,
                    clip_made: before.clip_made,
                    count,
                };
                let was = self.doc().clone();
                let controls = self.note_sel.controls.clone();
                if !self.history.amend_step(&mut self.song.doc, w.edit) {
                    return None;
                }
                self.after_change(&was, effects);
                chord.keys |= 1 << key;
                let picked = self.chord_indexes(before.clip, chord);
                self.set_selection(picked, controls);
                let sel = self.sel();
                if let Some(last) = self.sel_undo.last_mut() {
                    last.1 = sel;
                }
                chord.written = Some(Written {
                    count,
                    place: self.song_place(),
                    ..before
                });
            }
            None => {
                let pick = matches!(at, WriteAt::Track(_)).then(|| ClipPick::one(w.clip));
                self.apply_selecting(w.edit, Some((w.selected, false)), pick, effects);
                chord.keys = 1 << key;
                chord.written = Some(Written {
                    clip: w.clip,
                    clip_made: made,
                    count: 1,
                    place: self.song_place(),
                });
            }
        }
        None
    }

    /// All keys of the chord are let go: the play line moves one step on, when the chord's
    /// step is the last thing done and the line is still at the chord.
    fn chord_let_go(&mut self, effects: &mut Vec<Effect>) {
        let Some(chord) = self.step.chord.take() else {
            return;
        };
        let ours = chord.written.is_some_and(|w| w.place == self.song_place());
        if ours && !self.is_moving() && self.play_line() == chord.start {
            self.locate(chord.end, effects);
        }
    }

    /// Where a new chord goes: the shown clip, else the play target track, as the write tool
    /// with no clip. Nowhere while the piano roll shows a vocal clip.
    fn step_target(&self) -> Option<WriteAt> {
        if let Some(c) = self.shown() {
            return Some(WriteAt::Clip(c.id));
        }
        if self
            .piano_roll
            .is_some_and(|id| self.doc().clip(id).is_some())
        {
            return None;
        }
        Some(WriteAt::Track(self.song.session.play_target?))
    }

    /// As the write tool: with the scale locked, a key outside it is not written, except on a
    /// drum kit or a plugin that names its keys.
    fn step_out_of_scale(&self, at: WriteAt, key: u8) -> Option<StatusMessage> {
        let scale = self.song.session.roll.scale;
        if !scale.lock || scale.contains(key) {
            return None;
        }
        let track = match at {
            WriteAt::Clip(clip) => self.doc().clip(clip).map(|(t, _)| t),
            WriteAt::Track(track) => self.doc().track(track),
        }?;
        let drums = track.instrument.group() == InstrumentGroup::Drums
            || self.instrument_key_names(track.id).is_some();
        (!drums).then(|| StatusMessage::OutOfScale {
            key,
            root: scale.root(),
            mode: scale_mode(scale.mode),
        })
    }

    /// The indexes of the chord's notes in the clip's shown take.
    fn chord_indexes(&self, clip: ClipId, chord: &Chord) -> Vec<u32> {
        let Some((_, c)) = self.doc().clip(clip) else {
            return Vec::new();
        };
        let take = c.active_take();
        let zero = c.zero(take);
        (take.take.notes.iter().enumerate())
            .filter(|(_, n)| {
                zero + n.start as i64 == chord.start as i64
                    && n.key < 128
                    && chord.keys & (1 << n.key) != 0
            })
            .map(|(i, _)| i as u32)
            .collect()
    }
}

#[cfg(test)]
mod tests;
