//! Round 14 M7 in the song file (still version 7): `"song": {"frozen": [3, 5]}`, the ids of
//! the frozen tracks, and `"session": {"baked": [{"track": 3, "key": "9c…" (32 hex
//! digits), "file": "ベース（フリーズ） 12.wav", "uid": "0f…", "frames": 480000, "rate": 48000,
//! "channels": 2, "bits": 32, "start": 7680}]}`, the baked sounds of the frozen tracks: the
//! key of what each was made from, its file in the song's audio folder, and the tick its
//! first frame sounds at. Both are left out when no track is frozen. The baked sound of a
//! track that is not frozen is not saved (it is made again by itself), unless it came in a
//! pack (round 14 X7): `"insured": true`, left out when false. An entry that is not
//! understood, or names no keys track of the song, is skipped; a frozen track with no entry
//! sounds through its instrument until its baked sound is made again.

use std::sync::Arc;

use meloet_model::freeze::{baked_audio_id, mend_frozen};
use meloet_model::{AudioSource, BakeKey, Baked, Doc, Song, TrackId};
use serde::{Deserialize, Serialize};

use super::{hex, unhex, used_audio};

#[derive(Serialize, Deserialize)]
struct BakedFile {
    track: u32,
    key: String,
    file: String,
    uid: String,
    frames: u64,
    rate: u32,
    channels: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    bits: Option<u8>,
    start: u64,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    insured: bool,
}

pub(super) fn frozen_file(doc: &Doc) -> Vec<u32> {
    (doc.frozen.iter())
        .filter(|t| doc.is_frozen(**t))
        .map(|t| t.0)
        .collect()
}

/// Puts the marks of the file on `doc`, those of its keys tracks only.
pub(super) fn frozen_of(ids: Vec<u32>, doc: &mut Doc) {
    doc.frozen = Arc::new(ids.into_iter().map(TrackId).collect());
    mend_frozen(doc);
}

/// The baked sounds a save keeps: those of the frozen tracks, and those that came in a pack.
fn kept(song: &Song) -> impl Iterator<Item = &Baked> {
    (song.session.baked.iter()).filter(|b| b.insured || song.doc.is_frozen(b.track))
}

pub(super) fn baked_file(song: &Song) -> Vec<serde_json::Value> {
    kept(song)
        .map(|b| {
            let file = BakedFile {
                track: b.track.0,
                key: hex(&b.key.0),
                file: b.source.file.clone(),
                uid: hex(&b.source.uid),
                frames: b.source.frames,
                rate: b.source.sample_rate,
                channels: b.source.channels,
                bits: b.source.bits,
                start: b.start,
                insured: b.insured,
            };
            serde_json::to_value(file).expect("a baked sound always serializes")
        })
        .collect()
}

pub(super) fn baked_of(entries: Vec<serde_json::Value>, doc: &Doc) -> Vec<Baked> {
    let mut all: Vec<Baked> = Vec::new();
    for value in entries {
        let Ok(file) = serde_json::from_value::<BakedFile>(value) else {
            continue;
        };
        let track = TrackId(file.track);
        let good = doc.track(track).is_some_and(|t| !t.kind.is_vocal())
            && all.iter().all(|b| b.track != track)
            && file.frames > 0
            && file.rate > 0
            && (1..=2).contains(&file.channels)
            && !file.file.is_empty()
            && !file.file.contains(['/', '\\']);
        let (Some(key), Some(uid), true) = (unhex(&file.key), unhex(&file.uid), good) else {
            continue;
        };
        all.push(Baked {
            track,
            key: BakeKey(key),
            source: Arc::new(AudioSource {
                id: baked_audio_id(track),
                uid,
                file: file.file,
                frames: file.frames,
                sample_rate: file.rate,
                channels: file.channels,
                bits: file.bits,
                sha256: None,
            }),
            start: file.start,
            insured: file.insured,
        });
    }
    all
}

/// The audio files a save puts into the song's folder: what a take of a clip plays
/// ([`used_audio`]), and the baked sounds a save keeps.
pub fn saved_audio(song: &Song) -> Vec<Arc<AudioSource>> {
    let mut all = used_audio(&song.doc);
    all.extend(kept(song).map(|b| b.source.clone()));
    all
}

#[cfg(test)]
mod tests {
    use meloet_model::freeze::freeze_track;
    use meloet_model::{TICKS_PER_QUARTER, TrackId, edit};
    use serde_json::{Value, json};

    use super::super::vocal_tests::vocal_song;
    use super::super::{decode, encode};
    use super::*;

    const KEYS: TrackId = TrackId(1);
    const VOCAL: TrackId = TrackId(40);

    fn baked(track: TrackId) -> Baked {
        Baked {
            track,
            key: BakeKey([0xab; 16]),
            source: Arc::new(AudioSource {
                id: baked_audio_id(track),
                uid: [7; 16],
                file: "ピアノ（フリーズ） 9.wav".to_owned(),
                frames: 96_000,
                sample_rate: 48_000,
                channels: 2,
                bits: Some(32),
                sha256: None,
            }),
            start: 4 * TICKS_PER_QUARTER,
            insured: false,
        }
    }

    /// The song of the vocal tests with a clip on its keys track, which is frozen.
    fn frozen_song() -> Song {
        let mut song = vocal_song();
        let take = meloet_model::NewTake {
            origin: 4 * TICKS_PER_QUARTER,
            length: TICKS_PER_QUARTER,
            notes: Vec::new(),
            controls: Vec::new(),
        };
        song.doc = edit::add_recording(&song.doc, KEYS, vec![take], 0)
            .unwrap()
            .0
            .doc;
        song.doc = freeze_track(&song.doc, KEYS).unwrap().doc;
        song.session.baked = vec![baked(KEYS)];
        song
    }

    #[test]
    fn a_frozen_track_and_its_baked_sound_come_back_and_a_song_without_has_neither_field() {
        let song = frozen_song();
        let bytes = encode(&song);
        let json: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(json["version"], 7);
        assert_eq!(json["song"]["frozen"], json!([1]));
        assert_eq!(
            json["session"]["baked"],
            json!([{
                "track": 1,
                "key": "ab".repeat(16),
                "file": "ピアノ（フリーズ） 9.wav",
                "uid": "07".repeat(16),
                "frames": 96_000,
                "rate": 48_000,
                "channels": 2,
                "bits": 32,
                "start": 7_680,
            }])
        );
        let back = decode(&bytes).unwrap();
        assert!(back.doc.is_frozen(KEYS));
        assert_eq!(back.session.baked, song.session.baked);
        assert_eq!(back, song);
        // The file of the baked sound is put into the song's folder with the others.
        let names: Vec<String> = saved_audio(&song).iter().map(|a| a.file.clone()).collect();
        assert!(names.contains(&"ピアノ（フリーズ） 9.wav".to_owned()));

        let plain = vocal_song();
        let json: Value = serde_json::from_slice(&encode(&plain)).unwrap();
        assert!(json["song"].get("frozen").is_none());
        assert!(json["session"].get("baked").is_none());
        assert_eq!(saved_audio(&plain).len(), used_audio(&plain.doc).len());
    }

    #[test]
    fn the_baked_sound_of_a_track_that_is_not_frozen_is_not_saved() {
        let mut song = vocal_song();
        song.session.baked = vec![baked(KEYS)];
        let json: Value = serde_json::from_slice(&encode(&song)).unwrap();
        assert!(json["session"].get("baked").is_none());
        assert_eq!(saved_audio(&song).len(), used_audio(&song.doc).len());
    }

    #[test]
    fn a_baked_sound_that_came_in_a_pack_is_saved_though_its_track_is_not_frozen() {
        let mut song = vocal_song();
        song.session.baked = vec![Baked {
            insured: true,
            ..baked(KEYS)
        }];
        let bytes = encode(&song);
        let json: Value = serde_json::from_slice(&bytes).unwrap();
        assert!(json["song"].get("frozen").is_none());
        assert_eq!(json["session"]["baked"][0]["insured"], true);
        assert_eq!(decode(&bytes).unwrap().session.baked, song.session.baked);
        let names: Vec<String> = saved_audio(&song).iter().map(|a| a.file.clone()).collect();
        assert!(names.contains(&"ピアノ（フリーズ） 9.wav".to_owned()));
    }

    #[test]
    fn what_is_not_understood_is_skipped() {
        let mut json: Value = serde_json::from_slice(&encode(&frozen_song())).unwrap();
        let good = json["session"]["baked"][0].clone();
        let with = |field: &str, value: Value| {
            let mut entry = good.clone();
            entry[field] = value;
            entry
        };
        json["song"]["frozen"] = json!([1, VOCAL.0, 999]);
        json["session"]["baked"] = json!([
            7,
            with("track", json!(VOCAL.0)),
            with("track", json!(999)),
            with("key", json!("xyz")),
            with("file", json!("../other.wav")),
            with("frames", json!(0)),
            with("channels", json!(3)),
            good,
            // A second one for the same track.
            with("start", json!(0)),
        ]);
        let back = decode(&serde_json::to_vec(&json).unwrap()).unwrap();
        assert_eq!(back.doc.frozen.iter().copied().collect::<Vec<_>>(), [KEYS]);
        assert_eq!(back.session.baked, vec![baked(KEYS)]);

        // A list that is not one is no list.
        json["song"]["frozen"] = json!("all");
        json["session"]["baked"] = json!({"track": 1});
        let back = decode(&serde_json::to_vec(&json).unwrap()).unwrap();
        assert!(back.doc.frozen.is_empty());
        assert!(back.session.baked.is_empty());
    }
}
