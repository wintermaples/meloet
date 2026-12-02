//! Round 14 M1 in the song file: the returns after B, sends to them and sends before the
//! fader, and the outputs come back; a song with none of them is written as before, an old
//! song with its two sends opens as it was, and what cannot be is mended when read.

use serde_json::{Value, json};

use meloet_model::folders::{FolderId, group_tracks};
use meloet_model::mixer::{self, Gain};
use meloet_model::{AutoTarget, Bus, InstrumentRef, Language, OutTo, StripId, automation, edit};

use super::*;

/// Four tracks; two folders (the 2nd track, the 3rd); returns C and E (D added and taken
/// away), a delay on E; sends, one before the fader; a lane of the send to C; the first
/// folder's bus into the second's; the 4th track into the first folder's bus, and the 2nd
/// past its folder to the master.
fn routed() -> (Song, [TrackId; 4], [FolderId; 2]) {
    let mut song = Song::new_default();
    let mut doc = song.doc.clone();
    for _ in 0..3 {
        let last = doc.tracks.last().unwrap().id;
        doc = edit::add_track(&doc, Some(last), InstrumentRef::GRAND_PIANO, Language::Ja)
            .unwrap()
            .0
            .doc;
    }
    let t: Vec<TrackId> = doc.tracks.iter().map(|t| t.id).collect();
    let (e, a) = group_tracks(&doc, &t[1..2], Language::Ja).unwrap();
    let (e, b) = group_tracks(&e.doc, &t[2..3], Language::Ja).unwrap();
    doc = e.doc;
    for _ in 0..3 {
        doc = mixer::add_return(&doc).unwrap().0.doc;
    }
    doc = mixer::remove_return(&doc, Bus::D).unwrap().doc;
    let e_strip = StripId::Return(Bus::E);
    doc = mixer::add_effect(&doc, e_strip, 0, EffectKind::Delay)
        .unwrap()
        .doc;
    doc = mixer::set_gain(&doc, e_strip, Gain::from_db(-6.0))
        .unwrap()
        .doc;
    doc = mixer::toggle_return_mute(&doc, Bus::C).unwrap().doc;
    doc = mixer::set_send(&doc, t[0], Bus::C, Gain::from_db(-9.0))
        .unwrap()
        .doc;
    doc = mixer::set_send(&doc, t[0], Bus::E, Gain::from_db(3.0))
        .unwrap()
        .doc;
    doc = mixer::set_send_pre(&doc, t[0], Bus::E, true).unwrap().doc;
    doc = mixer::set_send_pre(&doc, t[3], Bus::A, true).unwrap().doc;
    let (e, lane) = automation::add_lane(&doc, t[0], AutoTarget::Send(Bus::C), false).unwrap();
    doc = automation::add_point(&e.doc, lane, 0, Some(0.5), 0.0)
        .unwrap()
        .0
        .doc;
    doc = mixer::set_folder_output(&doc, a, OutTo::Folder(b))
        .unwrap()
        .doc;
    doc = mixer::set_track_output(&doc, t[3], OutTo::Folder(a))
        .unwrap()
        .doc;
    doc = mixer::set_track_output(&doc, t[1], OutTo::Master)
        .unwrap()
        .doc;
    song.doc = doc;
    (song, [t[0], t[1], t[2], t[3]], [a, b])
}

#[test]
fn returns_sends_and_outputs_come_back_as_they_were() {
    let (song, _, [a, b]) = routed();
    let bytes = encode(&song);
    let v: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(v["version"], json!(7));
    let returns = v["song"]["mixer"]["returns"].as_object().unwrap();
    let mut letters: Vec<&str> = returns.keys().map(String::as_str).collect();
    letters.sort_unstable();
    assert_eq!(letters, ["a", "b", "c", "e"]);
    assert_eq!(returns["c"]["muted"], json!(true));
    assert_eq!(returns["e"]["gainDb"], json!(-6.0));
    let tracks = v["song"]["tracks"].as_array().unwrap();
    assert_eq!(
        tracks[0]["sends"],
        json!({"a": -15.0, "b": null, "c": -9.0, "e": 3.0})
    );
    assert_eq!(tracks[0]["sendsPre"], json!(["e"]));
    assert_eq!(tracks[3]["sendsPre"], json!(["a"]));
    assert!(tracks[1].get("sendsPre").is_none());
    assert_eq!(tracks[1]["output"], json!("master"));
    assert_eq!(tracks[3]["output"], json!(a.0));
    assert!(tracks[0].get("output").is_none() && tracks[2].get("output").is_none());
    let folders = v["song"]["folders"].as_array().unwrap();
    assert_eq!(folders[0]["output"], json!(b.0));
    assert!(folders[1].get("output").is_none());
    let back = decode(&bytes).unwrap();
    assert!(without_lane_ids(&back) == without_lane_ids(&song));
    // And once more.
    let again = decode(&encode(&back)).unwrap();
    assert!(without_lane_ids(&again) == without_lane_ids(&song));
}

/// A lane read from a file has a new id: the song with none of them.
fn without_lane_ids(song: &Song) -> Song {
    let mut song = song.clone();
    song.doc.next_id = 0;
    for track in &mut song.doc.tracks {
        for lane in &mut Arc::make_mut(track).automation {
            Arc::make_mut(lane).id = meloet_model::LaneId(0);
        }
    }
    song
}

#[test]
fn a_song_with_the_two_returns_is_written_as_before() {
    let song = Song::new_default();
    let v: Value = serde_json::from_slice(&encode(&song)).unwrap();
    let returns = v["song"]["mixer"]["returns"].as_object().unwrap();
    assert_eq!(returns.len(), 2);
    let track = v["song"]["tracks"][0].as_object().unwrap();
    assert_eq!(track["sends"], json!({"a": -15.0, "b": null}));
    assert!(!track.contains_key("sendsPre") && !track.contains_key("output"));
}

#[test]
fn an_old_song_with_its_two_sends_opens_as_it_was() {
    // As a meloet before round 14 wrote it: no field of M1 anywhere.
    let (song, t, _) = routed();
    let mut v: Value = serde_json::from_slice(&encode(&song)).unwrap();
    let returns = v["song"]["mixer"]["returns"].as_object_mut().unwrap();
    returns.retain(|k, _| k == "a" || k == "b");
    for track in v["song"]["tracks"].as_array_mut().unwrap() {
        let track = track.as_object_mut().unwrap();
        track.remove("sendsPre");
        track.remove("output");
        track["sends"]
            .as_object_mut()
            .unwrap()
            .retain(|k, _| k == "a" || k == "b");
        let lanes = track["automation"].as_array_mut().unwrap();
        lanes.retain(|l| l["target"]["bus"] != json!("c"));
    }
    for folder in v["song"]["folders"].as_array_mut().unwrap() {
        folder.as_object_mut().unwrap().remove("output");
    }
    let old = decode(&serde_json::to_vec(&v).unwrap()).unwrap();
    let doc = &old.doc;
    assert_eq!(doc.returns.count(), 2);
    assert_eq!(doc.returns[0], song.doc.returns[0]);
    assert_eq!(doc.returns[1], song.doc.returns[1]);
    let first = doc.track(t[0]).unwrap();
    assert_eq!(
        first.sends,
        mixer::sends_ab(Gain::from_db(-15.0), Gain::SILENT)
    );
    assert!(doc.tracks.iter().all(|t| t.sends_pre == [false; 8]));
    assert!(doc.tracks.iter().all(|t| t.output.is_none()));
    assert!(doc.folders.iter().all(|f| f.output.is_none()));
    // Each track goes where it sits.
    assert_eq!(
        mixer::track_output(doc, t[1]),
        doc.folder_of(t[1]).map(|f| OutTo::Folder(f.id))
    );
    assert_eq!(mixer::track_output(doc, t[3]), Some(OutTo::Master));
}

#[test]
fn what_cannot_be_is_mended_and_what_is_not_understood_is_left_out() {
    let (song, t, [a, b]) = routed();
    let mut v: Value = serde_json::from_slice(&encode(&song)).unwrap();
    {
        let returns = v["song"]["mixer"]["returns"].as_object_mut().unwrap();
        // A return that is not understood is not there: what went to it goes with it.
        returns.insert("c".into(), json!("?"));
        returns.insert("z".into(), json!({"gainDb": 0.0}));
        let tracks = v["song"]["tracks"].as_array_mut().unwrap();
        tracks[0]["sendsPre"] = json!(["e", "q", 3]);
        tracks[2]["sendsPre"] = json!("all");
        tracks[2]["sends"]["h"] = json!(0.0);
        tracks[2]["output"] = json!(9_999);
        tracks[1]["output"] = json!({"to": "master"});
        // The second bus back into the first: a ring.
        let folders = v["song"]["folders"].as_array_mut().unwrap();
        folders[1]["output"] = json!(a.0);
    }
    let back = decode(&serde_json::to_vec(&v).unwrap()).unwrap();
    let doc = &back.doc;
    assert!(!doc.returns.has(Bus::C) && doc.returns.has(Bus::E));
    let first = doc.track(t[0]).unwrap();
    assert_eq!(first.sends[Bus::C.index()], Gain::SILENT);
    assert!(first.automation.is_empty(), "the lane of the send to C");
    // A list with something not understood in it is not understood.
    assert_eq!(first.sends_pre, [false; 8]);
    let third = doc.track(t[2]).unwrap();
    assert_eq!(third.sends[Bus::H.index()], Gain::SILENT);
    assert_eq!(third.sends_pre, [false; 8]);
    assert_eq!(third.output, None);
    assert_eq!(doc.track(t[1]).unwrap().output, None);
    // The first folder in the song's order keeps its way.
    assert_eq!(doc.folder(a).unwrap().output, Some(b));
    assert_eq!(doc.folder(b).unwrap().output, None);
    assert_eq!(doc.check_lanes(), Ok(()));
    // What was read is a song that is written and read back the same.
    let again = decode(&encode(&back)).unwrap();
    assert!(without_lane_ids(&again) == without_lane_ids(&back));
}
