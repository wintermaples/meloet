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
    eq.set(dynamic_eq::of(1, dynamic_eq::GAIN), -9.0);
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
    assert_eq!(inserts[1]["params"]["midGain"], -9.0);
    assert_eq!(inserts[1]["key"], 1);
    let back = decode(&bytes).unwrap();
    assert_eq!(back, song);
    assert_eq!(encode(&back), bytes, "and is written the same again");

    // A song without them is as it was.
    let plain = String::from_utf8(encode(&Song::new_default())).unwrap();
    assert!(!plain.contains("multiband") && !plain.contains("dynamicEq"));
}

/// A song saved before the dynamic EQ could raise has 「下げる量」 (`midReduction`, 0 to 18 dB
/// down): it opens with the same cut, its lane goes through the same cuts, a folded lane stays
/// folded, and it is written back by the names of now.
#[test]
fn an_old_dynamic_eq_reduction_opens_as_the_same_cut() {
    let mut song = Song::new_default();
    let doc = &mut song.doc;
    let track = Arc::make_mut(&mut doc.tracks[0]);
    track.channel.inserts[0] = Some(Insert::new(NO_INSERT_ID, EffectKind::DynamicEq));
    track.channel.inserts[1] = None;
    track.channel.inserts[2] = None;
    renumber_inserts(doc);
    let track = Arc::make_mut(&mut doc.tracks[0]);
    let insert = track.channel.inserts[0].as_ref().unwrap().id;
    let gain = dynamic_eq::of(1, dynamic_eq::GAIN);
    let target = AutoTarget::Insert {
        insert,
        param: gain,
    };
    track.automation = vec![Arc::new(Lane {
        id: LaneId(doc.next_id),
        target,
        step: false,
        points: vec![AutoPoint::new(0, 0.0), AutoPoint::new(1920, 0.5)].into(),
        resting: false,
    })];
    doc.next_id += 1;
    let id = track.id;
    song.session.folded_lanes = vec![(id, target)];

    let mut json: Value = serde_json::from_slice(&encode(&song)).unwrap();
    let t = &mut json["song"]["tracks"][0];
    let params = t["inserts"][0]["params"].as_object_mut().unwrap();
    params.remove("midGain");
    params.insert("midReduction".into(), 9.0.into());
    t["automation"][0]["target"]["param"] = "midReduction".into();
    t["automation"][0]["points"] = serde_json::json!([[0, 0.0], [1920, 0.5], [3840, 1.0]]);
    json["session"]["foldedLanes"][0]["target"]["param"] = "midReduction".into();

    let back = decode(&serde_json::to_vec(&json).unwrap()).unwrap();
    let track = &back.doc.tracks[0];
    let eq = track.channel.inserts[0].as_ref().unwrap();
    assert_eq!(eq.value(gain), Some(-9.0));
    let lane = track.lane(target).unwrap();
    let spec = EffectKind::DynamicEq.param(gain).unwrap();
    let cuts: Vec<f32> = (lane.points.iter())
        .map(|p| spec.value_at(p.value))
        .collect();
    for (got, want) in cuts.iter().zip([0.0, -9.0, -18.0]) {
        assert!((got - want).abs() < 1.0e-4, "{cuts:?}");
    }
    assert_eq!(back.session.folded_lanes, [(id, target)]);

    let again: Value = serde_json::from_slice(&encode(&back)).unwrap();
    let t = &again["song"]["tracks"][0];
    assert_eq!(t["inserts"][0]["params"]["midGain"], -9.0);
    assert!(t["inserts"][0]["params"].get("midReduction").is_none());
    assert_eq!(t["automation"][0]["target"]["param"], "midGain");
}
