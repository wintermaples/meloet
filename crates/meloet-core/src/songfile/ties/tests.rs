//! Round 13 P5 in the song file: the keyboard knobs come back; a song without them is written
//! as before; what cannot be kept is left out and the song still reads.

use std::sync::Arc;

use meloet_model::effects::EffectKind;
use meloet_model::ties::{KnobTarget, KnobTie};
use meloet_model::{Bus, Doc, InsertId, PluginRef, Song, StripId, TrackId, mixer};
use serde_json::{Value, json};

use super::super::{decode, encode};

const T1: TrackId = TrackId(1);

fn tie(channel: u8, cc: u8, target: KnobTarget) -> KnobTie {
    KnobTie {
        channel,
        cc,
        target,
    }
}

/// The first track with a compressor in its first slot and a plugin in its second, and a
/// tie of every kind.
fn with_ties() -> Song {
    let mut song = Song::new_default();
    let doc = &song.doc;
    let doc = mixer::add_effect(doc, StripId::Track(T1), 0, EffectKind::Compressor)
        .unwrap()
        .doc;
    let zam = Arc::new(PluginRef::new("lv2:urn:zam", "ZamComp", "Zam", ""));
    let doc = mixer::add_plugin_effect(&doc, StripId::Track(T1), 1, zam)
        .unwrap()
        .doc;
    let ids: Vec<InsertId> = (doc.tracks[0].channel.inserts.iter())
        .flatten()
        .map(|i| i.id)
        .collect();
    let ties = vec![
        tie(0, 21, KnobTarget::Gain(StripId::Track(T1))),
        tie(0, 22, KnobTarget::Gain(StripId::Master)),
        tie(1, 23, KnobTarget::Pan(StripId::Return(Bus::B))),
        tie(2, 24, KnobTarget::Send(T1, Bus::A)),
        tie(
            3,
            25,
            KnobTarget::Insert {
                strip: StripId::Track(T1),
                insert: ids[0],
                param: 1,
            },
        ),
        tie(
            15,
            119,
            KnobTarget::Insert {
                strip: StripId::Track(T1),
                insert: ids[1],
                param: 4242,
            },
        ),
        tie(
            0,
            74,
            KnobTarget::Instrument {
                track: T1,
                param: 0,
            },
        ),
    ];
    song.doc = Doc {
        knob_ties: Arc::new(ties),
        ..doc
    };
    song
}

fn json_of(song: &Song) -> Value {
    serde_json::from_slice(&encode(song)).unwrap()
}

fn read(v: &Value) -> Song {
    decode(&serde_json::to_vec(v).unwrap()).unwrap()
}

#[test]
fn the_ties_come_back() {
    let song = with_ties();
    let v = json_of(&song);
    assert_eq!(v["version"], 7);
    let ties = &v["song"]["knobTies"];
    assert_eq!(
        ties[0],
        json!({"channel": 0, "cc": 21, "target": {"kind": "volume", "track": 1}})
    );
    assert_eq!(ties[1]["target"], json!({"kind": "volume", "master": true}));
    assert_eq!(ties[2]["target"], json!({"kind": "pan", "return": "b"}));
    assert_eq!(
        ties[3]["target"],
        json!({"kind": "send", "track": 1, "bus": "a"})
    );
    assert_eq!(ties[4]["target"]["kind"], "insert");
    assert_eq!(ties[4]["target"]["param"], 1);
    assert_eq!(
        ties[6]["target"],
        json!({"kind": "instrument", "track": 1, "param": 0})
    );
    let back = decode(&encode(&song)).unwrap();
    assert_eq!(back.doc.knob_ties, song.doc.knob_ties);
    assert_eq!(back, song);
}

#[test]
fn a_song_without_ties_is_written_as_before() {
    let song = Song::new_default();
    let v = json_of(&song);
    assert_eq!(v["song"].get("knobTies"), None);
    assert_eq!(read(&v), song);
}

#[test]
fn what_cannot_be_kept_is_left_out() {
    let song = with_ties();
    let mut v = json_of(&song);
    let kept = v["song"]["knobTies"][0].clone();
    v["song"]["knobTies"] = json!([
        kept,
        {"channel": 0, "cc": 21, "target": {"kind": "pan", "master": true}},
        {"channel": 5, "cc": 30, "target": {"kind": "volume", "track": 1}},
        {"channel": 16, "cc": 1, "target": {"kind": "volume", "master": true}},
        {"channel": 0, "cc": 123, "target": {"kind": "volume", "master": true}},
        {"channel": 0, "cc": 2, "target": {"kind": "volume", "track": 99}},
        {"channel": 0, "cc": 3, "target": {"kind": "send", "master": true, "bus": "a"}},
        {"channel": 0, "cc": 4, "target": {"kind": "insert", "track": 1, "insert": 999, "param": 0}},
        {"channel": 0, "cc": 5, "target": {"kind": "loudness", "master": true}},
        {"cc": 6},
        {"channel": 0, "cc": 7, "target": {"kind": "pan", "track": 1}},
    ]);
    let back = read(&v);
    assert_eq!(
        back.doc.knob_ties[..],
        [
            song.doc.knob_ties[0],
            tie(0, 7, KnobTarget::Pan(StripId::Track(T1))),
        ],
        "a knob or a target named before, numbers that are no knob's, and targets the \
         song does not have"
    );
}

#[test]
fn a_tie_to_a_folder_comes_back() {
    let mut song = Song::new_default();
    let (edit, folder) =
        meloet_model::folders::group_tracks(&song.doc, &[T1], meloet_model::Language::Ja).unwrap();
    song.doc = Doc {
        knob_ties: Arc::new(vec![tie(0, 21, KnobTarget::Gain(StripId::Folder(folder)))]),
        ..edit.doc
    };
    let v = json_of(&song);
    assert_eq!(
        v["song"]["knobTies"][0]["target"],
        json!({"kind": "volume", "folder": folder.0})
    );
    assert_eq!(read(&v).doc.knob_ties, song.doc.knob_ties);
}
