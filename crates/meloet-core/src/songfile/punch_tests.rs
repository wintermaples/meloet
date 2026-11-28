//! 「パンチ」 and 「録音の範囲」 in the song file (round 13, V4).

use meloet_model::{Song, TickRange};

use super::{decode, encode};

const BAR: u64 = 4 * meloet_model::TICKS_PER_QUARTER;

fn session_of(song: &Song) -> serde_json::Value {
    let v: serde_json::Value = serde_json::from_slice(&encode(song)).unwrap();
    v["session"].clone()
}

#[test]
fn the_range_and_the_switch_come_back_and_a_song_without_them_is_written_as_before() {
    let plain = Song::new_default();
    let session = session_of(&plain);
    assert!(session.get("punch").is_none() && session.get("punchOn").is_none());
    assert_eq!(decode(&encode(&plain)).unwrap(), plain);

    let mut song = Song::new_default();
    song.session.punch_range = TickRange::new(BAR, 3 * BAR);
    // The range is kept while the switch is off.
    let session = session_of(&song);
    assert_eq!(
        session["punch"],
        serde_json::json!({"start": BAR, "end": 3 * BAR})
    );
    assert!(session.get("punchOn").is_none());
    assert_eq!(decode(&encode(&song)).unwrap(), song);

    song.session.punch_on = true;
    assert_eq!(session_of(&song)["punchOn"], true);
    assert_eq!(decode(&encode(&song)).unwrap(), song);
}

#[test]
fn a_range_that_cannot_be_reads_as_none_and_the_switch_as_off() {
    let mut song = Song::new_default();
    song.session.punch_range = TickRange::new(BAR, 3 * BAR);
    song.session.punch_on = true;
    let mut v: serde_json::Value = serde_json::from_slice(&encode(&song)).unwrap();
    for bad in [
        serde_json::json!({"start": BAR, "end": BAR}),
        serde_json::json!({"start": 2 * BAR, "end": BAR}),
        serde_json::json!({"start": 0, "end": u64::MAX}),
        serde_json::json!("bar 2"),
    ] {
        v["session"]["punch"] = bad.clone();
        let back = decode(&serde_json::to_vec(&v).unwrap()).unwrap();
        assert_eq!(
            (back.session.punch_on, back.session.punch_range),
            (false, None),
            "{bad}"
        );
        assert_eq!(back.doc, song.doc, "the rest of the song reads");
    }
}
