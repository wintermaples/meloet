//! 「聞きくらべ」, an insert heard in and out in turn at the same loudness
//! (`EffectsCommand::CompareInsert`, `SetCompareIn`, `SetCompareMatch`, `EndCompare`).
//! Listening only: the song, the history and the export never change, and nothing is a step
//! or is saved.

use serde::{Deserialize, Serialize};

use crate::InsertRef;

/// The most the quieter of the two is not brought up to, nor the louder brought down by: a
/// difference past it is shown, and only this much of it is taken away.
pub const COMPARE_MATCH_MOST_DB: f32 = 24.0;

/// Seconds of sound (over the gates of BS.1770, going into the insert and coming out of it)
/// before the two are measured.
pub const COMPARE_MEASURE_S: u32 = 3;

/// The box 「聞きくらべ」 of an insert, while it is open (`WorkspaceView::compare`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct CompareView {
    /// The insert compared, where it is now (it follows `MoveInsert`). The box closes when it
    /// is taken out or replaced, or its strip goes.
    pub insert: InsertRef,
    /// 「入れる」 is heard (`false`: 「切る」). At first what the song has (`InsertView::bypassed`),
    /// and it follows a change of that.
    pub heard_in: bool,
    /// 「音量をそろえる」: the louder of the two is brought down to the other's loudness. On at
    /// first.
    pub matched: bool,
    /// How many dB louder the insert makes the sound (out − in, integrated loudness), to
    /// 0.1 dB; below 0: quieter. `None` until it is measured.
    pub louder_db: Option<f32>,
    /// It is being measured: no number yet, or `louder_db` is from before the insert changed
    /// (its values, its place, what it hears).
    pub measuring: bool,
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::CompareView;
    use crate::{Command, EffectsCommand, InsertRef, StripRef};

    fn both_ways<T>(v: T, json: serde_json::Value)
    where
        T: serde::Serialize + serde::de::DeserializeOwned + PartialEq + std::fmt::Debug,
    {
        assert_eq!(serde_json::to_value(&v).unwrap(), json);
        assert_eq!(serde_json::from_value::<T>(json).unwrap(), v);
    }

    #[test]
    fn the_commands_and_the_box() {
        let insert = InsertRef {
            strip: StripRef::Track { id: 2 },
            slot: 1,
        };
        both_ways(
            Command::Effects(EffectsCommand::CompareInsert { insert }),
            json!({"type": "compareInsert", "insert": {"strip": {"kind": "track", "id": 2}, "slot": 1}}),
        );
        both_ways(
            Command::Effects(EffectsCommand::SetCompareIn { heard_in: false }),
            json!({"type": "setCompareIn", "heardIn": false}),
        );
        both_ways(
            Command::Effects(EffectsCommand::SetCompareMatch { on: true }),
            json!({"type": "setCompareMatch", "on": true}),
        );
        both_ways(
            Command::Effects(EffectsCommand::EndCompare),
            json!({"type": "endCompare"}),
        );
        both_ways(
            CompareView {
                insert,
                heard_in: true,
                matched: true,
                louder_db: Some(1.5),
                measuring: false,
            },
            json!({
                "insert": {"strip": {"kind": "track", "id": 2}, "slot": 1},
                "heardIn": true, "matched": true, "louderDb": 1.5, "measuring": false,
            }),
        );
        both_ways(
            CompareView {
                insert: InsertRef {
                    strip: StripRef::Master,
                    slot: 3,
                },
                heard_in: false,
                matched: false,
                louder_db: None,
                measuring: true,
            },
            json!({
                "insert": {"strip": {"kind": "master"}, "slot": 3},
                "heardIn": false, "matched": false, "louderDb": null, "measuring": true,
            }),
        );
    }
}
