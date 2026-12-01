use std::collections::BTreeMap;

use super::*;
use crate::TrackId;
use crate::chords::{ChordQuality, add_chord};
use crate::edit::{NewTake, add_recording};
use crate::notes::splitmix64;
use crate::playback::{PlayKind, track_events};
use crate::song::Note;

const Q: u64 = TICKS_PER_QUARTER;
const BAR: u64 = 4 * Q;

/// Ticks of `ms` at the first song's 96 quarter notes a minute.
fn ms(ms: u64) -> u64 {
    (ms as f64 * 96.0 * Q as f64 / 60_000.0).round() as u64
}

fn chord(root: u8, quality: ChordQuality) -> Chord {
    Chord::new(root, quality).unwrap()
}

const C: (u8, ChordQuality) = (0, ChordQuality::Major);
const G: (u8, ChordQuality) = (7, ChordQuality::Major);
const A_MINOR: (u8, ChordQuality) = (9, ChordQuality::Minor);

/// A clip [BAR, 5 BAR) of one take. Notes are (start, length, key) and the pedal (tick, value),
/// at song positions; chords go on the lane.
fn song(
    notes: &[(u64, u64, u8)],
    pedal: &[(u64, u8)],
    chords: &[(u64, (u8, ChordQuality))],
) -> (Doc, ClipId) {
    let mut notes: Vec<Note> = (notes.iter())
        .map(|&(start, length, key)| Note {
            start: start - BAR,
            length,
            key,
            velocity: 90,
            from: None,
            made: crate::Made::Person,
        })
        .collect();
    notes.sort_by_key(|n| (n.start, n.key));
    let controls = (pedal.iter())
        .map(|&(tick, value)| ControlPoint {
            tick: tick - BAR,
            value: ControlValue::Cc {
                number: CC_SUSTAIN,
                value,
            },
        })
        .collect();
    let (e, added) = add_recording(
        &Doc::new_default(),
        TrackId(1),
        vec![NewTake {
            origin: BAR,
            length: 4 * BAR,
            notes,
            controls,
        }],
        0,
    )
    .unwrap();
    let mut doc = e.doc;
    for &(tick, (root, quality)) in chords {
        doc = add_chord(&doc, tick, chord(root, quality)).unwrap().0.doc;
    }
    (doc, added.clip)
}

fn pedal_of(doc: &Doc, clip: ClipId) -> Vec<(u64, u8)> {
    (song_controls(doc.clip(clip).unwrap().1).iter())
        .filter_map(|p| Some((p.tick, pedal_value(p)?)))
        .collect()
}

/// Every note of the clip's track as it is heard: (key, start) to where it stops ringing,
/// counted from the events the engine is given.
fn rings(doc: &Doc) -> BTreeMap<(u8, u64), u64> {
    let mut out = BTreeMap::new();
    let mut pedal = false;
    let mut held: BTreeMap<u8, u64> = BTreeMap::new();
    let mut ringing: BTreeMap<u8, u64> = BTreeMap::new();
    for e in track_events(doc, TrackId(1)) {
        match e.kind {
            PlayKind::NoteOn { key, .. } => {
                if let Some(on) = ringing.remove(&key) {
                    out.insert((key, on), e.tick);
                }
                held.insert(key, e.tick);
            }
            PlayKind::NoteOff { key } => {
                let on = held.remove(&key).unwrap();
                if pedal {
                    ringing.insert(key, on);
                } else {
                    out.insert((key, on), e.tick);
                }
            }
            PlayKind::Control(ControlValue::Cc {
                number: CC_SUSTAIN,
                value,
            }) => {
                pedal = value >= 64;
                if !pedal {
                    for (key, on) in std::mem::take(&mut ringing) {
                        out.insert((key, on), e.tick);
                    }
                }
            }
            PlayKind::Control(_) => {}
        }
    }
    assert!(held.is_empty() && ringing.is_empty());
    out
}

/// (start, length, key) at song positions.
type Notes = Vec<(u64, u64, u8)>;
/// (tick, value) at song positions.
type Pedal = Vec<(u64, u8)>;

const T: u64 = 2 * BAR;

/// C for a bar, then G for a bar, fingers leaving 30 ms before the bar line.
fn two_chords() -> Vec<(u64, u64, u8)> {
    let len = BAR - ms(30);
    vec![
        (BAR, len, 48),
        (BAR, len, 60),
        (BAR, len, 64),
        (BAR, len, 67),
        (T, len, 43),
        (T, len, 59),
        (T, len, 62),
        (T, len, 67),
    ]
}

/// The pedal down after the first chord, changed `late` ms after the second with 150 ms up,
/// let go before the third bar's end.
fn pedal_late(late: u64) -> Vec<(u64, u8)> {
    vec![
        (BAR + ms(100), 127),
        (T + ms(late), 0),
        (T + ms(late + 150), 127),
        (3 * BAR - ms(100), 0),
    ]
}

const LANE: [(u64, (u8, ChordQuality)); 2] = [(BAR, C), (T, G)];

#[test]
fn a_late_pedal_change_is_found_and_moved() {
    let (doc, clip) = song(&two_chords(), &pedal_late(180), &LANE);
    let spots = pedal_spots(&doc, clip).unwrap();
    assert_eq!(
        spots,
        vec![PedalSpot {
            at: T,
            until: T + ms(180),
            kind: PedalSpotKind::LateRelease,
            grade: 2,
            late_ms: 180,
            ring_ms: 180,
            // 67 is a tone of G: it does not make the new chord muddy.
            keys: vec![48, 60, 64],
            held: vec![],
            release: Some((T + ms(180), T + ms(20))),
            repress: Some((T + ms(330), T + ms(330) - (ms(180) - ms(20)))),
        }]
    );
    let before = rings(&doc);
    assert_eq!(before[&(60, BAR)], T + ms(180));

    let fixed = fix_pedal(&doc, clip, &[0]).unwrap();
    assert_eq!(fixed.edit.step, StepKind::FixPedal { clip, count: 1 });
    assert!(fixed.of_controls);
    assert_eq!(fixed.selected, vec![1, 2]);
    let new = fixed.edit.doc;
    assert_eq!(
        pedal_of(&new, clip),
        vec![
            (BAR + ms(100), 127),
            (T + ms(20), 0),
            (T + ms(330) - (ms(180) - ms(20)), 127),
            (3 * BAR - ms(100), 0),
        ]
    );
    // The take played stays as it was; the clip has one take as before.
    assert_eq!(pedal_of(&doc, clip), pedal_late(180));
    let (old_clip, new_clip) = (doc.clip(clip).unwrap().1, new.clip(clip).unwrap().1);
    assert_eq!(new_clip.keys().len(), 1);
    assert_ne!(
        new_clip.active_take().take.id,
        old_clip.active_take().take.id
    );
    assert_eq!(
        new_clip.active_take().take.notes,
        old_clip.active_take().take.notes
    );

    let after = rings(&new);
    for key in [48, 60, 64] {
        assert_eq!(after[&(key, BAR)], T + ms(20));
    }
    for key in [43, 59, 62, 67] {
        assert_eq!(after[&(key, T)], before[&(key, T)]);
    }
    assert_eq!(pedal_spots(&new, clip).unwrap(), vec![]);
    assert_eq!(fix_pedal(&new, clip, &[0]), Err(EditError::NoSuchNote(0)));
}

#[test]
fn a_pedal_changed_in_time_no_pedal_and_no_notes_give_nothing() {
    for late in [0, 20, 59] {
        let (doc, clip) = song(&two_chords(), &pedal_late(late), &LANE);
        assert_eq!(pedal_spots(&doc, clip).unwrap(), vec![], "{late} ms");
    }
    // Let go just before the chord, pressed after it.
    let pedal = [(BAR + ms(100), 127), (T - ms(10), 0), (T + ms(120), 127)];
    let (doc, clip) = song(&two_chords(), &pedal, &LANE);
    assert_eq!(pedal_spots(&doc, clip).unwrap(), vec![]);

    let (doc, clip) = song(&two_chords(), &[], &LANE);
    assert_eq!(pedal_spots(&doc, clip).unwrap(), vec![]);
    assert_eq!(fix_pedal(&doc, clip, &[]), Err(EditError::Unchanged));
    assert_eq!(fix_pedal(&doc, clip, &[0]), Err(EditError::NoSuchNote(0)));

    let (doc, clip) = song(&[], &pedal_late(180), &LANE);
    assert_eq!(pedal_spots(&doc, clip).unwrap(), vec![]);
    assert_eq!(
        pedal_spots(&doc, ClipId(999)),
        Err(EditError::NoSuchClip(ClipId(999)))
    );
}

#[test]
fn the_grade_follows_how_long_the_old_notes_ring() {
    for (late, grade) in [(60, 0), (99, 0), (100, 1), (149, 1), (150, 2), (400, 2)] {
        let (doc, clip) = song(&two_chords(), &pedal_late(late), &LANE);
        let spots = pedal_spots(&doc, clip).unwrap();
        assert_eq!(spots.len(), 1, "{late} ms");
        assert_eq!((spots[0].grade, spots[0].late_ms), (grade, late as u32));
        assert_eq!(spots[0].kind, PedalSpotKind::LateRelease);
    }
}

#[test]
fn a_pedal_that_sends_many_values_is_down_from_64() {
    // A pedal that never reaches 64 holds nothing.
    let soft = [(BAR + ms(100), 40), (T + ms(180), 10), (T + ms(330), 63)];
    let (doc, clip) = song(&two_chords(), &soft, &LANE);
    assert_eq!(pedal_spots(&doc, clip).unwrap(), vec![]);

    let pedal = [
        (BAR + ms(100), 30),
        (BAR + ms(110), 70),
        (BAR + ms(120), 127),
        (T + ms(100), 110),
        (T + ms(160), 80),
        (T + ms(180), 50),
        (T + ms(200), 0),
        (T + ms(310), 20),
        (T + ms(330), 64),
        (T + ms(350), 127),
        (3 * BAR - ms(100), 0),
    ];
    let (doc, clip) = song(&two_chords(), &pedal, &LANE);
    let spots = pedal_spots(&doc, clip).unwrap();
    assert_eq!(spots.len(), 1);
    assert_eq!(spots[0].late_ms, 180);
    assert_eq!(spots[0].release, Some((T + ms(180), T + ms(20))));
    let press = T + ms(330) - (ms(180) - ms(20));
    assert_eq!(spots[0].repress, Some((T + ms(330), press)));

    let new = fix_pedal(&doc, clip, &[0]).unwrap().edit.doc;
    // The values of a down pedal that the release passed over are gone, and so are the values
    // of an up pedal that the press passed over; the moved points keep their values.
    assert_eq!(
        pedal_of(&new, clip),
        vec![
            (BAR + ms(100), 30),
            (BAR + ms(110), 70),
            (BAR + ms(120), 127),
            (T + ms(20), 50),
            (press, 64),
            (T + ms(350), 127),
            (3 * BAR - ms(100), 0),
        ]
    );
    assert_eq!(pedal_spots(&new, clip).unwrap(), vec![]);
}

#[test]
fn a_value_of_an_up_pedal_after_the_moved_press_goes() {
    // 43 of the new chord is let go 250 ms after it: after the moved press, before the played
    // one. Were the 0 at 200 ms left, the pedal would come up again and not hold it.
    let mut notes = two_chords();
    notes[4].1 = ms(250);
    let pedal = [
        (BAR + ms(100), 127),
        (T + ms(180), 50),
        (T + ms(200), 0),
        (T + ms(330), 64),
        (3 * BAR - ms(100), 0),
    ];
    let (doc, clip) = song(&notes, &pedal, &LANE);
    assert_eq!(rings(&doc)[&(43, T)], T + ms(250));
    let new = fix_pedal(&doc, clip, &[0]).unwrap().edit.doc;
    assert_eq!(rings(&new)[&(43, T)], 3 * BAR - ms(100));
}

#[test]
fn keys_played_in_the_strike_count_as_the_new_chord() {
    // The lane says A minor, the hands play G, B and D with it: C and E are the lane's, G is
    // played again, so nothing of the chord before is foreign.
    let lane = [(BAR, C), (T, A_MINOR)];
    let (doc, clip) = song(&two_chords(), &pedal_late(180), &lane);
    assert_eq!(pedal_spots(&doc, clip).unwrap(), vec![]);
}

#[test]
fn only_shared_tones_left_is_no_spot() {
    let len = BAR - ms(30);
    let notes = [
        (BAR, len, 48),
        (BAR, len, 64),
        (T, len, 45),
        (T, len, 60),
        (T, len, 64),
    ];
    let lane = [(BAR, C), (T, A_MINOR)];
    let (doc, clip) = song(&notes, &pedal_late(180), &lane);
    assert_eq!(pedal_spots(&doc, clip).unwrap(), vec![]);
    // With a G in the first chord, that one is muddy.
    let mut notes = notes.to_vec();
    notes.push((BAR, len, 55));
    let (doc, clip) = song(&notes, &pedal_late(180), &lane);
    assert_eq!(pedal_spots(&doc, clip).unwrap()[0].keys, vec![55]);
}

#[test]
fn the_chords_are_read_from_the_notes_when_the_lane_has_none() {
    let (doc, clip) = song(&two_chords(), &pedal_late(180), &[]);
    let spots = pedal_spots(&doc, clip).unwrap();
    assert_eq!(spots.len(), 1);
    assert_eq!((spots[0].at, spots[0].late_ms), (T, 180));
    assert_eq!(spots[0].keys, vec![48, 60, 64]);
    // One chord over both bars: no change, nothing found.
    let len = BAR - ms(30);
    let same = [
        (BAR, len, 48),
        (BAR, len, 64),
        (BAR, len, 67),
        (T, len, 52),
        (T, len, 60),
        (T, len, 67),
    ];
    let (doc, clip) = song(&same, &pedal_late(180), &[]);
    assert_eq!(pedal_spots(&doc, clip).unwrap(), vec![]);
}

#[test]
fn the_change_is_where_the_chord_is_played_not_where_the_lane_has_it() {
    // Played 40 ms late and rolled over 60 ms: the strike starts at its first note.
    let len = BAR - ms(200);
    let at = T + ms(40);
    let notes = [
        (BAR, len, 48),
        (BAR, len, 64),
        (at, len, 43),
        (at + ms(30), len, 59),
        (at + ms(60), len, 62),
    ];
    let pedal = [(BAR + ms(100), 127), (at + ms(200), 0), (at + ms(300), 127)];
    let (doc, clip) = song(&notes, &pedal, &LANE);
    let spots = pedal_spots(&doc, clip).unwrap();
    assert_eq!(spots.len(), 1);
    assert_eq!((spots[0].at, spots[0].late_ms), (at, 200));
    assert_eq!(spots[0].release, Some((at + ms(200), at + ms(20))));

    // A chord played further than a sixteenth from the lane's place is not taken as it.
    let far = T + Q / 4 + 1;
    let notes = [
        (BAR, len, 48),
        (BAR, len, 64),
        (far, len, 43),
        (far, len, 59),
    ];
    let pedal = [
        (BAR + ms(100), 127),
        (far + ms(200), 0),
        (far + ms(300), 127),
    ];
    let (doc, clip) = song(&notes, &pedal, &LANE);
    assert_eq!(pedal_spots(&doc, clip).unwrap(), vec![]);
}

#[test]
fn the_press_waits_for_the_fingers_of_the_chord_before() {
    // 64 is held by its finger until 250 ms after the new chord; as played it stopped there,
    // between the release (180 ms) and the press (330 ms).
    let mut notes = two_chords();
    notes[2].1 = BAR + ms(250);
    let (doc, clip) = song(&notes, &pedal_late(180), &LANE);
    let spots = pedal_spots(&doc, clip).unwrap();
    assert_eq!(spots[0].keys, vec![48, 60]);
    assert_eq!(spots[0].repress, Some((T + ms(330), T + ms(250) + 1)));
    let new = fix_pedal(&doc, clip, &[0]).unwrap().edit.doc;
    assert_eq!(rings(&new)[&(64, BAR)], T + ms(250));
    assert_eq!(rings(&doc)[&(64, BAR)], T + ms(250));
    assert_eq!(pedal_spots(&new, clip).unwrap(), vec![]);

    // Held until just before the press: only the release moves.
    notes[2].1 = BAR + ms(330) - 1;
    let (doc, clip) = song(&notes, &pedal_late(180), &LANE);
    let spots = pedal_spots(&doc, clip).unwrap();
    assert_eq!(spots[0].repress, None);
    assert!(spots[0].release.is_some());
}

#[test]
fn a_pedal_let_go_and_not_pressed_again_moves_alone() {
    let pedal = [(BAR + ms(100), 127), (T + ms(180), 0)];
    let (doc, clip) = song(&two_chords(), &pedal, &LANE);
    let spots = pedal_spots(&doc, clip).unwrap();
    assert_eq!(spots[0].kind, PedalSpotKind::LateRelease);
    assert_eq!(spots[0].repress, None);
    let new = fix_pedal(&doc, clip, &[0]).unwrap().edit.doc;
    assert_eq!(
        pedal_of(&new, clip),
        vec![(BAR + ms(100), 127), (T + ms(20), 0)]
    );
}

#[test]
fn a_pedal_held_over_the_change_is_shown_and_not_moved() {
    // Down over both bars.
    let pedal = [(BAR + ms(100), 127), (3 * BAR - ms(100), 0)];
    let (doc, clip) = song(&two_chords(), &pedal, &LANE);
    let spots = pedal_spots(&doc, clip).unwrap();
    assert_eq!(spots.len(), 1);
    assert_eq!(spots[0].kind, PedalSpotKind::NoChange);
    assert_eq!(spots[0].keys, vec![48, 60, 64]);
    assert_eq!((spots[0].grade, spots[0].late_ms), (2, 0));
    assert_eq!(spots[0].until, 3 * BAR - ms(100));
    assert!(!spots[0].fixable());
    assert_eq!(fix_pedal(&doc, clip, &[0]), Err(EditError::Unchanged));

    // Down to the clip's end.
    let (doc, clip) = song(&two_chords(), &[(BAR + ms(100), 127)], &LANE);
    let spots = pedal_spots(&doc, clip).unwrap();
    assert_eq!(
        (spots[0].kind, spots[0].until),
        (PedalSpotKind::NoChange, 5 * BAR)
    );

    // Let go later than 600 ms after the chord: not a late change of it.
    let (doc, clip) = song(&two_chords(), &pedal_late(601), &LANE);
    assert_eq!(
        pedal_spots(&doc, clip).unwrap()[0].kind,
        PedalSpotKind::NoChange
    );
    let (doc, clip) = song(&two_chords(), &pedal_late(600), &LANE);
    assert_eq!(
        pedal_spots(&doc, clip).unwrap()[0].kind,
        PedalSpotKind::LateRelease
    );
}

#[test]
fn a_release_nearer_to_the_next_chord_belongs_to_that_one() {
    // Chords every half bar; the pedal changes only for the third, just before it.
    let half = BAR / 2;
    let len = half - ms(30);
    let third = T + half;
    let notes = [
        (BAR + half, len, 48),
        (BAR + half, len, 64),
        (T, len, 43),
        (T, len, 59),
        (third, len, 41),
        (third, len, 57),
    ];
    let pedal = [
        (BAR + half + ms(100), 127),
        (third - ms(10), 0),
        (third + ms(100), 127),
    ];
    let lane = [(BAR + half, C), (T, G), (third, (5, ChordQuality::Major))];
    let (doc, clip) = song(&notes, &pedal, &lane);
    let spots = pedal_spots(&doc, clip).unwrap();
    assert_eq!(spots.len(), 1);
    assert_eq!((spots[0].at, spots[0].kind), (T, PedalSpotKind::NoChange));
    assert_eq!(spots[0].until, third - ms(10));
}

/// The pedal changed in time, but pressed again 60 ms after the chord while the fingers of
/// the chord before stay down for `overlap` ms.
fn caught_again(overlap: u64) -> (Notes, Pedal) {
    let mut notes = two_chords();
    for n in &mut notes[..3] {
        n.1 = BAR + ms(overlap);
    }
    let pedal = vec![
        (BAR + ms(100), 127),
        (T + ms(10), 0),
        (T + ms(60), 127),
        (3 * BAR - ms(100), 0),
    ];
    (notes, pedal)
}

#[test]
fn a_press_that_catches_the_old_chord_again_moves_after_the_fingers() {
    let (notes, pedal) = caught_again(120);
    let (doc, clip) = song(&notes, &pedal, &LANE);
    let spots = pedal_spots(&doc, clip).unwrap();
    assert_eq!(
        spots,
        vec![PedalSpot {
            at: T,
            until: 3 * BAR - ms(100),
            kind: PedalSpotKind::EarlyRepress,
            grade: 2,
            late_ms: 0,
            ring_ms: ((BAR - ms(100) - ms(120)) as f64 / ms(1000) as f64 * 1000.0).round() as u32,
            keys: vec![48, 60, 64],
            held: vec![],
            release: None,
            repress: Some((T + ms(60), T + ms(120) + 1)),
        }]
    );
    assert_eq!(rings(&doc)[&(60, BAR)], 3 * BAR - ms(100));
    let fixed = fix_pedal(&doc, clip, &[0]).unwrap();
    assert_eq!(fixed.selected, vec![2]);
    let new = fixed.edit.doc;
    let after = rings(&new);
    assert_eq!(after[&(60, BAR)], T + ms(120));
    for key in [43, 59, 62, 67] {
        assert_eq!(after[&(key, T)], rings(&doc)[&(key, T)]);
    }
    assert_eq!(pedal_spots(&new, clip).unwrap(), vec![]);
}

#[test]
fn fingers_that_stay_too_long_are_only_shown() {
    // 400 ms: further than the press may go.
    let (notes, pedal) = caught_again(400);
    let (doc, clip) = song(&notes, &pedal, &LANE);
    let spots = pedal_spots(&doc, clip).unwrap();
    assert_eq!(spots.len(), 1);
    assert_eq!(spots[0].kind, PedalSpotKind::FingerHeld);
    assert_eq!(
        (&spots[0].keys, &spots[0].held),
        (&vec![], &vec![48, 60, 64])
    );
    assert!(!spots[0].fixable());
    assert_eq!(fix_pedal(&doc, clip, &[0]), Err(EditError::Unchanged));

    // 120 ms, but a note of the new chord is let go at 100 ms and rings by the pedal: a
    // later press would lose it.
    let (mut notes, pedal) = caught_again(120);
    notes[4].1 = ms(100);
    let (doc, clip) = song(&notes, &pedal, &LANE);
    let spots = pedal_spots(&doc, clip).unwrap();
    assert_eq!(spots[0].kind, PedalSpotKind::FingerHeld);
    assert_eq!(spots[0].held, vec![48, 60, 64]);
}

#[test]
fn a_late_release_with_fingers_left_moves_the_release_and_says_the_fingers() {
    // 48 is let go before the chord (muddy by the late release); 60 and 64 stay down past the
    // second press for 500 ms.
    let mut notes = two_chords();
    notes[1].1 = BAR + ms(500);
    notes[2].1 = BAR + ms(500);
    let (doc, clip) = song(&notes, &pedal_late(180), &LANE);
    let spots = pedal_spots(&doc, clip).unwrap();
    assert_eq!(spots.len(), 1);
    assert_eq!(spots[0].kind, PedalSpotKind::LateRelease);
    assert_eq!((&spots[0].keys, &spots[0].held), (&vec![48], &vec![60, 64]));
    let new = fix_pedal(&doc, clip, &[0]).unwrap().edit.doc;
    let again = pedal_spots(&new, clip).unwrap();
    assert_eq!(again.len(), 1);
    assert_eq!(again[0].kind, PedalSpotKind::FingerHeld);
    assert_eq!(rings(&new)[&(48, BAR)], T + ms(20));
}

#[test]
fn only_the_picked_spots_move() {
    // Three chords, the pedal late at both changes.
    let len = BAR - ms(30);
    let third = 3 * BAR;
    let mut notes = two_chords();
    notes.extend([(third, len, 41), (third, len, 57), (third, len, 60)]);
    let pedal = [
        (BAR + ms(100), 127),
        (T + ms(180), 0),
        (T + ms(330), 127),
        (third + ms(120), 0),
        (third + ms(300), 127),
        (4 * BAR - ms(100), 0),
    ];
    let lane = [(BAR, C), (T, G), (third, (5, ChordQuality::Major))];
    let (doc, clip) = song(&notes, &pedal, &lane);
    let spots = pedal_spots(&doc, clip).unwrap();
    assert_eq!(
        spots.iter().map(|s| (s.at, s.grade)).collect::<Vec<_>>(),
        vec![(T, 2), (third, 1)]
    );
    assert_eq!(spots[1].keys, vec![43, 59, 62, 67]);

    let second = fix_pedal(&doc, clip, &[1]).unwrap();
    assert_eq!(second.edit.step, StepKind::FixPedal { clip, count: 1 });
    let new = second.edit.doc;
    assert_eq!(pedal_of(&new, clip)[..3], pedal[..3]);
    assert_eq!(pedal_of(&new, clip)[3].0, third + ms(20));
    let left = pedal_spots(&new, clip).unwrap();
    assert_eq!(left, spots[..1]);

    let both = fix_pedal(&doc, clip, &[1, 0, 1]).unwrap();
    assert_eq!(both.edit.step, StepKind::FixPedal { clip, count: 2 });
    assert_eq!(both.selected, vec![1, 2, 3, 4]);
    assert_eq!(pedal_spots(&both.edit.doc, clip).unwrap(), vec![]);
    assert_eq!(fix_pedal(&doc, clip, &[2]), Err(EditError::NoSuchNote(2)));
}

#[test]
fn other_control_points_stay() {
    let (doc, clip) = song(&two_chords(), &pedal_late(180), &LANE);
    let modulation = |tick| ControlPoint {
        tick,
        value: ControlValue::Cc {
            number: 1,
            value: 40,
        },
    };
    let mut doc = doc;
    for tick in [T + ms(50), T + ms(100), T + ms(250)] {
        doc =
            crate::controls::add_control(&doc, clip, tick, crate::controls::ControlKind::Cc(1), 40)
                .unwrap()
                .edit
                .doc;
    }
    let new = fix_pedal(&doc, clip, &[0]).unwrap().edit.doc;
    let others: Vec<ControlPoint> = (song_controls(new.clip(clip).unwrap().1).into_iter())
        .filter(|p| pedal_value(p).is_none())
        .collect();
    assert_eq!(
        others,
        vec![
            modulation(T + ms(50)),
            modulation(T + ms(100)),
            modulation(T + ms(250))
        ]
    );
}

#[test]
fn a_take_that_starts_before_the_clip_and_notes_outside_it() {
    // The clip cut to start at the second bar's middle: the first chord does not sound in it
    // (playback starts no note in its middle), so nothing is muddy.
    let (doc, clip) = song(&two_chords(), &pedal_late(180), &LANE);
    let cut = crate::arrange::trim_clip(&doc, clip, crate::ClipEdge::Start, (BAR / 2) as i64)
        .unwrap()
        .doc;
    assert_eq!(rings(&cut).get(&(60, BAR)), None);
    assert_eq!(pedal_spots(&cut, clip).unwrap(), vec![]);
}

/// A made performance: a chord each bar from a fixed list, fingers and pedal by `seed`.
fn performance(seed: u64) -> (Doc, ClipId) {
    let mut state = seed;
    let mut rnd = |n: u64| {
        state = splitmix64(state);
        state % n
    };
    let roots = [0u8, 7, 9, 5];
    let mut notes = Vec::new();
    let mut pedal = Vec::new();
    let mut lane = Vec::new();
    for bar in 0..4u64 {
        let head = BAR + bar * BAR;
        let root = roots[bar as usize];
        let quality = if root == 9 {
            ChordQuality::Minor
        } else {
            ChordQuality::Major
        };
        lane.push((head, (root, quality)));
        let at = head + rnd(ms(30));
        let base = if bar % 2 == 0 { 36 } else { 60 };
        for (i, step) in [0u8, 4, 7, 12].into_iter().enumerate() {
            let step = if quality == ChordQuality::Minor && step == 4 {
                3
            } else {
                step
            };
            let on = at + i as u64 * rnd(ms(20));
            let len = Q + rnd(BAR);
            notes.push((on, len.min(5 * BAR - on), base + root + step));
        }
        // A melody note in the bar's second half.
        let on = head + BAR / 2 + rnd(Q);
        notes.push((on, Q / 4 + rnd(Q / 2), 84 + rnd(12) as u8));
        match rnd(4) {
            0 => {}
            1 => pedal.push((at + ms(40) + rnd(ms(300)), 127)),
            _ => {
                let up = at.saturating_sub(ms(40)) + rnd(ms(400));
                pedal.push((up, rnd(64) as u8));
                pedal.push((up + 1 + rnd(ms(300)), 64 + rnd(64) as u8));
            }
        }
    }
    pedal.sort();
    pedal.dedup_by_key(|p| p.0);
    pedal.retain(|p| p.0 >= BAR);
    song(&notes, &pedal, &lane)
}

#[test]
fn made_performances_keep_the_rules() {
    let mut fixed_some = 0;
    for seed in 0..400 {
        let (doc, clip) = performance(seed);
        let spots = pedal_spots(&doc, clip).unwrap();
        let all: Vec<usize> = (0..spots.len()).collect();
        let new = match fix_pedal(&doc, clip, &all) {
            Ok(e) => e.edit.doc,
            Err(EditError::Unchanged) => {
                assert!(spots.iter().all(|s| !s.fixable()), "seed {seed}");
                continue;
            }
            Err(e) => panic!("seed {seed}: {e:?}"),
        };
        fixed_some += 1;
        let (old_clip, new_clip) = (doc.clip(clip).unwrap().1, new.clip(clip).unwrap().1);
        assert_eq!(
            new_clip.active_take().take.notes,
            old_clip.active_take().take.notes
        );
        assert_eq!(
            (new_clip.start, new_clip.end),
            (old_clip.start, old_clip.end)
        );
        // The pedal is still in order of time, and goes down and up as many times at most.
        let points = pedal_of(&new, clip);
        assert!(points.windows(2).all(|w| w[0].0 <= w[1].0), "seed {seed}");
        assert!(points.len() <= pedal_of(&doc, clip).len());
        // Nothing is left that a second pass would move.
        let left = pedal_spots(&new, clip).unwrap();
        assert!(left.iter().all(|s| !s.fixable()), "seed {seed}: {left:?}");
        // A note of a chord before a moved change never rings longer than it did, and the
        // muddy ones stop by 20 ms after the chord or with their finger.
        let (before, after) = (rings(&doc), rings(&new));
        for s in spots.iter().filter(|s| s.fixable()) {
            for (&(key, on), &end) in &before {
                if on >= s.at || end <= s.at {
                    continue;
                }
                let now = after[&(key, on)];
                assert!(
                    now <= end,
                    "seed {seed}: key {key} at {on} rings to {now}, was {end}"
                );
            }
        }
    }
    assert!(fixed_some > 50, "{fixed_some}");
}
