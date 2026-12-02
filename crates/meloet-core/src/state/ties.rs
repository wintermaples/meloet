//! Keyboard knobs in the model: waiting for a knob to tie, and the values of
//! tied knobs. A value is heard at once, as a drag's (`commit: false`), and is a step once
//! every tied knob has rested for `REST_US`, one step for each knob that moved. The steps
//! wait for each other so that no step comes while a knob still moves: a step ends every
//! preview, and the sound of a knob still turning would go back for a moment.

use meloet_model::ties::{KnobTarget, KnobTie};
use meloet_protocol::{KNOB_REST_MS, KnobTarget as KnobTargetView, StatusMessage};

use super::{Effect, Model};
use crate::play::ties::{KnobMove, target_of, target_view};

/// How long the knobs rest before their values become steps.
pub(super) const REST_US: u64 = KNOB_REST_MS as u64 * 1000;

#[derive(Debug, Default)]
pub(super) struct Knobs {
    /// `KeysCommand::LearnKnob` waits for a knob for this.
    learning: Option<KnobTarget>,
    /// The knobs that moved and are not steps yet, in the order they first moved.
    moved: Vec<Moved>,
    /// When `moved` becomes steps.
    due_us: Option<u64>,
    /// `Play::serial` of the song the knobs moved in: in another song they are no steps.
    serial: u32,
}

#[derive(Debug, Clone, Copy)]
struct Moved {
    tie: KnobTie,
    value: u8,
}

impl Model {
    /// `KeysCommand::LearnKnob`.
    pub(super) fn learn_knob(&mut self, target: KnobTargetView, effects: &mut Vec<Effect>) {
        let target = target_of(target);
        if self.play.busy() || !self.play.has_knob_target(target) {
            return;
        }
        // What a knob changed is in the song before it may be tied to something else.
        self.commit_knobs(effects);
        self.knobs.learning = Some(target);
    }

    /// `KeysCommand::CancelKnobLearn` (Esc).
    pub(super) fn cancel_knob_learn(&mut self) {
        self.knobs.learning = None;
    }

    /// The first knob turned while learning: it is tied, as one step.
    pub(super) fn knob_learned(&mut self, channel: u8, cc: u8, effects: &mut Vec<Effect>) {
        if self.play.busy() {
            return;
        }
        let Some(target) = self.knobs.learning.take() else {
            return;
        };
        self.commit_knobs(effects);
        let tie = KnobTie {
            channel,
            cc,
            target,
        };
        if let Some(tie) = self.play.assign_knob_tie(tie, effects) {
            self.notice = Some(StatusMessage::KnobTied { tie });
        }
    }

    /// A tied knob at `value`: heard at once; a step once the knobs rest.
    pub(super) fn keyboard_knob(
        &mut self,
        channel: u8,
        cc: u8,
        value: u8,
        effects: &mut Vec<Effect>,
    ) {
        let Some(tie) = self.play.knob_tie(channel, cc) else {
            return;
        };
        let at = (self.knobs.moved.iter()).position(|m| (m.tie.channel, m.tie.cc) == (channel, cc));
        // Tied to something else since it last moved: that value is a step first.
        if at.is_some_and(|i| self.knobs.moved[i].tie != tie) {
            self.commit_knobs(effects);
        }
        if self.knobs.serial != self.play.serial() {
            self.knobs.moved.clear();
            self.knobs.serial = self.play.serial();
        }
        let first = match (self.knobs.moved.iter_mut()).find(|m| m.tie == tie) {
            Some(m) => {
                m.value = value;
                false
            }
            None => {
                self.knobs.moved.push(Moved { tie, value });
                true
            }
        };
        self.knobs.due_us = Some(self.now_us.saturating_add(REST_US));
        self.move_knob(tie.target, value, (first, false), effects);
    }

    /// The knobs have rested: their values become steps.
    pub(super) fn knob_due(&mut self, effects: &mut Vec<Effect>) {
        if self.knobs.due_us.is_some_and(|at| at <= self.now_us) {
            self.commit_knobs(effects);
        }
    }

    pub(super) fn knob_wake_us(&self) -> Option<u64> {
        self.knobs.due_us
    }

    /// Each knob that moved, as one step of its kind. Also before undo and redo, so that what
    /// a knob just did is the step they take back.
    pub(super) fn commit_knobs(&mut self, effects: &mut Vec<Effect>) {
        self.knobs.due_us = None;
        let moved = std::mem::take(&mut self.knobs.moved);
        if self.knobs.serial != self.play.serial() {
            return;
        }
        for m in moved {
            self.move_knob(m.tie.target, m.value, (false, true), effects);
        }
    }

    fn move_knob(
        &mut self,
        target: KnobTarget,
        value: u8,
        (first, commit): (bool, bool),
        effects: &mut Vec<Effect>,
    ) {
        match self.play.knob_move(target, value, commit) {
            Some(KnobMove::Command(command)) => {
                self.command(command, effects);
            }
            Some(KnobMove::Plugin {
                place,
                param,
                value,
            }) => (self.play).knob_plugin_param(place, param, value, (first, commit), effects),
            None => {}
        }
    }

    /// The target `KeysCommand::LearnKnob` waits for a knob for, while it may be tied.
    pub(super) fn knob_learning_view(&self) -> Option<KnobTargetView> {
        (self.knobs.learning)
            .filter(|_| !self.play.busy())
            .map(target_view)
    }

    /// For the MIDI thread: whether a knob is wanted for a tie, and the knobs tied now.
    pub fn knob_watch(&self) -> (bool, impl Iterator<Item = (u8, u8)> + '_) {
        let doc = &self.play.song().doc;
        (
            self.knob_learning_view().is_some(),
            doc.knob_ties.iter().map(|t| (t.channel, t.cc)),
        )
    }
}
