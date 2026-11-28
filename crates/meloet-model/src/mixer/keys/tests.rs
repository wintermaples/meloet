use super::*;
use crate::effects::EffectKind;
use crate::history::History;
use crate::mixer::add_effect;
use crate::{BuiltinInstrument, InstrumentRef, Language, edit};

/// A song of three tracks (1, 2, 3), each with a compressor in slot 0 and a gate in slot 1.
fn three() -> Doc {
    let mut doc = Doc::new_default();
    for _ in 0..2 {
        let piano = InstrumentRef::Builtin(BuiltinInstrument::GrandPiano);
        let (e, _) = edit::add_track(&doc, None, piano, Language::Ja).unwrap();
        doc = e.doc;
    }
    let ids: Vec<TrackId> = doc.tracks.iter().map(|t| t.id).collect();
    for id in ids {
        let strip = StripId::Track(id);
        doc = add_effect(&doc, strip, 0, EffectKind::Compressor)
            .unwrap()
            .doc;
        doc = add_effect(&doc, strip, 1, EffectKind::Gate).unwrap().doc;
    }
    doc
}

fn ids(doc: &Doc) -> [TrackId; 3] {
    [0, 1, 2].map(|i| doc.tracks[i].id)
}

fn key_of(doc: &Doc, track: TrackId, slot: usize) -> Option<TrackId> {
    doc.track(track).unwrap().channel.inserts[slot]
        .as_ref()
        .unwrap()
        .key
}

#[test]
fn a_compressor_or_a_gate_listens_to_another_track_as_one_step() {
    let doc = three();
    let [a, b, _] = ids(&doc);
    let e = set_key(&doc, b, 0, Some(a)).unwrap();
    assert_eq!(e.step, StepKind::SetKey { track: b, slot: 0 });
    assert_eq!(key_of(&e.doc, b, 0), Some(a));
    assert_eq!(key_of(&e.doc, b, 1), None);
    let e = set_key(&e.doc, b, 1, Some(a)).unwrap();
    assert_eq!(key_of(&e.doc, b, 1), Some(a));
    assert_eq!(
        set_key(&e.doc, b, 1, Some(a)).unwrap_err(),
        EditError::Unchanged
    );
    let back = set_key(&e.doc, b, 1, None).unwrap();
    assert_eq!(key_of(&back.doc, b, 1), None);
}

#[test]
fn only_a_compressor_or_a_gate_of_a_track_listens_elsewhere() {
    let mut doc = three();
    let [a, b, _] = ids(&doc);
    doc = add_effect(&doc, StripId::Track(b), 2, EffectKind::Reverb)
        .unwrap()
        .doc;
    assert_eq!(
        set_key(&doc, b, 2, Some(a)).unwrap_err(),
        EditError::NoSuchInsert
    );
    assert_eq!(
        set_key(&doc, b, 3, Some(a)).unwrap_err(),
        EditError::NoSuchInsert
    );
    assert_eq!(
        set_key(&doc, b, 0, Some(b)).unwrap_err(),
        EditError::NoSuchTrack(b)
    );
    let gone = TrackId(99);
    assert_eq!(
        set_key(&doc, b, 0, Some(gone)).unwrap_err(),
        EditError::NoSuchTrack(gone)
    );
}

#[test]
fn no_choice_makes_a_track_depend_on_itself() {
    let doc = three();
    let [a, b, c] = ids(&doc);
    // c listens to b, b listens to a: a may not listen to b or c, and c to nothing new but a.
    let doc = set_key(&doc, c, 0, Some(b)).unwrap().doc;
    let doc = set_key(&doc, b, 1, Some(a)).unwrap().doc;
    assert!(depends_on(&doc, c, a));
    assert!(!depends_on(&doc, a, c));
    assert!(!can_listen(&doc, a, b));
    assert!(!can_listen(&doc, a, c));
    assert!(!can_listen(&doc, b, c));
    assert!(can_listen(&doc, c, a));
    assert_eq!(
        set_key(&doc, a, 0, Some(c)).unwrap_err(),
        EditError::NoSuchTrack(c)
    );
    // Two inserts of one track may listen to the same track, or to two.
    let doc = set_key(&doc, c, 1, Some(a)).unwrap().doc;
    assert_eq!(key_of(&doc, c, 0), Some(b));
    assert_eq!(key_of(&doc, c, 1), Some(a));
}

#[test]
fn deleting_the_track_listened_to_brings_the_own_sound_back_in_the_same_step() {
    let doc = three();
    let [a, b, c] = ids(&doc);
    let mut now = doc.clone();
    let mut history = History::new();
    for e in [
        set_key(&now, b, 0, Some(a)).unwrap(),
        set_key(&set_key(&now, b, 0, Some(a)).unwrap().doc, c, 1, Some(a)).unwrap(),
    ] {
        history.apply(&mut now, e);
    }
    let before = now.clone();
    let e = edit::delete_track(&now, a).unwrap();
    history.apply(&mut now, e);
    assert_eq!(key_of(&now, b, 0), None);
    assert_eq!(key_of(&now, c, 1), None);
    assert_eq!(
        history.undo(&mut now),
        Some(StepKind::DeleteTrack { track: a })
    );
    assert_eq!(now, before);
    assert_eq!(key_of(&now, b, 0), Some(a));
    assert_eq!(key_of(&now, c, 1), Some(a));
}

#[test]
fn keys_that_cannot_be_are_dropped_from_a_song_that_was_read() {
    let doc = three();
    let [a, b, c] = ids(&doc);
    let mut doc = set_key(&doc, b, 0, Some(a)).unwrap().doc;
    let put = |doc: &mut Doc, track: TrackId, slot: usize, key: TrackId| {
        let t = doc.tracks.iter_mut().find(|t| t.id == track).unwrap();
        Arc::make_mut(t).channel.inserts[slot].as_mut().unwrap().key = Some(key);
    };
    // A loop (a listens to b, which listens to a), the track itself, one not there, the master.
    put(&mut doc, a, 1, b);
    put(&mut doc, c, 0, c);
    put(&mut doc, c, 1, TrackId(99));
    Arc::make_mut(&mut doc.master).inserts[0]
        .as_mut()
        .unwrap()
        .key = Some(a);
    drop_bad_keys(&mut doc);
    // Of the two that make the loop, the one of the track higher in the song stays.
    assert_eq!(key_of(&doc, a, 1), Some(b));
    assert_eq!(key_of(&doc, b, 0), None);
    assert_eq!(key_of(&doc, c, 0), None);
    assert_eq!(key_of(&doc, c, 1), None);
    assert_eq!(doc.master.inserts[0].as_ref().unwrap().key, None);
}
