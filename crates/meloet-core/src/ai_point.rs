//! 「AI に見せる」 (round 14 AI4; docs/architecture.md 27-39): what the person pointed at for
//! their AI app, as it was when they pointed. Core keeps the latest one (`state/ai_point.rs`)
//! and the AI link reads it ([`crate::ai::AiAsk::Pointed`]). Never a step, never saved.

use meloet_model::effects::EffectKind;
use meloet_model::{ClipId, TakeId, TickRange, TrackId};
use meloet_protocol::{HistoryRow, PluginSlotRef};

/// The newest steps a point keeps.
pub const AI_POINT_STEPS: usize = 5;
/// The selected notes a point keeps; `AiPointedNotes::total` counts them all.
pub const AI_POINT_NOTES: usize = 2000;

#[derive(Debug, Clone, PartialEq)]
pub struct AiPointed {
    /// What the person typed; may be empty.
    pub note: String,
    /// The selected track.
    pub track: Option<TrackId>,
    /// The selected clips, in the order of the tracks and then of time.
    pub clips: Vec<AiPointedClip>,
    /// The selected notes of the clip the piano roll shows.
    pub notes: Option<AiPointedNotes>,
    /// What the parameters panel shows: an effect or a plugin, and its chosen row.
    pub params: Option<AiPointedParams>,
    /// The play line, in ticks.
    pub position: u64,
    pub loop_range: Option<TickRange>,
    pub loop_on: bool,
    /// The newest steps done before the point (oldest first), as the history band says them.
    pub steps: Vec<HistoryRow>,
    /// Filled when read: the song changed since (a step made or undone, another one put in).
    pub changed_since: bool,
    /// Filled when read.
    pub seconds_ago: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AiPointedClip {
    pub clip: ClipId,
    pub track: TrackId,
    pub start: u64,
    pub end: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AiPointedNotes {
    pub clip: ClipId,
    /// The take the clip showed.
    pub take: TakeId,
    /// How many were selected; `notes` holds at most [`AI_POINT_NOTES`] of them.
    pub total: usize,
    pub notes: Vec<AiPointedNote>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AiPointedNote {
    /// In `AiPointedNotes::take`.
    pub index: u32,
    /// In the song, in ticks; below 0 for a note before the song's start.
    pub start: i64,
    pub length: u64,
    pub key: u8,
    pub velocity: u8,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AiPointedParams {
    pub slot: PluginSlotRef,
    /// A built-in effect's kind; `None` for a plugin or a sound.
    pub effect: Option<EffectKind>,
    /// The chosen row: a built-in effect's parameter index, a plugin's parameter id.
    pub row: Option<u32>,
    /// The name of a built-in effect's chosen parameter.
    pub param: Option<String>,
}
