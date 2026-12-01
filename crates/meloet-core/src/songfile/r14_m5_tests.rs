//! Round 14 M5 in the song file: the EQ's cuts and bands 5 to 8 are written by their names
//! only when they are not at their defaults, so an EQ of before is written as before, and the
//! file stays at version 7.

use serde_json::Value;

use super::*;
use meloet_model::effects::eq4;

fn with_eq(eq: Insert) -> Song {
    let mut song = Song::new_default();
    let doc = &mut song.doc;
    let track = Arc::make_mut(&mut doc.tracks[0]);
    track.channel.inserts[0] = Some(eq);
    renumber_inserts(doc);
    song
}

#[test]
fn an_eq_of_before_is_written_with_its_ten_rows() {
    let mut eq = Insert::new(NO_INSERT_ID, EffectKind::Eq4);
    eq.set(eq4::LOW_MID_GAIN, -3.0);
    let song = with_eq(eq);
    let bytes = encode(&song);
    let json: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(json["version"], 7);
    let params = json["song"]["tracks"][0]["inserts"][0]["params"]
        .as_object()
        .unwrap();
    assert_eq!(params.len(), 10);
    assert_eq!(params["lowMidGain"], -3.0);
    assert!(!params.contains_key("lowCut") && !params.contains_key("band5On"));
    assert_eq!(decode(&bytes).unwrap(), song);
}

#[test]
fn cuts_slopes_and_bands_in_use_come_back() {
    let mut eq = Insert::new(NO_INSERT_ID, EffectKind::Eq4);
    eq.set(eq4::LOW_CUT, 1.0);
    eq.set(eq4::LOW_SLOPE, 3.0);
    eq.set(eq4::HIGH_SLOPE, 0.0);
    eq.set(eq4::extra(2, eq4::ON), 1.0);
    eq.set(eq4::extra(2, eq4::FREQ), 2400.0);
    eq.set(eq4::extra(2, eq4::GAIN), -4.5);
    let song = with_eq(eq);
    let bytes = encode(&song);
    let json: Value = serde_json::from_slice(&bytes).unwrap();
    let params = &json["song"]["tracks"][0]["inserts"][0]["params"];
    assert_eq!(params["lowCut"], true);
    assert_eq!(params["lowSlope"], "db48");
    assert_eq!(params["highSlope"], "db12");
    assert_eq!(params["band7On"], true);
    assert_eq!(params["band7Freq"], 2400.0);
    assert_eq!(params["band7Gain"], -4.5);
    assert_eq!(params.get("highCut"), None, "at its default");
    assert_eq!(params.get("band7Width"), None);
    let back = decode(&bytes).unwrap();
    assert_eq!(back, song);
    assert_eq!(encode(&back), bytes, "and is written the same again");
}

#[test]
fn a_row_of_a_newer_shape_is_read_as_its_default() {
    let song = with_eq(Insert::new(NO_INSERT_ID, EffectKind::Eq4));
    let mut json: Value = serde_json::from_slice(&encode(&song)).unwrap();
    let params = &mut json["song"]["tracks"][0]["inserts"][0]["params"];
    params["lowSlope"] = Value::from("db96");
    params["band5On"] = Value::from(3.0);
    params["band9Freq"] = Value::from(100.0);
    let back = decode(&serde_json::to_vec(&json).unwrap()).unwrap();
    assert_eq!(back, song);
}
