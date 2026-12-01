//! Round 14 E11 in the song file: 「クセを残す」 of the panel and of a quantized take come
//! back, and a song without it is written as before.

use serde_json::{Value, json};

use meloet_model::Note;
use meloet_model::edit::{NewTake, add_recording};
use meloet_model::quantize::quantize;

use super::*;

const Q: u64 = meloet_model::TICKS_PER_QUARTER;

#[test]
fn the_habit_setting_comes_back() {
    let mut song = Song::new_default();
    let t1 = song.doc.tracks[0].id;
    let take = NewTake {
        origin: 0,
        length: 4 * Q,
        notes: vec![Note {
            start: 30,
            length: 100,
            key: 60,
            velocity: 100,
            from: None,
            made: meloet_model::Made::Person,
        }],
        controls: Vec::new(),
    };
    let (e, added) = add_recording(&song.doc, t1, vec![take], 0).unwrap();
    let q = QuantizeSettings::new(Grid::new(8, false).unwrap(), 100, 0, QuantizeAlign::Start)
        .unwrap()
        .with_habit(true);
    song.doc = quantize(&e.doc, added.clip, &[], q).unwrap().0.edit.doc;
    song.session.roll.quantize = q;

    let bytes = encode(&song);
    let v: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(v["version"], json!(7));
    assert_eq!(v["session"]["quantize"]["habit"], json!(true));
    let origins: Vec<&Value> = (v["takes"].as_array().unwrap().iter())
        .filter_map(|t| t.get("origin"))
        .collect();
    assert_eq!(origins.len(), 1);
    assert_eq!(origins[0]["habit"], json!(true));

    let back = decode(&bytes).unwrap();
    assert!(back.session.roll.quantize.keep_habit);
    assert_eq!(back.session.roll.quantize, q);
    assert_eq!(back.doc.tracks, song.doc.tracks);

    // Off: not written, and read as off.
    song.session.roll.quantize = q.with_habit(false);
    song.doc = quantize(&e.doc, added.clip, &[], q.with_habit(false))
        .unwrap()
        .0
        .edit
        .doc;
    let bytes = encode(&song);
    let v: Value = serde_json::from_slice(&bytes).unwrap();
    assert!(v["session"]["quantize"].get("habit").is_none());
    assert!(
        (v["takes"].as_array().unwrap().iter())
            .filter_map(|t| t.get("origin"))
            .all(|o| o.get("habit").is_none())
    );
    assert!(!decode(&bytes).unwrap().session.roll.quantize.keep_habit);
}
