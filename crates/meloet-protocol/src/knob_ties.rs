//! Keyboard knobs (spec 3): a control change of a
//! keyboard, by its channel and number, tied to a fader, a pan, a send or a parameter.
//!
//! 「鍵盤のつまみで動かす」 sends `KeysCommand::LearnKnob`; the first control change that comes is
//! tied to the target (one step, 「つまみを割り当てる」). Moving a tied knob moves the value
//! at once, as a drag does (`commit: false`), and 300 ms after it stops the value is one step
//! of its kind (「音量を変える」, 「パラメータを変える」 …), as `commit: true`. What a lane does
//! meanwhile is the mixer's drag rule (docs/architecture.md 21-11). A tied control change
//! never reaches the instrument, a recording or the screen's key events.

use serde::{Deserialize, Serialize};

use crate::{LaneName, SendBus, StripName, StripRef};

/// MIDI channels, 0..`KNOB_CHANNELS` (shown as 1..=16).
pub const KNOB_CHANNELS: u8 = 16;
/// The highest control change number a knob can be: 120..=127 are channel mode messages.
pub const KNOB_CC_MAX: u8 = 119;
/// How long a knob rests before its value becomes a step.
pub const KNOB_REST_MS: u32 = 300;

/// What a keyboard knob moves, by ids.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum KnobTarget {
    /// The fader of a track, a return or the master.
    Gain {
        strip: StripRef,
    },
    Pan {
        strip: StripRef,
    },
    /// A send knob of a track (`TrackView::id`).
    Send {
        track: u32,
        bus: SendBus,
    },
    /// A parameter of what sits in an insert slot of `strip`. `insert` is `InsertView::id`,
    /// not the slot. `param`: the place in the effect's table for an effect that comes with
    /// meloet, `ParamRow::id` for a plugin.
    Insert {
        strip: StripRef,
        insert: u32,
        param: u32,
    },
    /// A parameter of the plugin that is the track's instrument (`ParamRow::id`), or a knob
    /// of a sound that comes with meloet (its place in `SoundKnob::ALL`), as
    /// `AutoTarget::Instrument`.
    Instrument {
        track: u32,
        param: u32,
    },
}

/// A tie as it is named: 「CC 21 → 2 歌 の音量」. In the list, the status line and the history
/// band.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct KnobTieName {
    /// 0..`KNOB_CHANNELS`.
    pub channel: u8,
    pub cc: u8,
    /// The strip of the target: the track of a send or of an instrument's parameter.
    pub strip: StripName,
    pub what: LaneName,
}

/// A tie of the song (`SongView::knob_ties`), in the order they were made.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct KnobTieView {
    pub name: KnobTieName,
    pub target: KnobTarget,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Command, KeysCommand, StatusMessage, StepName, StepWhat, TrackRef};
    use serde_json::json;

    #[test]
    fn a_target_is_named_by_ids() {
        let target = KnobTarget::Insert {
            strip: StripRef::Track { id: 2 },
            insert: 7,
            param: 1,
        };
        assert_eq!(
            serde_json::to_value(target).unwrap(),
            json!({"kind": "insert", "strip": {"kind": "track", "id": 2}, "insert": 7, "param": 1})
        );
        let learn = Command::Keys(KeysCommand::LearnKnob {
            target: KnobTarget::Gain {
                strip: StripRef::Master,
            },
        });
        let text = r#"{"type":"learnKnob","target":{"kind":"gain","strip":{"kind":"master"}}}"#;
        assert_eq!(serde_json::from_str::<Command>(text).unwrap(), learn);
        assert_eq!(
            serde_json::from_str::<Command>(r#"{"type":"cancelKnobLearn"}"#).unwrap(),
            Command::Keys(KeysCommand::CancelKnobLearn)
        );
        assert_eq!(
            serde_json::from_str::<Command>(r#"{"type":"removeKnobTie","channel":0,"cc":21}"#)
                .unwrap(),
            Command::Keys(KeysCommand::RemoveKnobTie { channel: 0, cc: 21 })
        );
    }

    #[test]
    fn a_tie_is_named_for_the_list_the_status_line_and_the_history() {
        let name = KnobTieName {
            channel: 0,
            cc: 21,
            strip: StripName::Track {
                track: TrackRef {
                    number: 2,
                    name: "歌".into(),
                },
            },
            what: LaneName::Volume,
        };
        assert_eq!(
            serde_json::to_value(&name).unwrap(),
            json!({"channel": 0, "cc": 21,
                "strip": {"kind": "track", "track": {"number": 2, "name": "歌"}},
                "what": {"kind": "volume"}})
        );
        assert_eq!(
            serde_json::to_value(StatusMessage::KnobTied { tie: name.clone() }).unwrap()["id"],
            "knobTied"
        );
        assert_eq!(
            serde_json::to_value(StatusMessage::KnobLearning).unwrap(),
            json!({"id": "knobLearning"})
        );
        assert_eq!(
            serde_json::to_value(StepWhat::Knob { tie: name }).unwrap()["kind"],
            "knob"
        );
        let every = StepName::every_kind();
        assert!(every.contains(&StepName::AssignKnob) && every.contains(&StepName::RemoveKnob));
    }
}
