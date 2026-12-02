//! A batch: the steps made since a mark become one step, or are taken back
//! (docs/architecture.md 24-16 A). The AI link's batches and the macros use it.

use std::collections::BTreeSet;

use meloet_model::TrackId;
use meloet_model::history::Mark;

use super::history::StepNotes;
use super::{Play, Sel};
use crate::state::Effect;

/// Where the song and its history were when a batch began.
#[derive(Debug)]
pub(crate) struct BatchMark {
    history: Mark,
    sel_redo: Vec<(Sel, Sel)>,
    step_notes: StepNotes,
    loop_on: bool,
    soloed: BTreeSet<TrackId>,
}

impl BatchMark {
    /// Steps done when the batch began.
    pub(crate) fn undo_count(&self) -> u32 {
        self.history.undo_count() as u32
    }
}

impl Play {
    /// The song, and the place in its history: another value once anyone has changed the
    /// song, undone or redone a step, or put another song in its place.
    pub(crate) fn song_place(&self) -> (u32, u64) {
        (self.serial, self.history.version())
    }

    /// What of the session an intent of the screen can change with no step.
    pub(crate) fn session_switches(&self) -> (bool, BTreeSet<TrackId>) {
        let session = &self.song.session;
        (session.loop_on, session.soloed.clone())
    }

    /// A batch begins here. The name field of a marker just made is no part of that
    /// marker's step any more: a rename in the batch is a step of the batch.
    pub(crate) fn mark_batch(&mut self) -> BatchMark {
        self.tl.forget_fresh();
        let (loop_on, soloed) = self.session_switches();
        BatchMark {
            history: self.history.mark(),
            sel_redo: self.sel_redo.clone(),
            step_notes: self.step_notes.clone(),
            loop_on,
            soloed,
        }
    }

    /// Makes one step of the steps made since `mark`, when the song is at `end` still:
    /// its row says how many they were (「まとめて変える（N 個）」), and undoing it brings back
    /// what was selected before the first. Returns how many steps they were (0: none, or not
    /// at `end`).
    pub(crate) fn merge_batch(&mut self, mark: &BatchMark, end: (u32, u64)) -> usize {
        if end != self.song_place() {
            return 0;
        }
        let steps = self.history.merge(&mark.history, end.1);
        if steps < 2 {
            return steps;
        }
        let first = mark.history.undo_count();
        if let Some((_, after)) = self.sel_undo.last().cloned()
            && self.sel_undo.len() == first + steps
        {
            self.sel_undo.truncate(first + 1);
            self.sel_undo[first].1 = after;
        }
        // The same song under another number.
        let now = self.history.version();
        for version in [&mut self.saving, &mut self.saved_too] {
            if *version == Some(end.1) {
                *version = Some(now);
            }
        }
        steps
    }

    /// Takes back every step made since `mark`, and the solo marks and the loop's switch,
    /// when the song is at `end` still and meloet does not record: the engine, the plugins
    /// and the selection hear of it once, as of a jump in the history. The steps are not
    /// kept to redo; the steps that could be redone when the batch began can be again.
    /// Returns whether it was done.
    pub(crate) fn rewind_batch(
        &mut self,
        mark: BatchMark,
        end: (u32, u64),
        effects: &mut Vec<Effect>,
    ) -> bool {
        if end != self.song_place() || self.busy() {
            return false;
        }
        let BatchMark {
            history,
            sel_redo,
            step_notes,
            loop_on,
            soloed,
        } = mark;
        let first = history.undo_count();
        let before = self.doc().clone();
        if !self.history.rewind(&mut self.song.doc, history, end.1) {
            return false;
        }
        self.tl.forget_fresh();
        self.song.doc.name.clone_from(&before.name);
        let session = &mut self.song.session;
        session.loop_on = loop_on;
        session.soloed = soloed;
        if self.sel_undo.len() > first {
            self.after_change(&before, effects);
            let sel = self.sel_undo.drain(first..).next();
            self.sel_redo = sel_redo;
            self.step_notes = step_notes;
            if let Some((sel, _)) = sel {
                self.put_sel(sel, effects);
            }
        }
        self.send_loop(effects);
        self.sync_silent(effects);
        true
    }
}
