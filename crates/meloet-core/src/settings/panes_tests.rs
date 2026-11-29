//! The sizes chosen by dragging borders (user:2026-11-29) in settings.json.

use super::*;
use crate::layout::PaneSizes;

#[test]
fn chosen_sizes_read_back_and_are_left_out_when_there_are_none() {
    let dir = temp_dir("panes");
    let file = || {
        let text = std::fs::read_to_string(dir.join("settings.json")).unwrap();
        serde_json::from_str::<serde_json::Value>(&text).unwrap()
    };
    save(&dir, &Settings::default()).unwrap();
    assert_eq!(file().get("pane_sizes"), None);

    let settings = Settings {
        panes: PaneSizes {
            piano_roll: Some(400.0),
            right: Some(480.5),
            ..PaneSizes::default()
        },
        ..Settings::default()
    };
    save(&dir, &settings).unwrap();
    assert_eq!(
        file()["pane_sizes"],
        serde_json::json!({"piano_roll": 400.0, "right": 480.5})
    );
    assert_eq!(load(&dir), settings);
}

/// An older file has none; a broken one keeps the other fields; numbers no drag gives go.
#[test]
fn files_without_or_with_broken_sizes_read() {
    let dir = temp_dir("panes-old");
    let write = |rest: &str| {
        std::fs::write(
            dir.join("settings.json"),
            format!(r#"{{"version":1,"output":null,"scale":125{rest}}}"#),
        )
        .unwrap();
    };
    write("");
    assert_eq!(load(&dir).panes, PaneSizes::default());
    write(r#","pane_sizes":"tall""#);
    let read = load(&dir);
    assert_eq!((read.scale, read.panes), (125, PaneSizes::default()));
    write(r#","pane_sizes":{"mixer":-4,"history":0,"right":400,"later":1}"#);
    assert_eq!(
        load(&dir).panes,
        PaneSizes {
            right: Some(400.0),
            ..PaneSizes::default()
        }
    );
}
