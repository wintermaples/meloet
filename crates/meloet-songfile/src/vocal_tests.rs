//! Vocal tracks, the audio table and vocal clips in the song file (docs/architecture.md
//! 22-10, 22-15).

use serde_json::{Value, json};

use super::*;
use crate::test_help::vocal_song;

const Q: u64 = meloet_model::TICKS_PER_QUARTER;
const BAR: u64 = 4 * Q;

fn vocal_json() -> Value {
    serde_json::from_slice(&encode(&vocal_song())).unwrap()
}

fn reads(v: &Value) -> bool {
    match decode(&serde_json::to_vec(v).unwrap()) {
        Ok(_) => true,
        Err(ReadError::Broken(_)) => false,
        Err(other) => panic!("{other:?}"),
    }
}

#[test]
fn a_vocal_track_comes_back_as_it_was_and_shares_its_takes_and_files() {
    let song = vocal_song();
    let back = decode(&encode(&song)).unwrap();
    assert_eq!(back, song);
    let clips = &back.doc.tracks[1].clips;
    let take = |clip: usize, index: usize| &clips[clip].takes.vocal()[index].take;
    assert!(Arc::ptr_eq(take(0, 0), take(1, 0)));
    assert!(Arc::ptr_eq(&take(0, 0).source, &take(0, 1).source));
    assert!(Arc::ptr_eq(&take(0, 0).source, &back.doc.audio[0]));
    // A song with no vocal track is written as before, but for the empty audio table.
    let plain: Value = serde_json::from_slice(&encode(&Song::new_default())).unwrap();
    assert_eq!(plain.get("audioTakes"), None);
    assert_eq!(plain["song"]["audio"], json!([]));
    assert_eq!(plain["song"]["tracks"][0].get("kind"), None);
    assert_eq!(plain["song"]["tracks"][0].get("input"), None);
}

#[test]
fn the_shape_of_a_vocal_track_on_disk() {
    let v = vocal_json();
    assert_eq!(v["version"], 7);
    let track = &v["song"]["tracks"][1];
    assert_eq!(track["kind"], "vocal");
    assert_eq!(track["input"], "stereo12");
    assert_eq!(
        v["song"]["audio"][1],
        json!({"id": 51, "uid": "63646566676869 6a6b6c6d6e6f707172".replace(' ', ""),
               "file": "ドラム.wav", "frames": 960_000, "rate": 48_000, "channels": 1,
               "sha256": "ab".repeat(32)})
    );
    assert_eq!(v["song"]["audio"][0].get("sha256"), None);
    // The bits of a recorded file; a file of a kind with none leaves them out.
    assert_eq!(v["song"]["audio"][0]["bits"], 24);
    assert_eq!(v["song"]["audio"][1].get("bits"), None);
    assert_eq!(
        v["audioTakes"],
        json!([
            {"id": 52, "audio": 50, "firstFrame": 1_234, "frames": 240_000,
             "sync": {"tempo": 9_600, "headRamp": false, "points": []}},
            {"id": 53, "audio": 50, "firstFrame": 480_000, "frames": 240_000,
             "sync": {"tempo": 9_600, "headRamp": true,
                      "points": [{"tick": 2 * BAR, "tempo": 12_000, "ramp": false}]}},
            {"id": 54, "audio": 51, "firstFrame": 0, "frames": 240_000},
        ])
    );
    assert_eq!(
        track["clips"][1],
        json!({"id": 42, "name": "歌 テイク 42", "start": 8 * BAR, "end": 12 * BAR,
               "active": 0, "takes": [{"take": 52, "offset": -(4 * BAR as i64)}],
               "shape": {"fadeIn": 240, "fadeOut": Q, "gainDb": -3.0, "follow": false,
                         "semitones": -2, "cents": 15, "keepFormant": false}})
    );
    // The keys takes are no audio takes.
    assert_eq!(v["takes"], json!([]));
}

#[test]
fn a_file_that_does_not_read_says_why_for_the_log() {
    let why = |change: &dyn Fn(&mut Value)| {
        let mut v = vocal_json();
        change(&mut v);
        match decode(&serde_json::to_vec_pretty(&v).unwrap()) {
            Err(ReadError::Broken(why)) => why,
            other => panic!("{other:?}"),
        }
    };
    let text = why(&|v| v["song"]["audio"][0]["uid"] = json!("zz".repeat(16)));
    assert!(text.contains("is not 32 hex digits"), "{text}");
    assert!(text.contains(" line "), "{text}");
    let text = why(&|v| v["song"]["audio"][1]["sha256"] = json!("ab"));
    assert!(text.contains("is not 64 hex digits"), "{text}");
    // No sha256 at all, or null, still reads.
    let mut v = vocal_json();
    v["song"]["audio"][1]["sha256"] = Value::Null;
    assert!(reads(&v));
    let text = why(&|v| v["format"] = json!("other"));
    assert!(text.contains("format"), "{text}");
    let text = why(&|v| v["song"]["audio"][0]["channels"] = json!(3));
    assert_eq!(text, "a value breaks a rule of the song");
}

/// The valid bits of a wav's extensible head (20 in containers of 24, 12 in 16), as a song
/// file may hold them: the song reads, each as the next number the song file has, and is
/// written back so.
#[test]
fn bits_between_those_of_the_audio_table_read_as_the_next_one_up() {
    for (bits, read) in [
        (20, 24),
        (12, 16),
        (1, 8),
        (8, 8),
        (17, 24),
        (33, 64),
        (64, 64),
    ] {
        let mut v = vocal_json();
        v["song"]["audio"][0]["bits"] = json!(bits);
        let song = decode(&serde_json::to_vec(&v).unwrap()).expect("the song reads");
        assert_eq!(song.doc.audio[0].bits, Some(read), "{bits}");
        let back: Value = serde_json::from_slice(&encode(&song)).unwrap();
        assert_eq!(back["song"]["audio"][0]["bits"], read, "{bits}");
    }
    // And so does the recovery file that wraps such a song.
    let mut v = vocal_json();
    v["song"]["audio"][0]["bits"] = json!(20);
    let cause = crate::recovery::Cause::Sudden;
    let recovery = crate::recovery::encode(&vocal_song(), None, cause, 1);
    let mut file: Value = serde_json::from_slice(&recovery).unwrap();
    file["song"] = v;
    let back = crate::recovery::decode(&serde_json::to_vec(&file).unwrap()).expect("it reads");
    assert_eq!(back.song.doc.audio[0].bits, Some(24));
}

#[test]
fn vocal_tracks_and_audio_that_cannot_be_do_not_read() {
    assert!(reads(&vocal_json()));
    let broken = |change: &dyn Fn(&mut Value)| {
        let mut v = vocal_json();
        change(&mut v);
        !reads(&v)
    };
    fn track(v: &mut Value) -> &mut Value {
        &mut v["song"]["tracks"][1]
    }
    for bits in [0, 65, 255] {
        assert!(
            broken(&|v| v["song"]["audio"][0]["bits"] = json!(bits)),
            "{bits}"
        );
    }
    // The kind and the input.
    assert!(broken(&|v| track(v)["kind"] = json!("drums")));
    assert!(broken(&|v| track(v)["input"] = json!("mono3")));
    assert!(broken(&|v| v["song"]["tracks"][0]["input"] = json!("mono1")));
    // A clip holds what its track holds.
    assert!(broken(&|v| {
        track(v).as_object_mut().unwrap().remove("kind");
        track(v).as_object_mut().unwrap().remove("input");
    }));
    assert!(broken(&|v| {
        track(v)["clips"][0]
            .as_object_mut()
            .unwrap()
            .remove("shape");
    }));
    // The audio table.
    for (field, bad) in [
        ("file", json!("../歌.wav")),
        ("file", json!("音/歌.wav")),
        ("file", json!("")),
        ("file", json!("..")),
        ("uid", json!("abc")),
        ("uid", json!("zz".repeat(16))),
        ("rate", json!(0)),
        ("channels", json!(3)),
        ("channels", json!(0)),
        ("id", json!(51)),
        ("id", json!(41)),
        ("id", json!(60)),
        ("frames", json!(100)),
    ] {
        assert!(
            broken(&|v| v["song"]["audio"][0][field] = bad.clone()),
            "{field} {bad}"
        );
    }
    assert!(broken(&|v| v["song"]["audio"][1]["sha256"] = json!("ab")));
    // The takes.
    for (field, bad) in [
        ("audio", json!(99)),
        ("frames", json!(0)),
        ("firstFrame", json!(960_000)),
        ("firstFrame", json!(u64::MAX)),
        ("id", json!(53)),
        ("id", json!(50)),
        ("id", json!(41)),
    ] {
        assert!(
            broken(&|v| v["audioTakes"][0][field] = bad.clone()),
            "{field} {bad}"
        );
    }
    assert!(broken(&|v| v["audioTakes"][1]["sync"]["tempo"] = json!(1)));
    assert!(broken(&|v| v["audioTakes"][1]["sync"]["points"] =
        json!([{"tick": 0, "tempo": 9_600, "ramp": false}])));
    // The shape.
    for (field, bad) in [
        ("gainDb", json!(12.5)),
        ("gainDb", json!(-61.0)),
        ("semitones", json!(13)),
        ("cents", json!(-51)),
        ("fadeIn", json!(4 * BAR)),
        ("fadeOut", json!(u64::MAX)),
    ] {
        assert!(
            broken(&|v| track(v)["clips"][1]["shape"][field] = bad.clone()),
            "{field} {bad}"
        );
    }
    // A keys clip does not play an audio take, nor a vocal clip a keys take.
    assert!(broken(
        &|v| track(v)["clips"][0]["takes"][0]["take"] = json!(99)
    ));
}

#[test]
fn a_vocal_track_without_its_input_records_from_the_first_one() {
    let mut v = vocal_json();
    v["song"]["tracks"][1]
        .as_object_mut()
        .unwrap()
        .remove("input");
    let song = decode(&serde_json::to_vec(&v).unwrap()).unwrap();
    assert_eq!(
        song.doc.tracks[1].kind,
        TrackKind::Vocal {
            input: VocalInput::Mono1
        }
    );
    // What is not saved: the ● and the monitor are off in a song just opened.
    assert!(song.session.armed_vocals.is_empty());
    assert!(song.session.monitored.is_empty());
    assert_eq!(song.session.last_keys, None);
    assert_eq!(song.keys_target(), Some(TrackId(1)));
}

#[test]
fn the_stretching_and_the_pitch_of_a_clip_come_back() {
    let mut song = vocal_song();
    // Clip 42 shows take 52, as clip 41 has it too.
    let clip = ClipId(42);
    let edits: [&dyn Fn(&Doc) -> meloet_model::Edit; 5] = [
        &|doc| meloet_model::set_clip_follow(doc, clip, true).unwrap(),
        &|doc| meloet_model::set_clip_semitones(doc, clip, 2).unwrap(),
        &|doc| meloet_model::set_clip_cents(doc, clip, -30).unwrap(),
        &|doc| meloet_model::set_clip_keep_formant(doc, clip, true).unwrap(),
        &|doc| {
            let tempo = Tempo::from_centi(12_050).unwrap();
            meloet_model::set_source_tempo(doc, clip, tempo).unwrap().0
        },
    ];
    for edit in edits {
        song.doc = edit(&song.doc).doc;
    }

    let bytes = encode(&song);
    let back = decode(&bytes).unwrap();
    assert_eq!(back, song);
    let clips = &back.doc.tracks[1].clips;
    let shape = clips[1].takes.shape().unwrap();
    assert!(shape.follow && shape.keep_formant);
    assert_eq!((shape.semitones, shape.cents), (2, -30));
    // The new take is the clip's alone, with the one tempo; the other clip keeps the old.
    let new = &clips[1].takes.vocal()[0].take;
    assert_eq!(new.id, TakeId(60));
    assert_eq!(
        new.sync,
        Some(SourceTempo {
            tempo: Tempo::from_centi(12_050).unwrap(),
            head_ramp: false,
            points: Vec::new(),
        })
    );
    assert_eq!((new.first_frame, new.frames), (1_234, 240_000));
    let old = &clips[0].takes.vocal()[0].take;
    assert_eq!(old.id, TakeId(52));
    assert_eq!(old.sync.as_ref().unwrap().tempo, song.doc.timeline.tempo);
    assert!(Arc::ptr_eq(&new.source, &old.source));
    assert_eq!(back.doc.next_id, 61);

    let v: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(v["version"], 7);
    assert_eq!(
        v["song"]["tracks"][1]["clips"][1]["shape"],
        json!({"fadeIn": 240, "fadeOut": Q, "gainDb": -3.0, "follow": true,
               "semitones": 2, "cents": -30, "keepFormant": true})
    );
    assert_eq!(
        v["song"]["tracks"][1]["clips"][1]["takes"],
        json!([{"take": 60, "offset": -(4 * BAR as i64)}])
    );
    let takes = v["audioTakes"].as_array().unwrap();
    assert_eq!(takes.len(), 4);
    assert!(takes.contains(
        &json!({"id": 60, "audio": 50, "firstFrame": 1_234, "frames": 240_000,
                "sync": {"tempo": 12_050, "headRamp": false, "points": []}})
    ));
}

#[test]
fn the_pitch_method_is_written_only_when_it_is_stretch() {
    let mut song = vocal_song();
    song.doc = meloet_model::set_clip_pitch_method(&song.doc, ClipId(42), PitchMethod::Stretch)
        .unwrap()
        .doc;
    let bytes = encode(&song);
    assert_eq!(decode(&bytes).unwrap(), song);
    let mut v: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(v["version"], 7);
    let clips = &v["song"]["tracks"][1]["clips"];
    assert_eq!(clips[1]["shape"]["pitchMethod"], "stretch");
    // At 「声向き（PSOLA）」 the shape is written as before.
    assert_eq!(clips[0]["shape"].get("pitchMethod"), None);

    // What is not understood reads as 「声向き（PSOLA）」.
    let method = |v: &Value| {
        let song = decode(&serde_json::to_vec(v).unwrap()).unwrap();
        let (_, clip) = song.doc.clip(ClipId(42)).unwrap();
        clip.takes.shape().unwrap().method
    };
    for (written, read) in [
        (json!("psola"), PitchMethod::Psola),
        (json!("stretch"), PitchMethod::Stretch),
        (json!("phase"), PitchMethod::Psola),
        (json!(3), PitchMethod::Psola),
        (json!(null), PitchMethod::Psola),
    ] {
        v["song"]["tracks"][1]["clips"][1]["shape"]["pitchMethod"] = written;
        assert_eq!(method(&v), read);
    }
}

#[test]
fn a_lane_of_an_instrument_on_a_vocal_track_is_left_out() {
    let mut v = vocal_json();
    v["song"]["tracks"][1]["automation"] = json!([
        {"target": {"kind": "instrument", "param": 0}, "points": [[0, 0.5]]},
        {"target": {"kind": "volume"}, "points": [[0, 0.5]]},
    ]);
    let song = decode(&serde_json::to_vec(&v).unwrap()).unwrap();
    let lanes = &song.doc.tracks[1].automation;
    let targets: Vec<AutoTarget> = lanes.iter().map(|l| l.target).collect();
    assert_eq!(targets, [AutoTarget::Volume]);
    song.doc.check_lanes().unwrap();
}

#[test]
fn the_fixes_of_a_take_come_back_and_a_take_without_is_written_as_before() {
    let fixes = vec![
        BlobFix {
            from: 2_000,
            to: 9_000,
            cents: -100,
            flatten: 0,
        },
        BlobFix {
            from: 9_000,
            to: 5_000_000_000,
            cents: 0,
            flatten: 60,
        },
    ];
    let mut song = vocal_song();
    let mut track = Track::clone(&song.doc.tracks[1]);
    let mut clip = Clip::clone(&track.clips[2]);
    let ClipTakes::Vocal { takes, .. } = &mut clip.takes else {
        unreachable!()
    };
    takes[0].take = Arc::new(AudioTake {
        fixes: fixes.clone(),
        ..AudioTake::clone(&takes[0].take)
    });
    track.clips[2] = Arc::new(clip);
    song.doc.tracks[1] = Arc::new(track);

    let back = decode(&encode(&song)).unwrap();
    assert_eq!(back, song);
    assert_eq!(
        back.doc.tracks[1].clips[2].takes.vocal()[0].take.fixes,
        fixes
    );
    let v: Value = serde_json::from_slice(&encode(&song)).unwrap();
    let takes = v["audioTakes"].as_array().unwrap();
    let fixed: Vec<&Value> = takes.iter().filter(|t| t.get("fixes").is_some()).collect();
    assert_eq!(fixed.len(), 1);
    assert_eq!(
        fixed[0]["fixes"],
        json!([[2_000, 9_000, -100, 0], [9_000, 5_000_000_000u64, 0, 60]])
    );
    // No fixes: the take is written without them, and a file without them reads.
    assert!(
        vocal_json()["audioTakes"]
            .as_array()
            .unwrap()
            .iter()
            .all(|t| t.get("fixes").is_none())
    );

    // Fixes that cannot be are none; the take and the song still read.
    let at = takes.iter().position(|t| t.get("fixes").is_some()).unwrap();
    let mut v = v.clone();
    v["audioTakes"][at]["fixes"] = json!([[9_000, 2_000, -100, 0]]);
    let song = decode(&serde_json::to_vec(&v).unwrap()).unwrap();
    assert!(
        song.doc.tracks[1].clips[2].takes.vocal()[0]
            .take
            .fixes
            .is_empty()
    );
}

/// The warp markers of a take are written with it and read back; a take with
/// none is written as before.
#[test]
fn warp_markers_are_kept_and_left_out_when_there_are_none() {
    use meloet_model::WarpMarker;
    let warp = vec![
        WarpMarker { src: 0, at: 0 },
        WarpMarker {
            src: 24_000,
            at: 26_000,
        },
        WarpMarker {
            src: 5_000_000_000,
            at: 5_000_000_000,
        },
    ];
    let mut song = vocal_song();
    let mut track = Track::clone(&song.doc.tracks[1]);
    let mut clip = Clip::clone(&track.clips[2]);
    let ClipTakes::Vocal { takes, .. } = &mut clip.takes else {
        unreachable!()
    };
    takes[0].take = Arc::new(AudioTake {
        warp: warp.clone(),
        ..AudioTake::clone(&takes[0].take)
    });
    track.clips[2] = Arc::new(clip);
    song.doc.tracks[1] = Arc::new(track);

    let back = decode(&encode(&song)).unwrap();
    assert_eq!(back, song);
    assert_eq!(back.doc.tracks[1].clips[2].takes.vocal()[0].take.warp, warp);
    let v: Value = serde_json::from_slice(&encode(&song)).unwrap();
    assert_eq!(v["version"], json!(7));
    let takes = v["audioTakes"].as_array().unwrap();
    let warped: Vec<&Value> = takes.iter().filter(|t| t.get("warp").is_some()).collect();
    assert_eq!(warped.len(), 1);
    assert_eq!(
        warped[0]["warp"],
        json!([
            [0, 0],
            [24_000, 26_000],
            [5_000_000_000u64, 5_000_000_000u64]
        ])
    );
    assert!(
        vocal_json()["audioTakes"]
            .as_array()
            .unwrap()
            .iter()
            .all(|t| t.get("warp").is_none())
    );

    // Markers that cannot be are none; the take and the song still read.
    let at = takes.iter().position(|t| t.get("warp").is_some()).unwrap();
    let mut v = v.clone();
    v["audioTakes"][at]["warp"] = json!([[24_000, 26_000], [0, 0]]);
    let song = decode(&serde_json::to_vec(&v).unwrap()).unwrap();
    assert!(
        song.doc.tracks[1].clips[2].takes.vocal()[0]
            .take
            .warp
            .is_empty()
    );
}
