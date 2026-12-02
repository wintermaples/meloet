//! The AI help record through the AI link's socket: what the tools change is
//! marked as the AI's, the person's changes are not, and the marks are in the saved song.
#![cfg(target_os = "linux")]

mod common;
use common::*;

use std::path::PathBuf;

use meloet_protocol::{Command, MixerCommand, NotesCommand};
use serde_json::{Value, json};

fn note(at: &str, key: u32) -> Value {
    json!({ "at": at, "length": 480, "key": key, "velocity": 100 })
}

fn counts(v: &Value) -> (u64, u64, u64, u64) {
    let n = |name: &str| v[name].as_u64().unwrap();
    (
        n("person"),
        n("ai"),
        n("ai_then_person"),
        n("person_then_ai"),
    )
}

#[test]
fn the_record_tells_what_the_tools_and_the_person_made() {
    let r = running("ai-record");
    let mut c = Client::start(&r.socket);
    let empty = ok(&mut c, "get_ai_record", json!({}));
    assert_eq!(counts(&empty["notes"]), (0, 0, 0, 0));
    assert_eq!(empty["values_set_by_ai"], json!([]));

    // The person writes a note at the screen; the tools write two more and set a fader,
    // and a batch pans the track and writes a fourth note.
    r.core.send(Command::Notes(NotesCommand::AddNote {
        take: None,
        start: 0,
        length: 480,
        key: 60,
        velocity: 100,
    }));
    wait_for("the person's note", || steps(&r) == 1);
    ok(
        &mut c,
        "write_notes",
        json!({ "track": 1, "notes": [note("1.2.0", 64), note("1.3.0", 67)] }),
    );
    ok(&mut c, "set_volume", json!({ "track": 1, "db": -4 }));
    let operations = json!([
        { "tool": "set_pan", "arguments": { "track": 1, "pan": -20 } },
        { "tool": "write_notes", "arguments": { "track": 1, "notes": [note("1.4.0", 72)] } },
    ]);
    ok(&mut c, "batch", json!({ "operations": operations }));

    let record = ok(&mut c, "get_ai_record", json!({}));
    assert_eq!(counts(&record["notes"]), (1, 3, 0, 0), "{record}");
    assert_eq!(record["tracks"][0]["track"], 1);
    assert_eq!(counts(&record["tracks"][0]["notes"]), (1, 3, 0, 0));
    assert_eq!(
        record["values_set_by_ai"],
        json!([
            { "kind": "volume", "effect": null, "ai": 1, "ai_then_person": 0 },
            { "kind": "pan", "effect": null, "ai": 1, "ai_then_person": 0 },
        ])
    );
    let note_ja = record["note_ja"].as_str().unwrap();
    assert!(
        note_ja.contains("演奏：AI の助けを使いました（ノート 4 個のうち、AI が書いた音 3）。"),
        "{note_ja}"
    );
    let note_en = record["note_en"].as_str().unwrap();
    assert!(note_en.contains("Performance: AI helped (of 4 notes, 3 written by AI)."));

    // The person moves the fader: the value is both's.
    r.core.send(Command::Mixer(MixerCommand::SetGain {
        strip: meloet_protocol::StripRef::Track { id: 1 },
        db: Some(-7.0),
        commit: true,
    }));
    let before = steps(&r);
    wait_for("the person's fader", || {
        let read = r.core.ai_song().unwrap();
        read.undo_count == before || read.undo_count == before + 1
    });
    wait_for("the fader's mark", || {
        let record = ok(&mut c, "get_ai_record", json!({}));
        record["values_set_by_ai"][0]["ai_then_person"] == 1
    });

    // Saved, and opened again: the same record.
    let dir = scratch("ai-record-songs");
    let told = ok(&mut c, "get_ai_record", json!({}));
    let saved = ok(
        &mut c,
        "save_song_as",
        json!({ "folder": dir, "name": "記録" }),
    );
    let file = PathBuf::from(saved["file"].as_str().unwrap());
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(text.contains("\"made\""), "the marks are in the file");
    ok(&mut c, "new_song", json!({}));
    let fresh = ok(&mut c, "get_ai_record", json!({}));
    assert_eq!(counts(&fresh["notes"]), (0, 0, 0, 0));
    ok(&mut c, "open_song", json!({ "path": file }));
    let again = ok(&mut c, "get_ai_record", json!({}));
    for part in ["notes", "values_set_by_ai", "tracks"] {
        assert_eq!(again[part], told[part], "{part}");
    }
    // The note is of the song under its new name.
    let note_ja = again["note_ja"].as_str().unwrap();
    assert!(
        note_ja.starts_with("AI の使い方（「記録」）\n"),
        "{note_ja}"
    );

    let list = c.request("tools/list", json!({}), &mut Vec::new());
    let tool = (list["result"]["tools"].as_array().unwrap().iter())
        .find(|t| t["name"] == "get_ai_record")
        .expect("the tool is listed")
        .clone();
    assert_eq!(tool["annotations"]["readOnlyHint"], true);
}
