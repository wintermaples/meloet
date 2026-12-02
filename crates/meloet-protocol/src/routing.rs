//! Sends and buses (spec 3): up to eight returns (`SendBus` A to H; A and B are
//! always there), each send taken before or after the track's fader, and the output of a
//! track or of a folder's bus chosen between the master and the bus of a folder.

use serde::{Deserialize, Serialize};

use crate::FolderRef;

/// At most this many returns in a song: 「リターンを足す」 is disabled at this count.
pub const MAX_RETURNS: usize = 8;

/// Where the sound of a track or of a folder's bus goes after its fader.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum OutputRef {
    Master,
    /// The bus of the folder `id` (`FolderView::id`).
    Folder {
        id: u32,
    },
}

/// Where a strip goes, as a row of the history band names it: a folder by its name when the
/// step was made.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum OutputName {
    Master,
    Folder { folder: FolderRef },
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::{
        Command, MixerCommand, SPECTRUM_BANDS, SendBus, StatusMessage, StepName, StepWhat,
        StripName, Telemetry, TrackRef,
    };

    #[test]
    fn the_commands_of_sends_and_buses_have_these_shapes() {
        let cases = [
            (
                Command::Mixer(MixerCommand::AddReturn),
                json!({"type": "addReturn"}),
            ),
            (
                Command::Mixer(MixerCommand::RemoveReturn { bus: SendBus::C }),
                json!({"type": "removeReturn", "bus": "c"}),
            ),
            (
                Command::Mixer(MixerCommand::SetSendPre {
                    track: 3,
                    bus: SendBus::H,
                    pre: true,
                }),
                json!({"type": "setSendPre", "track": 3, "bus": "h", "pre": true}),
            ),
            (
                Command::Mixer(MixerCommand::SetTrackOutput {
                    track: 3,
                    to: OutputRef::Folder { id: 9 },
                }),
                json!({"type": "setTrackOutput", "track": 3, "to": {"kind": "folder", "id": 9}}),
            ),
            (
                Command::Mixer(MixerCommand::SetFolderOutput {
                    folder: 9,
                    to: OutputRef::Master,
                }),
                json!({"type": "setFolderOutput", "folder": 9, "to": {"kind": "master"}}),
            ),
        ];
        for (command, wire) in cases {
            assert_eq!(serde_json::to_value(&command).unwrap(), wire);
            assert_eq!(serde_json::from_value::<Command>(wire).unwrap(), command);
        }
    }

    #[test]
    fn the_buses_are_a_to_h() {
        let all = [
            SendBus::A,
            SendBus::B,
            SendBus::C,
            SendBus::D,
            SendBus::E,
            SendBus::F,
            SendBus::G,
            SendBus::H,
        ];
        assert_eq!(all.len(), MAX_RETURNS);
        let wire: Vec<_> = (all.iter())
            .map(|b| serde_json::to_value(b).unwrap())
            .collect();
        assert_eq!(wire, ["a", "b", "c", "d", "e", "f", "g", "h"]);
    }

    #[test]
    fn the_steps_and_the_status_lines_have_these_shapes() {
        for name in [
            StepName::AddReturn,
            StepName::RemoveReturn,
            StepName::SendBeforeFader,
            StepName::SendAfterFader,
            StepName::SetOutput,
        ] {
            assert!(StepName::every_kind().contains(&name));
        }
        assert_eq!(
            serde_json::to_value(StepName::SendBeforeFader).unwrap(),
            json!({"kind": "sendBeforeFader"})
        );
        let track = TrackRef {
            number: 3,
            name: "ベース".into(),
        };
        assert_eq!(
            serde_json::to_value(StepWhat::SendOf {
                track: track.clone(),
                bus: SendBus::C,
            })
            .unwrap(),
            json!({"kind": "sendOf", "track": {"number": 3, "name": "ベース"}, "bus": "c"})
        );
        assert_eq!(
            serde_json::to_value(StepWhat::Output {
                strip: StripName::Track { track },
                to: OutputName::Folder {
                    folder: FolderRef {
                        name: "ドラム".into()
                    }
                },
            })
            .unwrap(),
            json!({
                "kind": "output",
                "strip": {"kind": "track", "track": {"number": 3, "name": "ベース"}},
                "to": {"kind": "folder", "folder": {"name": "ドラム"}},
            })
        );
        assert_eq!(
            serde_json::to_value(StatusMessage::OutputLoop).unwrap(),
            json!({"id": "outputLoop"})
        );
        assert_eq!(
            serde_json::to_value(StatusMessage::TooManyReturns).unwrap(),
            json!({"id": "tooManyReturns"})
        );
    }

    #[test]
    fn the_meters_of_the_returns_after_b_come_after_the_folders() {
        let plain = Telemetry {
            track_peaks: vec![[0.5, 0.25]],
            folder_peaks: vec![[0.125, 0.0625]],
            ..Telemetry::default()
        };
        let mut old = Vec::new();
        plain.encode_into(&mut old);
        // With no return after B the bytes are those of before.
        assert_eq!(old[99], 0);
        let more = Telemetry {
            more_return_peaks: vec![[1.0, 0.5], [0.0, 0.75]],
            reference_spectrum: Some([7; SPECTRUM_BANDS]),
            ..plain.clone()
        };
        let mut bytes = Vec::new();
        more.encode_into(&mut bytes);
        assert_eq!(bytes.len(), more.encoded_len());
        assert_eq!(bytes[99], 2);
        assert_eq!(bytes.len(), old.len() + 16 + 24);
        assert_eq!(Telemetry::decode(&bytes).unwrap(), more);
        assert_eq!(Telemetry::decode(&old).unwrap(), plain);
        assert!(!plain.same_readings(&more));
        // A count that the length does not bear out.
        bytes[99] = 3;
        assert!(Telemetry::decode(&bytes).is_err());
    }
}
