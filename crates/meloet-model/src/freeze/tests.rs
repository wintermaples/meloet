use std::sync::Arc;

use super::*;
use crate::automation as auto;
use crate::edit::{add_recording, add_track, add_vocal_track, rename_track};
use crate::effects::EffectKind;
use crate::history::History;
use crate::mixer::{self, Bus, Gain, Pan, StripId};
use crate::song::Note;
use crate::time::Tempo;
use crate::{BuiltinInstrument, InstrumentRef, Language, NewTake, TICKS_PER_QUARTER, timeline};

const T1: TrackId = TrackId(1);
const Q: u64 = TICKS_PER_QUARTER;

/// Piano track 1 with a clip, a reverb in a slot, lanes for the fader and the reverb.
fn song() -> Doc {
    let strip = StripId::Track(T1);
    let mut doc = Doc::new_default();
    let take = NewTake {
        origin: 4 * Q,
        length: 4 * Q,
        notes: vec![Note {
            start: 0,
            length: Q,
            key: 60,
            velocity: 100,
            from: None,
            made: crate::Made::Person,
        }],
        controls: Vec::new(),
    };
    doc = add_recording(&doc, T1, vec![take], 0).unwrap().0.doc;
    doc = mixer::add_effect(&doc, strip, 0, EffectKind::Reverb)
        .unwrap()
        .doc;
    let reverb = doc.insert(strip, 0).unwrap().id;
    for target in [
        AutoTarget::Volume,
        AutoTarget::Insert {
            insert: reverb,
            param: 0,
        },
    ] {
        let (e, lane) = auto::add_lane(&doc, T1, target, false).unwrap();
        let (e, _, _) = auto::add_point(&e.doc, lane, 0, Some(0.25), 0.5).unwrap();
        doc = e.doc;
    }
    doc
}

#[test]
fn freezing_is_one_step_and_undo_takes_the_mark_off() {
    let mut doc = song();
    let mut history = History::new();
    let edit = freeze_track(&doc, T1).unwrap();
    assert_eq!(edit.step, StepKind::Freeze { track: T1 });
    let tracks = doc.tracks.clone();
    history.apply(&mut doc, edit);
    assert!(doc.is_frozen(T1));
    // Nothing else of the song moved.
    assert!(Arc::ptr_eq(&doc.tracks[0], &tracks[0]));
    assert_eq!(history.undo_count(), 1);
    assert_eq!(freeze_track(&doc, T1).unwrap_err(), EditError::Unchanged);

    let edit = unfreeze_track(&doc, T1).unwrap();
    assert_eq!(edit.step, StepKind::Unfreeze { track: T1 });
    history.apply(&mut doc, edit);
    assert!(!doc.is_frozen(T1));
    assert_eq!(unfreeze_track(&doc, T1).unwrap_err(), EditError::Unchanged);
    history.undo(&mut doc);
    assert!(doc.is_frozen(T1));
    history.undo(&mut doc);
    assert!(!doc.is_frozen(T1));
    assert_eq!(doc, song());
}

#[test]
fn what_cannot_be_frozen() {
    let doc = song();
    assert_eq!(can_freeze(&doc, T1), Ok(()));
    assert_eq!(can_freeze(&doc, TrackId(99)), Err(FreezeNo::NoSuchTrack));
    // A track with no clip.
    let synth = InstrumentRef::Builtin(BuiltinInstrument::SynthLead);
    let (e, empty) = add_track(&doc, None, synth, Language::Ja).unwrap();
    assert_eq!(can_freeze(&e.doc, empty), Err(FreezeNo::Nothing));
    let (e, vocal) = add_vocal_track(&e.doc, None, Language::Ja).unwrap();
    assert_eq!(can_freeze(&e.doc, vocal), Err(FreezeNo::WrongKind));
    assert_eq!(
        freeze_track(&e.doc, vocal).unwrap_err(),
        EditError::Unchanged
    );
    // A compressor that listens to another track.
    let strip = StripId::Track(T1);
    let keyed = mixer::add_effect(&e.doc, strip, 1, EffectKind::Compressor)
        .unwrap()
        .doc;
    let keyed = mixer::set_key(&keyed, T1, 1, Some(empty)).unwrap().doc;
    assert_eq!(can_freeze(&keyed, T1), Err(FreezeNo::Keyed));
    let frozen = freeze_track(&doc, T1).unwrap().doc;
    assert_eq!(can_freeze(&frozen, T1), Err(FreezeNo::Already));
}

#[test]
fn the_sound_is_the_clips_the_instrument_the_inserts_and_their_lanes() {
    let doc = song();
    let strip = StripId::Track(T1);
    let same = |after: &Doc| same_sound(&doc, after, T1);

    // The strip stays live: none of it is in the baked sound.
    let mut live = mixer::set_gain(&doc, strip, Gain::from_db(-6.0))
        .unwrap()
        .doc;
    live = mixer::set_pan(&live, strip, Pan::new(-30)).unwrap().doc;
    live = mixer::set_send(&live, T1, Bus::B, Gain::from_db(-10.0))
        .unwrap()
        .doc;
    live = rename_track(&live, T1, "ベース").unwrap().doc;
    let (e, lane) = auto::add_lane(&live, T1, AutoTarget::Pan, false).unwrap();
    live = auto::add_point(&e.doc, lane, Q, Some(0.5), 0.5)
        .unwrap()
        .0
        .doc;
    assert!(same(&live));
    assert_eq!(sound_doc(&doc, T1), sound_doc(&live, T1));
    // The quick answer is the answer of the tracks made.
    for other in [&live, &doc] {
        let (a, b) = (doc.track(T1).unwrap(), other.track(T1).unwrap());
        assert_eq!(same_sound_track(a, b), sound_track(a) == sound_track(b));
    }

    // The slots, their lanes, the instrument and the notes are.
    let slot = mixer::set_param(&doc, strip, 0, EffectKind::Reverb, 0, 0.9)
        .unwrap()
        .doc;
    assert!(!same(&slot));
    assert_ne!(
        sound_track(doc.track(T1).unwrap()),
        sound_track(slot.track(T1).unwrap())
    );
    let more = mixer::add_effect(&doc, strip, 1, EffectKind::Delay)
        .unwrap()
        .doc;
    assert!(!same(&more));
    let lane = doc.tracks[0]
        .automation
        .iter()
        .find(|l| matches!(l.target, AutoTarget::Insert { .. }))
        .unwrap()
        .id;
    let moved = auto::add_point(&doc, lane, Q, Some(0.5), 0.9)
        .unwrap()
        .0
        .doc;
    assert!(!same(&moved));
    let take = NewTake {
        origin: 12 * Q,
        length: Q,
        notes: Vec::new(),
        controls: Vec::new(),
    };
    let notes = add_recording(&doc, T1, vec![take], 0).unwrap().0.doc;
    assert!(!same(&notes));
    assert!(!same_sound(&doc, &Doc::new_default(), TrackId(5)));

    // The tempo is in the sound's song (the notes sound where it puts them).
    let tempo = Tempo::from_centi(14_000).unwrap();
    let faster = timeline::set_tempo(&doc, tempo).unwrap().doc;
    assert!(same(&faster));
    assert_ne!(sound_doc(&doc, T1), sound_doc(&faster, T1));

    // Nothing but the track and the tempo is in it.
    let alone = sound_doc(&live, T1).unwrap();
    assert_eq!(alone.tracks.len(), 1);
    assert_eq!(alone.tracks[0].channel.gain, Gain::UNITY);
    assert!(alone.tracks[0].name.is_empty());
    assert_eq!(alone.tracks[0].automation.len(), 1);
    assert!(alone.returns.get(Bus::A).is_some_and(|r| r.muted));
    assert!(alone.frozen.is_empty());
}

#[test]
fn the_baked_sound_is_a_clip_as_long_as_its_audio_on_the_tempo_there() {
    let doc = song();
    let baked = Baked {
        track: T1,
        key: BakeKey([3; 16]),
        source: Arc::new(AudioSource {
            id: baked_audio_id(T1),
            uid: [9; 16],
            file: "baked.wav".to_owned(),
            frames: 48_000 * 5,
            sample_rate: 48_000,
            channels: 2,
            bits: Some(32),
            sha256: None,
        }),
        start: 4 * Q,
        insured: false,
    };
    // 96 a minute: 5 seconds are 8 quarter notes.
    let clip = baked_clip(&doc, &baked).unwrap();
    assert_eq!((clip.start, clip.end), (4 * Q, 12 * Q));
    let shape = clip.takes.shape().unwrap();
    assert!(!shape.follow);
    assert_eq!((shape.fade_in, shape.fade_out), (0, 0));
    let take = clip.active_audio().unwrap();
    assert_eq!((take.take.first_frame, take.take.frames), (0, 48_000 * 5));
    assert_eq!(bake_span(&doc, T1), TickRange::new(4 * Q, 8 * Q));

    let empty = Baked {
        source: Arc::new(AudioSource {
            frames: 0,
            ..AudioSource::clone(&baked.source)
        }),
        ..baked
    };
    assert!(baked_clip(&doc, &empty).is_none());
}

#[test]
fn a_song_read_from_a_file_keeps_only_the_marks_of_its_keys_tracks() {
    let mut doc = song();
    let (e, vocal) = add_vocal_track(&doc, None, Language::Ja).unwrap();
    doc = e.doc;
    doc.frozen = Arc::new([T1, vocal, TrackId(77)].into_iter().collect());
    assert!(!doc.is_frozen(TrackId(77)));
    mend_frozen(&mut doc);
    assert_eq!(doc.frozen.iter().copied().collect::<Vec<_>>(), [T1]);
}
