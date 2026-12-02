//! 「ノートを加工する」 of the piano roll's right panel: `NotesCommand::ShapeNotes`.

use serde::{Deserialize, Serialize};

/// 「ストラム」's box, in ms.
pub const STRUM_MS_MIN: u16 = 5;
pub const STRUM_MS_MAX: u16 = 200;
/// 「ゆれ」's box, ± ms.
pub const JITTER_MS_MIN: u8 = 1;
pub const JITTER_MS_MAX: u8 = 50;

/// What `NotesCommand::ShapeNotes` does to the notes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum NoteShape {
    /// 「ストラム」 「上から」 / 「下から」: in each chord (starts less than a 64th note after its
    /// first start), the notes start `ms` apart (5..=200), the highest or the lowest first,
    /// through the tempo map at the chord's start; each end stays (a note whose start would
    /// reach its end keeps its length). One step (「ストラム」).
    Strum { ms: u16, from: StrumFrom },
    /// 「ゆれ」 「かける」: each start moves by a whole number of ms from −`ms` to +`ms`
    /// (1..=50), from (`seed`, the note's index) as `NotesCommand::RandomVelocity`'s. Lengths stay.
    /// One step (「タイミングをゆらす」).
    Jitter { ms: u8, seed: u32 },
    /// 「移調」: the keys move by `semitones` together, stopping where the first of them would
    /// leave 0..=127. One step (「移調」).
    Transpose { semitones: i8 },
    /// 「上下を反対に」: each key mirrored around the middle of the lowest and the highest.
    /// One step (「上下を反対にする」).
    Mirror,
    /// 「後ろから」: each start mirrored around the middle of the earliest and the latest
    /// start; lengths stay. One step (「後ろからにする」).
    Reverse,
}

/// 「上から」 or 「下から」 of 「ストラム」.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum StrumFrom {
    /// 「上から」: the highest first.
    Top,
    /// 「下から」: the lowest first.
    Bottom,
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use crate::{Command, NoteShape, NotesCommand, StepName, StrumFrom};

    fn both_ways<T>(v: T, json: Value)
    where
        T: serde::Serialize + serde::de::DeserializeOwned + PartialEq + std::fmt::Debug,
    {
        assert_eq!(serde_json::to_value(&v).unwrap(), json);
        assert_eq!(serde_json::from_value::<T>(json).unwrap(), v);
    }

    #[test]
    fn shaping_notes() {
        let shapes = [
            (
                NoteShape::Strum {
                    ms: 30,
                    from: StrumFrom::Top,
                },
                json!({"kind": "strum", "ms": 30, "from": "top"}),
            ),
            (
                NoteShape::Jitter { ms: 10, seed: 7 },
                json!({"kind": "jitter", "ms": 10, "seed": 7}),
            ),
            (
                NoteShape::Transpose { semitones: -12 },
                json!({"kind": "transpose", "semitones": -12}),
            ),
            (NoteShape::Mirror, json!({"kind": "mirror"})),
            (NoteShape::Reverse, json!({"kind": "reverse"})),
        ];
        for (shape, json) in shapes {
            both_ways(shape, json);
        }
        both_ways(
            Command::Notes(NotesCommand::ShapeNotes {
                take: 6,
                notes: vec![0, 2],
                shape: NoteShape::Strum {
                    ms: 5,
                    from: StrumFrom::Bottom,
                },
            }),
            json!({"type": "shapeNotes", "take": 6, "notes": [0, 2],
                   "shape": {"kind": "strum", "ms": 5, "from": "bottom"}}),
        );
    }

    #[test]
    fn the_step_names() {
        let names = [
            (StepName::Strum, "strum"),
            (StepName::JitterStarts, "jitterStarts"),
            (StepName::Transpose, "transpose"),
            (StepName::MirrorKeys, "mirrorKeys"),
            (StepName::ReverseStarts, "reverseStarts"),
        ];
        for (name, kind) in names {
            assert!(StepName::every_kind().contains(&name), "{kind}");
            both_ways(name, json!({ "kind": kind }));
        }
    }
}
