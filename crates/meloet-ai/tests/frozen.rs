//! A frozen track takes no step that would change its sound. Through the AI link's socket,
//! every family of tools says so: the answer is an error that names the track, the song is
//! as it was and the undo history has no new step. (The plugin families: `params.rs`,
//! `plugstate.rs`.)
#![cfg(target_os = "linux")]

mod common;
use common::*;

use serde_json::{Value, json};

fn note(at: &str, key: u32) -> Value {
    json!({ "at": at, "length": 960, "key": key, "velocity": 100 })
}

/// A song whose track 1 has a clip of two bars with notes. Returns the clip and its take.
fn with_notes(c: &mut Client) -> (u64, u64) {
    let notes = [note("1.1.0", 60), note("2.1.0", 64)];
    let wrote = ok(c, "write_notes", json!({ "track": 1, "notes": notes }));
    let ids = |key: &str| {
        wrote[key]
            .as_u64()
            .unwrap_or_else(|| panic!("{key}: {wrote}"))
    };
    (ids("clip"), ids("take"))
}

#[test]
fn the_notes_of_a_frozen_track_are_not_written_or_deleted() {
    let r = running("frozen-notes");
    let mut c = Client::start(&r.socket);
    let (clip, take) = with_notes(&mut c);
    let frozen = freeze(&r, 1);
    let calls = [
        (
            "write_notes",
            json!({ "track": 1, "notes": [note("1.3.0", 67)] }),
        ),
        (
            "write_notes",
            json!({ "clip": clip, "notes": [note("1.3.0", 67)] }),
        ),
        ("delete_notes", json!({ "take": take, "notes": [0] })),
    ];
    for (tool, args) in calls {
        frozen_refuses(&mut c, &r, &frozen, tool, args);
    }
}

#[test]
fn the_clips_of_a_frozen_track_are_not_split_made_or_deleted() {
    let r = running("frozen-clips");
    let mut c = Client::start(&r.socket);
    let (clip, _) = with_notes(&mut c);
    let frozen = freeze(&r, 1);
    let calls = [
        ("split_clip", json!({ "clip": clip, "at": "2.1.0" })),
        ("create_clip", json!({ "track": 1, "at": "9.1.0" })),
        ("delete_clips", json!({ "clips": [clip] })),
    ];
    for (tool, args) in calls {
        frozen_refuses(&mut c, &r, &frozen, tool, args);
    }
}

#[test]
fn a_chord_a_frozen_track_follows_is_not_changed_alone_or_among_others() {
    let r = running("frozen-chords");
    let mut c = Client::start(&r.socket);
    with_notes(&mut c);
    let chords = json!({ "chords": [
        { "at": "1.1.0", "chord": "C" },
        { "at": "2.1.0", "chord": "C" },
    ] });
    ok(&mut c, "write_chords", chords);
    ok(
        &mut c,
        "set_follow_chords",
        json!({ "track": 1, "on": true }),
    );
    let frozen = freeze(&r, 1);
    // One chord, and several as one step: none of them is kept.
    let one = json!({ "chords": [{ "at": "2.1.0", "chord": "F" }] });
    frozen_refuses(&mut c, &r, &frozen, "write_chords", one);
    let several = json!({ "chords": [
        { "at": "5.1.0", "chord": "G" },
        { "at": "2.1.0", "chord": "F" },
    ] });
    frozen_takes_back(&mut c, &r, &frozen, "write_chords", several);
    // Inside a batch the whole batch is taken back.
    let operations = json!([
        { "tool": "set_tempo", "arguments": { "bpm": 101 } },
        { "tool": "write_chords", "arguments": { "chords": [{ "at": "2.1.0", "chord": "F" }] } },
    ]);
    frozen_takes_back(
        &mut c,
        &r,
        &frozen,
        "batch",
        json!({ "operations": operations }),
    );
}

#[test]
fn the_lanes_of_a_frozen_track_s_effect_are_not_written_and_its_parameters_are_not_set() {
    let r = running("frozen-effect");
    let mut c = Client::start(&r.socket);
    with_notes(&mut c);
    ok(
        &mut c,
        "insert_effect",
        json!({ "track": 1, "slot": 1, "effect": "delay" }),
    );
    let lane = json!({ "track": 1, "target": "insert", "slot": 1, "param": 3 });
    ok(&mut c, "add_lane", lane.clone());
    let with = |more: Value| {
        let mut args = lane.clone();
        args.as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        args
    };
    let points = json!({ "points": [{ "at": "1.1.0", "value": 0.2 }] });
    ok(&mut c, "write_automation", with(points));
    let frozen = freeze(&r, 1);

    // Automation.
    let points = json!({ "points": [{ "at": "2.1.0", "value": 0.8 }] });
    frozen_refuses(&mut c, &r, &frozen, "write_automation", with(points));
    frozen_refuses(
        &mut c,
        &r,
        &frozen,
        "delete_automation",
        with(json!({ "points": [0] })),
    );
    frozen_refuses(&mut c, &r, &frozen, "delete_lane", lane.clone());
    // The effect's parameters, one and several, and the effect itself.
    let at = json!({ "track": 1, "slot": 1 });
    let with = |more: Value| {
        let mut args = at.clone();
        args.as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        args
    };
    frozen_refuses(
        &mut c,
        &r,
        &frozen,
        "set_param",
        with(json!({ "param": "intervalStep", "text": "sixteenth" })),
    );
    let several = json!({ "params": [
        { "param": "intervalStep", "text": "sixteenth" },
        { "param": "sync", "text": "off" },
    ] });
    frozen_refuses(&mut c, &r, &frozen, "set_params", with(several));
    frozen_refuses(&mut c, &r, &frozen, "remove_effect", at.clone());
    frozen_refuses(
        &mut c,
        &r,
        &frozen,
        "set_instrument",
        json!({ "track": 1, "sound": "synthBass" }),
    );

    // What is not in the baked sound still goes: the fader is one step.
    let before = steps(&r);
    ok(&mut c, "set_volume", json!({ "track": 1, "db": -6.0 }));
    assert_eq!(steps(&r), before + 1);
}
