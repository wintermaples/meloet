//! Round 14 E1 in the song file: the kept grooves, the parent and the 「型」 of a quantize
//! come back as they were, a song with none is written as before, and what cannot be is
//! left out when read.

use serde_json::{Value, json};

use meloet_model::edit::{NewTake, add_recording};
use meloet_model::groove::{MAX_GROOVES, extract_groove, set_groove_parent};
use meloet_model::quantize::quantize;
use meloet_model::{BuiltinGroove, GrooveChoice, GrooveId, Note};

use super::*;

const Q: u64 = meloet_model::TICKS_PER_QUARTER;

/// A clip of two notes on track 1, its groove kept, track 1 the parent, the take quantized
/// with a built-in groove and its velocities, and the panel set to the kept groove.
fn song() -> (Song, GrooveId) {
    let mut song = Song::new_default();
    let t1 = song.doc.tracks[0].id;
    let note = |start, velocity| Note {
        start,
        length: 100,
        key: 60,
        velocity,
        from: None,
        made: meloet_model::Made::Person,
    };
    let take = NewTake {
        origin: 0,
        length: 4 * Q,
        notes: vec![note(30, 100), note(Q / 2 - 50, 40)],
        controls: Vec::new(),
    };
    let (e, added) = add_recording(&song.doc, t1, vec![take], 0).unwrap();
    let grid = Grid::new(8, false).unwrap();
    let (e, id) = extract_groove(&e.doc, added.clip, grid, "ドラム", &[]).unwrap();
    let doc = set_groove_parent(&e.doc, Some(t1)).unwrap().doc;
    let swing = BuiltinGroove::from_id("swing16").unwrap();
    let q = QuantizeSettings::new(grid, 50, 0, QuantizeAlign::Start)
        .unwrap()
        .with_groove(GrooveChoice::Builtin(swing), true);
    song.doc = quantize(&doc, added.clip, &[], q).unwrap().0.edit.doc;
    song.session.roll.quantize = q.with_groove(GrooveChoice::Stored(id), false);
    (song, id)
}

#[test]
fn grooves_come_back_as_they_were() {
    let (song, id) = song();
    let bytes = encode(&song);
    let v: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(v["version"], json!(7));
    let g = &v["song"]["grooves"];
    assert_eq!(g["parent"], json!(song.doc.tracks[0].id.0));
    assert_eq!(g["kept"].as_array().unwrap().len(), 1);
    assert_eq!(g["kept"][0]["name"], json!("ドラム"));
    assert_eq!(g["kept"][0]["step"], json!(Q / 2));
    assert_eq!(g["kept"][0]["cells"][0], json!([30, 100]));
    assert_eq!(g["kept"][0]["cells"][1], json!([-50, 40]));
    assert_eq!(g["kept"][0]["cells"][2], json!([0, null]));
    assert_eq!(
        v["session"]["quantize"]["groove"],
        json!({"kind": "kept", "id": id.0})
    );
    let origins: Vec<&Value> = (v["takes"].as_array().unwrap().iter())
        .filter_map(|t| t.get("origin"))
        .collect();
    assert_eq!(origins.len(), 1);
    assert_eq!(
        origins[0]["groove"],
        json!({"kind": "builtin", "id": "swing16", "velocity": true})
    );

    let back = decode(&bytes).unwrap();
    assert_eq!(back.doc.grooves, song.doc.grooves);
    assert_eq!(back.session.roll.quantize, song.session.roll.quantize);
    assert_eq!(back.doc.tracks, song.doc.tracks);
    assert_eq!(decode(&encode(&back)).unwrap().doc, back.doc);

    // The parent alone is written too, and 「ノリの親」 as the 型.
    let mut alone = Song::new_default();
    let t1 = alone.doc.tracks[0].id;
    alone.doc = set_groove_parent(&alone.doc, Some(t1)).unwrap().doc;
    let q = alone.session.roll.quantize;
    alone.session.roll.quantize = q.with_groove(GrooveChoice::Parent, false);
    let v: Value = serde_json::from_slice(&encode(&alone)).unwrap();
    assert_eq!(v["song"]["grooves"], json!({ "parent": t1.0 }));
    assert_eq!(
        v["session"]["quantize"]["groove"],
        json!({"kind": "parent"})
    );
    let back = decode(&encode(&alone)).unwrap();
    assert_eq!(back.doc.groove_parent(), Some(t1));
    assert_eq!(back.session.roll.quantize.groove, GrooveChoice::Parent);
}

#[test]
fn a_song_with_no_grooves_is_written_as_before() {
    let v: Value = serde_json::from_slice(&encode(&Song::new_default())).unwrap();
    assert!(v["song"].get("grooves").is_none());
    assert!(v["session"]["quantize"].get("groove").is_none());
}

fn changed(change: impl FnOnce(&mut Value)) -> Song {
    let mut v: Value = serde_json::from_slice(&encode(&song().0)).unwrap();
    change(&mut v);
    decode(&serde_json::to_vec(&v).unwrap()).unwrap()
}

#[test]
fn what_cannot_be_is_left_out_and_the_song_opens() {
    let (song, id) = song();
    let good =
        |id: u32, name: &str| json!({"id": id, "name": name, "step": 480, "cells": [[0, 90]]});
    let back = changed(|v| {
        v["song"]["grooves"] = json!({
            "kept": [
                7,
                {"id": 1, "name": "no cells"},
                {"id": 1, "name": "none", "step": 480, "cells": []},
                {"id": 1, "name": "late", "step": 480, "cells": [[240, 90]]},
                {"id": 1, "name": "loud", "step": 480, "cells": [[0, 200]]},
                {"id": 1, "name": "still", "step": 0, "cells": [[0, 90]]},
                good(id.0, "a"),
                good(id.0, "the same id"),
                good(4_000_000, "an id not given out"),
                good(id.0 - 1, "b"),
            ],
            "parent": 9_999,
        });
    });
    let names: Vec<&str> = (back.doc.grooves.stored.iter()).map(|g| &*g.name).collect();
    assert_eq!(names, ["a", "b"]);
    assert_eq!(back.doc.groove_parent(), None);
    assert_eq!(back.doc.tracks, song.doc.tracks);

    // No grooves that are grooves: none, and the rest of the song is there.
    for bad in [
        json!("x"),
        json!([1, 2]),
        json!({"kept": "x", "parent": "y"}),
    ] {
        let back = changed(|v| v["song"]["grooves"] = bad);
        assert!(back.doc.grooves.stored.is_empty());
        assert_eq!(back.doc.tracks.len(), song.doc.tracks.len());
    }
    // Only as many as a song holds.
    let many: Vec<Value> = (0..MAX_GROOVES as u32 + 3).map(|n| good(n, "g")).collect();
    let back = changed(|v| {
        v["song"]["nextId"] = json!(1_000);
        v["song"]["grooves"] = json!({ "kept": many });
    });
    assert_eq!(back.doc.grooves.stored.len(), MAX_GROOVES);

    // A 型 that is not understood is the grid; the rest of the settings stay.
    for bad in [
        json!("swing"),
        json!({"kind": "builtin", "id": "nothing"}),
        json!({"kind": "kept", "id": "x"}),
        json!({"kind": "later"}),
    ] {
        let back = changed(|v| v["session"]["quantize"]["groove"] = bad);
        let q = back.session.roll.quantize;
        assert_eq!(q.groove, GrooveChoice::Grid);
        assert_eq!(q.strength(), 50);
    }
    // A kept groove the song does not have stays the choice as it is written (it quantizes
    // as the grid).
    let back = changed(|v| v["session"]["quantize"]["groove"] = json!({"kind": "kept", "id": 77}));
    let q = back.session.roll.quantize;
    assert_eq!(q.groove, GrooveChoice::Stored(GrooveId(77)));
}
