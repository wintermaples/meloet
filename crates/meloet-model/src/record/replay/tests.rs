use super::*;
use crate::edit::add_recording;
use crate::history::StepKind;
use crate::notes::song_notes;
use crate::song::Note;
use crate::{TICKS_PER_QUARTER, TrackId};

const T1: TrackId = TrackId(1);
const Q: i64 = TICKS_PER_QUARTER as i64;
const BAR: i64 = 4 * Q;
/// A sixteenth.
const S: i64 = Q / 4;

fn h(start: i64, length: i64, key: u8) -> Heard {
    Heard {
        start,
        end: start + length,
        key,
    }
}

/// The old notes that go, by start and key.
fn gone(old: &[Heard], new: &[Heard]) -> Vec<(i64, u8)> {
    let r = replaced(old, new, false);
    r.goes.iter().map(|&i| (old[i].start, old[i].key)).collect()
}

fn gone_drums(old: &[Heard], new: &[Heard]) -> Vec<(i64, u8)> {
    let r = replaced(old, new, true);
    r.goes.iter().map(|&i| (old[i].start, old[i].key)).collect()
}

#[test]
fn nothing_played_or_nothing_there_replaces_nothing() {
    assert_eq!(replaced(&[], &[h(0, Q, 60)], false), Replaced::default());
    assert_eq!(replaced(&[h(0, Q, 60)], &[], false), Replaced::default());
}

#[test]
fn one_note_played_again_replaces_its_old_self_only() {
    let old = [h(0, Q, 60), h(Q, Q, 62), h(2 * Q, Q, 64)];
    assert_eq!(gone(&old, &[h(Q + 30, Q, 62)]), [(Q, 62)]);
}

#[test]
fn early_and_late_up_to_the_window_and_not_past_it() {
    let old = [h(BAR, Q, 60)];
    assert_eq!(gone(&old, &[h(BAR + REPLAY_WINDOW, 100, 60)]), [(BAR, 60)]);
    assert_eq!(gone(&old, &[h(BAR - REPLAY_WINDOW, 100, 60)]), [(BAR, 60)]);
    assert_eq!(gone(&old, &[h(BAR + REPLAY_WINDOW + 1, 100, 60)]), []);
    // Far too early and short: the old note is not touched at all.
    let r = replaced(&old, &[h(BAR - Q, 100, 60)], false);
    assert_eq!(r, Replaced::default());
}

#[test]
fn the_other_hand_stays_while_the_right_hand_is_replayed() {
    // Left hand: a chord on each beat around C3. Right hand: eighths around C5.
    let mut old = Vec::new();
    for beat in 0..8 {
        for key in [48, 52, 55] {
            old.push(h(beat * Q, Q, key));
        }
        old.push(h(beat * Q, Q / 2, 72 + (beat % 5) as u8));
        old.push(h(beat * Q + Q / 2, Q / 2, 74 + (beat % 3) as u8));
    }
    // The right hand of the second bar again, a little off the grid.
    let new: Vec<Heard> = (4..8)
        .flat_map(|beat| {
            [
                h(beat * Q + 25, Q / 2 - 40, 72 + (beat % 5) as u8),
                h(beat * Q + Q / 2 - 30, Q / 2, 74 + (beat % 3) as u8),
            ]
        })
        .collect();
    let went = gone(&old, &new);
    assert_eq!(went.len(), 8);
    // Every right-hand note of the second bar went; the first bar and the left hand stay.
    assert!(went.iter().all(|&(start, key)| start >= BAR && key >= 72));
}

#[test]
fn a_held_bass_note_stays_under_a_replayed_melody() {
    let old = [
        h(0, 2 * BAR, 36),
        h(BAR, 2 * BAR, 43),
        h(BAR, Q, 67),
        h(BAR + Q, Q, 69),
        h(BAR + 2 * Q, Q, 71),
    ];
    let new = [h(BAR, Q, 67), h(BAR + Q, Q, 69), h(BAR + 2 * Q, Q, 72)];
    let r = replaced(&old, &new, false);
    assert_eq!(r.goes, [2, 3, 4]);
    assert!(r.cut.is_empty());
}

#[test]
fn the_notes_before_and_after_a_fast_run_stay() {
    // A run of sixteenths; the middle beat is played again.
    let old: Vec<Heard> = (0..12).map(|i| h(i * S, S, 60 + i as u8)).collect();
    let new: Vec<Heard> = (4..8)
        .map(|i| h(i * S + 20, S - 10, 60 + i as u8))
        .collect();
    let went = gone(&old, &new);
    assert_eq!(went, [(4 * S, 64), (5 * S, 65), (6 * S, 66), (7 * S, 67)]);
}

#[test]
fn a_last_key_held_into_the_next_old_note_does_not_take_it() {
    let old = [h(0, Q, 60), h(Q, Q, 62), h(2 * Q, Q, 60)];
    // The second note again, let go 100 ticks after the third old note starts.
    assert_eq!(gone(&old, &[h(Q, Q + 100, 62)]), [(Q, 62)]);
    // Held a beat longer, alone: the third old note is not in its hand (one key).
    assert_eq!(gone(&old, &[h(Q, 2 * Q, 62)]), [(Q, 62)]);
    // Held with a lower key: the time under the keys counts as replayed.
    let low_high = [h(Q, 2 * Q, 62), h(Q, 2 * Q, 59)];
    assert_eq!(gone(&old, &low_high), [(Q, 62), (2 * Q, 60)]);
}

#[test]
fn a_wrong_note_inside_the_phrase_goes_though_no_new_note_has_its_key() {
    // C D F# F G was played; C D E F G is played again (F# was the slip).
    let old = [
        h(0, S, 60),
        h(S, S, 62),
        h(2 * S, S, 66),
        h(3 * S, S, 65),
        h(4 * S, S, 67),
    ];
    let new: Vec<Heard> = [60, 62, 64, 65, 67]
        .iter()
        .enumerate()
        .map(|(i, &key)| h(i as i64 * S + 15, S, key))
        .collect();
    assert_eq!(gone(&old, &new).len(), 5);
}

#[test]
fn a_wrong_key_played_right_alone_takes_the_old_note_next_to_it() {
    // D4 should have been E4; only E4 is played.
    let old = [h(0, Q, 60), h(Q, Q, 62), h(2 * Q, Q, 67), h(Q, Q, 48)];
    assert_eq!(gone(&old, &[h(Q + 40, Q, 64)]), [(Q, 62)]);
    // A third away is not a slip of the finger: the old note stays.
    assert_eq!(gone(&old, &[h(Q + 40, Q, 65)]), []);
    // Too far in time.
    assert_eq!(gone(&old, &[h(Q + REPLAY_WINDOW + 1, S, 64)]), []);
}

#[test]
fn a_note_added_to_a_chord_takes_one_neighbour_at_most() {
    // C E G is there; D is played with it: only one of C and E goes (the lower on a tie).
    let old = [h(0, Q, 60), h(0, Q, 64), h(0, Q, 67)];
    assert_eq!(gone(&old, &[h(10, Q, 62)]), [(0, 60)]);
    // A key that has its old note takes no neighbour.
    assert_eq!(gone(&old, &[h(10, Q, 64)]), [(0, 64)]);
}

#[test]
fn two_hands_played_again_leave_the_part_between_them() {
    // Bass, an inner pad, a melody; the bass and the melody are played again.
    let old = [
        h(0, BAR, 36),
        h(0, BAR, 55),
        h(0, BAR, 58),
        h(0, Q, 79),
        h(Q, Q, 81),
    ];
    let new = [h(20, BAR, 36), h(10, Q, 79), h(Q + 10, Q, 81)];
    assert_eq!(gone(&old, &new), [(0, 36), (0, 79), (Q, 81)]);
}

#[test]
fn keys_within_an_octave_are_one_hand_and_further_are_two() {
    let old = [h(0, Q, 66)];
    assert_eq!(gone(&old, &[h(0, Q, 60), h(0, Q, 72)]), [(0, 66)]);
    assert_eq!(gone(&old, &[h(0, Q, 60), h(0, Q, 73)]), []);
}

#[test]
fn the_hand_is_read_where_the_old_note_is_not_over_the_whole_phrase() {
    // The replayed line climbs over four bars. An old note at the height of its end, but
    // back where the line was still low, stays.
    let new: Vec<Heard> = (0..16).map(|i| h(i * Q, Q, 48 + 2 * i as u8)).collect();
    let old = [h(0, Q, 76), h(15 * Q, Q, 76), h(0, Q, 49)];
    assert_eq!(gone(&old, &new), [(15 * Q, 76), (0, 49)]);
}

#[test]
fn two_phrases_far_apart_leave_what_is_between() {
    let old: Vec<Heard> = (0..12).map(|i| h(i * Q, Q, 60)).collect();
    // Beat 0 and beat 8 again, short; between them more than the join.
    let new = [h(0, S, 60), h(8 * Q, S, 60)];
    assert_eq!(gone(&old, &new), [(0, 60), (8 * Q, 60)]);
    // With a rest of the join exactly, the notes in the rest go too.
    let near = [h(0, Q, 60), h(Q - REPLAY_WINDOW + REPLAY_JOIN, S, 60)];
    let went = gone(&old, &near);
    assert_eq!(went, [(0, 60), (Q, 60), (2 * Q, 60), (3 * Q, 60)]);
    let far = [h(0, Q, 60), h(Q - REPLAY_WINDOW + REPLAY_JOIN + 1, S, 60)];
    assert_eq!(gone(&old, &far), [(0, 60), (3 * Q, 60)]);
}

#[test]
fn drums_only_the_struck_keys_are_replaced() {
    // Kick on 1 and 3, snare on 2 and 4, hats on every eighth, for two bars.
    let mut old = Vec::new();
    for beat in 0..8 {
        old.push(h(beat * Q, 60, if beat % 2 == 0 { 36 } else { 38 }));
        old.push(h(beat * Q, 60, 42));
        old.push(h(beat * Q + Q / 2, 60, 42));
    }
    // The second bar's kick and snare again, with a kick added on the "and" of 3.
    let new = [
        h(4 * Q + 10, 50, 36),
        h(5 * Q - 20, 50, 38),
        h(6 * Q + 5, 50, 36),
        h(6 * Q + Q / 2, 50, 36),
        h(7 * Q + 12, 50, 38),
    ];
    let went = gone_drums(&old, &new);
    assert_eq!(
        went,
        [(4 * Q, 36), (5 * Q, 38), (6 * Q, 36), (7 * Q, 38)],
        "the hats and the first bar stay"
    );
}

#[test]
fn drums_a_struck_key_replaces_its_old_hits_anywhere_in_the_phrase() {
    // The old snare has a ghost note; the new one plays only the backbeat.
    let old = [
        h(Q, 40, 38),
        h(Q + 3 * S, 40, 38),
        h(3 * Q, 40, 38),
        h(Q, 40, 36),
    ];
    let new = [h(Q + 10, 40, 38), h(3 * Q - 10, 40, 38)];
    assert_eq!(gone_drums(&old, &new).len(), 3);
}

#[test]
fn a_key_struck_again_under_a_long_old_note_cuts_it() {
    // A bass note over two bars; the same key again at the second bar.
    let old = [h(0, 2 * BAR, 36)];
    let r = replaced(&old, &[h(BAR, BAR, 36)], false);
    assert!(r.goes.is_empty());
    assert_eq!(r.cut, [(0, BAR)]);
    // The first of several strikes cuts it.
    let r = replaced(&old, &[h(BAR + Q, Q, 36), h(BAR, S, 36)], false);
    assert_eq!(r.cut, [(0, BAR)]);
}

thread_local! {
    /// The new notes looked at around an old one, counted by `replaced`.
    pub(super) static STEPS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

#[test]
fn many_notes_stay_fast() {
    // Twice the notes at the same density take about twice the steps, not four times.
    let steps = |n: i64| {
        let old: Vec<Heard> = (0..5 * n)
            .map(|i| h(i * 60, 50, 40 + (i % 40) as u8))
            .collect();
        let new: Vec<Heard> = (0..n).map(|i| h(i * 200, Q, 50 + (i % 20) as u8)).collect();
        STEPS.with(|steps| steps.set(0));
        let r = replaced(&old, &new, false);
        assert!(!r.goes.is_empty());
        STEPS.with(std::cell::Cell::get)
    };
    let (half, whole) = (steps(2_000), steps(4_000));
    assert!(half > 0 && whole < 3 * half, "{half} then {whole}");
}

// ---- the edit ----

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

fn take(origin: u64, length: u64, notes: Vec<Note>) -> NewTake {
    NewTake {
        origin,
        length,
        notes,
        controls: Vec::new(),
    }
}

fn shown(doc: &Doc) -> Vec<(u64, u64, u8)> {
    let clip = &doc.track(T1).unwrap().clips[0];
    let mut notes: Vec<_> = (song_notes(clip).iter())
        .map(|n| (n.start, n.length, n.key))
        .collect();
    notes.sort();
    notes
}

/// Two bars: a bass note under five melody notes, the second of them wrong.
fn two_hands() -> Doc {
    let q = Q as u64;
    let notes = vec![
        note(0, 8 * q, 36),
        note(0, q, 72),
        note(q, q, 74),
        note(2 * q, q, 77),
        note(3 * q, q, 77),
        note(4 * q, q, 79),
    ];
    let first = take(0, 2 * BAR as u64, notes);
    add_recording(&Doc::new_default(), T1, vec![first], 0)
        .unwrap()
        .0
        .doc
}

#[test]
fn the_replay_is_one_edit_of_the_shown_take_in_place() {
    let doc = two_hands();
    let q = Q as u64;
    let before = doc.track(T1).unwrap().clips[0].clone();
    // Beats 2 and 3 of the right hand again: E for the wrong D, and the F.
    let again = take(
        q,
        2 * q,
        vec![note(20, q - 40, 76), note(q + 10, q - 30, 77)],
    );
    let (edit, added) = replay_recording(&doc, T1, again, false).unwrap();
    assert_eq!(
        edit.step,
        StepKind::Replay {
            track: T1,
            clip: before.id
        }
    );
    assert_eq!(added.clip, before.id);
    let clip = &edit.doc.track(T1).unwrap().clips[0];
    assert_eq!(clip.takes.len(), before.takes.len());
    assert_ne!(clip.active_take_id(), before.active_take_id());
    assert_eq!((clip.start, clip.end), (before.start, before.end));
    assert_eq!(
        shown(&edit.doc),
        [
            (0, q, 72),
            (0, 8 * q, 36),
            (q + 20, q - 40, 76),
            (2 * q + 10, q - 30, 77),
            (3 * q, q, 77),
            (4 * q, q, 79),
        ]
    );
    // The take that was there is as it was.
    assert_eq!(shown(&doc).len(), 6);
    assert!(shown(&doc).contains(&(q, q, 74)));
}

#[test]
fn a_cut_note_is_shorter_in_the_new_take() {
    let doc = two_hands();
    let q = Q as u64;
    let again = take(4 * q, 4 * q, vec![note(0, 2 * q, 36)]);
    let (edit, _) = replay_recording(&doc, T1, again, false).unwrap();
    let notes = shown(&edit.doc);
    assert!(notes.contains(&(0, 4 * q, 36)), "{notes:?}");
    assert!(notes.contains(&(4 * q, 2 * q, 36)));
    assert_eq!(notes.len(), 7);
}

#[test]
fn with_no_clip_there_it_records_a_new_clip() {
    let doc = two_hands();
    let bar = BAR as u64;
    let again = take(4 * bar, bar, vec![note(0, Q as u64, 60)]);
    let (edit, _) = replay_recording(&doc, T1, again, false).unwrap();
    assert!(matches!(edit.step, StepKind::Record { takes: 1, .. }));
    assert_eq!(edit.doc.track(T1).unwrap().clips.len(), 2);
    assert_eq!(shown(&edit.doc).len(), 6);
}

#[test]
fn notes_trimmed_off_by_the_clip_are_not_replaced() {
    let doc = two_hands();
    let clip = doc.track(T1).unwrap().clips[0].id;
    // The clip now ends after its first bar: the note at beat 5 is trimmed off.
    let doc = crate::arrange::trim_clip(&doc, clip, crate::arrange::ClipEdge::End, -BAR)
        .unwrap()
        .doc;
    let clip = &doc.track(T1).unwrap().clips[0];
    let r = replaced_in(clip, &[h(4 * Q, Q, 79), h(3 * Q, Q, 77)], false);
    let take = &clip.active_take().take;
    let keys: Vec<u8> = (take.notes.iter().enumerate())
        .filter(|(i, _)| r.goes.contains(i))
        .map(|(_, n)| n.key)
        .collect();
    assert_eq!(keys, [77]);
}

#[test]
fn drums_through_the_edit() {
    let q = Q as u64;
    let first = take(
        0,
        BAR as u64,
        vec![
            note(0, 60, 36),
            note(0, 60, 42),
            note(q, 60, 38),
            note(q, 60, 42),
        ],
    );
    let doc = add_recording(&Doc::new_default(), T1, vec![first], 0)
        .unwrap()
        .0
        .doc;
    let again = take(0, BAR as u64, vec![note(q + 30, 60, 38)]);
    let (edit, _) = replay_recording(&doc, T1, again, true).unwrap();
    assert_eq!(
        shown(&edit.doc),
        [(0, 60, 36), (0, 60, 42), (q, 60, 42), (q + 30, 60, 38)]
    );
}
