//! Round 13 P2 in the song file: 「何の音で下げるか」 of a compressor or a gate comes back, is
//! left out for 「このトラック」, and one that cannot be is dropped when read.

use serde_json::Value;

use super::*;

/// The song a person starts from, with a second track whose compressor (slot 0) hears the
/// first, and a gate (slot 1) that hears its own sound.
fn keyed() -> Song {
    let mut song = Song::new_default();
    let doc = &mut song.doc;
    let mut second = Track::clone(&doc.tracks[0]);
    second.id = TrackId(2);
    second.name = "ベース".into();
    let mut compressor = Insert::new(NO_INSERT_ID, EffectKind::Compressor);
    compressor.key = Some(TrackId(1));
    second.channel.inserts[0] = Some(compressor);
    second.channel.inserts[1] = Some(Insert::new(NO_INSERT_ID, EffectKind::Gate));
    doc.tracks.push(Arc::new(second));
    renumber_inserts(doc);
    song
}

fn inserts_json(bytes: &[u8]) -> Vec<Value> {
    let json: Value = serde_json::from_slice(bytes).unwrap();
    let tracks = json["song"]["tracks"].as_array().unwrap();
    tracks[1]["inserts"].as_array().unwrap().clone()
}

#[test]
fn what_a_compressor_hears_comes_back_and_its_own_sound_is_left_out() {
    let song = keyed();
    let bytes = encode(&song);
    let inserts = inserts_json(&bytes);
    assert_eq!(inserts[0]["key"], Value::from(1));
    assert!(inserts[1].get("key").is_none(), "{}", inserts[1]);
    let back = decode(&bytes).unwrap();
    assert_eq!(back, song);
    assert_eq!(encode(&back), bytes, "and is written the same again");
    // A song without it is as it was before round 13.
    let plain = Song::new_default();
    assert!(
        !String::from_utf8(encode(&plain))
            .unwrap()
            .contains("\"key\"")
    );
}

#[test]
fn a_key_that_cannot_be_is_dropped_when_read() {
    let text = String::from_utf8(encode(&keyed())).unwrap();
    let key = |doc: &Doc| doc.tracks[1].channel.inserts[0].as_ref().unwrap().key;
    for (bad, why) in [
        ("\"key\":2", "its own track"),
        ("\"key\":99", "a track that is not there"),
        ("\"key\":\"one\"", "not a number"),
        ("\"key\":-1", "not an id"),
    ] {
        let changed = text.replacen("\"key\":1", bad, 1);
        assert_ne!(changed, text);
        let song = decode(changed.as_bytes()).unwrap();
        assert_eq!(key(&song.doc), None, "{why}");
    }
    // On an effect that cannot hear another track: the reverb of return A.
    let mut song = keyed();
    let mut a = Return::clone(&song.doc.returns[0]);
    a.channel.inserts[0].as_mut().unwrap().key = Some(TrackId(1));
    song.doc.returns[0] = Arc::new(a);
    let back = decode(&encode(&song)).unwrap();
    assert_eq!(
        back.doc.returns[0].channel.inserts[0].as_ref().unwrap().key,
        None
    );
    assert_eq!(key(&back.doc), Some(TrackId(1)));
}
