use super::super::tests::{A, C, D, E, F, G, chord};
use super::super::{ChordQuality as Q, add_chord, add_key_change};
use super::*;
use crate::notes::{self, WriteAt};
use crate::roll::ScaleMode;
use crate::song::Note;
use crate::tempo_map::MeterChange;
use crate::time::{Meter, TICKS_PER_QUARTER};
use std::sync::Arc;

const BAR: u64 = 4 * TICKS_PER_QUARTER;
const BEAT: u64 = TICKS_PER_QUARTER;

fn note(start: u64, length: u64, key: u8) -> Note {
    Note {
        from: None,
        start,
        length,
        key,
        velocity: 90,
        made: crate::Made::Person,
    }
}

fn with(notes: &[Note]) -> Doc {
    let doc = Doc::new_default();
    notes::write_notes(&doc, WriteAt::Track(TrackId(1)), notes)
        .unwrap()
        .edit
        .doc
}

fn read(doc: &Doc) -> Vec<(u64, Chord)> {
    read_with(doc, None)
}

fn read_with(doc: &Doc, key: Option<SongKey>) -> Vec<(u64, Chord)> {
    let (e, count) = read_chords(doc, TrackId(1), key).unwrap();
    assert_eq!(
        e.step,
        StepKind::ReadChords {
            track: TrackId(1),
            count
        }
    );
    (e.doc.chords.chords.iter())
        .map(|c| (c.tick, c.chord))
        .collect()
}

fn triad(at: u64, length: u64, keys: [u8; 3]) -> Vec<Note> {
    keys.map(|k| note(at, length, k)).to_vec()
}

#[test]
fn a_held_triad_is_its_chord() {
    assert_eq!(
        read(&with(&triad(0, BAR, [60, 64, 67]))),
        [(0, chord(C, Q::Major))]
    );
    assert_eq!(
        read(&with(&triad(0, BAR, [57, 60, 64]))),
        [(0, chord(A, Q::Minor))]
    );
    // An inversion: E in the bass, still C.
    assert_eq!(
        read(&with(&triad(0, BAR, [52, 55, 60]))),
        [(0, chord(C, Q::Major))]
    );
    // Seventh chords with every tone.
    let g7: Vec<Note> = [55, 59, 62, 65].map(|k| note(0, BAR, k)).to_vec();
    assert_eq!(read(&with(&g7)), [(0, chord(G, Q::Seventh))]);
    let dm7: Vec<Note> = [50, 53, 57, 60].map(|k| note(0, BAR, k)).to_vec();
    assert_eq!(read(&with(&dm7)), [(0, chord(D, Q::MinorSeventh))]);
}

#[test]
fn few_notes_read_as_the_simplest_chord() {
    // A power chord: C major comes first of the chords on C.
    assert_eq!(
        read(&with(&[note(0, BAR, 48), note(0, BAR, 55)])),
        [(0, chord(C, Q::Major))]
    );
    // One note.
    assert_eq!(read(&with(&[note(0, BAR, 60)])), [(0, chord(C, Q::Major))]);
    // A short passing B over a held C triad does not make it CM7.
    let mut notes = triad(0, BAR, [60, 64, 67]);
    notes.push(note(BAR / 2, BEAT / 4, 71));
    assert_eq!(read(&with(&notes)), [(0, chord(C, Q::Major))]);
    // C E G A, all as long, C in the bass: the four notes of Am7 win (no sixth chords).
    let c6: Vec<Note> = [48, 64, 67, 69].map(|k| note(0, BAR, k)).to_vec();
    assert_eq!(read(&with(&c6)), [(0, chord(A, Q::MinorSeventh))]);
}

#[test]
fn the_key_breaks_a_tie() {
    let bass_a = with(&[note(0, BAR, 45)]);
    assert_eq!(read(&bass_a), [(0, chord(A, Q::Major))]);
    let c_major = SongKey::new(C, ScaleMode::Major);
    assert_eq!(read_with(&bass_a, c_major), [(0, chord(A, Q::Minor))]);
    // A key change of the lane wins over the key given.
    let (k, _) = add_key_change(&bass_a, 0, SongKey::new(A, ScaleMode::Major).unwrap()).unwrap();
    assert_eq!(read_with(&k.doc, c_major), [(0, chord(A, Q::Major))]);
}

#[test]
fn a_bar_of_two_chords_is_split_at_its_half() {
    let mut notes = triad(0, 2 * BEAT, [60, 64, 67]);
    notes.extend(triad(2 * BEAT, 2 * BEAT, [60, 65, 69]));
    notes.extend(triad(BAR, BAR, [55, 59, 62]));
    assert_eq!(
        read(&with(&notes)),
        [
            (0, chord(C, Q::Major)),
            (2 * BEAT, chord(F, Q::Major)),
            (BAR, chord(G, Q::Major))
        ]
    );
}

#[test]
fn a_bar_of_three_beats_is_not_split() {
    let mut doc = Doc::new_default();
    let mut t = crate::tempo_map::Timeline::clone(&doc.timeline);
    t.meter = Meter::new(3, 4).unwrap();
    doc.timeline = Arc::new(t);
    let mut notes = triad(0, 2 * BEAT, [60, 64, 67]);
    notes.extend(triad(2 * BEAT, BEAT, [60, 65, 69]));
    let doc = notes::write_notes(&doc, WriteAt::Track(TrackId(1)), &notes)
        .unwrap()
        .edit
        .doc;
    assert_eq!(read(&doc).len(), 1);
}

#[test]
fn the_same_chord_again_and_empty_bars_write_nothing() {
    let mut notes = triad(0, BAR, [60, 64, 67]);
    notes.extend(triad(BAR, BAR, [64, 67, 72]));
    notes.extend(triad(3 * BAR, BAR, [57, 60, 64]));
    assert_eq!(
        read(&with(&notes)),
        [(0, chord(C, Q::Major)), (3 * BAR, chord(A, Q::Minor))]
    );
    // A cluster that is no chord: nothing is read.
    let cluster: Vec<Note> = [60, 61, 62, 63].map(|k| note(0, BAR, k)).to_vec();
    assert_eq!(
        read_chords(&with(&cluster), TrackId(1), None).map(drop),
        Err(EditError::Unchanged)
    );
}

#[test]
fn only_the_lanes_chords_over_the_notes_are_replaced() {
    let doc = with(&triad(2 * BAR, BAR, [62, 65, 69]));
    let (e, kept) = add_chord(&doc, 0, chord(E, Q::Minor)).unwrap();
    let (e, gone) = add_chord(&e.doc, 2 * BAR + BEAT, chord(G, Q::Major)).unwrap();
    let (e, after) = add_chord(&e.doc, 3 * BAR, chord(A, Q::Minor)).unwrap();
    let (e, count) = read_chords(&e.doc, TrackId(1), None).unwrap();
    assert_eq!(count, 1);
    let doc = e.doc;
    assert!(doc.chord_mark(kept).is_some());
    assert!(doc.chord_mark(gone).is_none());
    assert!(doc.chord_mark(after).is_some());
    let marks: Vec<(u64, Chord)> = doc
        .chords
        .chords
        .iter()
        .map(|c| (c.tick, c.chord))
        .collect();
    assert_eq!(
        marks,
        [
            (0, chord(E, Q::Minor)),
            (2 * BAR, chord(D, Q::Minor)),
            (3 * BAR, chord(A, Q::Minor))
        ]
    );
    // Reading again changes nothing.
    assert_eq!(
        read_chords(&doc, TrackId(1), None).map(drop),
        Err(EditError::Unchanged)
    );
}

#[test]
fn notes_count_inside_their_clip_only() {
    // A held A under a C triad that the clip's end cuts after one beat: Am, not C.
    let mut doc = with(&[
        note(0, BAR, 45),
        note(0, 4 * BEAT, 48),
        note(0, 4 * BEAT, 52),
    ]);
    let mut notes = triad(0, BEAT, [60, 64, 67]);
    notes.extend(triad(BAR, BAR, [65, 69, 72]));
    doc = notes::write_notes(&doc, WriteAt::Track(TrackId(1)), &notes)
        .unwrap()
        .edit
        .doc;
    let clip = Arc::make_mut(&mut Arc::make_mut(&mut doc.tracks[0]).clips[0]);
    clip.end = BAR;
    assert_eq!(read(&doc), [(0, chord(A, Q::Minor))]);
}

#[test]
fn a_vocal_or_drum_track_or_no_notes_reads_nothing() {
    let doc = Doc::new_default();
    assert_eq!(
        read_chords(&doc, TrackId(1), None).map(drop),
        Err(EditError::Unchanged)
    );
    assert_eq!(
        read_chords(&doc, TrackId(7), None).map(drop),
        Err(EditError::NoSuchTrack(TrackId(7)))
    );
    let mut drums = with(&triad(0, BAR, [36, 38, 42]));
    Arc::make_mut(&mut drums.tracks[0]).instrument =
        crate::InstrumentRef::Builtin(crate::BuiltinInstrument::StudioKit);
    assert_eq!(
        read_chords(&drums, TrackId(1), None).map(drop),
        Err(EditError::NotKeys)
    );
}

#[test]
fn bars_follow_the_meter_changes() {
    let mut doc = Doc::new_default();
    let mut t = crate::tempo_map::Timeline::clone(&doc.timeline);
    t.meter_changes.push(MeterChange {
        bar: 1,
        meter: Meter::new(2, 4).unwrap(),
    });
    doc.timeline = Arc::new(t);
    let mut notes = triad(0, BAR, [60, 64, 67]);
    notes.extend(triad(BAR, BEAT, [60, 65, 69]));
    notes.extend(triad(BAR + BEAT, BEAT, [59, 62, 67]));
    let doc = notes::write_notes(&doc, WriteAt::Track(TrackId(1)), &notes)
        .unwrap()
        .edit
        .doc;
    assert_eq!(
        read(&doc),
        [
            (0, chord(C, Q::Major)),
            (BAR, chord(F, Q::Major)),
            (BAR + BEAT, chord(G, Q::Major))
        ]
    );
}
