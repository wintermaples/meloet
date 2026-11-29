//! Round 14 E4 in the song file: a sound of the song's audio comes back as it was, its file is
//! one the song names and saves, and one that cannot be played reads as the sine wave.

use std::sync::Arc;

use serde_json::{Value, json};

use meloet_model::audio::clips::ImportedAudio;
use meloet_model::audio::record::NewAudio;
use meloet_model::sampler::{add_audio_source, make_sampler};
use meloet_model::{
    InstrumentRef, Kept, KeysForm, Language, SamplerForm, SamplerId, SamplerRef, SliceBy,
    SlicesForm, Song, TrackId,
};

use super::super::{decode, encode, used_audio};

/// A song with two sounds of one file: one on every key (with a loop), one in slices; and a
/// third track that plays the first sound too.
fn song() -> (Song, [TrackId; 3]) {
    let mut song = Song::new_default();
    let file = ImportedAudio {
        audio: NewAudio {
            uid: [9; 16],
            file: "ドラム.wav".to_owned(),
            frames: 96_000,
            sample_rate: 48_000,
            channels: 2,
            bits: Some(24),
        },
        sha256: [4; 32],
        name: "ドラム".to_owned(),
    };
    let (doc, audio) = add_audio_source(&song.doc, file).unwrap();
    let sound = |form| SamplerRef {
        id: SamplerId(0),
        name: "ドラム".into(),
        audio: audio.clone(),
        first_frame: 1_000,
        frames: 90_000,
        form,
        kept: Kept::NONE,
    };
    let keys = SamplerForm::Keys(KeysForm {
        looped: Some((10_000, 20_000)),
        root: 48,
        sustain: 70,
        ..KeysForm::new(90_000)
    });
    let slices = SamplerForm::Slices(SlicesForm {
        by: SliceBy::Beats,
        cuts: Arc::from([0, 24_000, 48_000]),
    });
    let (e, a) = make_sampler(&doc, None, sound(keys), Language::Ja).unwrap();
    let (e, b) = make_sampler(&e.doc, None, sound(slices), Language::Ja).unwrap();
    let mut doc = e.doc;
    let first = doc.tracks[0].id;
    let shared = doc.track(a).unwrap().instrument.clone();
    let mut t = meloet_model::Track::clone(&doc.tracks[0]);
    t.instrument = shared;
    doc.tracks[0] = Arc::new(t);
    song.doc = doc;
    (song, [first, a, b])
}

fn json_of(song: &Song) -> Value {
    serde_json::from_slice(&encode(song)).unwrap()
}

#[test]
fn a_sound_comes_back_as_it_was() {
    let (song, [first, a, b]) = song();
    let read = decode(&encode(&song)).unwrap();
    for t in [first, a, b] {
        assert_eq!(
            read.doc.track(t).unwrap().instrument,
            song.doc.track(t).unwrap().instrument,
            "{t:?}"
        );
    }
    assert!(read.doc.next_id >= song.doc.next_id);
    // The file is named by the song, though no clip plays it.
    assert_eq!(used_audio(&song.doc).len(), 1);
    assert_eq!(read.doc.audio.len(), 1);
}

#[test]
fn the_written_form() {
    let (song, [_, a, b]) = song();
    let v = json_of(&song);
    let tracks = v["song"]["tracks"].as_array().unwrap();
    let of = |id: TrackId| {
        (tracks.iter())
            .find(|t| t["id"] == id.0)
            .map(|t| t["instrument"].clone())
            .unwrap()
    };
    let InstrumentRef::Sampler(s) = &song.doc.track(a).unwrap().instrument else {
        panic!()
    };
    assert_eq!(
        of(a),
        json!({"kind": "sampler", "id": s.id.0, "name": "ドラム", "audio": s.audio.id.0,
               "first": 1000, "frames": 90000,
               "keys": {"start": 0, "end": 90000, "loop": [10000, 20000], "root": 48,
                        "attack": 2, "decay": 300, "sustain": 70, "release": 300}})
    );
    assert_eq!(
        of(b)["slices"],
        json!({"by": "beats", "cuts": [0, 24000, 48000]})
    );
}

/// Edits `field` of the first sampler track's instrument in the written song and reads it.
fn read_with(edit: impl Fn(&mut Value)) -> Song {
    let (song, [_, a, _]) = song();
    let mut v = json_of(&song);
    for t in v["song"]["tracks"].as_array_mut().unwrap() {
        if t["id"] == a.0 {
            edit(&mut t["instrument"]);
        }
    }
    decode(&serde_json::to_vec(&v).unwrap()).unwrap()
}

#[test]
fn one_that_cannot_be_played_is_the_sine_wave() {
    let sine = |song: &Song| {
        let (_, [_, a, _]) = self::song();
        song.doc.track(a).unwrap().instrument == InstrumentRef::SINE
    };
    assert!(sine(&read_with(|i| i["audio"] = json!(9999))));
    assert!(sine(&read_with(|i| i["frames"] = json!(200_000))));
    assert!(sine(&read_with(|i| i["keys"]["end"] = json!(95_000))));
    assert!(sine(&read_with(|i| {
        i["slices"] = json!({"by": "beats", "cuts": [0]});
    })));
    assert!(sine(&read_with(|i| {
        i.as_object_mut().unwrap().remove("keys");
        i["slices"] = json!({"by": "somehow", "cuts": [0]});
    })));
    // Fields a newer meloet writes are kept.
    let kept = read_with(|i| i["shine"] = json!(3));
    let (_, [_, a, _]) = song();
    let InstrumentRef::Sampler(s) = &kept.doc.track(a).unwrap().instrument else {
        panic!()
    };
    assert_eq!(s.kept.text(), Some(r#"{"shine":3}"#));
    assert_eq!(
        json_of(&kept)["song"]["tracks"][1]["instrument"]["shine"],
        3
    );
}

#[test]
fn no_new_id_is_a_sounds() {
    let read = read_with(|i| i["id"] = json!(5_000));
    assert!(read.doc.next_id > 5_000);
}
