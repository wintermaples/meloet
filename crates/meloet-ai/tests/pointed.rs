//! 「AI に見せる」 through the AI link's socket: the person points in meloet,
//! the AI reads it with get_pointed.
#![cfg(target_os = "linux")]

mod common;
use common::*;

use meloet_protocol::{
    AiCommand, ArrangeCommand, Command, EffectsCommand, InsertRef, NotesCommand, SelectMode,
    StripRef,
};
use serde_json::json;

/// Until the core has done what was sent before (the link and the screen go to the same
/// thread, in order).
fn settled(r: &Running) {
    r.core.ai_song().unwrap();
}

#[test]
fn the_ai_reads_what_the_person_pointed_at_and_nothing_is_a_step() {
    let r = running("pointed");
    let mut c = Client::start(&r.socket);

    let none = ok(&mut c, "get_pointed", json!({}));
    assert_eq!(none, json!({ "pointed": false }));

    ok(&mut c, "add_track", json!({ "sound": "sine" }));
    let wrote = ok(
        &mut c,
        "write_notes",
        json!({ "track": 1, "origin": "5.1.0", "notes": [
            [0, 960, 48, 100], [1920, 960, 50, 90], [3840, 960, 52, 80]
        ] }),
    );
    let clip = wrote["clip"].as_u64().unwrap() as u32;
    let take = wrote["take"].as_u64().unwrap() as u32;
    ok(
        &mut c,
        "insert_effect",
        json!({ "track": 1, "slot": 2, "effect": "compressor" }),
    );
    let steps_before = steps(&r);

    // The person: the clip, two of its notes, the compressor's second row.
    r.core.send(Command::Arrange(ArrangeCommand::SelectClip {
        clip: Some(clip),
    }));
    r.core.send(Command::Notes(NotesCommand::SelectNotes {
        take,
        notes: vec![1, 2],
        mode: SelectMode::Replace,
    }));
    let track = r.core.ai_song().unwrap().song.doc.tracks[0].id.0;
    r.core.send(Command::Effects(EffectsCommand::SelectInsert {
        insert: Some(InsertRef {
            strip: StripRef::Track { id: track },
            slot: 1,
        }),
    }));
    r.core.send(Command::Effects(EffectsCommand::SelectParam {
        param: Some(1),
    }));
    r.core.send(Command::Ai(AiCommand::PointForAi {
        note: "このベースを跳ねさせて".into(),
    }));
    settled(&r);

    let p = ok(&mut c, "get_pointed", json!({}));
    assert_eq!(p["pointed"], true, "{p}");
    assert_eq!(p["note"], "このベースを跳ねさせて");
    assert_eq!(p["song_changed_since"], false);
    assert_eq!(p["track"]["track"], 1);
    assert_eq!(p["track"]["track_id"], format!("id:{track}"));
    assert_eq!(p["clips"][0]["clip"], clip);
    assert_eq!(p["notes"]["clip"], clip);
    assert_eq!(p["notes"]["take"], take);
    assert_eq!(p["notes"]["take_shown_now"], true);
    assert_eq!(p["notes"]["total"], 2);
    assert_eq!(p["notes"]["notes"][0]["index"], 1);
    assert_eq!(p["notes"]["notes"][0]["key"], 50);
    assert_eq!(p["notes"]["notes"][0]["at"], "5.2.0");
    assert_eq!(p["range"]["from"]["at"], "5.2.0");
    assert_eq!(p["range"]["to"]["at"], "5.3.960");
    assert_eq!(p["params"]["slot"], 2);
    assert_eq!(p["params"]["effect"], "compressor");
    assert_eq!(p["params"]["param"]["index"], 1);
    assert!(p["params"]["param"]["name"].is_string(), "{p}");
    assert_eq!(p["position"]["at"], "1.1.0");
    assert_eq!(p["loop"], json!(null));
    let rows = p["recent_steps"].as_array().unwrap();
    assert!(!rows.is_empty() && rows.len() <= 5, "{p}");
    assert_eq!(rows.last().unwrap()["name"]["kind"], "addEffect", "{p}");
    assert_eq!(steps(&r), steps_before, "pointing and reading are no steps");

    // A step after the point: still kept, and said.
    ok(&mut c, "undo", json!({}));
    let after = ok(&mut c, "get_pointed", json!({}));
    assert_eq!(after["song_changed_since"], true);
    assert_eq!(after["note"], "このベースを跳ねさせて");

    r.core.send(Command::Ai(AiCommand::ClearAiPoint));
    settled(&r);
    assert_eq!(
        ok(&mut c, "get_pointed", json!({})),
        json!({ "pointed": false })
    );
}
