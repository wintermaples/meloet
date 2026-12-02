//! 「ペダルのにごり取り」 (spec 3; docs/architecture.md 27-34).
//!
//! Rust finds, in the shown take of the piano roll's keys clip, the chord changes where notes
//! of the chord before still ring by the sustain pedal alone (`PianoRollView::pedal`).
//! `NotesCommand::FixPedal` moves the pedal changes of the spots named to the usual form: one step,
//! a new take in place of the shown one.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum PedalSpotKind {
    /// The pedal is let go late after the new chord: the fix moves the change earlier.
    LateRelease,
    /// The pedal is pressed again while fingers still hold the chord before: the fix moves
    /// the press later.
    EarlyRepress,
    /// The pedal stays down over the chord change. Shown only.
    NoChange,
    /// Fingers hold the chord before so long that no move of the pedal helps. Shown only.
    FingerHeld,
}

/// A pedal point as played (`from`) and where the fix puts it (`to`), song ticks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct PedalMoveView {
    pub from: u64,
    pub to: u64,
}

/// One place where the pedal makes the sound muddy.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct PedalSpotView {
    /// Where the new chord is played, a song tick.
    pub at: u64,
    /// Where the notes of `keys` (of `held` when `keys` is empty) stop ringing.
    pub until: u64,
    pub kind: PedalSpotKind,
    /// How clearly muddy: 2 「はっきりにごる所だけ」 shows it too, 1 「ふつう」, 0 only
    /// 「全部」.
    pub grade: u8,
    /// How long after the chord the pedal is let go; 0 unless `LateRelease`.
    pub late_ms: u32,
    /// The longest a note of `keys` (of `held` when `keys` is empty) rings by the pedal
    /// alone.
    pub ring_ms: u32,
    /// The keys of the muddy notes that the fix clears (for `NoChange`: the muddy notes),
    /// from the lowest, each once.
    pub keys: Vec<u8>,
    /// 「ここは指で残っています」: the keys left by fingers, which the fix does not clear.
    pub held: Vec<u8>,
    /// The pedal's release. `None` when the fix leaves it.
    pub release: Option<PedalMoveView>,
    /// The pedal's second press. `None` when the fix leaves it.
    pub repress: Option<PedalMoveView>,
}

/// `PianoRollView::pedal`: the spots of the shown take of `ArrangeView::piano_roll_clip`, in
/// the order of the song. Empty for a vocal clip and for a take with no pedal.
/// `NotesCommand::FixPedal` names them by their index here.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct PedalFixView {
    pub spots: Vec<PedalSpotView>,
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::{Command, NotesCommand, StepName};

    fn both_ways<T>(v: T, json: serde_json::Value)
    where
        T: serde::Serialize + serde::de::DeserializeOwned + PartialEq + std::fmt::Debug,
    {
        assert_eq!(serde_json::to_value(&v).unwrap(), json);
        assert_eq!(serde_json::from_value::<T>(json).unwrap(), v);
    }

    #[test]
    fn the_command_and_the_step() {
        both_ways(
            Command::Notes(NotesCommand::FixPedal {
                take: 40,
                spots: vec![0, 2],
            }),
            json!({"type": "fixPedal", "take": 40, "spots": [0, 2]}),
        );
        both_ways(StepName::FixPedal, json!({"kind": "fixPedal"}));
    }

    #[test]
    fn the_view() {
        both_ways(PedalFixView::default(), json!({"spots": []}));
        both_ways(
            PedalFixView {
                spots: vec![
                    PedalSpotView {
                        at: 30720,
                        until: 31273,
                        kind: PedalSpotKind::LateRelease,
                        grade: 2,
                        late_ms: 180,
                        ring_ms: 180,
                        keys: vec![52, 55, 60],
                        held: vec![],
                        release: Some(PedalMoveView {
                            from: 31273,
                            to: 30781,
                        }),
                        repress: Some(PedalMoveView {
                            from: 31734,
                            to: 31242,
                        }),
                    },
                    PedalSpotView {
                        at: 61440,
                        until: 69120,
                        kind: PedalSpotKind::FingerHeld,
                        grade: 1,
                        late_ms: 0,
                        ring_ms: 120,
                        keys: vec![],
                        held: vec![53],
                        release: None,
                        repress: None,
                    },
                ],
            },
            json!({"spots": [
                {"at": 30720, "until": 31273, "kind": "lateRelease", "grade": 2, "lateMs": 180,
                 "ringMs": 180, "keys": [52, 55, 60], "held": [],
                 "release": {"from": 31273, "to": 30781},
                 "repress": {"from": 31734, "to": 31242}},
                {"at": 61440, "until": 69120, "kind": "fingerHeld", "grade": 1, "lateMs": 0,
                 "ringMs": 120, "keys": [], "held": [53], "release": null, "repress": null},
            ]}),
        );
    }
}
