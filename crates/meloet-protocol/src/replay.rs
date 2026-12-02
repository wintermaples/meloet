//! 「弾き直し」: replaying replaces only what was replayed (docs/architecture.md 27-30).
//!
//! With 「弾き直し」 on (`TransportCommand::SetReplay`, next to 「重ねる」), a recording on a keys
//! clip goes into its shown take in place of the old notes it replays
//! (`meloet_model::record::replay`). `TransportCommand::ReplayPlayed` does the same with what was
//! played without recording. The notes that go are said ahead: `PianoRollView::replay` for
//! what was played, `ServerMessage::ReplayGoing` for the recording going on.

use serde::{Deserialize, Serialize};

/// `TransportView::replay`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ReplayModeView {
    /// 「弾き直し」 (`TransportCommand::SetReplay`). Never on together with
    /// `TransportView::overdub`.
    pub on: bool,
    /// 「さっきのを、弾き直しとして入れる」 can be pressed (`TransportCommand::ReplayPlayed`):
    /// something was played along with the song on the keys target track. Changes only
    /// when that turns, not with every key.
    pub can_put_played: bool,
}

/// A note at song positions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ReplayNote {
    pub start: u64,
    pub length: u64,
    pub key: u8,
    pub velocity: u8,
}

/// `PianoRollView::replay`: what `TransportCommand::ReplayPlayed` would do to the shown take
/// (`PianoRollView::take`) now. There only once the playing is over (the song stopped, or
/// the keys went to something else), so it does not move under the eyes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ReplayView {
    /// Indexes in the shown take of the notes that would go, in order. A note that would
    /// only get shorter is among them, with its shorter self in `comes`.
    pub goes: Vec<u32>,
    /// The notes that would come, in order of start.
    pub comes: Vec<ReplayNote>,
}

/// `ServerMessage::ReplayGoing`: while recording with 「弾き直し」, the notes of the take
/// the piano roll shows that the keys played so far in this pass replace. Sent when the set
/// changes; the last one for a recording counts, and none is held past its end.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ReplayGoing {
    /// `RecordingView::id`.
    pub recording: u32,
    /// The take the indexes are of; for another shown take they mean nothing.
    pub take: u32,
    /// Indexes of the notes that go, in order.
    pub notes: Vec<u32>,
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::{Command, ServerMessage, StepName, TransportCommand};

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
            Command::Transport(TransportCommand::SetReplay { on: true }),
            json!({"type": "setReplay", "on": true}),
        );
        both_ways(
            Command::Transport(TransportCommand::ReplayPlayed),
            json!({"type": "replayPlayed"}),
        );
    }

    #[test]
    fn the_views() {
        both_ways(
            ReplayModeView {
                on: true,
                can_put_played: false,
            },
            json!({"on": true, "canPutPlayed": false}),
        );
        both_ways(
            ReplayView {
                goes: vec![2, 5],
                comes: vec![ReplayNote {
                    start: 7680,
                    length: 480,
                    key: 64,
                    velocity: 90,
                }],
            },
            json!({"goes": [2, 5],
                   "comes": [{"start": 7680, "length": 480, "key": 64, "velocity": 90}]}),
        );
    }

    #[test]
    fn the_message_and_the_step_name() {
        both_ways(
            ServerMessage::ReplayGoing(ReplayGoing {
                recording: 3,
                take: 41,
                notes: vec![4, 5],
            }),
            json!({"kind": "replayGoing", "recording": 3, "take": 41, "notes": [4, 5]}),
        );
        both_ways(StepName::Replay, json!({"kind": "replay"}));
        assert!(StepName::every_kind().contains(&StepName::Replay));
    }
}
