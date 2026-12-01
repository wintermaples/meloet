use std::sync::Arc;

use super::*;
use crate::edit::{NewTake, add_recording};
use crate::tempo_map::Timeline;
use crate::time::{Meter, TICKS_PER_QUARTER, Tempo};

const T1: TrackId = TrackId(1);
const Q: u64 = TICKS_PER_QUARTER;
const BAR: u64 = 4 * Q;

fn note(start: u64, length: u64, key: u8) -> Note {
    Note {
        from: None,
        start,
        length,
        key,
        velocity: 100,
        made: crate::Made::Person,
    }
}

/// One clip from `BAR` to `5 × BAR` at 120 (one ms is 3.84 ticks), holding `notes` (from the
/// clip's start).
fn one_clip(mut notes: Vec<Note>) -> (Doc, ClipId) {
    notes.sort_by_key(|n| (n.start, n.key));
    let mut doc = Doc::new_default();
    doc.timeline = Arc::new(Timeline::new(
        Tempo::from_centi(12_000).unwrap(),
        Meter::FOUR_FOUR,
    ));
    let (edit, added) = add_recording(
        &doc,
        T1,
        vec![NewTake {
            origin: BAR,
            length: 4 * BAR,
            notes,
            controls: Vec::new(),
        }],
        0,
    )
    .unwrap();
    (edit.doc, added.clip)
}

/// (start from the clip's start, length, key) of each note, in the take's order.
fn shown(doc: &Doc, clip: ClipId) -> Vec<(i64, u64, u8)> {
    song_notes(doc.clip(clip).unwrap().1)
        .iter()
        .map(|n| (n.start as i64 - BAR as i64, n.length, n.key))
        .collect()
}

fn chord() -> Vec<Note> {
    vec![note(Q, Q, 60), note(Q, Q, 64), note(Q + 30, Q, 67)]
}

#[test]
fn strum_spreads_each_chord_with_the_ends_kept() {
    let (doc, clip) = one_clip([chord(), vec![note(3 * Q, Q, 72)]].concat());
    let e = strum(&doc, clip, &[0, 1, 2, 3], 30, StrumFrom::Top).unwrap();
    // 30 ms = 115.2 ticks, 60 ms = 230.4.
    assert_eq!(
        shown(&e.edit.doc, clip),
        [
            // It started 30 ticks late; its end stays.
            (Q as i64, Q + 30, 67),
            (Q as i64 + 115, Q - 115, 64),
            (Q as i64 + 230, Q - 230, 60),
            (3 * Q as i64, Q, 72),
        ]
    );
    assert_eq!(e.selected, [0, 1, 2, 3]);
    assert_eq!(e.edit.step, StepKind::Strum { clip, count: 4 });

    let e = strum(&doc, clip, &[0, 1, 2], 30, StrumFrom::Bottom).unwrap();
    assert_eq!(
        shown(&e.edit.doc, clip)[..3],
        [
            (Q as i64, Q, 60),
            (Q as i64 + 115, Q - 115, 64),
            (Q as i64 + 230, Q + 30 - 230, 67),
        ]
    );
    // A note alone has nothing to spread.
    assert_eq!(
        strum(&doc, clip, &[3], 30, StrumFrom::Top).unwrap_err(),
        EditError::Unchanged
    );
}

#[test]
fn strum_follows_the_tempo_and_keeps_short_notes_whole() {
    let (mut doc, clip) = one_clip(vec![note(Q, 100, 60), note(Q, 100, 64)]);
    doc.timeline = Arc::new(Timeline::new(
        Tempo::from_centi(6_000).unwrap(),
        Meter::FOUR_FOUR,
    ));
    // At 60, 30 ms = 57.6 ticks; 200 ms = 384, past the end of a 100-tick note.
    let e = strum(&doc, clip, &[0, 1], 30, StrumFrom::Bottom).unwrap();
    assert_eq!(
        shown(&e.edit.doc, clip),
        [(Q as i64, 100, 60), (Q as i64 + 58, 42, 64)]
    );
    let e = strum(&doc, clip, &[0, 1], 200, StrumFrom::Bottom).unwrap();
    assert_eq!(
        shown(&e.edit.doc, clip),
        [(Q as i64, 100, 60), (Q as i64 + 384, 100, 64)]
    );
}

#[test]
fn strum_stops_at_the_clip_end() {
    let end = 4 * BAR;
    let (doc, clip) = one_clip(vec![note(end - 10, 5, 60), note(end - 10, 5, 64)]);
    let e = strum(&doc, clip, &[0, 1], 200, StrumFrom::Bottom).unwrap();
    assert_eq!(
        shown(&e.edit.doc, clip),
        [(end as i64 - 10, 5, 60), (end as i64 - 1, 5, 64)]
    );
}

#[test]
fn jitter_moves_by_whole_ms_and_stays_in_the_clip() {
    let notes: Vec<Note> = (0..8).map(|i| note(i * Q, 10, 60)).collect();
    let (doc, clip) = one_clip(notes);
    let all: Vec<usize> = (0..8).collect();
    let e = jitter_starts(&doc, clip, &all, 10, 3).unwrap();
    let after = shown(&e.edit.doc, clip);
    let before = shown(&doc, clip);
    // Each start moved by the note's random ms, rounded to ticks; the first stops at the clip.
    for (i, b) in before.iter().enumerate() {
        let d = random_delta(3, i, 10);
        let want = (b.0 + (d as f64 * 3.84).round() as i64).max(0);
        assert!(after.iter().any(|a| a.0 == want), "note {i}: {want}");
    }
    assert!(after.iter().all(|a| a.0 >= 0 && a.1 == 10));
    assert_eq!(e.selected.len(), 8);
    assert_eq!(e.edit.step, StepKind::JitterStarts { clip, count: 8 });
    let again = jitter_starts(&doc, clip, &all, 10, 3).unwrap();
    assert_eq!(shown(&again.edit.doc, clip), after);
}

#[test]
fn transpose_moves_together_and_stops_at_the_keys() {
    let (doc, clip) = one_clip(vec![note(0, 10, 60), note(Q, 10, 120)]);
    let e = transpose(&doc, clip, &[0, 1], -12).unwrap();
    assert_eq!(shown(&e.edit.doc, clip), [(0, 10, 48), (Q as i64, 10, 108)]);
    assert_eq!(e.edit.step, StepKind::Transpose { clip, count: 2 });
    // +12 stops at 127 for both: the chord keeps its shape.
    let e = transpose(&doc, clip, &[0, 1], 12).unwrap();
    assert_eq!(shown(&e.edit.doc, clip), [(0, 10, 67), (Q as i64, 10, 127)]);
    let e = transpose(&e.edit.doc, clip, &[0, 1], 1).unwrap_err();
    assert_eq!(e, EditError::Unchanged);
    // Only the picked move.
    let e = transpose(&doc, clip, &[0], 1).unwrap();
    assert_eq!(shown(&e.edit.doc, clip), [(0, 10, 61), (Q as i64, 10, 120)]);
}

#[test]
fn mirror_turns_the_keys_over() {
    let (doc, clip) = one_clip(vec![note(0, 10, 60), note(Q, 10, 64), note(2 * Q, 10, 67)]);
    let e = mirror_keys(&doc, clip, &[0, 1, 2]).unwrap();
    assert_eq!(
        shown(&e.edit.doc, clip),
        [(0, 10, 67), (Q as i64, 10, 63), (2 * Q as i64, 10, 60)]
    );
    assert_eq!(e.edit.step, StepKind::MirrorKeys { clip, count: 3 });
    assert_eq!(e.selected, [0, 1, 2]);
    // One key: nothing to turn over.
    assert_eq!(
        mirror_keys(&doc, clip, &[1]).unwrap_err(),
        EditError::Unchanged
    );
}

#[test]
fn reverse_turns_the_starts_around() {
    let notes = vec![
        note(0, Q, 60),
        note(0, Q, 64),
        note(Q, 10, 62),
        note(3 * Q, 2 * Q, 65),
        note(4 * Q, 10, 70),
    ];
    let (doc, clip) = one_clip(notes);
    // Index 4 is not picked: the span is 0 to 3 Q.
    let e = reverse_starts(&doc, clip, &[0, 1, 2, 3]).unwrap();
    assert_eq!(
        shown(&e.edit.doc, clip),
        [
            (0, 2 * Q, 65),
            (2 * Q as i64, 10, 62),
            (3 * Q as i64, Q, 60),
            (3 * Q as i64, Q, 64),
            (4 * Q as i64, 10, 70),
        ]
    );
    assert_eq!(e.selected, [0, 1, 2, 3]);
    assert_eq!(e.edit.step, StepKind::ReverseStarts { clip, count: 4 });
}
