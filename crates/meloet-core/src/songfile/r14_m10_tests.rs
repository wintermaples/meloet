//! Round 14 M10 in the song file: mix snapshots come back as they were, a song with none is
//! written as before, and what a snapshot may not hold is left out when read.

use serde_json::{Value, json};

use meloet_model::effects::compressor;
use meloet_model::folders::group_tracks;
use meloet_model::mix_snapshots::{MAX_MIX_SNAPSHOTS, Mix, save_mix_snapshot};
use meloet_model::mixer::{self, Gain};
use meloet_model::{Bus, InstrumentRef, Language, Pan, PluginRef, StripId, edit};

use super::*;

/// Two tracks, a folder, return C, a compressor and a plugin on track 1, and two snapshots:
/// 「はじめ」 of that, and 「あと」 after the mixer was moved.
fn song() -> Song {
    let mut song = Song::new_default();
    let mut doc = song.doc.clone();
    let t1 = doc.tracks[0].id;
    doc = edit::add_track(&doc, Some(t1), InstrumentRef::GRAND_PIANO, Language::Ja)
        .unwrap()
        .0
        .doc;
    let t2 = doc.tracks[1].id;
    doc = group_tracks(&doc, &[t2], Language::Ja).unwrap().0.doc;
    doc = mixer::add_return(&doc).unwrap().0.doc;
    let s1 = StripId::Track(t1);
    doc = mixer::add_effect(&doc, s1, 0, EffectKind::Compressor)
        .unwrap()
        .doc;
    let plugin = Arc::new(PluginRef::new(
        "lv2:http://distrho.sf.net/plugins/MVerb",
        "MVerb",
        "DISTRHO",
        "/usr/lib/lv2/MVerb.lv2",
    ));
    doc = mixer::add_plugin_effect(&doc, s1, 2, plugin).unwrap().doc;
    doc = mixer::set_send(&doc, t1, Bus::C, Gain::from_db(-9.0))
        .unwrap()
        .doc;
    doc = mixer::set_send_pre(&doc, t1, Bus::C, true).unwrap().doc;
    doc = save_mix_snapshot(&doc, "はじめ", false).unwrap().doc;
    doc = mixer::set_gain(&doc, s1, Gain::SILENT).unwrap().doc;
    doc = mixer::set_pan(&doc, StripId::Master, Pan::new(-20))
        .unwrap()
        .doc;
    doc = mixer::set_param(&doc, s1, 0, EffectKind::Compressor, compressor::RATIO, 8.0)
        .unwrap()
        .doc;
    doc = mixer::toggle_bypass(&doc, s1, 2).unwrap().doc;
    doc = save_mix_snapshot(&doc, "あと", false).unwrap().doc;
    song.doc = doc;
    song
}

#[test]
fn snapshots_come_back_as_they_were() {
    let song = song();
    let bytes = encode(&song);
    let v: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(v["version"], json!(7));
    let all = v["song"]["mixSnapshots"].as_array().unwrap();
    assert_eq!(all.len(), 2);
    assert_eq!(all[0]["name"], json!("はじめ"));
    let t1 = &all[0]["tracks"][0];
    assert_eq!(t1["gainDb"], json!(0.0));
    assert_eq!(t1["sends"], json!({"a": -15.0, "c": -9.0}));
    assert_eq!(t1["sendsPre"], json!(["c"]));
    assert_eq!(t1["inserts"][0]["effect"], json!("compressor"));
    assert_eq!(t1["inserts"][0]["params"]["ratio"], json!(4.0));
    assert!(t1["inserts"][0].get("bypassed").is_none());
    // A plugin: its id, and its 「とばす」 only when on.
    let id = song.doc.tracks[0].channel.inserts[2].as_ref().unwrap().id.0;
    assert_eq!(t1["inserts"][1], json!({ "id": id }));
    assert_eq!(all[1]["tracks"][0]["gainDb"], Value::Null);
    assert_eq!(all[1]["tracks"][0]["inserts"][1]["bypassed"], json!(true));
    assert_eq!(all[1]["master"]["pan"], json!(-20));
    let letters: Vec<&str> = (all[0]["returns"].as_array().unwrap().iter())
        .map(|r| r["bus"].as_str().unwrap())
        .collect();
    assert_eq!(letters, ["a", "b", "c"]);
    assert_eq!(all[0]["folders"].as_array().unwrap().len(), 1);

    let back = decode(&bytes).unwrap();
    assert_eq!(back.doc.mix_snapshots, song.doc.mix_snapshots);
    assert_eq!(*back.doc.mix_snapshots[1].mix, Mix::of(&back.doc));
    // And once more.
    let again = decode(&encode(&back)).unwrap();
    assert_eq!(again.doc.mix_snapshots, song.doc.mix_snapshots);
}

#[test]
fn a_song_with_no_snapshots_is_written_as_before() {
    let v: Value = serde_json::from_slice(&encode(&Song::new_default())).unwrap();
    assert!(v["song"].get("mixSnapshots").is_none());
}

fn with_snapshots(snapshots: Value) -> Song {
    let mut v: Value = serde_json::from_slice(&encode(&song())).unwrap();
    v["song"]["mixSnapshots"] = snapshots;
    decode(&serde_json::to_vec(&v).unwrap()).unwrap()
}

#[test]
fn what_is_not_understood_is_left_out_and_the_song_opens() {
    let strip = json!({"gainDb": 0.0, "pan": 0, "inserts": []});
    let good = |name: &str| json!({"name": name, "master": strip});
    let back = with_snapshots(json!([
        7,
        {"name": "no master"},
        good("  a  "),
        good("a"),
        good(""),
        good("b\u{7}"),
        {"name": "c", "master": {"gainDb": "loud", "pan": 0}},
        good("d"),
    ]));
    let names: Vec<&str> = (back.doc.mix_snapshots.iter()).map(|s| &*s.name).collect();
    assert_eq!(names, ["a", "d"]);
    // A list that is no list: none.
    assert!(with_snapshots(json!("x")).doc.mix_snapshots.is_empty());
    // Only as many as a song holds.
    let many: Vec<Value> = (0..MAX_MIX_SNAPSHOTS + 3)
        .map(|n| good(&format!("{n}")))
        .collect();
    let back = with_snapshots(json!(many));
    assert_eq!(back.doc.mix_snapshots.len(), MAX_MIX_SNAPSHOTS);
}

#[test]
fn ids_the_song_has_not_given_out_are_left_out_and_values_are_brought_into_range() {
    let song = song();
    let next = song.doc.next_id;
    let comp = song.doc.tracks[0].channel.inserts[0].as_ref().unwrap().id.0;
    let strip = json!({"gainDb": 0.0, "pan": 0});
    let back = with_snapshots(json!([{
        "name": "a",
        "tracks": [
            {"id": 1, "gainDb": 99.0, "pan": 500, "sends": {"b": -200.0, "z": 0.0},
             "sendsPre": ["b", "z"],
             "inserts": [
                 {"id": comp, "effect": "compressor", "params": {"ratio": 1.0e9, "what": 1}},
                 {"id": comp, "effect": "eq4"},
                 {"id": next + 5, "effect": "eq4"},
                 {"id": 2, "effect": "an effect of a later meloet"},
                 "x",
             ]},
            {"id": 1, "gainDb": -1.0, "pan": 0},
            {"id": next + 7, "gainDb": -1.0, "pan": 0},
            {"gainDb": -1.0, "pan": 0},
        ],
        "returns": [{"bus": "b", "gainDb": null, "pan": 0}, {"bus": "a", "gainDb": 0.0, "pan": 0},
                    {"bus": "a", "gainDb": -3.0, "pan": 0}, {"bus": "q", "gainDb": 0.0, "pan": 0}],
        "folders": [{"id": next + 9, "gainDb": 0.0, "pan": 0}],
        "master": strip,
    }]));
    let mix = &back.doc.mix_snapshots[0].mix;
    assert_eq!(mix.tracks.len(), 1);
    let t = &mix.tracks[0];
    assert_eq!(t.strip.gain, Gain::from_db(Gain::MAX_DB));
    assert_eq!(t.strip.pan, Pan::new(100));
    assert_eq!(t.sends[1], Gain::SILENT);
    assert!(t.pre[1] && !t.pre[0]);
    assert_eq!(t.strip.inserts.len(), 1);
    let most = EffectKind::Compressor.params()[compressor::RATIO as usize].max;
    assert_eq!(t.strip.inserts[0].values[compressor::RATIO as usize], most);
    assert_eq!(
        t.strip.inserts[0].values.len(),
        EffectKind::Compressor.params().len()
    );
    let buses: Vec<Bus> = mix.returns.iter().map(|r| r.0).collect();
    assert_eq!(buses, [Bus::A, Bus::B]);
    assert_eq!(mix.returns[0].1.gain, Gain::UNITY);
    assert!(mix.folders.is_empty());
}
