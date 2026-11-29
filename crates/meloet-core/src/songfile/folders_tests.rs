//! Round 13 P1 in the song file: the folders, their buses and which are folded come back, a
//! song with none is written as before, and what cannot be is mended when read.

use serde_json::Value;

use meloet_model::folders::{FolderId, group_tracks};
use meloet_model::mixer::{self, Gain};
use meloet_model::{InstrumentRef, Language, StripId, edit};

use super::*;

/// Four tracks, the 2nd and 3rd in a folder 「ドラム」 with a compressor on its bus, muted and
/// folded.
fn with_folder() -> (Song, FolderId) {
    let mut song = Song::new_default();
    let mut doc = song.doc.clone();
    for _ in 0..3 {
        let last = doc.tracks.last().unwrap().id;
        doc = edit::add_track(&doc, Some(last), InstrumentRef::GRAND_PIANO, Language::Ja)
            .unwrap()
            .0
            .doc;
    }
    let ids: Vec<TrackId> = doc.tracks.iter().map(|t| t.id).collect();
    let (e, folder) = group_tracks(&doc, &ids[1..3], Language::Ja).unwrap();
    doc = e.doc;
    doc = meloet_model::folders::rename_folder(&doc, folder, "ドラム")
        .unwrap()
        .doc;
    doc = meloet_model::folders::toggle_folder_mute(&doc, folder)
        .unwrap()
        .doc;
    let strip = StripId::Folder(folder);
    doc = mixer::set_gain(&doc, strip, Gain::from_db(-3.0))
        .unwrap()
        .doc;
    doc = mixer::add_effect(&doc, strip, 1, EffectKind::Compressor)
        .unwrap()
        .doc;
    song.doc = doc;
    song.session.folded_folders.insert(folder);
    (song, folder)
}

#[test]
fn folders_come_back_as_they_were() {
    let (song, folder) = with_folder();
    let bytes = encode(&song);
    let json: Value = serde_json::from_slice(&bytes).unwrap();
    let f = &json["song"]["folders"][0];
    assert_eq!(f["id"], Value::from(folder.0));
    assert_eq!(f["name"], Value::from("ドラム"));
    assert_eq!(f["muted"], Value::from(true));
    assert_eq!(f["gainDb"], Value::from(-3.0));
    assert_eq!(
        json["session"]["foldedFolders"],
        serde_json::json!([folder.0])
    );
    let back = decode(&bytes).unwrap();
    assert_eq!(back, song);
    assert_eq!(encode(&back), bytes, "and is written the same again");
}

#[test]
fn a_song_without_folders_is_written_as_before() {
    let text = String::from_utf8(encode(&Song::new_default())).unwrap();
    assert!(!text.contains("folders"), "{text}");
    assert!(!text.contains("foldedFolders"));
}

#[test]
fn what_cannot_be_is_mended_when_read() {
    let (song, folder) = with_folder();
    let text = String::from_utf8(encode(&song)).unwrap();
    let ids: Vec<u32> = song.doc.tracks.iter().map(|t| t.id.0).collect();
    let tracks = format!("\"tracks\":[{},{}]", ids[1], ids[2]);
    assert!(text.contains(&tracks));
    // Tracks that are not next to one another: the first run is kept.
    let apart = text.replacen(&tracks, &format!("\"tracks\":[{},{}]", ids[1], ids[3]), 1);
    let back = decode(apart.as_bytes()).unwrap();
    assert_eq!(back.doc.folders[0].tracks, vec![TrackId(ids[1])]);
    // A track that is not there.
    let gone = text.replacen(&tracks, &format!("\"tracks\":[999,{}]", ids[2]), 1);
    let back = decode(gone.as_bytes()).unwrap();
    assert_eq!(back.doc.folders[0].tracks, vec![TrackId(ids[2])]);
    // None at all: the folder goes, and so does its fold.
    let none = text.replacen(&tracks, "\"tracks\":[999]", 1);
    let back = decode(none.as_bytes()).unwrap();
    assert!(back.doc.folders.is_empty());
    assert!(back.session.folded_folders.is_empty());
    // An id another thing of the song has: the folder gets a new one.
    let clash = text.replacen(
        &format!("\"gainDb\":-3.0,\"id\":{}", folder.0),
        "\"gainDb\":-3.0,\"id\":1",
        1,
    );
    assert_ne!(clash, text);
    let back = decode(clash.as_bytes()).unwrap();
    assert_eq!(back.doc.folders.len(), 1);
    assert_ne!(back.doc.folders[0].id, FolderId(1));
    assert!(back.doc.folders[0].id.0 >= song.doc.next_id);
    // Not understood: skipped.
    let odd = text.replacen("\"name\":\"ドラム\"", "\"name\":7", 1);
    assert!(decode(odd.as_bytes()).unwrap().doc.folders.is_empty());
}
