//! What the engine has in place of the song's notes, clips, lanes and tempo. Three things
//! put something there: another order of the sections (`sections.rs`), what plays of a
//! proposal (`proposal.rs`) and a cell of the take table (`taketable.rs`). Each keeps its own
//! book of what it told, and tells the engine from the song when that book is empty: so only
//! one of them is heard at a time, and one that starts ends the others here first
//! ([`Play::leave_heard`], called by each of the three before it tells anything). What the
//! engine has of a proposal is told and taken back here too.

use std::sync::Arc;

use meloet_model::Doc;

use super::Play;
use crate::ai::ProposalEnd;
use crate::state::Effect;

/// One of the things heard in place of the song.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum HeardBy {
    Sections,
    Proposal,
    TakeLine,
}

impl Play {
    /// Ends everything heard in place of the song but `keep`, each with its listening, its
    /// position and its loop: the engine has the song again where they told it something
    /// else. The transport is stopped only by another order that ends.
    pub(super) fn leave_heard(&mut self, keep: HeardBy, effects: &mut Vec<Effect>) {
        // Another order first: the position it goes back to is a place of the song.
        if keep != HeardBy::Sections {
            self.end_hear_sections(effects);
        }
        if keep != HeardBy::TakeLine {
            self.end_take_hearing(effects);
        }
        if keep != HeardBy::Proposal {
            self.end_hear_proposal();
            self.sync_heard_proposal(effects);
        }
    }

    /// After every input, before `sync_mix`: the engine has what plays of the proposal
    /// heard in place of the song, or the song again.
    pub fn sync_heard_proposal(&mut self, effects: &mut Vec<Effect>) {
        self.proposal_follows();
        let want = (self.proposal_heard())
            .filter(|h| h.then && !h.as_song)
            .map(|h| h.plays.clone());
        let same = match (&self.proposals.told, &want) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        };
        if same {
            return;
        }
        let song = Arc::new(self.doc().clone());
        let was = self.proposals.told.take().unwrap_or_else(|| song.clone());
        let to = want.clone().unwrap_or(song);
        self.tell_doc(&was, &to, effects);
        self.proposals.told = want;
    }

    /// The song is about to be told to the engine anew by a step (`after_change`): the
    /// engine is first given the song from before the step back, so that the step is told
    /// from what it was made from. (An id the proposal gave out can be given out again by
    /// the step, to something else.)
    pub(super) fn leave_heard_proposal(&mut self, before: &Doc, effects: &mut Vec<Effect>) {
        if let Some(told) = self.proposals.told.take() {
            self.tell_doc(&told, before, effects);
        }
    }

    /// The engine was told the whole song anew (a new stream), or will be (another song).
    pub(super) fn proposal_untold(&mut self) {
        self.proposals.told = None;
        if self.proposal_heard().is_some() {
            self.end_listening();
        }
    }

    /// Whether the engine has something else in place of the song.
    pub(super) fn hears_proposal(&self) -> bool {
        self.proposals.told.is_some()
    }

    /// Another song: its proposals are not of it.
    pub(super) fn proposals_of_another_song(&mut self) {
        self.proposals.told = None;
        self.drop_all_proposals(ProposalEnd::SongChanged);
    }
}
