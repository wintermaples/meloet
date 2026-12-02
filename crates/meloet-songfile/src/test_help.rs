//! Test help: songs that the tests of this crate, and of the crates that use it (with the
//! feature `test-help`), build on.

use std::sync::Arc;

use meloet_model::{
    AudioId, AudioShape, AudioSource, AudioTake, Clip, ClipGain, ClipId, ClipTake, ClipTakes, Doc,
    InstrumentRef, PitchMethod, Song, SourceTempo, TakeId, Tempo, TempoPoint, Track, TrackColor,
    TrackId, TrackKind, VocalInput,
};

use crate::{NO_INSERT_ID, give_insert_ids, inserts_mut};

const Q: u64 = meloet_model::TICKS_PER_QUARTER;
const BAR: u64 = 4 * Q;

/// Gives every insert of `doc` an id from `doc.next_id`, as a file that has none is read. For
/// songs put together by hand around a new song, whose inserts have the ids 1 to 3.
pub fn renumber_inserts(doc: &mut Doc) {
    for insert in inserts_mut(doc) {
        insert.id = NO_INSERT_ID;
    }
    give_insert_ids(doc, |_| false).expect("ids are left");
}

/// The new song with a vocal track (id 40) below the piano: two clips that share an audio
/// file, the first with two takes, one of them recorded inside a tempo ramp.
pub fn vocal_song() -> Song {
    let mut song = Song::new_default();
    let tempo = song.doc.timeline.tempo;
    let source = |id: u32, file: &str, sha256: Option<[u8; 32]>| {
        Arc::new(AudioSource {
            id: AudioId(id),
            uid: std::array::from_fn(|i| (id as u8).wrapping_mul(17).wrapping_add(i as u8)),
            file: file.to_owned(),
            frames: 960_000,
            sample_rate: 48_000,
            channels: 1,
            // A file brought in may be of a kind with no bits (mp3).
            bits: sha256.is_none().then_some(24),
            sha256,
        })
    };
    let recorded = source(50, "歌 テイク 1.wav", None);
    let brought = source(51, "ドラム.wav", Some([0xab; 32]));
    let take = |id: u32, source: &Arc<AudioSource>, first_frame: u64, sync| {
        Arc::new(AudioTake {
            id: TakeId(id),
            source: source.clone(),
            first_frame,
            frames: 240_000,
            sync,
            fixes: Vec::new(),
            warp: Vec::new(),
        })
    };
    let plain = Some(SourceTempo {
        tempo,
        head_ramp: false,
        points: Vec::new(),
    });
    let ramped = Some(SourceTempo {
        tempo,
        head_ramp: true,
        points: vec![TempoPoint {
            tick: 2 * BAR,
            tempo: Tempo::from_centi(12_000).unwrap(),
            ramp: false,
        }],
    });
    let (t52, t53, t54) = (
        take(52, &recorded, 1_234, plain),
        take(53, &recorded, 480_000, ramped),
        take(54, &brought, 0, None),
    );
    let clip = |id: u32, start: u64, takes: Vec<(Arc<AudioTake>, i64)>, active, shape| {
        Arc::new(Clip {
            id: ClipId(id),
            name: format!("歌 テイク {id}"),
            start,
            end: start + 4 * BAR,
            takes: ClipTakes::Vocal {
                takes: (takes.into_iter())
                    .map(|(take, offset)| ClipTake { take, offset })
                    .collect(),
                shape,
            },
            active,
            comp: Vec::new(),
            level: meloet_model::ClipLevel::NONE,
        })
    };
    let shaped = AudioShape {
        fade_in: 240,
        fade_out: Q,
        gain: ClipGain::from_db(-3.0).unwrap(),
        follow: false,
        semitones: -2,
        cents: 15,
        keep_formant: false,
        tune: None,
        method: PitchMethod::Psola,
    };
    let keys = Track::clone(&song.doc.tracks[0]);
    song.doc.tracks.push(Arc::new(Track {
        id: TrackId(40),
        name: "歌".to_owned(),
        color: TrackColor::for_index(1),
        kind: TrackKind::Vocal {
            input: VocalInput::Stereo12,
        },
        instrument: InstrumentRef::SINE,
        sends: meloet_model::NO_SENDS,
        clips: vec![
            clip(
                41,
                4 * BAR,
                vec![(t52.clone(), 0), (t53, -(Q as i64))],
                1,
                AudioShape::RECORDED,
            ),
            // The same take in a second clip, as after a cut.
            clip(42, 8 * BAR, vec![(t52, -(4 * BAR as i64))], 0, shaped),
            clip(43, 16 * BAR, vec![(t54, 0)], 0, AudioShape::RECORDED),
        ],
        ..keys
    }));
    song.doc.audio = Arc::new(vec![recorded, brought]);
    song.doc.next_id = 60;
    song
}

#[cfg(test)]
pub(crate) use meloet_testkit::temp_dir;
