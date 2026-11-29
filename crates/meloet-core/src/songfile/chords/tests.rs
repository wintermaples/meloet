use meloet_model::chords::{add_chord, add_key_change, set_follow};
use meloet_model::{ScaleMode, Song};
use serde_json::json;

use super::super::{decode, encode};
use super::*;

const BAR: u64 = 4 * meloet_model::TICKS_PER_QUARTER;

fn with_lane() -> Song {
    let song = Song::new_default();
    let doc = &song.doc;
    let am7 = Chord::new(9, ChordQuality::MinorSeventh).unwrap();
    let f = Chord::new(5, ChordQuality::Major).unwrap();
    let (e, _) = add_chord(doc, 2 * BAR, f).unwrap();
    let (e, _) = add_chord(&e.doc, 0, am7).unwrap();
    let (e, _) =
        add_key_change(&e.doc, 0, SongKey::new(7, ScaleMode::Mixolydian).unwrap()).unwrap();
    let e = set_follow(&e.doc, TrackId(1), true).unwrap();
    Song { doc: e.doc, ..song }
}

/// The chords, the key changes and the followers, without ids.
type Marks = (Vec<(u64, Chord)>, Vec<(u64, SongKey)>, Vec<TrackId>);

fn marks(song: &Song) -> Marks {
    let lane = &song.doc.chords;
    (
        lane.chords.iter().map(|c| (c.tick, c.chord)).collect(),
        lane.keys.iter().map(|k| (k.tick, k.key)).collect(),
        lane.followers.iter().copied().collect(),
    )
}

#[test]
fn the_lane_comes_back_after_a_save_and_an_open() {
    let song = with_lane();
    let bytes = encode(&song);
    let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(
        json["song"]["chords"],
        json!({
            "chords": [{"tick": 0, "root": 9, "quality": "minorSeventh"},
                       {"tick": 2 * BAR, "root": 5, "quality": "major"}],
            "keys": [{"tick": 0, "root": 7, "mode": "mixolydian"}],
            "follow": [1],
        })
    );
    assert_eq!(json["version"], 7);
    let back = decode(&bytes).unwrap();
    assert_eq!(marks(&back), marks(&song));
    // New ids, none of them given to anything else.
    let ids: Vec<u32> = (back.doc.chords.chords.iter().map(|c| c.id.0))
        .chain(back.doc.chords.keys.iter().map(|k| k.id.0))
        .collect();
    assert!(ids.iter().all(|&id| id < back.doc.next_id));
    let mut sorted = ids.clone();
    sorted.sort();
    sorted.dedup();
    assert_eq!(sorted.len(), ids.len());
}

#[test]
fn a_song_without_a_lane_has_no_field() {
    let song = Song::new_default();
    let bytes = encode(&song);
    let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(json["song"].get("chords"), None);
    assert!(decode(&bytes).unwrap().doc.chords.is_empty());
}

#[test]
fn what_is_not_understood_is_skipped() {
    let doc = Song::new_default().doc;
    let mut next = 40;
    let lane = chords_of(
        Some(json!({
            "chords": [
                {"tick": 7680, "root": 0, "quality": "major"},
                {"tick": 0, "root": 2, "quality": "minorSeventh"},
                {"tick": 7680, "root": 7, "quality": "major"},
                {"tick": 1920, "root": 12, "quality": "major"},
                {"tick": 3840, "root": 4, "quality": "thirteenthFlatNine"},
                {"tick": MAX_TICK + 1, "root": 4, "quality": "minor"},
                "C",
            ],
            "keys": [{"tick": 0, "root": 7, "mode": "lydian"}, {"tick": 0, "root": 9, "mode": "minor"}],
            "follow": [1, 99, "x"],
        })),
        &doc,
        &mut next,
    )
    .unwrap();
    let seen: Vec<(u32, u64, u8)> = (lane.chords.iter())
        .map(|c| (c.id.0, c.tick, c.chord.root()))
        .collect();
    assert_eq!(seen, [(41, 0, 2), (40, 7680, 0)]);
    assert_eq!(lane.keys.len(), 1);
    assert_eq!(lane.keys[0].key.root(), 9);
    assert_eq!(
        lane.followers.iter().copied().collect::<Vec<_>>(),
        [TrackId(1)]
    );
    assert_eq!(next, 43);
    // Not a lane at all: an empty one.
    assert!(
        chords_of(Some(json!([1, 2])), &doc, &mut next)
            .unwrap()
            .is_empty()
    );
    let mut full = u32::MAX;
    assert_eq!(
        chords_of(
            Some(json!({"chords": [{"tick": 0, "root": 0, "quality": "major"}]})),
            &doc,
            &mut full
        ),
        None
    );
}
