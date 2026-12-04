//! The tools that hear audio, through the AI link's socket: the voice of a
//! vocal clip and 「音程を直す」, the pitch method, 「ハモリを作る」, and the song compared with a
//! reference file.
mod common;
use common::*;

use std::path::Path;

use serde_json::{Value, json};

/// A 16-bit wav at 48 kHz of a sine of `hz`, `channels` 1 or 2.
fn sine_wav(path: &Path, hz: f64, seconds: f64, channels: u16) {
    let rate = 48_000u32;
    let frames = (f64::from(rate) * seconds) as u32;
    let data = frames * 2 * u32::from(channels);
    let mut bytes = Vec::new();
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&(36 + data).to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt ");
    bytes.extend_from_slice(&16u32.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&channels.to_le_bytes());
    bytes.extend_from_slice(&rate.to_le_bytes());
    bytes.extend_from_slice(&(rate * 2 * u32::from(channels)).to_le_bytes());
    bytes.extend_from_slice(&(2 * channels).to_le_bytes());
    bytes.extend_from_slice(&16u16.to_le_bytes());
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&data.to_le_bytes());
    for i in 0..frames {
        let t = f64::from(i) / f64::from(rate);
        let s = ((t * hz * std::f64::consts::TAU).sin() * 12_000.0) as i16;
        for _ in 0..channels {
            bytes.extend_from_slice(&s.to_le_bytes());
        }
    }
    std::fs::write(path, bytes).unwrap();
}

/// A vocal clip of a 440 Hz sine (A4) at bar 2; its id.
fn sung_clip(c: &mut Client, dir: &Path) -> Value {
    let file = dir.join("a4.wav");
    sine_wav(&file, 440.0, 2.0, 1);
    ok(c, "import_audio", json!({ "path": file, "at": "2.1.0" }));
    let overview = ok(c, "song_overview", json!({}));
    let clip = (overview["clips"].as_array().unwrap().iter())
        .find(|c| c["kind"] == "audio")
        .unwrap_or_else(|| panic!("{overview}"));
    clip["id"].clone()
}

#[test]
fn the_voice_of_a_clip_is_read_fixed_and_given_a_harmony() {
    let r = running("ai1-voice");
    let mut c = Client::start(&r.socket);
    let dir = scratch("ai1-voice-in");
    let clip = sung_clip(&mut c, &dir);
    let before = r.core.ai_song().unwrap();

    let at = steps(&r);
    let voice = ok(&mut c, "get_voice", json!({ "clip": clip }));
    assert_eq!(steps(&r), at, "reading is no step");
    let blobs = voice["blobs"].as_array().unwrap();
    assert!(!blobs.is_empty(), "{voice}");
    let sung: Vec<&Value> = blobs.iter().filter(|b| !b["sung_note"].is_null()).collect();
    assert!(!sung.is_empty(), "{voice}");
    for b in &sung {
        let note = b["sung_note"].as_f64().unwrap();
        assert!((note - 69.0).abs() < 0.3, "A4 is 69: {b}");
        assert_eq!(b["sung_name"], "A4");
        assert_eq!(b["moved_cents"], 0);
    }
    let start = sung[0]["start"]["tick"].as_u64().unwrap();
    assert!(
        (7680..7680 + 1920).contains(&start),
        "it sounds from bar 2: {voice}"
    );
    assert_eq!(voice["method"], "psola");
    let take = voice["take"].clone();
    let from = sung[0]["from"].clone();

    // A semitone up, as one step; the clip shows a new take over the same audio.
    let at = steps(&r);
    let fixed = ok(
        &mut c,
        "fix_pitch",
        json!({ "clip": clip, "take": take, "blobs": [from], "change": { "kind": "move", "cents": 100 } }),
    );
    assert_eq!(steps(&r), at + 1, "{fixed}");
    assert_ne!(fixed["take"], take, "{fixed}");
    assert_eq!(fixed["blobs"][0]["moved_cents"], 100, "{fixed}");
    assert_eq!(fixed["blobs"][0]["heard_name"], "A#4", "{fixed}");
    let text = refused(
        &mut c,
        "fix_pitch",
        json!({ "clip": clip, "take": take, "change": { "kind": "to_scale" } }),
    );
    assert!(text.contains("Call get_voice again"), "an old take: {text}");
    let text = refused(
        &mut c,
        "fix_pitch",
        json!({ "clip": clip, "blobs": [1], "change": { "kind": "flatten", "percent": 50 } }),
    );
    assert!(text.contains("get_voice"), "{text}");
    // Every blob on its key, then a semitone down: the moved one to A, the rest to G#.
    one_step_each(
        &mut c,
        &r,
        &[(
            "fix_pitch",
            json!({ "clip": clip, "change": { "kind": "to_key", "semitones": -1 } }),
        )],
    );

    one_step_each(
        &mut c,
        &r,
        &[(
            "set_pitch_method",
            json!({ "clip": clip, "method": "stretch" }),
        )],
    );
    let same = ok(
        &mut c,
        "set_pitch_method",
        json!({ "clip": clip, "method": "stretch" }),
    );
    assert_eq!(same["changed"], false);

    let at = steps(&r);
    let made = ok(
        &mut c,
        "make_harmony",
        json!({ "clip": clip, "kind": "octave_above" }),
    );
    assert_eq!(steps(&r), at + 1, "{made}");
    assert_eq!(made["track"], 3, "right below the clip's track: {made}");
    let song = r.core.ai_song().unwrap();
    assert_eq!(song.song.doc.tracks.len(), 3);
    assert!(song.song.doc.tracks[2].kind.is_vocal());

    // A keys clip has no voice.
    ok(&mut c, "add_track", json!({ "sound": "sine" }));
    let wrote = ok(
        &mut c,
        "write_notes",
        json!({ "track": 4, "notes": [{ "at": "1.1.0", "length": 960, "key": 60, "velocity": 90 }] }),
    );
    let text = refused(&mut c, "get_voice", json!({ "clip": wrote["clip"] }));
    assert!(text.contains("keys clip"), "{text}");
    refused(&mut c, "get_voice", json!({ "clip": 9999 }));
    let text = refused(
        &mut c,
        "batch",
        json!({ "operations": [{ "tool": "get_voice", "arguments": { "clip": clip } }] }),
    );
    assert!(text.contains("reads"), "{text}");

    // Inside a batch, a fix by `from` is a part of the one step.
    let voice = ok(&mut c, "get_voice", json!({ "clip": clip }));
    let from = voice["blobs"][0]["from"].clone();
    let at = steps(&r);
    // A blob the voice does not have, beside one it has: nothing is done, as outside a batch.
    let text = refused(
        &mut c,
        "batch",
        json!({ "operations": [
            { "tool": "fix_pitch", "arguments": { "clip": clip, "blobs": [from, 987_654_321],
                "change": { "kind": "move", "cents": 50 } } },
        ] }),
    );
    assert!(text.contains("has no blob from 987654321"), "{text}");
    assert_eq!(steps(&r), at, "{text}");
    let batch = ok(
        &mut c,
        "batch",
        json!({ "operations": [
            { "tool": "fix_pitch", "arguments": { "clip": clip, "blobs": [from],
                "change": { "kind": "flatten", "percent": 80 } } },
            { "tool": "set_pitch_method", "arguments": { "clip": clip, "method": "psola" } },
        ] }),
    );
    assert_eq!(steps(&r), at + 1, "{batch}");
    let _ = std::fs::remove_dir_all(&dir);
    for _ in 0..steps(&r) - before.undo_count {
        ok(&mut c, "undo", json!({}));
    }
    let back = r.core.ai_song().unwrap();
    assert_eq!(back.song.doc.tracks, before.song.doc.tracks);
}

#[test]
#[cfg_attr(
    windows,
    ignore = "the export's folder is not put in place on Windows yet"
)]
fn the_mix_is_compared_with_a_reference_file() {
    let r = running("ai1-reference");
    let mut c = Client::start(&r.socket);
    let dir = scratch("ai1-reference-in");
    ok(&mut c, "add_track", json!({ "sound": "sine" }));
    let notes: Vec<Value> = (0..4)
        .map(|i| json!({ "start": i * 1920, "length": 1900, "key": 81, "velocity": 110 }))
        .collect();
    ok(&mut c, "write_notes", json!({ "track": 2, "notes": notes }));

    let text = refused(
        &mut c,
        "compare_reference",
        json!({ "from_bar": 1, "to_bar": 1 }),
    );
    assert!(text.contains("参考曲"), "{text}");
    let low = dir.join("low.wav");
    sine_wav(&low, 60.0, 3.0, 2);
    let at = steps(&r);
    let compared = ok(
        &mut c,
        "compare_reference",
        json!({ "from_bar": 1, "to_bar": 1, "file": low }),
    );
    assert_eq!(steps(&r), at, "measuring is no step");
    let bands = compared["bands"].as_array().unwrap();
    assert_eq!(bands.len(), 5, "{compared}");
    assert_eq!(bands[0]["band"], "low");
    let reference_low = bands[0]["reference_share_percent"].as_f64().unwrap();
    assert!(reference_low > 95.0, "a 60 Hz sine is all low: {compared}");
    let song_low = bands[0]["song_share_percent"].as_f64().unwrap();
    assert!(song_low < 5.0, "an A5 sine has next to no low: {compared}");
    assert!(bands[0]["balance_difference_db"].as_f64().unwrap() < -10.0);
    assert_eq!(compared["reference"]["seconds"], 3.0);
    assert!(
        compared["reference"]["lufs"].as_f64().is_some(),
        "{compared}"
    );
    assert!(compared["song"]["lufs"].as_f64().is_some(), "{compared}");
    assert!(compared["lufs_difference"].as_f64().is_some(), "{compared}");

    let octave = ok(
        &mut c,
        "compare_reference",
        json!({ "from_bar": 1, "to_bar": 1, "file": low, "bands": "octave" }),
    );
    assert_eq!(octave["bands"].as_array().unwrap().len(), 10, "{octave}");
    let broken = dir.join("broken.wav");
    std::fs::write(&broken, b"not audio").unwrap();
    let text = refused(
        &mut c,
        "compare_reference",
        json!({ "from_bar": 1, "to_bar": 1, "file": broken }),
    );
    assert!(text.contains("does not read"), "{text}");
    refused(
        &mut c,
        "compare_reference",
        json!({ "from_bar": 1, "to_bar": 1, "file": "relative.wav" }),
    );
    let _ = std::fs::remove_dir_all(&dir);
}
