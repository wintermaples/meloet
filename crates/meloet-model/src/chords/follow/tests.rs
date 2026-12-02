use super::super::tests::{A, C, D, F, G, chord};
use super::super::{ChordQuality as Q, add_chord, delete_chord, move_chord, set_chord, set_follow};
use super::*;
use crate::edit::add_track;
use crate::history::History;
use crate::notes::{self, WriteAt};
use crate::roll::ScaleMode;
use crate::{InstrumentRef, Language, TrackId};

const BAR: u64 = 4 * TICKS_PER_QUARTER;

fn key(root: u8, mode: ScaleMode) -> SongKey {
    SongKey::new(root, mode).unwrap()
}

#[test]
fn a_chord_tone_keeps_its_role_and_moves_with_the_root() {
    let c = chord(C, Q::Major);
    // C → F: up a fourth, the shorter way.
    let f = chord(F, Q::Major);
    let to_f: Vec<u8> = [36, 60, 64, 67]
        .map(|k| followed_key(k, c, f, None))
        .to_vec();
    assert_eq!(to_f, [41, 65, 69, 72]);
    // C → G: down a fourth.
    let g = chord(G, Q::Major);
    let to_g: Vec<u8> = [60, 64, 67].map(|k| followed_key(k, c, g, None)).to_vec();
    assert_eq!(to_g, [55, 59, 62]);
    // C → Am: the third and the fifth take Am's.
    let am = chord(A, Q::Minor);
    let to_am: Vec<u8> = [60, 64, 67].map(|k| followed_key(k, c, am, None)).to_vec();
    assert_eq!(to_am, [57, 60, 64]);
    // A quality only: the third goes down to the minor third, the others stay.
    let cm = chord(C, Q::Minor);
    let to_cm: Vec<u8> = [60, 64, 67].map(|k| followed_key(k, c, cm, None)).to_vec();
    assert_eq!(to_cm, [60, 63, 67]);
    // Sus: the third's role is the 2nd or the 4th.
    assert_eq!(followed_key(64, c, chord(C, Q::Sus4), None), 65);
    assert_eq!(
        followed_key(62, chord(C, Q::Sus2), chord(C, Q::Sus4), None),
        65
    );
    // Dm7 → G7: the minor third to the major third, the seventh to the seventh.
    let dm7 = chord(D, Q::MinorSeventh);
    let g7 = chord(G, Q::Seventh);
    let to_g7: Vec<u8> = [62, 65, 69, 72]
        .map(|k| followed_key(k, dm7, g7, None))
        .to_vec();
    assert_eq!(to_g7, [67, 71, 74, 77]);
}

#[test]
fn a_role_the_new_chord_lacks_goes_to_its_nearest_note() {
    // C7 → C: B♭4 has no seventh to go to; C5 is nearer than A4 or G4.
    assert_eq!(
        followed_key(70, chord(C, Q::Seventh), chord(C, Q::Major), None),
        72
    );
    // C → C7: nothing has the seventh's role before, so the triad stays.
    let to: Vec<u8> = [60, 64, 67]
        .map(|k| followed_key(k, chord(C, Q::Major), chord(C, Q::Seventh), None))
        .to_vec();
    assert_eq!(to, [60, 64, 67]);
}

#[test]
fn other_notes_move_with_the_root_and_stay_in_the_key() {
    let c = chord(C, Q::Major);
    let am = chord(A, Q::Minor);
    let c_major = key(C, ScaleMode::Major);
    // D over C → B over Am, in C major.
    assert_eq!(followed_key(62, c, am, Some(c_major)), 59);
    // B over C → G♯ is out of C major: to the nearer of G and A, the lower.
    assert_eq!(followed_key(71, c, am, Some(c_major)), 67);
    assert_eq!(followed_key(71, c, am, None), 68, "no key: with the root");
    // A note already out of the key just moves.
    assert_eq!(followed_key(61, c, am, Some(c_major)), 58);
    // Add9's ninth has no role: it moves with the root.
    assert_eq!(
        followed_key(62, chord(C, Q::Add9), chord(F, Q::Add9), None),
        67
    );
}

#[test]
fn a_tritone_there_and_back_gives_the_same_keys() {
    let c = chord(C, Q::Major);
    let fs = chord(6, Q::Major);
    let there: Vec<u8> = [60, 64, 67].map(|k| followed_key(k, c, fs, None)).to_vec();
    assert_eq!(there, [66, 70, 73]);
    let back: Vec<u8> = there
        .iter()
        .map(|&k| followed_key(k, fs, c, None))
        .collect();
    assert_eq!(back, [60, 64, 67]);
}

#[test]
fn keys_stay_inside_by_octaves() {
    assert_eq!(
        followed_key(125, chord(C, Q::Major), chord(F, Q::Major), None),
        118
    );
    assert_eq!(
        followed_key(1, chord(C, Q::Major), chord(G, Q::Major), None),
        8
    );
}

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

/// Track 1 (the piano) with a C triad and a low C in bars 0 and 1, following; track 2 with
/// the same, not following. The lane has C at 0 and G at bar 1.
fn song() -> Doc {
    let doc = Doc::new_default();
    let (e, two) = add_track(&doc, None, InstrumentRef::GRAND_PIANO, Language::Ja).unwrap();
    let mut doc = e.doc;
    let bars: Vec<Note> = [0, BAR]
        .into_iter()
        .flat_map(|at| [36, 60, 64, 67].map(|k| note(at, BAR, k)))
        .collect();
    for track in [TrackId(1), two] {
        doc = notes::write_notes(&doc, WriteAt::Track(track), &bars)
            .unwrap()
            .edit
            .doc;
    }
    let (e, _) = add_chord(&doc, 0, chord(C, Q::Major)).unwrap();
    let (e, _) = add_chord(&e.doc, BAR, chord(C, Q::Major)).unwrap();
    set_follow(&e.doc, TrackId(1), true).unwrap().doc
}

fn keys_of(doc: &Doc, track: usize) -> Vec<(u64, u8)> {
    let clip = &doc.tracks[track].clips[0];
    let (up, l) = lifted(clip);
    song_notes(&up)
        .into_iter()
        .map(|n| (n.start - l, n.key))
        .collect()
}

#[test]
fn changing_a_chord_moves_only_the_followers_notes_under_it() {
    let doc = song();
    let second = doc.chords.chords[1].id;
    let take = doc.tracks[0].clips[0].active_take_id();
    let e = set_chord(&doc, second, chord(G, Q::Major), None).unwrap();
    assert_eq!(e.step, StepKind::ChangeChord { chord: second });
    assert_eq!(
        keys_of(&e.doc, 0),
        [
            (0, 36),
            (0, 60),
            (0, 64),
            (0, 67),
            (BAR, 31),
            (BAR, 55),
            (BAR, 59),
            (BAR, 62)
        ]
    );
    assert_eq!(keys_of(&e.doc, 1), keys_of(&doc, 1), "not following");
    let clip = &e.doc.tracks[0].clips[0];
    assert_ne!(clip.active_take_id(), take, "a new take");
    assert_eq!(clip.keys().len(), doc.tracks[0].clips[0].keys().len());

    // Undo puts the notes back with the chord.
    let mut now = doc.clone();
    let mut h = History::default();
    h.apply(&mut now, e);
    h.undo(&mut now);
    assert_eq!(keys_of(&now, 0), keys_of(&doc, 0));
    assert_eq!(now.tracks[0].clips[0].active_take_id(), take);
}

#[test]
fn writing_a_chord_moves_nothing_and_moving_or_deleting_one_does() {
    let doc = song();
    let first = doc.chords.chords[0].id;
    let second = doc.chords.chords[1].id;
    // Bar 1 under F.
    let f = set_chord(&doc, second, chord(F, Q::Major), None)
        .unwrap()
        .doc;
    assert_eq!(
        keys_of(&f, 0)[4..],
        [(BAR, 41), (BAR, 65), (BAR, 69), (BAR, 72)]
    );
    // A new chord in bar 2 has nothing under it to move, and one in bar 0 moves nothing.
    let (written, _) = add_chord(&f, BAR / 2, chord(A, Q::Minor)).unwrap();
    assert_eq!(keys_of(&written.doc, 0), keys_of(&f, 0));

    // Deleting F: bar 1 is under C again.
    let deleted = delete_chord(&f, second, None).unwrap().doc;
    assert_eq!(keys_of(&deleted, 0), keys_of(&doc, 0));
    // Deleting the first: bar 0 has no chord left, so its notes stay.
    let deleted = delete_chord(&f, first, None).unwrap().doc;
    assert_eq!(keys_of(&deleted, 0), keys_of(&f, 0));
    // Moving F to bar 2: bar 1 is under C again.
    let moved = move_chord(&f, second, 2 * BAR, None).unwrap().doc;
    assert_eq!(keys_of(&moved, 0), keys_of(&doc, 0));
}

#[test]
fn a_note_played_a_little_early_counts_in_the_next_chord() {
    let doc = song();
    let early = notes::write_notes(
        &doc,
        WriteAt::Track(TrackId(1)),
        &[note(BAR - 100, 400, 76)],
    )
    .unwrap()
    .edit
    .doc;
    let second = doc.chords.chords[1].id;
    let e = set_chord(&early, second, chord(F, Q::Major), None).unwrap();
    let moved: Vec<(u64, u8)> = (keys_of(&e.doc, 0).into_iter())
        .filter(|&(t, _)| t == BAR - 100)
        .collect();
    assert_eq!(
        moved,
        [(BAR - 100, 81)],
        "E5 the third of C → A5 the third of F"
    );
}

#[test]
fn two_notes_brought_onto_one_key_become_one() {
    let doc = Doc::new_default();
    let doc = notes::write_notes(
        &doc,
        WriteAt::Track(TrackId(1)),
        &[note(0, BAR, 60), note(0, BAR, 70), note(0, BAR, 72)],
    )
    .unwrap()
    .edit
    .doc;
    let (e, id) = add_chord(&doc, 0, chord(C, Q::Seventh)).unwrap();
    let doc = set_follow(&e.doc, TrackId(1), true).unwrap().doc;
    let e = set_chord(&doc, id, chord(C, Q::Major), None).unwrap();
    assert_eq!(keys_of(&e.doc, 0), [(0, 60), (0, 72)]);
}

#[test]
fn the_key_of_the_lane_keeps_other_notes_in_it() {
    let doc = Doc::new_default();
    let doc = notes::write_notes(
        &doc,
        WriteAt::Track(TrackId(1)),
        &[note(0, BAR, 60), note(BAR / 2, BAR / 2, 71)],
    )
    .unwrap()
    .edit
    .doc;
    let (e, id) = add_chord(&doc, 0, chord(C, Q::Major)).unwrap();
    let doc = set_follow(&e.doc, TrackId(1), true).unwrap().doc;
    // With the piano roll's C major given.
    let e = set_chord(&doc, id, chord(A, Q::Minor), Some(key(C, ScaleMode::Major))).unwrap();
    assert_eq!(keys_of(&e.doc, 0), [(0, 57), (BAR / 2, 67)]);
    // A key change of the lane wins over what is given.
    let (k, _) = super::super::add_key_change(&doc, 0, key(A, ScaleMode::HarmonicMinor)).unwrap();
    let e = set_chord(
        &k.doc,
        id,
        chord(A, Q::Minor),
        Some(key(C, ScaleMode::Major)),
    )
    .unwrap();
    assert_eq!(
        keys_of(&e.doc, 0),
        [(0, 57), (BAR / 2, 68)],
        "G♯ is in A harmonic minor"
    );
}
