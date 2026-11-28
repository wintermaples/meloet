//! Round 13 V3 in the song file (`r13_v3`): 「声の音」, 「強さ」 and the marks of the inserts a
//! voice preset put come back; a song without them is written as before; what is not
//! understood reads as 「なし」 or 60 %.

use meloet_model::StripId;
use meloet_model::voice::{self, VoiceChoice, VoicePreset};
use serde_json::{Value, json};

use super::vocal_tests::vocal_song;
use super::*;

/// `vocal_song` with 「ラップ」 at 85 % on the vocal track, its EQ changed by hand, and an
/// insert of the person's own after the chain.
fn with_voice() -> Song {
    let mut song = vocal_song();
    let vocal = song.doc.tracks[1].id;
    let strip = StripId::Track(vocal);
    let doc = &song.doc;
    let doc = meloet_model::mixer::add_effect(doc, strip, 0, EffectKind::Limiter)
        .unwrap()
        .doc;
    let doc = voice::set_voice_preset(&doc, vocal, Some(VoicePreset::Rap))
        .unwrap()
        .doc;
    let doc = voice::set_voice_strength(&doc, vocal, 85).unwrap().doc;
    let doc = meloet_model::mixer::set_param(
        &doc,
        strip,
        1,
        EffectKind::Eq4,
        meloet_model::effects::eq4::HIGH_GAIN,
        4.5,
    )
    .unwrap()
    .doc;
    song.doc = doc;
    song
}

fn json_of(song: &Song) -> Value {
    serde_json::from_slice(&encode(song)).unwrap()
}

fn read(v: &Value) -> Option<Song> {
    decode(&serde_json::to_vec(v).unwrap()).ok()
}

#[test]
fn the_voice_comes_back() {
    let song = with_voice();
    let v = json_of(&song);
    assert_eq!(v["version"], 7);
    let vocal = &v["song"]["tracks"][1];
    assert_eq!(vocal["voice"], json!({"preset": "rap", "strength": 85}));
    let marks: Vec<Value> = (vocal["inserts"].as_array().unwrap().iter())
        .map(|slot| slot.get("voice").cloned().unwrap_or(Value::Null))
        .collect();
    assert_eq!(marks, [json!(true), json!(true), json!(true), Value::Null]);
    assert_eq!(vocal["inserts"][3]["effect"], "limiter");
    let back = decode(&encode(&song)).unwrap();
    assert_eq!(back, song);
    let t = &back.doc.tracks[1];
    assert_eq!(
        t.voice,
        Some(VoiceChoice {
            preset: VoicePreset::Rap,
            strength: 85
        })
    );
    assert!(voice::changed(t), "the hand's change is still seen");
}

#[test]
fn a_song_without_a_voice_is_written_as_before() {
    let song = vocal_song();
    let v = json_of(&song);
    for track in v["song"]["tracks"].as_array().unwrap() {
        assert_eq!(track.get("voice"), None);
        for slot in track["inserts"].as_array().unwrap() {
            assert_eq!(slot.get("voice"), None);
        }
    }
    let back = read(&v).unwrap();
    assert_eq!(back, song);
    assert!(back.doc.tracks.iter().all(|t| t.voice.is_none()));
}

#[test]
fn what_is_not_understood_reads_as_none_or_sixty() {
    let at = |v: &Value| read(v).unwrap().doc.tracks[1].voice;
    let mut v = json_of(&with_voice());
    v["song"]["tracks"][1]["voice"] = json!({"preset": "opera", "strength": 85});
    assert_eq!(at(&v), None);
    let song = read(&v).unwrap();
    let marked = (song.doc.tracks[1].channel.inserts.iter().flatten())
        .filter(|i| i.voice)
        .count();
    assert_eq!(marked, 3, "the marks stay for the next preset to replace");

    v["song"]["tracks"][1]["voice"] = json!({"preset": "hall", "strength": "loud"});
    assert_eq!(at(&v).map(|c| c.strength), Some(60));
    v["song"]["tracks"][1]["voice"] = json!({"preset": "hall"});
    assert_eq!(at(&v).map(|c| c.strength), Some(60));
    v["song"]["tracks"][1]["voice"] = json!({"preset": "hall", "strength": 250});
    assert_eq!(at(&v).map(|c| c.strength), Some(100));
    v["song"]["tracks"][1]["voice"] = json!("hall");
    assert_eq!(at(&v), None);
    v["song"]["tracks"][1]["inserts"][0]["voice"] = json!("yes");
    let song = read(&v).unwrap();
    assert!(
        !song.doc.tracks[1].channel.inserts[0]
            .as_ref()
            .unwrap()
            .voice
    );

    // A keys track has no voice.
    let mut v = json_of(&with_voice());
    v["song"]["tracks"][0]["voice"] = json!({"preset": "clear", "strength": 60});
    assert_eq!(read(&v).unwrap().doc.tracks[0].voice, None);
}
