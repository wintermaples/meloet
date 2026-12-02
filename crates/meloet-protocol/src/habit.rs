//! A quantize that keeps the player's habit (spec 3;
//! docs/architecture.md 27-31).
//!
//! 「クセを残す」 of the quantize panel (`PianoRollView::habit`, `NotesCommand::SetKeepHabit`) makes
//! the next `NotesCommand::Quantize` put right only the one-off part of each note's timing error:
//! a note stays as far from its target as the habit of its cell says. While it is on, Rust
//! sends 「タイミングのクセ」 of the shown clip as a small chart.

use serde::{Deserialize, Serialize};

/// 「クセを残す」 and the chart under it.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct HabitView {
    /// What the next `NotesCommand::Quantize` does.
    pub keep: bool,
    /// The habit of the notes of `ArrangeView::piano_roll_clip`, measured where they were
    /// played, against what the quantize settings aim them at. `None` while `keep` is off,
    /// and when the clip is not a keys clip or has no note.
    pub chart: Option<HabitChartView>,
}

/// One bar of the meter at the clip's head, cut into the cells of the quantize settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct HabitChartView {
    /// Ticks of the bar, of one beat (the metronome's click) and of one cell.
    pub bar: u32,
    pub beat: u32,
    pub step: u32,
    /// How long one tick lasts at the clip's head, in nanoseconds; the screen turns ticks
    /// into milliseconds with it.
    pub tick_nanos: u32,
    /// A cell with fewer notes has no habit of its own.
    pub min_hits: u32,
    /// The cells that have a note, in the order of `at`.
    pub cells: Vec<HabitCellView>,
}

/// A cell of the bar: the notes aimed at the line `at` ticks after the head of their bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct HabitCellView {
    pub at: u32,
    /// How many notes.
    pub hits: u32,
    /// Where they were played from their target, in the middle (the median), in ticks; later
    /// is positive.
    pub middle: i32,
    /// How far from `middle` a note is on average, in ticks.
    pub spread: u32,
    /// How far from its target a quantize leaves a note of this cell: the habit. 0 when the
    /// cell has none (too few notes, or as many early as late).
    pub kept: i32,
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::{Command, NotesCommand};

    fn both_ways<T>(v: T, json: serde_json::Value)
    where
        T: serde::Serialize + serde::de::DeserializeOwned + PartialEq + std::fmt::Debug,
    {
        assert_eq!(serde_json::to_value(&v).unwrap(), json);
        assert_eq!(serde_json::from_value::<T>(json).unwrap(), v);
    }

    #[test]
    fn the_command() {
        both_ways(
            Command::Notes(NotesCommand::SetKeepHabit { keep: true }),
            json!({"type": "setKeepHabit", "keep": true}),
        );
    }

    #[test]
    fn the_view() {
        both_ways(HabitView::default(), json!({"keep": false, "chart": null}));
        both_ways(
            HabitView {
                keep: true,
                chart: Some(HabitChartView {
                    bar: 7680,
                    beat: 1920,
                    step: 960,
                    tick_nanos: 260_417,
                    min_hits: 4,
                    cells: vec![HabitCellView {
                        at: 1920,
                        hits: 8,
                        middle: 58,
                        spread: 12,
                        kept: 58,
                    }],
                }),
            },
            json!({
                "keep": true,
                "chart": {
                    "bar": 7680, "beat": 1920, "step": 960, "tickNanos": 260417, "minHits": 4,
                    "cells": [{"at": 1920, "hits": 8, "middle": 58, "spread": 12, "kept": 58}],
                },
            }),
        );
    }
}
