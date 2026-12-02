//! Several tracks recorded at once. The ● of a keys track can be set by hand
//! (`KeysCommand::ToggleKeysArm`), and a keys track takes one keyboard or all of them
//! (`KeysCommand::SetKeysFrom`).

use serde::{Deserialize, Serialize};

/// At most this many keys tracks have their ● set by hand.
pub const MAX_ARMED_KEYS: u8 = 8;

/// The keyboards of a keys track (`TrackView::keys_in`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct KeysInView {
    /// The ● is lit: R records what the track's keyboard plays to this track.
    pub armed: bool,
    /// The ● was set by hand. While no track of the song has it so, the ● is on the keys
    /// target and moves with it (spec 3, 12-A), and pressing a ● selects its track; while
    /// one has, pressing a ● turns it on or off.
    pub by_hand: bool,
    /// The keyboard the track takes (`KeyboardView::id`); `None`: every keyboard.
    pub from: Option<String>,
    /// What to show for `from`: the keyboard's name, or its id while it is not plugged in.
    pub from_name: Option<String>,
    /// The keyboard of `from` is plugged in now. True when `from` is `None`.
    pub from_ready: bool,
}

/// A keys track other than the one of `TransportView::recording` that is being recorded to
/// (`TransportView::recording_keys`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct KeysRecordingView {
    pub track: u32,
    /// Where the recording starts.
    pub from: u64,
    /// The number the first take of this recording gets on the track.
    pub take: u32,
    /// The clip the take will join, when there is one under the start.
    pub clip: Option<u32>,
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{KeysInView, KeysRecordingView};
    use crate::{Command, KeysCommand, StatusMessage};

    fn both_ways<T>(v: T, json: serde_json::Value)
    where
        T: serde::Serialize + serde::de::DeserializeOwned + PartialEq + std::fmt::Debug,
    {
        assert_eq!(serde_json::to_value(&v).unwrap(), json);
        assert_eq!(serde_json::from_value::<T>(json).unwrap(), v);
    }

    #[test]
    fn the_commands_the_views_and_the_notices() {
        both_ways(
            Command::Keys(KeysCommand::ToggleKeysArm { track: 4 }),
            json!({"type": "toggleKeysArm", "track": 4}),
        );
        both_ways(
            Command::Keys(KeysCommand::SetKeysFrom {
                track: 4,
                keyboard: Some("Keystation 49 MK3:MIDI 1".into()),
            }),
            json!({"type": "setKeysFrom", "track": 4, "keyboard": "Keystation 49 MK3:MIDI 1"}),
        );
        both_ways(
            Command::Keys(KeysCommand::SetKeysFrom {
                track: 4,
                keyboard: None,
            }),
            json!({"type": "setKeysFrom", "track": 4, "keyboard": null}),
        );
        both_ways(
            KeysInView {
                armed: true,
                by_hand: true,
                from: Some("a:b".into()),
                from_name: Some("a".into()),
                from_ready: false,
            },
            json!({
                "armed": true, "byHand": true, "from": "a:b", "fromName": "a",
                "fromReady": false,
            }),
        );
        both_ways(
            KeysRecordingView {
                track: 3,
                from: 7680,
                take: 2,
                clip: None,
            },
            json!({"track": 3, "from": 7680, "take": 2, "clip": null}),
        );
        both_ways(
            StatusMessage::TooManyArmedKeys { max: 8 },
            json!({"id": "tooManyArmedKeys", "max": 8}),
        );
        both_ways(
            StatusMessage::RecordingTracks { count: 3 },
            json!({"id": "recordingTracks", "count": 3}),
        );
    }
}
