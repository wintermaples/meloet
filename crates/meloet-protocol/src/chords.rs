//! The chord lane (spec 3): chords at ticks and the song's key changes in the
//! arrange's 「コード」 lane (`TimelineView::chords`), the tracks that follow the chords
//! (「コードについて行く」), 「ノートから読む」 and 「進行から並べる」 into the lane. Chords and key
//! changes are named by their ids; one picked is `TimelineRef::Chord` or `KeyChange`, and
//! `TimelineCommand::DeleteTimeline` takes it away.

use serde::{Deserialize, Serialize};

use crate::ScaleMode;

/// The kinds of chord, in the order of the lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum ChordQuality {
    /// 0 4 7.
    Major,
    /// 0 3 7.
    Minor,
    /// 0 4 7 10.
    Seventh,
    /// 0 4 7 11.
    MajorSeventh,
    /// 0 3 7 10.
    MinorSeventh,
    /// 0 5 7.
    Sus4,
    /// 0 2 7.
    Sus2,
    /// 0 3 6.
    Dim,
    /// 0 4 8.
    Aug,
    /// m7(♭5): 0 3 6 10.
    HalfDim,
    /// 0 3 6 9.
    DimSeventh,
    /// 0 4 7 14.
    Add9,
}

impl ChordQuality {
    pub const ALL: [ChordQuality; 12] = [
        ChordQuality::Major,
        ChordQuality::Minor,
        ChordQuality::Seventh,
        ChordQuality::MajorSeventh,
        ChordQuality::MinorSeventh,
        ChordQuality::Sus4,
        ChordQuality::Sus2,
        ChordQuality::Dim,
        ChordQuality::Aug,
        ChordQuality::HalfDim,
        ChordQuality::DimSeventh,
        ChordQuality::Add9,
    ];
}

/// A chord: its root (0..=11 is C..B) and its kind. A root past 11 does nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ChordName {
    pub root: u8,
    pub quality: ChordQuality,
}

/// A key of the song: its root (0..=11 is C..B) and its kind of scale.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct KeyName {
    pub root: u8,
    pub mode: ScaleMode,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ChordView {
    /// Stays with the chord for as long as the song is open. Commands name chords by it.
    pub id: u32,
    /// A tick has one chord at most.
    pub tick: u64,
    /// Where it stops sounding: the next chord's tick, or for the last one the song's end (the
    /// head of the bar where the last clip ends), at least the end of its own bar.
    pub end: u64,
    pub chord: ChordName,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct KeyChangeView {
    pub id: u32,
    /// A tick has one key change at most. The key holds until the next one.
    pub tick: u64,
    pub key: KeyName,
}

/// `TimelineView::chords`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ChordLaneView {
    /// In the order of `tick`.
    pub chords: Vec<ChordView>,
    /// In the order of `tick`.
    pub keys: Vec<KeyChangeView>,
    /// The tracks set to 「コードについて行く」 (`TimelineCommand::SetFollowChords`), in the order of
    /// id; only tracks the song has.
    pub followers: Vec<u32>,
}

/// A chord of `TimelineCommand::PlaceProgression`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ChordAt {
    pub tick: u64,
    pub chord: ChordName,
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;
    use crate::{
        Command, NoteAt, StatusMessage, StepName, StepWhat, TimelineCommand, TimelineRef,
        WorkspaceCommand,
    };

    fn both_ways<T>(v: T, json: Value)
    where
        T: serde::Serialize + serde::de::DeserializeOwned + PartialEq + std::fmt::Debug,
    {
        assert_eq!(serde_json::to_value(&v).unwrap(), json);
        assert_eq!(serde_json::from_value::<T>(json).unwrap(), v);
    }

    const AM7: ChordName = ChordName {
        root: 9,
        quality: ChordQuality::MinorSeventh,
    };
    const G_MAJOR: KeyName = KeyName {
        root: 7,
        mode: ScaleMode::Major,
    };

    #[test]
    fn the_commands() {
        both_ways(
            Command::Timeline(TimelineCommand::AddChord {
                tick: 7680,
                chord: AM7,
            }),
            json!({"type": "addChord", "tick": 7680, "chord": {"root": 9, "quality": "minorSeventh"}}),
        );
        both_ways(
            Command::Timeline(TimelineCommand::SetChord {
                id: 9,
                chord: ChordName {
                    root: 0,
                    quality: ChordQuality::HalfDim,
                },
            }),
            json!({"type": "setChord", "id": 9, "chord": {"root": 0, "quality": "halfDim"}}),
        );
        both_ways(
            Command::Timeline(TimelineCommand::MoveChord { id: 9, tick: 1920 }),
            json!({"type": "moveChord", "id": 9, "tick": 1920}),
        );
        both_ways(
            Command::Timeline(TimelineCommand::AddKeyChange {
                tick: 0,
                key: G_MAJOR,
            }),
            json!({"type": "addKeyChange", "tick": 0, "key": {"root": 7, "mode": "major"}}),
        );
        both_ways(
            Command::Timeline(TimelineCommand::SetKeyChange {
                id: 4,
                key: G_MAJOR,
            }),
            json!({"type": "setKeyChange", "id": 4, "key": {"root": 7, "mode": "major"}}),
        );
        both_ways(
            Command::Timeline(TimelineCommand::MoveKeyChange { id: 4, tick: 7680 }),
            json!({"type": "moveKeyChange", "id": 4, "tick": 7680}),
        );
        both_ways(
            Command::Timeline(TimelineCommand::ReadChords { track: 3 }),
            json!({"type": "readChords", "track": 3}),
        );
        both_ways(
            Command::Timeline(TimelineCommand::PlaceProgression {
                take: Some(12),
                notes: vec![NoteAt {
                    start: 0,
                    length: 7680,
                    key: 53,
                    velocity: 100,
                }],
                chords: vec![ChordAt {
                    tick: 0,
                    chord: ChordName {
                        root: 5,
                        quality: ChordQuality::Major,
                    },
                }],
            }),
            json!({"type": "placeProgression", "take": 12,
                "notes": [{"start": 0, "length": 7680, "key": 53, "velocity": 100}],
                "chords": [{"tick": 0, "chord": {"root": 5, "quality": "major"}}]}),
        );
        both_ways(
            Command::Timeline(TimelineCommand::SetFollowChords { track: 3, on: true }),
            json!({"type": "setFollowChords", "track": 3, "on": true}),
        );
        both_ways(
            Command::Workspace(WorkspaceCommand::SetChordsLane { on: true }),
            json!({"type": "setChordsLane", "on": true}),
        );
        both_ways(
            Command::Timeline(TimelineCommand::DeleteTimeline {
                target: TimelineRef::Chord { id: 9 },
            }),
            json!({"type": "deleteTimeline", "target": {"kind": "chord", "id": 9}}),
        );
        both_ways(
            Command::Timeline(TimelineCommand::DeleteTimeline {
                target: TimelineRef::KeyChange { id: 4 },
            }),
            json!({"type": "deleteTimeline", "target": {"kind": "keyChange", "id": 4}}),
        );
    }

    #[test]
    fn the_view() {
        both_ways(
            ChordLaneView {
                chords: vec![ChordView {
                    id: 9,
                    tick: 0,
                    end: 7680,
                    chord: AM7,
                }],
                keys: vec![KeyChangeView {
                    id: 4,
                    tick: 0,
                    key: G_MAJOR,
                }],
                followers: vec![3],
            },
            json!({
                "chords": [{"id": 9, "tick": 0, "end": 7680, "chord": {"root": 9, "quality": "minorSeventh"}}],
                "keys": [{"id": 4, "tick": 0, "key": {"root": 7, "mode": "major"}}],
                "followers": [3],
            }),
        );
    }

    #[test]
    fn the_steps_and_the_status() {
        both_ways(StepName::WriteChord, json!({"kind": "writeChord"}));
        both_ways(StepName::ReadChords, json!({"kind": "readChords"}));
        both_ways(
            StepName::PlaceProgression,
            json!({"kind": "placeProgression"}),
        );
        both_ways(StepName::FollowChords, json!({"kind": "followChords"}));
        both_ways(
            StepWhat::Chord { chord: AM7 },
            json!({"kind": "chord", "chord": {"root": 9, "quality": "minorSeventh"}}),
        );
        both_ways(
            StepWhat::ChordChange {
                from: AM7,
                to: ChordName {
                    root: 2,
                    quality: ChordQuality::Seventh,
                },
            },
            json!({"kind": "chordChange", "from": {"root": 9, "quality": "minorSeventh"},
                "to": {"root": 2, "quality": "seventh"}}),
        );
        both_ways(
            StepWhat::Key { key: G_MAJOR },
            json!({"kind": "key", "key": {"root": 7, "mode": "major"}}),
        );
        both_ways(
            StepWhat::KeyChange {
                from: G_MAJOR,
                to: KeyName {
                    root: 9,
                    mode: ScaleMode::Minor,
                },
            },
            json!({"kind": "keyChange", "from": {"root": 7, "mode": "major"},
                "to": {"root": 9, "mode": "minor"}}),
        );
        both_ways(
            StepWhat::Chords { count: 4 },
            json!({"kind": "chords", "count": 4}),
        );
        both_ways(StatusMessage::NoChordsRead, json!({"id": "noChordsRead"}));
    }

    #[test]
    fn the_kinds_are_the_models() {
        assert_eq!(
            ChordQuality::ALL.len(),
            meloet_model::ChordQuality::ALL.len()
        );
    }
}
