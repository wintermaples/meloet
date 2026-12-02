//! Keys takes compared note by note (docs/architecture.md 27-22).
//!
//! The piano roll shows a keys clip's take against another take of the same clip
//! (`NotesCommand::CompareTake`, not a step, not saved): Rust pairs the notes
//! (`meloet_model::notes::keycomp`) and says here which differ. 「こちらをもらう」
//! (`NotesCommand::TakeFromTake`) and 「真ん中をとる」 (`NotesCommand::MedianTake`) are one step each.

use serde::{Deserialize, Serialize};

/// A note both takes have that differs. `mine` is its index in the shown take's notes,
/// `theirs` in the other take's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct TakePairView {
    pub mine: u32,
    pub theirs: u32,
    /// 「位置がずれた音」: the starts are a 64th note or more apart.
    pub moved: bool,
    /// 「強さが違う音」: the velocities are 16 or more apart.
    pub velocity: bool,
}

/// `PianoRollView::compare`: the take the shown take (`PianoRollView::take`) is compared
/// with, and the notes that differ. Only notes that start inside the clip count. Notes the
/// two takes share that do not differ are not listed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct TakeCompareView {
    /// The other take: fetch its notes with `take_notes`.
    pub other: u32,
    /// "テイク 4": its number in the clip, from 1.
    pub number: u32,
    /// The other take's tick 0 is at `clip.start + offset` in the song.
    pub offset: i64,
    /// Indexes in the shown take of the notes only it has, in order.
    pub only_mine: Vec<u32>,
    /// Indexes in the other take of the notes only it has, in order.
    pub only_theirs: Vec<u32>,
    /// The pairs with `moved` or `velocity`, in order of `mine`.
    pub changed: Vec<TakePairView>,
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::{Command, NotesCommand, StepName};

    fn both_ways<T>(v: T, json: serde_json::Value)
    where
        T: Serialize + serde::de::DeserializeOwned + PartialEq + std::fmt::Debug,
    {
        assert_eq!(serde_json::to_value(&v).unwrap(), json);
        assert_eq!(serde_json::from_value::<T>(json).unwrap(), v);
    }

    #[test]
    fn the_commands() {
        both_ways(
            Command::Notes(NotesCommand::CompareTake {
                clip: 31,
                number: Some(4),
            }),
            json!({"type": "compareTake", "clip": 31, "number": 4}),
        );
        both_ways(
            Command::Notes(NotesCommand::CompareTake {
                clip: 31,
                number: None,
            }),
            json!({"type": "compareTake", "clip": 31, "number": null}),
        );
        both_ways(
            Command::Notes(NotesCommand::TakeFromTake {
                take: 40,
                other: 44,
                mine: vec![1, 2],
                theirs: vec![7],
            }),
            json!({"type": "takeFromTake", "take": 40, "other": 44, "mine": [1, 2], "theirs": [7]}),
        );
        both_ways(
            Command::Notes(NotesCommand::MedianTake {
                take: 40,
                numbers: vec![1, 2, 4],
            }),
            json!({"type": "medianTake", "take": 40, "numbers": [1, 2, 4]}),
        );
    }

    #[test]
    fn the_view() {
        both_ways(
            TakeCompareView {
                other: 44,
                number: 4,
                offset: -120,
                only_mine: vec![3],
                only_theirs: vec![5, 6],
                changed: vec![TakePairView {
                    mine: 1,
                    theirs: 1,
                    moved: true,
                    velocity: false,
                }],
            },
            json!({
                "other": 44, "number": 4, "offset": -120,
                "onlyMine": [3], "onlyTheirs": [5, 6],
                "changed": [{"mine": 1, "theirs": 1, "moved": true, "velocity": false}],
            }),
        );
    }

    #[test]
    fn the_step_names() {
        both_ways(StepName::TakeFromTake, json!({"kind": "takeFromTake"}));
        both_ways(StepName::MedianTake, json!({"kind": "medianTake"}));
        let all = StepName::every_kind();
        assert!(all.contains(&StepName::TakeFromTake) && all.contains(&StepName::MedianTake));
    }
}
