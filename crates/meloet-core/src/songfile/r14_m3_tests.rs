//! Round 14 M3 in the song file: the multiband compressor and the dynamic EQ are written by
//! their names with their values and what they hear, and the file stays at version 7.

use serde_json::Value;

use super::*;
use meloet_model::effects::{dynamic_eq, multiband};

#[test]
fn the_multiband_compressor_and_the_dynamic_eq_come_back() {
    let mut song = Song::new_default();
    let doc = &mut song.doc;
    let mut second = Track::clone(&doc.tracks[0]);
    second.id = TrackId(2);
    let mut bands = Insert::new(NO_INSERT_ID, EffectKind::Multiband);
    bands.set(multiband::LOW_SPLIT, 120.0);
    bands.set(multiband::of(2, multiband::RATIO), 6.0);
    bands.key = Some(TrackId(1));
    let mut eq = Insert::new(NO_INSERT_ID, EffectKind::DynamicEq);
    eq.set(dynamic_eq::of(1, dynamic_eq::FREQUENCY), 2500.0);
    eq.set(dynamic_eq::of(1, dynamic_eq::REDUCTION), 9.0);
    eq.key = Some(TrackId(1));
    second.channel.inserts[0] = Some(bands);
    second.channel.inserts[1] = Some(eq);
    doc.tracks.push(Arc::new(second));
    renumber_inserts(doc);

    let bytes = encode(&song);
    let json: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(json["version"], 7);
    let inserts = &json["song"]["tracks"][1]["inserts"];
    assert_eq!(inserts[0]["effect"], "multiband");
    assert_eq!(inserts[0]["params"]["lowSplit"], 120.0);
    assert_eq!(inserts[0]["params"]["highRatio"], 6.0);
    assert_eq!(inserts[0]["key"], 1);
    assert_eq!(inserts[1]["effect"], "dynamicEq");
    assert_eq!(inserts[1]["params"]["midFreq"], 2500.0);
    assert_eq!(inserts[1]["params"]["midReduction"], 9.0);
    assert_eq!(inserts[1]["key"], 1);
    let back = decode(&bytes).unwrap();
    assert_eq!(back, song);
    assert_eq!(encode(&back), bytes, "and is written the same again");

    // A song without them is as it was.
    let plain = String::from_utf8(encode(&Song::new_default())).unwrap();
    assert!(!plain.contains("multiband") && !plain.contains("dynamicEq"));
}
