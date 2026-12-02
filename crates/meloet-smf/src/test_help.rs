//! Test help: the song that the tests of this crate, and of the crates that use it (with the
//! feature `test-help`), build on.

use meloet_model::song::Note;
use meloet_model::{
    BuiltinInstrument, Doc, InstrumentRef, Language, Meter, NewTake, Tempo, TrackId, arrange, edit,
    timeline,
};

pub const BAR: u64 = 7_680;

/// What [`song`] holds.
pub struct Parts {
    pub piano: TrackId,
    pub drums: TrackId,
    pub vocals: TrackId,
    pub bass: TrackId,
    pub empty: TrackId,
}

fn tempo(bpm: u32) -> Tempo {
    Tempo::from_centi(bpm * 100).unwrap()
}

pub(crate) fn note(start: u64, length: u64, key: u8, velocity: u8) -> Note {
    Note {
        start,
        length,
        key,
        velocity,
        from: None,
        made: meloet_model::Made::Person,
    }
}

pub(crate) fn recorded(
    doc: &Doc,
    track: TrackId,
    origin: u64,
    length: u64,
    notes: Vec<Note>,
) -> Doc {
    let take = NewTake {
        origin,
        length,
        notes,
        controls: Vec::new(),
    };
    edit::add_recording(doc, track, vec![take], 0)
        .unwrap()
        .0
        .doc
}

fn keys_track(doc: &Doc, instrument: BuiltinInstrument, name: &str) -> (Doc, TrackId) {
    let instrument = InstrumentRef::Builtin(instrument);
    let (e, id) = edit::add_track(doc, None, instrument, Language::Ja).unwrap();
    (
        edit::rename_track(&e.doc, id, name).map_or(e.doc, |r| r.doc),
        id,
    )
}

/// Four bars: 120 a minute, a ramp from bar 2 down to 60 at bar 3, 100 from bar 4, which is
/// in 3/4. In the order of the tracks: 「ピアノ」 (a note crosses bar 2, one rings past
/// the clip's end, one is past it: the take is longer than the clip), 「ドラム」 (an electronic kit, on bar 2), 「ボーカル」 (a vocal track),
/// 「ベース」 (muted), 「空」 (no clip).
pub fn song() -> (Doc, Parts) {
    let mut doc = Doc::new_default();
    doc.name = "テストの曲".to_owned();
    let piano = doc.tracks[0].id;
    let doc = timeline::set_tempo(&doc, tempo(120)).unwrap().doc;
    let doc = timeline::add_tempo_point(&doc, BAR, tempo(120))
        .unwrap()
        .doc;
    let doc = timeline::set_tempo_ramp(&doc, BAR, true).unwrap().doc;
    let doc = timeline::add_tempo_point(&doc, 2 * BAR, tempo(60))
        .unwrap()
        .doc;
    let doc = timeline::add_tempo_point(&doc, 3 * BAR, tempo(100))
        .unwrap()
        .doc;
    let doc = timeline::add_meter_change(&doc, 3, Meter::new(3, 4).unwrap())
        .unwrap()
        .doc;
    assert!(!doc.timeline.tempo_points[1].ramp);

    let doc = edit::rename_track(&doc, piano, "ピアノ").map_or(doc, |e| e.doc);
    let doc = recorded(
        &doc,
        piano,
        0,
        5 * BAR,
        vec![
            note(0, 960, 60, 100),
            note(BAR - 480, 960, 62, 90),
            note(2 * BAR, 1_920, 64, 80),
            note(4 * BAR - 480, 1_920, 65, 70),
            note(4 * BAR + 960, 480, 67, 70),
        ],
    );
    let clip = doc.tracks[0].clips[0].id;
    let doc = arrange::set_clip_length(&doc, clip, 4 * BAR).unwrap().doc;
    let (doc, drums) = keys_track(&doc, BuiltinInstrument::ElectroKit, "ドラム");
    let hits = (0..8).map(|i| note(i * 960, 400, [36, 38][i as usize % 2], 110));
    let doc = recorded(&doc, drums, BAR, BAR, hits.collect());
    let (e, vocals) = edit::add_vocal_track(&doc, None, Language::Ja).unwrap();
    let doc = edit::rename_track(&e.doc, vocals, "ボーカル").unwrap().doc;
    let (doc, bass) = keys_track(&doc, BuiltinInstrument::FingerBass, "ベース");
    let doc = recorded(&doc, bass, 0, 2 * BAR, vec![note(0, 3_840, 40, 64)]);
    let doc = edit::toggle_mute(&doc, bass).unwrap().doc;
    let (doc, empty) = keys_track(&doc, BuiltinInstrument::GrandPiano, "空");
    let parts = Parts {
        piano,
        drums,
        vocals,
        bass,
        empty,
    };
    (doc, parts)
}
