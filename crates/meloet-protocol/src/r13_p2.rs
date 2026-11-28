//! Round 13 P2, 「何の音で下げるか」 (the sidechain of the compressor and the gate).

use serde::{Deserialize, Serialize};

/// A row of the list of 「何の音で下げるか」 (after 「このトラック」, which is always there).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct KeyChoice {
    /// `TrackView::id`; the screen names it by its number and name.
    pub track: u32,
    /// False for a track whose sound comes from the track of the insert (it listens to it,
    /// or to one that does): the row is disabled.
    pub usable: bool,
}
