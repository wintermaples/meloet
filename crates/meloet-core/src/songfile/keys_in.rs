//! Round 14 R1 in the song file (still version 7): `"session": {"keysFrom": [{"track": 3,
//! "keyboard": "Keystation 49 MK3:MIDI 1"}]}`, the keyboard each keys track takes
//! (`meloet_midi::Keyboard::id`). A track that takes every keyboard has no entry, and the
//! field is left out when no track has one; an entry that is not understood, names no keys
//! track or names no keyboard is skipped. Which tracks have their ● set is not saved.

use std::collections::BTreeMap;

use meloet_model::{Doc, TrackId};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
struct KeysFromFile {
    track: u32,
    keyboard: String,
}

fn keys(doc: &Doc, id: TrackId) -> bool {
    doc.track(id).is_some_and(|t| !t.kind.is_vocal())
}

pub(super) fn keys_from_file(
    kept: &BTreeMap<TrackId, String>,
    doc: &Doc,
) -> Vec<serde_json::Value> {
    (kept.iter())
        .filter(|(id, keyboard)| !keyboard.is_empty() && keys(doc, **id))
        .map(|(id, keyboard)| {
            let file = KeysFromFile {
                track: id.0,
                keyboard: keyboard.clone(),
            };
            serde_json::to_value(file).expect("a keyboard's id always serializes")
        })
        .collect()
}

pub(super) fn keys_from_of(
    entries: Vec<serde_json::Value>,
    doc: &Doc,
) -> BTreeMap<TrackId, String> {
    (entries.into_iter())
        .filter_map(|v| {
            let file: KeysFromFile = serde_json::from_value(v).ok()?;
            let id = TrackId(file.track);
            (keys(doc, id) && !file.keyboard.is_empty()).then_some((id, file.keyboard))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use meloet_model::TrackId;
    use serde_json::{Value, json};

    use super::super::vocal_tests::vocal_song;
    use super::super::{decode, encode};

    const VOCAL: TrackId = TrackId(40);
    const KEYS: TrackId = TrackId(1);

    #[test]
    fn the_keyboard_of_a_keys_track_is_saved_and_read_back_and_left_out_for_all() {
        let plain: Value = serde_json::from_slice(&encode(&vocal_song())).unwrap();
        assert_eq!(plain["session"].get("keysFrom"), None);

        let mut song = vocal_song();
        assert!(song.set_keys_from(KEYS, Some("Keystation 49 MK3:MIDI 1".into())));
        // A vocal track and a track that is gone are not written; the ● is not saved.
        let from = &mut song.session.keys_in.from;
        from.insert(VOCAL, "x".into());
        from.insert(TrackId(999), "y".into());
        song.session.keys_in.armed.insert(KEYS);
        let bytes = encode(&song);
        let v: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(
            v["session"]["keysFrom"],
            json!([{"track": 1, "keyboard": "Keystation 49 MK3:MIDI 1"}])
        );
        let back = decode(&bytes).unwrap();
        assert_eq!(back.keys_from(KEYS), Some("Keystation 49 MK3:MIDI 1"));
        assert_eq!(back.session.keys_in.from.len(), 1);
        assert!(back.session.keys_in.armed.is_empty());
        assert_eq!(back.doc, song.doc);
    }

    #[test]
    fn entries_that_are_not_understood_are_skipped() {
        let mut v: Value = serde_json::from_slice(&encode(&vocal_song())).unwrap();
        v["session"]["keysFrom"] = json!([
            {"track": 40, "keyboard": "a vocal track"},
            {"track": 999, "keyboard": "no such track"},
            {"track": 1},
            "keyboard",
            {"track": 1, "keyboard": ""},
            {"track": 1, "keyboard": "b:c"},
        ]);
        let song = decode(&serde_json::to_vec(&v).unwrap()).unwrap();
        let want = [(KEYS, "b:c".to_owned())].into_iter().collect();
        assert_eq!(song.session.keys_in.from, want);
    }
}
