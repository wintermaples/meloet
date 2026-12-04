//! The tools through the AI link's socket: lyrics, chords, folders, where sound
//! goes, voice presets, punch, note shaping, automation curves, sections and grooves.
#![cfg(target_os = "linux")]

mod common;
use common::*;

use meloet_core::ai::AiSong;
use serde_json::{Value, json};

fn song(r: &Running) -> AiSong {
    r.core.ai_song().unwrap()
}

fn note(at: &str, key: u32) -> Value {
    json!({ "at": at, "length": 960, "key": key, "velocity": 100 })
}

/// Undo back to `before`, then what `undo_all` does not look at.
fn all_back(c: &mut Client, r: &Running, before: &AiSong) {
    undo_all(c, r, before);
    let back = song(r);
    assert_eq!(back.song.doc.lyrics, before.song.doc.lyrics);
    assert_eq!(back.song.doc.chords, before.song.doc.chords);
    assert_eq!(back.song.doc.folders, before.song.doc.folders);
    assert_eq!(back.song.doc.grooves, before.song.doc.grooves);
}

#[test]
fn lyric_lines_are_written_changed_moved_pasted_and_deleted_as_steps() {
    let r = running("ai1-lyrics");
    let mut c = Client::start(&r.socket);
    let before = song(&r);
    let at = steps(&r);
    let added = ok(
        &mut c,
        "add_lyric",
        json!({ "at": "2.3.0", "text": " 夜空に ひかる " }),
    );
    assert_eq!(steps(&r), at + 1, "{added}");
    assert_eq!(added["start"]["at"], "2.1.0", "the head of the bar");
    let id = added["id"].as_u64().unwrap();
    let text = refused(&mut c, "add_lyric", json!({ "at": "2.2.0", "text": "x" }));
    assert!(text.contains("set_lyric"), "{text}");
    refused(&mut c, "add_lyric", json!({ "at": 1, "text": "  " }));

    one_step_each(
        &mut c,
        &r,
        &[
            ("set_lyric", json!({ "id": id, "text": "星が ひかる" })),
            ("move_lyric", json!({ "id": id, "to": "3.1.0" })),
        ],
    );
    let same = ok(
        &mut c,
        "set_lyric",
        json!({ "id": id, "text": "星が ひかる" }),
    );
    assert_eq!(same["changed"], false);
    let text = refused(&mut c, "set_lyric", json!({ "id": 999, "text": "a" }));
    assert!(text.contains("get_lyrics"), "{text}");

    let at = steps(&r);
    let pasted = ok(
        &mut c,
        "paste_lyrics",
        json!({ "at": "5.2.0", "text": "一行め\n\n二行め\n三行め" }),
    );
    assert_eq!(steps(&r), at + 1, "{pasted}");
    let lines = pasted["lines"].as_array().unwrap();
    let starts: Vec<&str> = lines
        .iter()
        .map(|l| l["start"]["at"].as_str().unwrap())
        .collect();
    assert_eq!(starts, ["5.1.0", "6.1.0", "7.1.0"]);

    let got = ok(&mut c, "get_lyrics", json!({}));
    assert_eq!(got["total"], 4, "{got}");
    assert_eq!(got["lines"][0]["text"], "星が ひかる");
    assert_eq!(got["lines"][0]["start"]["at"], "3.1.0");
    assert_eq!(got["lines"][0]["until"]["at"], "5.1.0");
    assert_eq!(
        got["lines"][3]["until"]["at"], "11.1.0",
        "4 bars for the last"
    );
    let part = ok(
        &mut c,
        "get_lyrics",
        json!({ "from": "6.1.0", "to": "7.1.0" }),
    );
    assert_eq!(part["lines"].as_array().unwrap().len(), 1, "{part}");

    one_step_each(&mut c, &r, &[("delete_lyric", json!({ "id": id }))]);
    refused(&mut c, "delete_lyric", json!({ "id": id }));
    assert_eq!(ok(&mut c, "song_overview", json!({}))["lyric_lines"], 3);
    all_back(&mut c, &r, &before);
}

#[test]
fn chords_and_keys_are_written_read_and_followed() {
    let r = running("ai1-chords");
    let mut c = Client::start(&r.socket);
    ok(&mut c, "add_track", json!({ "sound": "sine" }));
    let before = song(&r);

    // Four chords, one step; a place inside a beat goes to its head.
    let at = steps(&r);
    let wrote = ok(
        &mut c,
        "write_chords",
        json!({ "chords": [
            { "at": "1.1.0", "chord": "C" },
            { "at": "2.1.0", "chord": "Am7" },
            { "at": "3.1.100", "chord": "F" },
            { "at": "4", "chord": "G7" },
        ] }),
    );
    assert_eq!(steps(&r), at + 1, "{wrote}");
    assert_eq!(wrote["written"], 4);
    let got = ok(&mut c, "get_chords", json!({}));
    let names: Vec<&str> = (got["chords"].as_array().unwrap().iter())
        .map(|c| c["chord"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["C", "Am7", "F", "G7"], "{got}");
    assert_eq!(got["chords"][2]["start"]["at"], "3.1.0");
    assert_eq!(got["chords"][0]["until"]["at"], "2.1.0");
    let text = refused(
        &mut c,
        "write_chords",
        json!({ "chords": [{ "at": 1, "chord": "C/E" }] }),
    );
    assert!(text.contains("slash"), "{text}");

    // The same again changes nothing; one changed is one step.
    let same = ok(
        &mut c,
        "write_chords",
        json!({ "chords": [{ "at": 1, "chord": "C" }] }),
    );
    assert_eq!(same["changed"], false, "{same}");
    let am7 = got["chords"][1]["id"].clone();
    one_step_each(
        &mut c,
        &r,
        &[
            (
                "write_chords",
                json!({ "chords": [{ "at": "2.1.0", "chord": "Dm" }] }),
            ),
            ("move_chord", json!({ "id": am7, "to": "2.3.0" })),
            ("set_key_change", json!({ "at": "1.2.0", "key": "C major" })),
            ("set_key_change", json!({ "at": "1.1.0", "key": "A minor" })),
        ],
    );
    let got = ok(
        &mut c,
        "get_chords",
        json!({ "from": "2.1.0", "to": "3.1.0" }),
    );
    assert_eq!(
        got["chords"][0]["chord"], "C",
        "C sounds into the range: {got}"
    );
    assert_eq!(
        (
            got["chords"][1]["chord"].as_str(),
            got["chords"][1]["start"]["at"].as_str()
        ),
        (Some("Dm"), Some("2.3.0"))
    );
    assert_eq!(got["key_changes"].as_array().unwrap().len(), 1);
    assert_eq!(got["key_changes"][0]["key"], "A minor");

    // Deleting by range is one step.
    let at = steps(&r);
    let deleted = ok(
        &mut c,
        "delete_chords",
        json!({ "from": "3.1.0", "to": "5.1.0" }),
    );
    assert_eq!((deleted["deleted"].as_u64(), steps(&r)), (Some(2), at + 1));
    let key = got["key_changes"][0]["id"].clone();
    one_step_each(&mut c, &r, &[("delete_key_change", json!({ "id": key }))]);

    // Chords read from notes; a following track.
    let notes = [note("5.1.0", 60), note("5.1.0", 64), note("5.1.0", 67)];
    ok(&mut c, "write_notes", json!({ "track": 2, "notes": notes }));
    let read = ok(&mut c, "read_chords", json!({ "track": 2 }));
    let chords = read["chords"].as_array().unwrap();
    assert!(
        chords
            .iter()
            .any(|c| c["chord"] == "C" && c["start"]["at"] == "5.1.0"),
        "{read}"
    );
    one_step_each(
        &mut c,
        &r,
        &[("set_follow_chords", json!({ "track": 2, "on": true }))],
    );
    let got = ok(&mut c, "get_chords", json!({}));
    assert_eq!(got["following_tracks"], json!([2]), "{got}");
    let again = ok(
        &mut c,
        "set_follow_chords",
        json!({ "track": 2, "on": true }),
    );
    assert_eq!(again["changed"], false);
    ok(&mut c, "add_vocal_track", json!({}));
    refused(
        &mut c,
        "set_follow_chords",
        json!({ "track": 3, "on": true }),
    );
    refused(&mut c, "read_chords", json!({ "track": 3 }));
    assert!(
        ok(&mut c, "song_overview", json!({}))["chords"]
            .as_u64()
            .unwrap()
            > 0
    );
    all_back(&mut c, &r, &before);
}

#[test]
fn folders_are_made_filled_mixed_and_undone() {
    let r = running("ai1-folders");
    let mut c = Client::start(&r.socket);
    for _ in 0..3 {
        ok(&mut c, "add_track", json!({ "sound": "sine" }));
    }
    let before = song(&r);
    let at = steps(&r);
    let grouped = ok(&mut c, "group_tracks", json!({ "tracks": [2, 4] }));
    assert_eq!(steps(&r), at + 1, "{grouped}");
    let folder = grouped["folder"]["id"].as_u64().unwrap();
    assert_eq!(
        grouped["folder"]["tracks"],
        json!([2, 3]),
        "4 comes right below 2"
    );
    let text = refused(&mut c, "group_tracks", json!({ "tracks": [3] }));
    assert!(text.contains("set_track_folder"), "{text}");

    one_step_each(
        &mut c,
        &r,
        &[
            (
                "rename_folder",
                json!({ "folder": folder, "name": "Drums" }),
            ),
            (
                "set_volume",
                json!({ "bus": { "folder": "Drums" }, "db": -4 }),
            ),
            ("set_pan", json!({ "bus": { "folder": folder }, "pan": 20 })),
            (
                "set_mute",
                json!({ "bus": { "folder": "drums" }, "on": true }),
            ),
            (
                "insert_effect",
                json!({ "bus": { "folder": folder }, "slot": 1, "effect": "compressor" }),
            ),
            (
                "set_param",
                json!({ "bus": { "folder": folder }, "slot": 1, "param": 0, "value": -20 }),
            ),
        ],
    );
    let mixer = ok(&mut c, "get_mixer", json!({}));
    let f = &mixer["folders"][0];
    assert_eq!(f["name"], "Drums", "{mixer}");
    assert_eq!(f["volume_db"], -4.0);
    assert_eq!(f["muted"], true);
    assert_eq!(f["inserts"][0]["effect"], "compressor");
    assert_eq!(mixer["tracks"][1]["folder"]["name"], "Drums");
    assert_eq!(mixer["tracks"][1]["output"]["folder"], "Drums");
    let overview = ok(&mut c, "song_overview", json!({}));
    assert_eq!(overview["tracks"][2]["folder"]["id"], folder);
    assert_eq!(overview["tracks"][0]["folder"], Value::Null);
    let same = ok(
        &mut c,
        "set_mute",
        json!({ "bus": { "folder": folder }, "on": true }),
    );
    assert_eq!(same["changed"], false);
    let text = refused(
        &mut c,
        "set_volume",
        json!({ "bus": { "folder": "Nope" }, "db": 0 }),
    );
    assert!(text.contains("get_mixer"), "{text}");
    let text = refused(&mut c, "set_volume", json!({ "bus": "return_z", "db": 0 }));
    assert!(text.contains("folder"), "{text}");

    // Solo of a folder is every track of it, and no step.
    let at = steps(&r);
    ok(&mut c, "set_solo", json!({ "folder": folder, "on": true }));
    assert_eq!(steps(&r), at);
    let soloed = &song(&r).song.session.soloed;
    let ids: Vec<_> = song(&r).song.doc.tracks.iter().map(|t| t.id).collect();
    assert!(soloed.contains(&ids[1]) && soloed.contains(&ids[2]) && soloed.len() == 2);
    ok(&mut c, "set_solo", json!({ "folder": folder, "on": false }));
    refused(&mut c, "set_solo", json!({ "on": true }));

    // In and out.
    let moved = ok(
        &mut c,
        "set_track_folder",
        json!({ "track": 4, "folder": "Drums" }),
    );
    assert_eq!(moved["folder"]["name"], "Drums", "{moved}");
    assert_eq!(moved["track"], 4);
    let out = ok(
        &mut c,
        "set_track_folder",
        json!({ "track": 2, "folder": null }),
    );
    assert_eq!(out["folder"], Value::Null, "{out}");
    assert_eq!(out["track"], 4, "right below the folder's last track");
    let same = ok(
        &mut c,
        "set_track_folder",
        json!({ "track": 4, "folder": null }),
    );
    assert_eq!(same["changed"], false);

    one_step_each(
        &mut c,
        &r,
        &[("ungroup_folder", json!({ "folder": folder }))],
    );
    assert!(song(&r).song.doc.folders.is_empty());
    all_back(&mut c, &r, &before);
}

#[test]
fn a_name_two_folders_share_names_neither() {
    let r = running("ai1-folder-names");
    let mut c = Client::start(&r.socket);
    for _ in 0..2 {
        ok(&mut c, "add_track", json!({ "sound": "sine" }));
    }
    for track in [2, 3] {
        let grouped = ok(&mut c, "group_tracks", json!({ "tracks": [track] }));
        let folder = grouped["folder"]["id"].clone();
        ok(
            &mut c,
            "rename_folder",
            json!({ "folder": folder, "name": "Drums" }),
        );
    }
    let before = song(&r);
    for (tool, args) in [
        ("ungroup_folder", json!({ "folder": "Drums" })),
        (
            "set_volume",
            json!({ "bus": { "folder": "Drums" }, "db": -6 }),
        ),
        ("set_track_folder", json!({ "track": 1, "folder": "Drums" })),
    ] {
        let text = refused(&mut c, tool, args);
        assert!(
            text.contains("several folders are called \"Drums\""),
            "{tool}: {text}"
        );
    }
    let after = song(&r);
    assert_eq!(after.undo_count, before.undo_count);
    assert_eq!(after.song.doc.folders, before.song.doc.folders);
}

#[test]
fn a_name_two_folders_share_in_any_case_names_neither() {
    let r = running("ai1-folder-cases");
    let mut c = Client::start(&r.socket);
    for _ in 0..2 {
        ok(&mut c, "add_track", json!({ "sound": "sine" }));
    }
    for (track, name) in [(2, "Drums"), (3, "drums")] {
        let grouped = ok(&mut c, "group_tracks", json!({ "tracks": [track] }));
        let folder = grouped["folder"]["id"].clone();
        ok(
            &mut c,
            "rename_folder",
            json!({ "folder": folder, "name": name }),
        );
    }
    let before = song(&r);
    for (tool, args) in [
        ("ungroup_folder", json!({ "folder": "DRUMS" })),
        (
            "set_volume",
            json!({ "bus": { "folder": "DRUMS" }, "db": -6 }),
        ),
        ("set_track_folder", json!({ "track": 1, "folder": "DRUMS" })),
    ] {
        let text = refused(&mut c, tool, args);
        assert!(
            text.contains("several folders are called \"DRUMS\""),
            "{tool}: {text}"
        );
    }
    let after = song(&r);
    assert_eq!(after.undo_count, before.undo_count);
    assert_eq!(after.song.doc.folders, before.song.doc.folders);
}

#[test]
fn returns_sends_outputs_and_keys_are_steps() {
    let r = running("ai1-routing");
    let mut c = Client::start(&r.socket);
    for _ in 0..2 {
        ok(&mut c, "add_track", json!({ "sound": "sine" }));
    }
    let before = song(&r);
    let at = steps(&r);
    let added = ok(&mut c, "add_return", json!({}));
    assert_eq!(steps(&r), at + 1, "{added}");
    assert_eq!(added["bus"], "return_c");
    assert_eq!(added["send"], "c");
    let grouped = ok(&mut c, "group_tracks", json!({ "tracks": [3] }));
    let folder = grouped["folder"]["id"].clone();
    one_step_each(
        &mut c,
        &r,
        &[
            ("set_send", json!({ "track": 2, "send": "c", "db": -6 })),
            (
                "set_send_pre",
                json!({ "track": 2, "send": "c", "before_fader": true }),
            ),
            (
                "set_output",
                json!({ "track": 2, "to": { "folder": folder } }),
            ),
            ("set_output", json!({ "track": 3, "to": "master" })),
            (
                "insert_effect",
                json!({ "track": 2, "slot": 1, "effect": "compressor" }),
            ),
            (
                "set_effect_key",
                json!({ "track": 2, "slot": 1, "listen_to": 1 }),
            ),
            (
                "insert_effect",
                json!({ "bus": "return_c", "slot": 1, "effect": "reverb" }),
            ),
        ],
    );
    let mixer = ok(&mut c, "get_mixer", json!({}));
    let t2 = &mixer["tracks"][1];
    assert_eq!(t2["sends_before_fader"], json!(["c"]), "{mixer}");
    assert_eq!(t2["send_c_db"], -6.0);
    assert_eq!(t2["output"]["folder_id"], folder);
    assert_eq!(t2["inserts"][0]["listens_to"]["track"], 1);
    assert_eq!(mixer["tracks"][2]["output"], "master");
    let same = ok(
        &mut c,
        "set_effect_key",
        json!({ "track": 2, "slot": 1, "listen_to": 1 }),
    );
    assert_eq!(same["changed"], false);
    let text = refused(
        &mut c,
        "set_effect_key",
        json!({ "track": 2, "slot": 1, "listen_to": 2 }),
    );
    assert!(text.contains("cannot be listened to"), "{text}");
    ok(
        &mut c,
        "insert_effect",
        json!({ "track": 2, "slot": 2, "effect": "reverb" }),
    );
    let text = refused(
        &mut c,
        "set_effect_key",
        json!({ "track": 2, "slot": 2, "listen_to": 1 }),
    );
    assert!(text.contains("compressor"), "{text}");
    let text = refused(
        &mut c,
        "set_output",
        json!({ "folder": folder, "to": { "folder": folder } }),
    );
    assert!(text.contains("itself"), "{text}");
    let text = refused(&mut c, "remove_return", json!({ "send": "a" }));
    assert!(text.contains("stay"), "{text}");
    refused(&mut c, "remove_return", json!({ "send": "d" }));
    one_step_each(&mut c, &r, &[("remove_return", json!({ "send": "c" }))]);
    assert!(!song(&r).song.doc.returns.has(meloet_model::Bus::C));
    all_back(&mut c, &r, &before);
}

#[test]
fn a_vocal_track_gets_a_voice_preset_and_its_strength() {
    let r = running("ai1-voice-preset");
    let mut c = Client::start(&r.socket);
    ok(&mut c, "add_vocal_track", json!({}));
    let before = song(&r);
    let text = refused(
        &mut c,
        "set_voice_strength",
        json!({ "track": 2, "percent": 30 }),
    );
    assert!(text.contains("set_voice_preset"), "{text}");
    one_step_each(
        &mut c,
        &r,
        &[
            ("set_voice_preset", json!({ "track": 2, "preset": "hall" })),
            ("set_voice_strength", json!({ "track": 2, "percent": 30 })),
        ],
    );
    let mixer = ok(&mut c, "get_mixer", json!({}));
    let t = &mixer["tracks"][1];
    assert_eq!(
        t["voice_preset"],
        json!({ "preset": "hall", "strength": 30 }),
        "{mixer}"
    );
    assert!(!t["inserts"].as_array().unwrap().is_empty());
    assert_eq!(
        mixer["tracks"][0].get("voice_preset"),
        None,
        "a keys track has none"
    );
    let same = ok(
        &mut c,
        "set_voice_preset",
        json!({ "track": 2, "preset": "hall" }),
    );
    assert_eq!(same["changed"], false);
    refused(
        &mut c,
        "set_voice_preset",
        json!({ "track": 1, "preset": "hall" }),
    );
    one_step_each(
        &mut c,
        &r,
        &[("set_voice_preset", json!({ "track": 2, "preset": null }))],
    );
    all_back(&mut c, &r, &before);
}

#[test]
fn the_punch_range_is_kept_but_is_no_step() {
    let r = running("ai1-punch");
    let mut c = Client::start(&r.socket);
    let at = steps(&r);
    let text = refused(&mut c, "set_punch", json!({ "on": true }));
    assert!(text.contains("start"), "{text}");
    let set = ok(
        &mut c,
        "set_punch",
        json!({ "on": true, "start": "3.1.0", "end": "5.1.0" }),
    );
    assert_eq!(set["punch"]["on"], true, "{set}");
    assert_eq!(set["punch"]["start"]["at"], "3.1.0");
    assert_eq!(steps(&r), at, "no step");
    assert!(song(&r).unsaved, "but the song is changed");
    let same = ok(&mut c, "set_punch", json!({ "on": true }));
    assert_eq!(same["changed"], false);
    let off = ok(&mut c, "set_punch", json!({ "on": false }));
    assert_eq!(off["punch"]["on"], false);
    assert_eq!(off["punch"]["end"]["at"], "5.1.0", "the range is kept");
    let overview = ok(&mut c, "song_overview", json!({}));
    assert_eq!(overview["punch"]["on"], false, "{overview}");
    let text = refused(
        &mut c,
        "batch",
        json!({ "operations": [{ "tool": "set_punch", "arguments": { "on": true } }] }),
    );
    assert!(text.contains("Nothing was run"), "{text}");
    refused(
        &mut c,
        "set_punch",
        json!({ "on": true, "start": "5.1.0", "end": "3.1.0" }),
    );
}

#[test]
fn notes_are_shaped_as_one_step() {
    let r = running("ai1-shape");
    let mut c = Client::start(&r.socket);
    ok(&mut c, "add_track", json!({ "sound": "sine" }));
    let wrote = ok(
        &mut c,
        "write_notes",
        json!({ "track": 2, "notes": [note("1.1.0", 60), note("1.1.0", 64), note("1.3.0", 67)] }),
    );
    let clip = wrote["clip"].clone();
    let before = song(&r);
    let notes = ok(&mut c, "get_notes", json!({ "clip": clip }));
    let take = notes["take"].clone();
    let at = steps(&r);
    let shaped = ok(
        &mut c,
        "shape_notes",
        json!({ "take": take, "shape": { "kind": "transpose", "semitones": 2 } }),
    );
    assert_eq!(steps(&r), at + 1, "{shaped}");
    assert_ne!(shaped["take"], take, "a new take");
    let keys: Vec<u64> = (ok(&mut c, "get_notes", json!({ "clip": clip }))["notes"]
        .as_array()
        .unwrap()
        .iter())
    .map(|n| n["key"].as_u64().unwrap())
    .collect();
    assert_eq!(keys, [62, 66, 69]);
    let take = shaped["take"].clone();
    one_step_each(
        &mut c,
        &r,
        &[(
            "shape_notes",
            json!({ "take": take, "notes": [0, 1], "shape": { "kind": "strum", "ms": 30, "from": "bottom" } }),
        )],
    );
    let got = ok(&mut c, "get_notes", json!({ "clip": clip }));
    let starts: Vec<i64> = (got["notes"].as_array().unwrap().iter())
        .map(|n| n["start"].as_i64().unwrap())
        .collect();
    assert_ne!(starts[0], starts[1], "{got}");
    let text = refused(
        &mut c,
        "shape_notes",
        json!({ "take": take, "shape": { "kind": "mirror" } }),
    );
    assert!(text.contains("get_notes"), "an old take: {text}");
    refused(
        &mut c,
        "shape_notes",
        json!({ "take": got["take"], "notes": [9], "shape": { "kind": "reverse" } }),
    );
    refused(
        &mut c,
        "shape_notes",
        json!({ "take": got["take"], "shape": { "kind": "strum", "ms": 2, "from": "top" } }),
    );
    undo_all(&mut c, &r, &before);
}

#[test]
fn automation_lines_bend_and_shapes_go_in() {
    let r = running("ai1-curves");
    let mut c = Client::start(&r.socket);
    ok(&mut c, "add_track", json!({ "sound": "sine" }));
    ok(
        &mut c,
        "add_lane",
        json!({ "track": 2, "target": "volume" }),
    );
    let points = [
        json!({ "at": "1.1.0", "value": 0.2 }),
        json!({ "at": "2.1.0", "value": 0.8 }),
        json!({ "at": "3.1.0", "value": 0.4 }),
    ];
    ok(
        &mut c,
        "write_automation",
        json!({ "track": 2, "target": "volume", "points": points }),
    );
    let before = song(&r);
    one_step_each(
        &mut c,
        &r,
        &[(
            "set_automation_curve",
            json!({ "track": 2, "target": "volume", "point": 0, "curve": "s", "amount": 0.5 }),
        )],
    );
    let lanes = ok(&mut c, "get_automation", json!({ "track": 2 }));
    let lane = &lanes["lanes"][0];
    assert_eq!(lane["points"][0]["curve"]["kind"], "s", "{lanes}");
    assert_eq!(lane["points"][0]["curve"]["amount"], 0.5);
    assert_eq!(lane["points"][1].get("curve"), None, "a straight line");
    let same = ok(
        &mut c,
        "set_automation_curve",
        json!({ "track": 2, "target": "volume", "point": 0, "curve": "s", "amount": 0.5 }),
    );
    assert_eq!(same["changed"], false);
    let text = refused(
        &mut c,
        "set_automation_curve",
        json!({ "track": 2, "target": "volume", "point": 2, "curve": "bend", "amount": 0.5 }),
    );
    assert!(text.contains("points 0 to 1"), "{text}");
    let text = refused(
        &mut c,
        "set_automation_curve",
        json!({ "track": 2, "target": "volume", "point": u32::MAX, "curve": "bend", "amount": 0.5 }),
    );
    assert!(text.contains("points 0 to 1"), "{text}");
    refused(
        &mut c,
        "set_automation_curve",
        json!({ "track": 2, "target": "pan", "point": 0, "curve": "bend", "amount": 0.5 }),
    );

    let at = steps(&r);
    let shaped = ok(
        &mut c,
        "insert_automation_shape",
        json!({ "track": 2, "target": "volume", "shape": "wave", "start": "4.1.0",
            "end": "6.1.0", "every": 1920, "low": 0.3, "high": 0.7 }),
    );
    assert_eq!(steps(&r), at + 1, "{shaped}");
    assert!(
        shaped["points_in_stretch"].as_u64().unwrap() >= 8,
        "{shaped}"
    );
    refused(
        &mut c,
        "insert_automation_shape",
        json!({ "track": 2, "target": "volume", "shape": "saw", "start": "4.1.0",
            "end": "6.1.0", "every": 10, "low": 0.3, "high": 0.7 }),
    );
    ok(&mut c, "add_lane", json!({ "track": 2, "target": "mute" }));
    let text = refused(
        &mut c,
        "insert_automation_shape",
        json!({ "track": 2, "target": "mute", "shape": "wave", "start": "4.1.0",
            "end": "6.1.0", "every": 1920, "low": 0, "high": 1 }),
    );
    assert!(text.contains("stairs"), "{text}");

    // A send to return C has a lane too.
    ok(&mut c, "add_return", json!({}));
    ok(
        &mut c,
        "add_lane",
        json!({ "track": 2, "target": "send_c" }),
    );
    let lanes = ok(&mut c, "get_automation", json!({ "track": 2 }));
    assert!(
        (lanes["lanes"].as_array().unwrap().iter()).any(|l| l["target"] == "send_c"),
        "{lanes}"
    );
    refused(
        &mut c,
        "add_lane",
        json!({ "track": 2, "target": "send_d" }),
    );
    all_back(&mut c, &r, &before);
}

#[test]
fn sections_are_moved_reordered_copied_and_taken_out() {
    let r = running("ai1-sections");
    let mut c = Client::start(&r.socket);
    ok(&mut c, "add_track", json!({ "sound": "sine" }));
    let notes = [note("1.1.0", 60), note("3.1.0", 64), note("5.1.0", 67)];
    ok(&mut c, "write_notes", json!({ "track": 2, "notes": notes }));
    for (name, at) in [("A", "1.1.0"), ("B", "3.1.0"), ("C", "5.1.0")] {
        ok(&mut c, "add_marker", json!({ "name": name, "at": at }));
    }
    let before = song(&r);
    let got = ok(&mut c, "get_sections", json!({}));
    let sections = got["sections"].as_array().unwrap();
    assert_eq!(sections.len(), 3, "{got}");
    assert_eq!(sections[1]["name"], "B");
    assert_eq!(sections[1]["bars"], 2);
    assert_eq!(sections[2]["end"]["at"], "6.1.0", "{got}");
    let b = sections[1]["marker"].clone();

    // The key of the note that sounds from the head of `bar` on track 2.
    let key_at = |r: &Running, bar: i64| {
        let s = song(r);
        let t = &s.song.doc.tracks[1];
        let tick = (bar - 1) * 7680;
        t.clips.iter().find_map(|c| {
            let zero = c.zero(c.active_take());
            (c.active_take().take.notes.iter())
                .find(|n| zero + n.start as i64 == tick)
                .filter(|_| c.start as i64 <= tick && tick < c.end as i64)
                .map(|n| n.key)
        })
    };
    one_step_each(
        &mut c,
        &r,
        &[("move_section", json!({ "section": "B", "before": null }))],
    );
    assert_eq!(key_at(&r, 3), Some(67), "C comes forward");
    assert_eq!(key_at(&r, 4), Some(64), "B goes last");
    one_step_each(
        &mut c,
        &r,
        &[("reorder_sections", json!({ "order": ["A", "B", "C"] }))],
    );
    assert_eq!(key_at(&r, 3), Some(64));
    let same = ok(
        &mut c,
        "reorder_sections",
        json!({ "order": ["A", "B", "C"] }),
    );
    assert_eq!(same["changed"], false);
    let same = ok(
        &mut c,
        "move_section",
        json!({ "section": "A", "before": "B" }),
    );
    assert_eq!(same["changed"], false, "A is in front of B already");
    one_step_each(
        &mut c,
        &r,
        &[
            ("duplicate_section", json!({ "section": b })),
            ("insert_bars", json!({ "section": "C", "bars": 2 })),
        ],
    );
    assert_eq!(key_at(&r, 5), Some(64), "B twice");
    assert_eq!(key_at(&r, 9), Some(67), "C after 2 empty bars");
    let at = steps(&r);
    let deleted = ok(&mut c, "delete_section", json!({ "section": "A" }));
    assert_eq!(steps(&r), at + 1, "{deleted}");
    assert_eq!(key_at(&r, 1), Some(64));
    let text = refused(
        &mut c,
        "move_section",
        json!({ "section": "Z", "before": null }),
    );
    assert!(text.contains("get_sections"), "{text}");
    ok(
        &mut c,
        "add_marker",
        json!({ "name": "odd", "at": "2.2.0" }),
    );
    let text = refused(&mut c, "duplicate_section", json!({ "section": "odd" }));
    assert!(text.contains("heads of bars"), "{text}");
    let text = refused(&mut c, "reorder_sections", json!({ "order": ["B"] }));
    assert!(text.contains("heads of bars"), "{text}");
    ok(&mut c, "undo", json!({}));
    all_back(&mut c, &r, &before);
}

#[test]
fn grooves_are_taken_kept_and_used_by_quantize() {
    let r = running("ai1-grooves");
    let mut c = Client::start(&r.socket);
    ok(&mut c, "add_track", json!({ "sound": "sine" }));
    ok(&mut c, "add_track", json!({ "sound": "sine" }));
    let played: Vec<Value> = (0..8)
        .map(|i| json!({ "start": i * 480 + if i % 2 == 1 { 120 } else { 0 }, "length": 240, "key": 60, "velocity": 100 }))
        .collect();
    let wrote = ok(
        &mut c,
        "write_notes",
        json!({ "track": 2, "notes": played }),
    );
    let groove_clip = wrote["clip"].clone();
    let straight: Vec<Value> = (0..8)
        .map(|i| json!({ "start": i * 480, "length": 240, "key": 64, "velocity": 100 }))
        .collect();
    let wrote = ok(
        &mut c,
        "write_notes",
        json!({ "track": 3, "notes": straight }),
    );
    let clip = wrote["clip"].clone();
    let before = song(&r);

    let list = ok(&mut c, "list_grooves", json!({}));
    assert!(
        (list["builtin"].as_array().unwrap().iter()).any(|g| g["groove"] == "swing16"),
        "{list}"
    );
    assert_eq!(list["parent"], Value::Null);
    let at = steps(&r);
    let taken = ok(&mut c, "extract_groove", json!({ "clip": groove_clip }));
    assert_eq!(steps(&r), at + 1, "{taken}");
    let stored = taken["groove"]["groove"].as_str().unwrap().to_owned();
    assert!(stored.starts_with("stored:"), "{taken}");

    let take = ok(&mut c, "get_notes", json!({ "clip": clip }))["take"].clone();
    let at = steps(&r);
    ok(
        &mut c,
        "quantize_notes",
        json!({ "take": take, "notes": [0, 1, 2, 3, 4, 5, 6, 7], "grid": 16, "groove": stored }),
    );
    assert_eq!(steps(&r), at + 1);
    let got = ok(&mut c, "get_notes", json!({ "clip": clip }));
    assert_ne!(
        got["notes"][1]["start"], 480,
        "pulled toward the groove: {got}"
    );
    let text = refused(
        &mut c,
        "quantize_notes",
        json!({ "take": got["take"], "notes": [0], "grid": 16, "groove": "parent" }),
    );
    assert!(text.contains("set_groove_parent"), "{text}");
    refused(
        &mut c,
        "quantize_notes",
        json!({ "take": got["take"], "notes": [0], "grid": 16, "groove": "nope" }),
    );
    one_step_each(&mut c, &r, &[("set_groove_parent", json!({ "track": 2 }))]);
    assert_eq!(ok(&mut c, "list_grooves", json!({}))["parent"]["track"], 2);
    ok(
        &mut c,
        "quantize_notes",
        json!({ "take": got["take"], "notes": [0, 1], "grid": 16, "groove": "parent", "groove_velocity": true }),
    );
    let id = taken["groove"]["id"].clone();
    one_step_each(&mut c, &r, &[("delete_groove", json!({ "id": id }))]);
    refused(&mut c, "delete_groove", json!({ "id": id }));
    all_back(&mut c, &r, &before);
}

#[test]
fn new_tools_go_into_a_batch_as_one_step() {
    let r = running("ai1-batch");
    let mut c = Client::start(&r.socket);
    ok(&mut c, "add_track", json!({ "sound": "sine" }));
    ok(&mut c, "add_track", json!({ "sound": "sine" }));
    let before = song(&r);
    let at = steps(&r);
    let done = ok(
        &mut c,
        "batch",
        json!({ "operations": [
            { "tool": "write_chords", "arguments": { "chords": [
                { "at": 1, "chord": "C" }, { "at": "2", "chord": "G" }] } },
            { "tool": "add_lyric", "arguments": { "at": 1, "text": "はじまり" } },
            { "tool": "group_tracks", "arguments": { "tracks": [2, 3] } },
            { "tool": "add_return", "arguments": {} },
        ] }),
    );
    assert_eq!(steps(&r), at + 1, "{done}");
    assert_eq!(done["step"]["name"]["kind"], "batch", "{done}");
    let s = song(&r);
    assert_eq!(s.song.doc.chords.chords.len(), 2);
    assert_eq!(s.song.doc.lyrics.len(), 1);
    assert_eq!(s.song.doc.folders.len(), 1);

    // One failing operation takes back the chords written before it.
    let at = steps(&r);
    let failed = c.call(
        "batch",
        json!({ "operations": [
            { "tool": "write_chords", "arguments": { "chords": [{ "at": "3", "chord": "F" }] } },
            { "tool": "delete_lyric", "arguments": { "id": 9999 } },
        ] }),
    );
    assert_eq!(failed["isError"], true, "{failed}");
    assert_eq!(steps(&r), at);
    assert_eq!(song(&r).song.doc.chords.chords.len(), 2);
    ok(&mut c, "undo", json!({}));
    all_back(&mut c, &r, &before);
}

#[test]
fn the_new_tools_say_what_they_are() {
    let r = running("ai1-list");
    let mut c = Client::start(&r.socket);
    let list = c.request("tools/list", json!({}), &mut Vec::new());
    let tools = list["result"]["tools"].as_array().unwrap();
    let named = |n: &str| {
        (tools.iter())
            .find(|t| t["name"] == n)
            .unwrap_or_else(|| panic!("{n}"))
            .clone()
    };
    for n in [
        "get_lyrics",
        "get_chords",
        "get_voice",
        "get_sections",
        "list_grooves",
        "compare_reference",
    ] {
        assert_eq!(named(n)["annotations"]["readOnlyHint"], true, "{n}");
    }
    for n in [
        "delete_lyric",
        "paste_lyrics",
        "delete_chords",
        "delete_key_change",
        "read_chords",
        "ungroup_folder",
        "remove_return",
        "insert_automation_shape",
        "reorder_sections",
        "delete_section",
        "delete_groove",
    ] {
        assert_eq!(named(n)["annotations"]["destructiveHint"], true, "{n}");
    }
    for n in [
        "add_lyric",
        "write_chords",
        "group_tracks",
        "set_output",
        "set_effect_key",
        "set_voice_preset",
        "fix_pitch",
        "make_harmony",
        "set_punch",
        "shape_notes",
        "move_section",
        "extract_groove",
    ] {
        assert_eq!(named(n)["annotations"]["destructiveHint"], false, "{n}");
    }
    // A folder's bus is a bus of the mixer's tools.
    let schema = named("set_volume")["inputSchema"].to_string();
    assert!(schema.contains("folder"), "{schema}");
}
