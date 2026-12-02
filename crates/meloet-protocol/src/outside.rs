//! 「外の機械」, a keys track whose sound is an outside device. Its notes,
//! controllers and bend go to a port of the PC's MIDI (`SoundView::Outside`, chosen on the
//! shelf as `SoundRef::Outside`), early by its 「早めに出す」 (`KeysCommand::SetOutside`, one step
//! 「外の機械の設定を変える」). The MIDI clock goes to a port of the PC's choosing
//! (`KeysCommand::SetMidiClock`, a setting of this PC, not a step). 「外の音を録る準備」
//! (`KeysCommand::PrepareOutsideRecording`) puts a vocal track with its ● lit under the track, so
//! that R records the device's sound coming back (the first of two steps; R is the second).

use serde::{Deserialize, Serialize};

/// The most 「早めに出す」 can be, in ms.
pub const OUTSIDE_EARLY_MAX_MS: u16 = 500;

/// A port of the PC's MIDI meloet can send to (`AudioView::midi_outs`), in the order the PC
/// lists them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct OutPortView {
    /// Names the port in commands; the same when the device is plugged in again.
    pub id: String,
    /// The device's name (「reface DX」).
    pub name: String,
    /// The port's own name, shown thin after the name when a device has more than one.
    pub port_name: String,
}

/// The outside device of a track as the song has it (`SoundView::Outside`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct OutsideView {
    /// `OutPortView::id`.
    pub port: String,
    /// The device's name: the port's now, or the one it had when chosen while it is not here.
    pub name: String,
    /// 0..=15, shown 1..=16.
    pub channel: u8,
    /// 「早めに出す」, 0..=`OUTSIDE_EARLY_MAX_MS`.
    pub early_ms: u16,
    /// The port is there now. When not, the song keeps the choice and nothing is sent: the
    /// name is shown with 「（つながっていません）」.
    pub connected: bool,
}

/// Where the MIDI clock goes (`AudioView::midi_clock`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct MidiClockView {
    pub port: String,
    pub name: String,
    pub connected: bool,
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::{
        AudioView, Command, FreezeBlocked, KeysCommand, SoundName, SoundRef, SoundView,
        StatusMessage, StepName, TrackRef,
    };

    fn both_ways<T>(value: T, json: serde_json::Value)
    where
        T: Serialize + for<'de> Deserialize<'de> + PartialEq + std::fmt::Debug,
    {
        assert_eq!(serde_json::to_value(&value).unwrap(), json);
        assert_eq!(serde_json::from_value::<T>(json).unwrap(), value);
    }

    #[test]
    fn the_views() {
        both_ways(
            OutPortView {
                id: "reface DX:reface DX MIDI 1".into(),
                name: "reface DX".into(),
                port_name: "reface DX MIDI 1".into(),
            },
            json!({"id": "reface DX:reface DX MIDI 1", "name": "reface DX",
                   "portName": "reface DX MIDI 1"}),
        );
        both_ways(
            SoundView::Outside(OutsideView {
                port: "reface DX:reface DX MIDI 1".into(),
                name: "reface DX".into(),
                channel: 0,
                early_ms: 12,
                connected: false,
            }),
            json!({"kind": "outside", "port": "reface DX:reface DX MIDI 1",
                   "name": "reface DX", "channel": 0, "earlyMs": 12, "connected": false}),
        );
        both_ways(
            SoundRef::Outside {
                port: "reface DX:reface DX MIDI 1".into(),
            },
            json!({"kind": "outside", "port": "reface DX:reface DX MIDI 1"}),
        );
        both_ways(
            SoundName::Outside {
                name: "reface DX".into(),
            },
            json!({"kind": "outside", "name": "reface DX"}),
        );
        both_ways(
            MidiClockView {
                port: "TR-8S:TR-8S MIDI 1".into(),
                name: "TR-8S".into(),
                connected: true,
            },
            json!({"port": "TR-8S:TR-8S MIDI 1", "name": "TR-8S", "connected": true}),
        );
        both_ways(FreezeBlocked::Outside, json!("outside"));
        let _: fn(&AudioView) -> (&Vec<OutPortView>, &Option<MidiClockView>) =
            |a| (&a.midi_outs, &a.midi_clock);
    }

    #[test]
    fn the_commands() {
        both_ways(
            Command::Keys(KeysCommand::SetOutside {
                track: 3,
                channel: 9,
                early_ms: 15,
            }),
            json!({"type": "setOutside", "track": 3, "channel": 9, "earlyMs": 15}),
        );
        both_ways(
            Command::Keys(KeysCommand::SetMidiClock {
                port: Some("TR-8S:TR-8S MIDI 1".into()),
            }),
            json!({"type": "setMidiClock", "port": "TR-8S:TR-8S MIDI 1"}),
        );
        both_ways(
            Command::Keys(KeysCommand::SetMidiClock { port: None }),
            json!({"type": "setMidiClock", "port": null}),
        );
        both_ways(
            Command::Keys(KeysCommand::PrepareOutsideRecording { track: 3 }),
            json!({"type": "prepareOutsideRecording", "track": 3}),
        );
    }

    #[test]
    fn the_limit_is_the_models() {
        assert_eq!(OUTSIDE_EARLY_MAX_MS, meloet_model::OUTSIDE_EARLY_MAX_MS);
    }

    /// Writes `ui/src/bridge/generated/r14x2.ts`.
    #[test]
    fn export_outside_numbers() {
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../ui/src/bridge/generated");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("r14x2.ts"),
            format!(
                "// Written by `cargo test -p meloet-protocol`. Do not edit this file manually.\n\n\
                 /** The most 「早めに出す」 of an outside device can be, in ms. */\n\
                 export const OUTSIDE_EARLY_MAX_MS = {OUTSIDE_EARLY_MAX_MS};\n",
            ),
        )
        .unwrap();
    }

    #[test]
    fn the_status_and_the_step_name() {
        both_ways(
            StatusMessage::OutsideRecordingReady {
                track: TrackRef {
                    number: 4,
                    name: "reface DX の音".into(),
                },
            },
            json!({"id": "outsideRecordingReady",
                   "track": {"number": 4, "name": "reface DX の音"}}),
        );
        both_ways(StepName::SetOutside, json!({"kind": "setOutside"}));
        assert!(StepName::every_kind().contains(&StepName::SetOutside));
    }
}
