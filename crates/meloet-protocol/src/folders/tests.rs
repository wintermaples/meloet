use serde_json::json;

use crate::telemetry::Telemetry;
use crate::{Command, StripRef, TracksCommand};

#[test]
fn the_commands_of_folders_have_these_shapes() {
    let cases = [
        (
            Command::Tracks(TracksCommand::GroupTracks { tracks: vec![3, 5] }),
            json!({"type": "groupTracks", "tracks": [3, 5]}),
        ),
        (
            Command::Tracks(TracksCommand::UngroupFolder { folder: 9 }),
            json!({"type": "ungroupFolder", "folder": 9}),
        ),
        (
            Command::Tracks(TracksCommand::PlaceTrack {
                track: 3,
                to: 1,
                folder: None,
            }),
            json!({"type": "placeTrack", "track": 3, "to": 1, "folder": null}),
        ),
        (
            Command::Tracks(TracksCommand::RenameFolder {
                folder: 9,
                name: "ドラム".into(),
            }),
            json!({"type": "renameFolder", "folder": 9, "name": "ドラム"}),
        ),
        (
            Command::Tracks(TracksCommand::FoldFolder {
                folder: 9,
                folded: true,
            }),
            json!({"type": "foldFolder", "folder": 9, "folded": true}),
        ),
        (
            Command::Tracks(TracksCommand::ToggleFolderMute { folder: 9 }),
            json!({"type": "toggleFolderMute", "folder": 9}),
        ),
        (
            Command::Tracks(TracksCommand::ToggleFolderSolo { folder: 9 }),
            json!({"type": "toggleFolderSolo", "folder": 9}),
        ),
    ];
    for (command, wire) in cases {
        assert_eq!(serde_json::to_value(&command).unwrap(), wire);
        assert_eq!(serde_json::from_value::<Command>(wire).unwrap(), command);
    }
    let strip = StripRef::Folder { id: 9 };
    assert_eq!(
        serde_json::to_value(strip).unwrap(),
        json!({"kind": "folder", "id": 9})
    );
}

#[test]
fn the_folders_meters_come_after_the_mic_meters() {
    let t = Telemetry {
        track_peaks: vec![[0.25, 0.5]],
        folder_peaks: vec![[0.125, 0.0625], [1.5, 0.0]],
        ..Telemetry::default()
    };
    let mut b = Vec::new();
    t.encode_into(&mut b);
    assert_eq!(b.len(), 124 + 8 + 16);
    assert_eq!(b.len(), t.encoded_len());
    assert_eq!(b[90..92], 2u16.to_le_bytes(), "folder count");
    assert_eq!(b[132..136], 0.125f32.to_le_bytes(), "folder 1 left");
    assert_eq!(b[136..140], 0.0625f32.to_le_bytes(), "folder 1 right");
    assert_eq!(b[140..144], 1.5f32.to_le_bytes(), "folder 2 left");
    assert_eq!(Telemetry::decode(&b).unwrap(), t);
    assert!(!t.same_readings(&Telemetry {
        folder_peaks: vec![[0.125, 0.0625], [1.0, 0.0]],
        ..t.clone()
    }));
}
