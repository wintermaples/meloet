//! What the engine has in place of the song's notes, clips, lanes and tempo. Three things
//! put something there: another order of the sections (`sections.rs`), what plays of a
//! proposal (`proposal.rs`) and a cell of the take table (`taketable.rs`). Each keeps its own
//! book of what it told, and tells the engine from the song when that book is empty: so only
//! one of them is heard at a time, and one that starts ends the others here first.

use super::Play;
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
}
