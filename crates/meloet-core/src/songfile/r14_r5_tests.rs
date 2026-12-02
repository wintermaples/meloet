//! Round 14 R5: the volume line of a vocal clip in the song file.

use serde_json::{Value, json};

use super::vocal_tests::vocal_song;
use super::*;
use meloet_model::{ClipLevel, LevelPoint};

fn pt(tick: u64, db: f64) -> LevelPoint {
    LevelPoint {
        tick,
        gain: ClipGain::from_db(db).unwrap(),
    }
}

#[test]
fn the_volume_line_comes_back_and_is_left_out_when_there_is_none() {
    let line = vec![pt(0, 0.0), pt(480, 3.5), pt(1_920, -12.25)];
    let mut song = vocal_song();
    let mut track = Track::clone(&song.doc.tracks[1]);
    track.clips[1] = Arc::new(Clip {
        level: ClipLevel::new(line.clone()),
        ..Clip::clone(&track.clips[1])
    });
    song.doc.tracks[1] = Arc::new(track);

    let back = decode(&encode(&song)).unwrap();
    assert_eq!(back, song);
    assert_eq!(back.doc.tracks[1].clips[1].level.points(), line);
    let v: Value = serde_json::from_slice(&encode(&song)).unwrap();
    assert_eq!(v["version"], json!(7));
    let clips = v["song"]["tracks"][1]["clips"].as_array().unwrap();
    assert_eq!(
        clips[1]["level"],
        json!([[0, 0], [480, 350], [1920, -1225]])
    );
    assert!(clips[0].get("level").is_none() && clips[2].get("level").is_none());

    // A line that cannot be is none; the clip and the song still read.
    for bad in [
        json!([[480, 0], [0, 100]]),
        json!([[0, 2000]]),
        json!([[999_999, 0]]),
        json!("loud"),
    ] {
        let mut v = v.clone();
        v["song"]["tracks"][1]["clips"][1]["level"] = bad;
        let song = decode(&serde_json::to_vec(&v).unwrap()).unwrap();
        assert!(song.doc.tracks[1].clips[1].level.is_empty());
    }
    // A keys clip has none.
    let mut keys = Song::new_default();
    let doc = &mut keys.doc;
    let (edit, clip) = meloet_model::notes::create_clip(doc, doc.tracks[0].id, 0).unwrap();
    *doc = edit.doc;
    let mut v: Value = serde_json::from_slice(&encode(&keys)).unwrap();
    v["song"]["tracks"][0]["clips"][0]["level"] = json!([[0, 100]]);
    let back = decode(&serde_json::to_vec(&v).unwrap()).unwrap();
    assert!(back.doc.clip(clip).unwrap().1.level.is_empty());
}
