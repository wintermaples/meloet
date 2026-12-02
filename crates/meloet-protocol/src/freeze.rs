//! 「フリーズ」, the ❄ of a keys track (`TracksCommand::SetFrozen`, `EndStandIn`;
//! `TrackView::freeze`). A frozen track sounds from its baked sound (what it gave through
//! its instrument and its inserts) with its plugins stopped; the fader, the pan, the sends
//! and the output stay live. The same baked sound stands in by itself for a track that is
//! not frozen while the PC cannot keep up or a plugin of the track has stopped: that is
//! listening only (no step, nothing saved).

use serde::{Deserialize, Serialize};

/// What the ❄ of a keys track shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum FreezeState {
    /// Not frozen: its instrument and its inserts sound.
    Off,
    /// Frozen, and its baked sound is not there yet (being made, or made anew after the
    /// tempo changed): its instrument and its inserts still sound.
    Preparing,
    /// Frozen: the baked sound is what sounds, and its plugins are stopped.
    Frozen,
    /// Not frozen: the baked sound stands in by itself, the plugins stay
    /// (`FreezeView::stand_in` says why). `TracksCommand::EndStandIn` brings them back.
    StandIn,
}

/// Why a baked sound stands in for a track that is not frozen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum StandInWhy {
    /// The sound broke up: the PC could not keep up.
    Overload,
    /// A plugin of the track stopped, or is still being loaded.
    PluginDown,
    /// A plugin of the track is not on this PC: the baked sound that came with the song
    /// sounds in its place.
    PluginMissing,
}

/// Why the ❄ of a track cannot be set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum FreezeBlocked {
    /// The track has no clip.
    Nothing,
    /// One of its inserts listens to another track (「何の音で下げるか」).
    Keyed,
    /// Its sound is an outside device: meloet has none of it to bake.
    Outside,
}

/// The ❄ of a keys track (`TrackView::freeze`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct FreezeView {
    pub state: FreezeState,
    /// 0..=99 while the baked sound of this track is being made now; `None` otherwise.
    pub percent: Option<u8>,
    /// With `FreezeState::StandIn`.
    pub stand_in: Option<StandInWhy>,
    /// With `FreezeState::Off`: the ❄ is shown disabled.
    pub blocked: Option<FreezeBlocked>,
    /// Not frozen, and the baked sound the song has for the track came in a pack and is the
    /// track's sound as it is: the ❄ freezes the track with it, without asking the plugins
    /// (「入っていた音で鳴らす」).
    #[serde(default)]
    pub packed: bool,
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::{Command, StatusMessage, StepName, TrackRef, TracksCommand};

    fn both_ways<T>(v: T, json: serde_json::Value)
    where
        T: serde::Serialize + serde::de::DeserializeOwned + PartialEq + std::fmt::Debug,
    {
        assert_eq!(serde_json::to_value(&v).unwrap(), json);
        assert_eq!(serde_json::from_value::<T>(json).unwrap(), v);
    }

    #[test]
    fn the_commands_the_view_and_the_messages() {
        both_ways(
            Command::Tracks(TracksCommand::SetFrozen { track: 3, on: true }),
            json!({"type": "setFrozen", "track": 3, "on": true}),
        );
        both_ways(
            Command::Tracks(TracksCommand::EndStandIn { track: 3 }),
            json!({"type": "endStandIn", "track": 3}),
        );
        both_ways(
            FreezeView {
                state: FreezeState::Preparing,
                percent: Some(40),
                stand_in: None,
                blocked: None,
                packed: false,
            },
            json!({"state": "preparing", "percent": 40, "standIn": null, "blocked": null, "packed": false}),
        );
        both_ways(
            FreezeView {
                state: FreezeState::StandIn,
                percent: None,
                stand_in: Some(StandInWhy::PluginDown),
                blocked: None,
                packed: false,
            },
            json!({"state": "standIn", "percent": null, "standIn": "pluginDown", "blocked": null, "packed": false}),
        );
        both_ways(FreezeBlocked::Keyed, json!("keyed"));
        let track = TrackRef {
            number: 2,
            name: "ベース".to_owned(),
        };
        both_ways(
            StatusMessage::FrozenTrack {
                track: track.clone(),
            },
            json!({"id": "frozenTrack", "track": {"number": 2, "name": "ベース"}}),
        );
        both_ways(
            StatusMessage::FreezeFailed { track },
            json!({"id": "freezeFailed", "track": {"number": 2, "name": "ベース"}}),
        );
        both_ways(
            StatusMessage::FreezeBlocked {
                why: FreezeBlocked::Nothing,
            },
            json!({"id": "freezeBlocked", "why": "nothing"}),
        );
        both_ways(
            StatusMessage::FrozenLost { count: 2 },
            json!({"id": "frozenLost", "count": 2}),
        );
        both_ways(
            StatusMessage::StoodIn {
                count: 3,
                why: StandInWhy::Overload,
            },
            json!({"id": "stoodIn", "count": 3, "why": "overload"}),
        );
    }

    #[test]
    fn the_step_names() {
        for name in [StepName::Freeze, StepName::Unfreeze] {
            assert!(StepName::every_kind().contains(&name));
        }
        assert_eq!(
            serde_json::to_value(StepName::Unfreeze).unwrap(),
            json!({"kind": "unfreeze"})
        );
    }
}
