use super::*;
use crate::history::History;
use crate::notes::{self, WriteAt};
use crate::sections;
use crate::song::Note;
use crate::tempo_map::MeterChange;
use crate::time::{Meter, TICKS_PER_QUARTER};

const BAR: u64 = 4 * TICKS_PER_QUARTER;
const BEAT: u64 = TICKS_PER_QUARTER;

pub(super) fn chord(root: u8, quality: ChordQuality) -> Chord {
    Chord::new(root, quality).unwrap()
}

pub(super) const C: u8 = 0;
pub(super) const D: u8 = 2;
pub(super) const E: u8 = 4;
pub(super) const F: u8 = 5;
pub(super) const G: u8 = 7;
pub(super) const A: u8 = 9;

fn marks(doc: &Doc) -> Vec<(u64, Chord)> {
    (doc.chords.chords.iter())
        .map(|c| (c.tick, c.chord))
        .collect()
}

/// A song whose first track has one clip from 0 to the end of bar `bars`, a note in its
/// first and its last bar.
fn with_clip(bars: u64) -> Doc {
    let doc = Doc::new_default();
    let note = |bar: u64| Note {
        from: None,
        start: bar * BAR,
        length: BAR,
        key: 60,
        velocity: 100,
        made: crate::Made::Person,
    };
    let written =
        notes::write_notes(&doc, WriteAt::Track(TrackId(1)), &[note(0), note(bars - 1)]).unwrap();
    let mut doc = written.edit.doc;
    Arc::make_mut(&mut Arc::make_mut(&mut doc.tracks[0]).clips[0]).end = bars * BAR;
    assert_eq!(sections::last_clip_end(&doc), bars * BAR);
    doc
}

#[test]
fn the_tones_of_each_kind() {
    let c = |q| -> Vec<u8> { chord(C, q).pitch_classes().collect() };
    assert_eq!(c(ChordQuality::Major), [0, 4, 7]);
    assert_eq!(c(ChordQuality::Minor), [0, 3, 7]);
    assert_eq!(c(ChordQuality::Dim), [0, 3, 6]);
    assert_eq!(c(ChordQuality::Aug), [0, 4, 8]);
    assert_eq!(c(ChordQuality::Sus2), [0, 2, 7]);
    assert_eq!(c(ChordQuality::Sus4), [0, 5, 7]);
    assert_eq!(c(ChordQuality::Seventh), [0, 4, 7, 10]);
    assert_eq!(c(ChordQuality::MajorSeventh), [0, 4, 7, 11]);
    assert_eq!(c(ChordQuality::MinorSeventh), [0, 3, 7, 10]);
    assert_eq!(c(ChordQuality::HalfDim), [0, 3, 6, 10]);
    assert_eq!(c(ChordQuality::DimSeventh), [0, 3, 6, 9]);
    assert_eq!(c(ChordQuality::Add9), [0, 4, 7, 2]);
    let a7: Vec<u8> = chord(A, ChordQuality::Seventh).pitch_classes().collect();
    assert_eq!(a7, [9, 1, 4, 7]);
    assert!(chord(A, ChordQuality::Minor).has(72), "C5 is in Am");
    assert_eq!(chord(A, ChordQuality::Minor).role_of(64), Some(2));
    assert_eq!(
        chord(C, ChordQuality::Add9).role_of(62),
        None,
        "the ninth has no role"
    );
    assert_eq!(Chord::new(12, ChordQuality::Major), None);
    assert_eq!(ChordQuality::ALL.len(), 12);
    let g = SongKey::new(G, ScaleMode::Major).unwrap();
    assert!(g.contains(66) && !g.contains(65));
    assert_eq!(SongKey::new(12, ScaleMode::Major), None);
}

#[test]
fn chords_are_written_changed_moved_and_deleted() {
    let doc = Doc::new_default();
    let (e, a) = add_chord(&doc, 2 * BAR, chord(F, ChordQuality::Major)).unwrap();
    assert_eq!(e.step, StepKind::WriteChord { chord: a });
    assert_eq!(e.doc.next_id, doc.next_id + 1);
    let (e, b) = add_chord(&e.doc, 0, chord(C, ChordQuality::Major)).unwrap();
    let doc = e.doc;
    assert_eq!(
        marks(&doc),
        [
            (0, chord(C, ChordQuality::Major)),
            (2 * BAR, chord(F, ChordQuality::Major))
        ]
    );
    assert_eq!(
        add_chord(&doc, 0, chord(G, ChordQuality::Major)),
        Err(EditError::Unchanged)
    );
    assert_eq!(
        add_chord(&doc, MAX_TICK + 1, chord(G, ChordQuality::Major)),
        Err(EditError::OffTheSong)
    );

    let e = set_chord(&doc, b, chord(A, ChordQuality::Minor), None).unwrap();
    assert_eq!(e.step, StepKind::ChangeChord { chord: b });
    assert_eq!(
        e.doc.chord_mark(b).unwrap().chord,
        chord(A, ChordQuality::Minor)
    );
    assert_eq!(
        set_chord(&doc, b, chord(C, ChordQuality::Major), None),
        Err(EditError::Unchanged)
    );
    assert_eq!(
        set_chord(&doc, ChordId(999), chord(C, ChordQuality::Major), None),
        Err(EditError::NoSuchPoint)
    );

    let e = move_chord(&doc, b, 3 * BAR, None).unwrap();
    assert_eq!(e.step, StepKind::MoveChord { chord: b });
    assert_eq!(
        marks(&e.doc),
        [
            (2 * BAR, chord(F, ChordQuality::Major)),
            (3 * BAR, chord(C, ChordQuality::Major))
        ]
    );
    // Onto the other chord: that one goes.
    let e = move_chord(&doc, b, 2 * BAR, None).unwrap();
    assert_eq!(marks(&e.doc), [(2 * BAR, chord(C, ChordQuality::Major))]);
    assert_eq!(e.doc.chord_mark(a), None);
    assert_eq!(move_chord(&doc, b, 0, None), Err(EditError::Unchanged));

    let e = delete_chord(&doc, a, None).unwrap();
    assert_eq!(e.step, StepKind::DeleteChord { chord: a });
    assert_eq!(marks(&e.doc), [(0, chord(C, ChordQuality::Major))]);
    assert_eq!(delete_chord(&doc, a, None).map(drop), Ok(()));
    assert_eq!(
        delete_chord(&doc, ChordId(999), None),
        Err(EditError::NoSuchPoint)
    );
}

#[test]
fn a_chord_lasts_until_the_next_and_the_last_until_the_song_ends() {
    let doc = with_clip(6);
    let map = TempoMap::new(&doc.timeline);
    assert_eq!(chord_at(&doc, &map, 0), None);
    let (e, a) = add_chord(&doc, BAR, chord(C, ChordQuality::Major)).unwrap();
    let (e, b) = add_chord(&e.doc, 2 * BAR + 2 * BEAT, chord(G, ChordQuality::Major)).unwrap();
    let doc = e.doc;
    let spans = chord_spans(&doc, &map);
    assert_eq!(
        spans,
        [
            ChordSpan {
                id: a,
                tick: BAR,
                end: 2 * BAR + 2 * BEAT,
                chord: chord(C, ChordQuality::Major)
            },
            ChordSpan {
                id: b,
                tick: 2 * BAR + 2 * BEAT,
                end: 6 * BAR,
                chord: chord(G, ChordQuality::Major)
            },
        ]
    );
    assert_eq!(chord_at(&doc, &map, BAR - 1), None);
    assert_eq!(chord_at(&doc, &map, BAR).unwrap().id, a);
    assert_eq!(chord_at(&doc, &map, 2 * BAR + 2 * BEAT - 1).unwrap().id, a);
    assert_eq!(chord_at(&doc, &map, 2 * BAR + 2 * BEAT).unwrap().id, b);
    assert_eq!(chord_at(&doc, &map, 6 * BAR - 1).unwrap().id, b);
    assert_eq!(chord_at(&doc, &map, 6 * BAR), None, "after the song's end");
    let ids = |v: Vec<ChordSpan>| v.into_iter().map(|s| s.id).collect::<Vec<_>>();
    assert_eq!(ids(chords_in(&doc, &map, 0, BAR)), []);
    assert_eq!(ids(chords_in(&doc, &map, 0, BAR + 1)), [a]);
    assert_eq!(ids(chords_in(&doc, &map, 2 * BAR, 3 * BAR)), [a, b]);
    assert_eq!(ids(chords_in(&doc, &map, 3 * BAR, 9 * BAR)), [b]);
    assert_eq!(ids(chords_in(&doc, &map, 6 * BAR, 9 * BAR)), []);

    // Past the song's end, the last chord still lasts to the end of its bar.
    let (e, c) = add_chord(&doc, 8 * BAR + BEAT, chord(F, ChordQuality::Major)).unwrap();
    let span = chord_at(&e.doc, &map, 8 * BAR + BEAT).unwrap();
    assert_eq!((span.id, span.end), (c, 9 * BAR));
    // A song with no clips: to the end of the bar.
    let empty = Doc::new_default();
    let (e, _) = add_chord(&empty, 0, chord(C, ChordQuality::Major)).unwrap();
    assert_eq!(chord_spans(&e.doc, &map)[0].end, BAR);
}

#[test]
fn key_changes_hold_until_the_next() {
    let doc = Doc::new_default();
    assert_eq!(key_at(&doc, 0), None);
    let g = SongKey::new(G, ScaleMode::Major).unwrap();
    let am = SongKey::new(A, ScaleMode::Minor).unwrap();
    let (e, k) = add_key_change(&doc, 4 * BAR, g).unwrap();
    assert_eq!(e.step, StepKind::WriteKeyChange { key: k });
    let (e, _) = add_key_change(&e.doc, 0, SongKey::new(C, ScaleMode::Major).unwrap()).unwrap();
    let doc = e.doc;
    assert_eq!(key_at(&doc, 4 * BAR - 1).unwrap().root(), C);
    assert_eq!(key_at(&doc, 4 * BAR), Some(g));
    assert_eq!(key_at(&doc, MAX_TICK), Some(g));
    assert_eq!(add_key_change(&doc, 0, g), Err(EditError::Unchanged));

    let e = set_key_change(&doc, k, am).unwrap();
    assert_eq!(e.step, StepKind::ChangeKeyChange { key: k });
    assert_eq!(key_at(&e.doc, 5 * BAR), Some(am));
    assert_eq!(set_key_change(&doc, k, g), Err(EditError::Unchanged));
    let e = move_key_change(&doc, k, 0).unwrap();
    assert_eq!(e.step, StepKind::MoveKeyChange { key: k });
    assert_eq!(e.doc.chords.keys.len(), 1, "the one at 0 went");
    assert_eq!(key_at(&e.doc, 0), Some(g));
    let e = delete_key_change(&doc, k).unwrap();
    assert_eq!(e.step, StepKind::DeleteKeyChange { key: k });
    assert_eq!(key_at(&e.doc, 9 * BAR).unwrap().root(), C);
    assert_eq!(
        delete_key_change(&doc, KeyChangeId(999)),
        Err(EditError::NoSuchPoint)
    );
}

#[test]
fn only_a_keys_track_that_is_not_drums_follows() {
    let doc = Doc::new_default();
    let e = set_follow(&doc, TrackId(1), true).unwrap();
    assert_eq!(
        e.step,
        StepKind::FollowChords {
            track: TrackId(1),
            on: true
        }
    );
    assert!(e.doc.chords.followers.contains(&TrackId(1)));
    assert_eq!(
        set_follow(&e.doc, TrackId(1), true),
        Err(EditError::Unchanged)
    );
    let off = set_follow(&e.doc, TrackId(1), false).unwrap();
    assert!(off.doc.chords.followers.is_empty());
    assert_eq!(
        set_follow(&doc, TrackId(9), true),
        Err(EditError::NoSuchTrack(TrackId(9)))
    );
    let mut drums = doc.clone();
    let t = Arc::make_mut(&mut drums.tracks[0]);
    t.instrument = crate::InstrumentRef::Builtin(crate::BuiltinInstrument::StudioKit);
    assert_eq!(
        set_follow(&drums, TrackId(1), true),
        Err(EditError::NotKeys)
    );
}

#[test]
fn placed_chords_replace_those_in_their_range() {
    let doc = Doc::new_default();
    let (e, _) = add_chord(&doc, 0, chord(C, ChordQuality::Major)).unwrap();
    let (e, _) = add_chord(&e.doc, 2 * BAR, chord(D, ChordQuality::Minor)).unwrap();
    let (e, kept) = add_chord(&e.doc, 8 * BAR, chord(E, ChordQuality::Minor)).unwrap();
    let doc = e.doc;
    let (new, count) = place_chords(
        &doc,
        BAR,
        5 * BAR,
        &[
            (BAR, chord(C, ChordQuality::Major)),
            (2 * BAR, chord(F, ChordQuality::Major)),
            (3 * BAR, chord(G, ChordQuality::Major)),
            (4 * BAR, chord(G, ChordQuality::Major)),
            (9 * BAR, chord(A, ChordQuality::Minor)),
        ],
    )
    .unwrap();
    // The C at bar 1 is the one sounding before; the second G is the one before it.
    assert_eq!(count, 2);
    assert_eq!(
        marks(&new),
        [
            (0, chord(C, ChordQuality::Major)),
            (2 * BAR, chord(F, ChordQuality::Major)),
            (3 * BAR, chord(G, ChordQuality::Major)),
            (8 * BAR, chord(E, ChordQuality::Minor)),
        ]
    );
    assert!(new.chord_mark(kept).is_some());
    assert_eq!(new.next_id, doc.next_id + 2);
}

#[test]
fn undo_brings_the_lane_back() {
    let mut doc = Doc::new_default();
    let mut h = History::default();
    let (e, a) = add_chord(&doc, 0, chord(C, ChordQuality::Major)).unwrap();
    h.apply(&mut doc, e);
    let e = set_chord(&doc, a, chord(A, ChordQuality::Minor), None).unwrap();
    h.apply(&mut doc, e);
    let e = set_follow(&doc, TrackId(1), true).unwrap();
    h.apply(&mut doc, e);
    assert_eq!(
        h.undo(&mut doc),
        Some(StepKind::FollowChords {
            track: TrackId(1),
            on: true
        })
    );
    assert!(doc.chords.followers.is_empty());
    assert_eq!(h.undo(&mut doc), Some(StepKind::ChangeChord { chord: a }));
    assert_eq!(marks(&doc), [(0, chord(C, ChordQuality::Major))]);
    assert_eq!(h.undo(&mut doc), Some(StepKind::WriteChord { chord: a }));
    assert!(doc.chords.is_empty());
}

#[test]
fn sections_move_copy_and_keep_chords() {
    let doc = with_clip(8);
    let (e, a) = add_chord(&doc, 0, chord(C, ChordQuality::Major)).unwrap();
    let (e, b) = add_chord(&e.doc, BAR, chord(F, ChordQuality::Major)).unwrap();
    let (e, _) = add_chord(&e.doc, 3 * BAR, chord(G, ChordQuality::Major)).unwrap();
    let g = SongKey::new(G, ScaleMode::Major).unwrap();
    let (e, k) = add_key_change(&e.doc, BAR, g).unwrap();
    let doc = e.doc;
    let c = chord(C, ChordQuality::Major);
    let f = chord(F, ChordQuality::Major);
    let gg = chord(G, ChordQuality::Major);

    // Two empty bars at bar 1: the C goes on through them, F follows.
    let put = sections::insert_time(&doc, BAR, 2).unwrap();
    assert_eq!(marks(&put), [(0, c), (3 * BAR, f), (5 * BAR, gg)]);
    assert_eq!(put.chord_mark(b).unwrap().tick, 3 * BAR);
    assert_eq!(put.key_change(k).unwrap().tick, 3 * BAR);

    // Bars 1 and 2 (from 0) taken out: F was sounding at bar 2, and stays there.
    let taken = sections::remove_time(&doc, 2 * BAR, 3 * BAR).unwrap();
    assert_eq!(marks(&taken), [(0, c), (BAR, f), (2 * BAR, gg)]);
    // Bar 0 taken out: what started bar 1 is at 0.
    let taken = sections::remove_time(&doc, 0, BAR).unwrap();
    assert_eq!(marks(&taken), [(0, f), (2 * BAR, gg)]);
    assert_eq!(key_at(&taken, 0), Some(g));
    // From the middle of F's span to the middle of nothing: the seam gets F back.
    let taken = sections::remove_time(&doc, BAR, 2 * BAR).unwrap();
    assert_eq!(marks(&taken), [(0, c), (BAR, f), (2 * BAR, gg)]);

    // Bars 0 and 1 copied after themselves.
    let copied = sections::duplicate_range(&doc, 0, 2 * BAR).unwrap();
    assert_eq!(
        marks(&copied),
        [(0, c), (BAR, f), (2 * BAR, c), (3 * BAR, f), (5 * BAR, gg)]
    );
    assert_eq!(copied.chord_mark(a).unwrap().tick, 0);
    let keys: Vec<u64> = copied.chords.keys.iter().map(|k| k.tick).collect();
    assert_eq!(keys, [BAR, 3 * BAR]);
}

#[test]
fn a_meter_change_moves_with_chord_reading_bars() {
    let mut doc = Doc::new_default();
    let mut t = crate::tempo_map::Timeline::clone(&doc.timeline);
    t.meter_changes.push(MeterChange {
        bar: 1,
        meter: Meter::new(3, 4).unwrap(),
    });
    doc.timeline = Arc::new(t);
    let map = TempoMap::new(&doc.timeline);
    let (e, _) = add_chord(&doc, BAR, chord(C, ChordQuality::Major)).unwrap();
    assert_eq!(chord_spans(&e.doc, &map)[0].end, BAR + 3 * BEAT);
}
