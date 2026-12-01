use super::*;
use crate::edit::{EditError, NewTake, add_recording};
use crate::groove::{BuiltinGroove, GrooveChoice};
use crate::quantize::{Aim, habit_chart, quantize, target};
use crate::roll::{Grid, QuantizeAlign, QuantizeSettings};
use crate::song::{ClipId, Doc, Note};
use crate::tempo_map::{MeterChange, Timeline};
use crate::time::{Meter, TICKS_PER_QUARTER, Tempo};
use crate::{TrackId, notes::song_notes};

const Q: u64 = TICKS_PER_QUARTER;
const BAR: u64 = 4 * Q;
const E: u64 = Q / 2;

fn settings(division: u16, strength: u8) -> QuantizeSettings {
    QuantizeSettings::new(
        Grid::new(division, false).unwrap(),
        strength,
        0,
        QuantizeAlign::Start,
    )
    .unwrap()
}

fn keeping(division: u16, strength: u8) -> QuantizeSettings {
    settings(division, strength).with_habit(true)
}

/// A clip of `bars` bars at bar 2 of one recorded take; `starts` are ticks after its head.
fn played(bars: u64, starts: &[u64]) -> (Doc, ClipId) {
    let take = NewTake {
        origin: BAR,
        length: bars * BAR,
        notes: (starts.iter())
            .map(|&start| Note {
                start,
                length: 100,
                key: 60,
                velocity: 100,
                from: None,
                made: crate::Made::Person,
            })
            .collect(),
        controls: Vec::new(),
    };
    let (e, added) = add_recording(&Doc::new_default(), TrackId(1), vec![take], 0).unwrap();
    (e.doc, added.clip)
}

/// The starts of the clip's notes, in ticks after the clip's head.
fn starts(doc: &Doc, clip: ClipId) -> Vec<u64> {
    song_notes(doc.clip(clip).unwrap().1)
        .iter()
        .map(|n| n.start - BAR)
        .collect()
}

/// The same numbers every run, each within `-width..=width`.
fn jitter(width: i64) -> impl FnMut() -> i64 {
    let mut seed = 0x2545_f491_4f6c_dd1d_u64;
    move || {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((seed >> 33) % (2 * width as u64 + 1)) as i64 - width
    }
}

fn cell(hits: &[i64]) -> CellHabit {
    CellHabit::of(hits.to_vec())
}

#[test]
fn the_middle_of_a_cell_is_its_median() {
    assert_eq!(cell(&[30, 10, 20]).middle, 20);
    assert_eq!(cell(&[10, 20, 31, 40]).middle, 26, "half away from 0");
    assert_eq!(cell(&[-10, -20, -31, -40]).middle, -26);
    assert_eq!(cell(&[10, 20, 30, 40]).middle, 25);
    assert_eq!(cell(&[7]).middle, 7);
    // One wild note does not move it.
    assert_eq!(cell(&[38, 40, 41, 42, 400]).middle, 41);
    // The mean distance from the median.
    assert_eq!(cell(&[30, 40, 50, 60]).spread, 10);
    assert_eq!(cell(&[40, 40, 40, 40]).spread, 0);
    assert_eq!(cell(&[40, 41]).spread, 1, "half goes up");
}

#[test]
fn a_cell_is_steady_with_enough_hits_on_one_side() {
    assert!(cell(&[40, 50, 60, 70]).steady);
    assert!(cell(&[-5, -4, -3, -2]).steady);
    assert!(!cell(&[40, 50, 60]).steady, "three hits say nothing");
    // Three of four on the median's side.
    assert!(cell(&[-10, 20, 30, 40]).steady);
    assert!(!cell(&[-10, -20, 30, 40, 50, 60]).steady);
    assert!(cell(&[-10, -20, 30, 40, 50, 60, 70, 80]).steady);
    // A hit on the target is on no side.
    assert!(!cell(&[0, 0, 30, 40]).steady);
    // Both sides the same: no habit.
    let c = cell(&[-20, -10, 10, 20]);
    assert_eq!((c.middle, c.steady, c.kept()), (0, false, 0));
    assert_eq!(
        cell(&[-30, -10, 10, 20, 30]).kept(),
        0,
        "two of five against"
    );
    assert_eq!(cell(&[40, 50, 60, 70]).kept(), 55);
}

#[test]
fn a_note_takes_the_habit_of_its_bar_cell_or_of_its_place_in_the_beat() {
    let at = |in_bar: u64| Place {
        in_bar,
        in_beat: in_bar % Q,
    };
    // The off-beat of beat 2 has 4 hits; those of beats 1, 3 and 4 two each.
    let mut hits = vec![(at(Q + E), 60); 4];
    for beat in [0, 2, 3] {
        hits.extend([(at(beat * Q + E), 20); 2]);
    }
    hits.extend([(at(0), 30); 3]);
    let h = Habit::of(hits);
    assert_eq!(h.kept(at(Q + E)), 60, "its own cell");
    // Too few in the cell: the place in the beat (4 × 60 and 6 × 20; the median is 20).
    assert_eq!(h.kept(at(E)), 20);
    assert_eq!(h.kept(at(3 * Q + E)), 20);
    // Too few in both: none.
    assert_eq!(h.kept(at(0)), 0);
    assert_eq!(
        h.kept(at(Q)),
        0,
        "the beat place has the 3 hits of the bar's head"
    );
    // A cell never hit.
    assert_eq!(h.kept(at(Q / 4)), 0);
    assert_eq!(Habit::default().kept(at(0)), 0);
}

#[test]
fn the_place_of_a_line_counts_from_its_bar_and_its_click() {
    let mut timeline = Timeline::new(Tempo::from_centi(12_000).unwrap(), Meter::FOUR_FOUR);
    timeline.meter_changes.push(MeterChange {
        bar: 2,
        meter: Meter::new(6, 8).unwrap(),
    });
    let map = TempoMap::new(&timeline);
    let p = |line| place(line, &map);
    assert_eq!(
        p(BAR + 3 * Q + E),
        Place {
            in_bar: 3 * Q + E,
            in_beat: E
        }
    );
    // 6/8 from bar 3 on: a bar is 6 eighths, a click 3.
    let head = 2 * BAR;
    let bar = 6 * E;
    assert_eq!(
        p(head),
        Place {
            in_bar: 0,
            in_beat: 0
        }
    );
    assert_eq!(
        p(head + bar + 4 * E),
        Place {
            in_bar: 4 * E,
            in_beat: E
        }
    );
}

#[test]
fn the_line_of_a_target_is_its_cell_without_swing_or_shift() {
    let map = TempoMap::new(&Timeline::new(
        Tempo::from_centi(12_000).unwrap(),
        Meter::FOUR_FOUR,
    ));
    let swung = QuantizeSettings::new(Grid::new(8, false).unwrap(), 100, 100, QuantizeAlign::Start)
        .unwrap();
    let t = target(E + 100, swung, &Aim::Grid, &map);
    assert_eq!((t.tick, t.line), (E + E / 3, E));
    // A groove's cell that is pulled earlier or later is still that cell.
    let groove = BuiltinGroove::from_id("swing16").unwrap().groove();
    let aim = Aim::Groove {
        groove: &groove,
        velocity: false,
    };
    let s = Q / 4;
    let t = target(BAR + s + 150, settings(16, 100), &aim, &map);
    assert_eq!((t.tick, t.line), (BAR + s + 77, BAR + s));
}

/// `bars` bars of eighths: beats 2 and 4 late by `late`, every note off by a jitter.
fn late_backbeat(bars: u64, late: i64, width: i64) -> Vec<u64> {
    let mut j = jitter(width);
    (0..bars * 8)
        .map(|i| {
            let line = (i * E) as i64;
            let back = matches!(i % 8, 2 | 6);
            (line + if back { late } else { 0 } + j()).max(0) as u64
        })
        .collect()
}

#[test]
fn a_late_backbeat_stays_and_the_jitter_goes() {
    let (doc, clip) = played(8, &late_backbeat(8, 60, 25));
    // Without the habit, every note is on its line.
    let (e, _) = quantize(&doc, clip, &[], settings(8, 100)).unwrap();
    assert!((starts(&e.edit.doc, clip).iter().enumerate()).all(|(i, &s)| s == i as u64 * E));

    let (e, count) = quantize(&doc, clip, &[], keeping(8, 100)).unwrap();
    assert_eq!(count, 64);
    let after = starts(&e.edit.doc, clip);
    let lean = |i: usize| after[i] as i64 - (i as u64 * E) as i64;
    for i in 0..64 {
        // No one-off error is left: all notes of a cell of the bar are as far from the line.
        assert_eq!(lean(i), lean(i % 8), "note {i}");
        if matches!(i % 8, 2 | 6) {
            assert!(
                (lean(i) - 60).abs() <= 15,
                "the backbeat is late by {}",
                lean(i)
            );
        } else {
            assert!(lean(i).abs() <= 15, "note {i} leans by {}", lean(i));
        }
    }
    // The chart says the same, before the quantize and after it.
    let chart = habit_chart(&doc, clip, settings(8, 100), &[]).unwrap();
    assert_eq!(
        chart,
        habit_chart(&e.edit.doc, clip, keeping(8, 100), &[]).unwrap()
    );
    assert_eq!((chart.bar, chart.beat, chart.step), (BAR, Q, E));
    assert_eq!(chart.cells.len(), 8);
    for (i, c) in chart.cells.iter().enumerate() {
        assert_eq!((c.at, c.hits), (i as u64 * E, 8));
        assert_eq!(c.kept, lean(i));
        assert!(c.spread > 0 && c.spread <= 25);
    }
    // Again with the same settings: nothing to do.
    assert_eq!(
        quantize(&e.edit.doc, clip, &[], keeping(8, 100)).unwrap_err(),
        EditError::Unchanged
    );
    // Then without the habit: from where the notes were played to the lines.
    let (e, _) = quantize(&e.edit.doc, clip, &[], settings(8, 100)).unwrap();
    assert!((starts(&e.edit.doc, clip).iter().enumerate()).all(|(i, &s)| s == i as u64 * E));
}

#[test]
fn the_strength_goes_toward_the_target_with_its_habit() {
    // Beat 2 of four bars: late by 80, 80, 80 and 120.
    let (doc, clip) = played(
        4,
        &[Q + 80, BAR + Q + 80, 2 * BAR + Q + 80, 3 * BAR + Q + 120],
    );
    let (e, _) = quantize(&doc, clip, &[], keeping(4, 100)).unwrap();
    assert_eq!(
        starts(&e.edit.doc, clip),
        [Q + 80, BAR + Q + 80, 2 * BAR + Q + 80, 3 * BAR + Q + 80]
    );
    let (e, _) = quantize(&doc, clip, &[], keeping(4, 50)).unwrap();
    assert_eq!(starts(&e.edit.doc, clip)[3], 3 * BAR + Q + 100);
    // The habit is the clip's, whichever notes are picked.
    let (e, count) = quantize(&doc, clip, &[3], keeping(4, 100)).unwrap();
    assert_eq!(count, 1);
    assert_eq!(starts(&e.edit.doc, clip)[3], 3 * BAR + Q + 80);
    assert_eq!(e.selected, [3]);
    // Notes that are their habit already: nothing to do.
    assert_eq!(
        quantize(&doc, clip, &[0, 1, 2], keeping(4, 100)).unwrap_err(),
        EditError::Unchanged
    );
}

#[test]
fn too_few_notes_have_no_habit() {
    let late = [Q + 80, BAR + Q + 80, 2 * BAR + Q + 80];
    let (doc, clip) = played(4, &late);
    let (e, _) = quantize(&doc, clip, &[], keeping(4, 100)).unwrap();
    assert_eq!(starts(&e.edit.doc, clip), [Q, BAR + Q, 2 * BAR + Q]);
    let chart = habit_chart(&doc, clip, settings(4, 100), &[]).unwrap();
    assert_eq!(chart.cells.len(), 1);
    let c = chart.cells[0];
    assert_eq!((c.at, c.hits, c.middle, c.spread, c.kept), (Q, 3, 80, 0, 0));
    // No note, no chart.
    let (doc, clip) = played(1, &[]);
    assert_eq!(habit_chart(&doc, clip, settings(4, 100), &[]), None);
}

#[test]
fn a_short_clip_finds_the_habit_by_the_place_in_the_beat() {
    // Two bars of eighths, the off-beats early by 40: two hits a cell, eight a place.
    let notes: Vec<u64> = (0..16)
        .map(|i| i * E - if i % 2 == 1 { 40 } else { 0 })
        .collect();
    let mut wild = notes.clone();
    wild[5] += 90;
    let (doc, clip) = played(2, &wild);
    let (e, _) = quantize(&doc, clip, &[], keeping(8, 100)).unwrap();
    assert_eq!(starts(&e.edit.doc, clip), notes);
    let chart = habit_chart(&doc, clip, settings(8, 100), &[]).unwrap();
    assert!(chart.cells.iter().all(|c| c.hits == 2));
    assert!((chart.cells.iter()).all(|c| c.kept == if c.at % Q == E { -40 } else { 0 }));
}

#[test]
fn the_habit_is_measured_against_the_groove() {
    // 「スウィング 16」 puts every second sixteenth 77 later; the player is 30 behind that.
    let s = Q / 4;
    let notes: Vec<u64> = (0..16)
        .map(|i| i * s + if i % 2 == 1 { 77 + 30 } else { 0 })
        .collect();
    let mut loose = notes.clone();
    loose[3] += 25;
    loose[9] -= 25;
    let (doc, clip) = played(1, &loose);
    let groove = GrooveChoice::Builtin(BuiltinGroove::from_id("swing16").unwrap());
    let with = keeping(16, 100).with_groove(groove, false);
    let (e, _) = quantize(&doc, clip, &[], with).unwrap();
    assert_eq!(starts(&e.edit.doc, clip), notes);
    let (e, _) = quantize(&doc, clip, &[], with.with_habit(false)).unwrap();
    assert_eq!(starts(&e.edit.doc, clip)[3], 3 * s + 77);
}

#[test]
fn an_end_has_no_habit() {
    let s = QuantizeSettings::new(
        Grid::new(4, false).unwrap(),
        100,
        0,
        QuantizeAlign::StartAndEnd,
    )
    .unwrap()
    .with_habit(true);
    // Beat 2 late by 80, each note 100 long: the start keeps the 80, the end goes to its line.
    let (doc, clip) = played(
        4,
        &[Q + 80, BAR + Q + 80, 2 * BAR + Q + 80, 3 * BAR + Q + 120],
    );
    let (e, _) = quantize(&doc, clip, &[], s).unwrap();
    let notes = song_notes(e.edit.doc.clip(clip).unwrap().1);
    assert_eq!(
        (notes[3].start, notes[3].length),
        (BAR + 3 * BAR + Q + 80, Q),
        "an end on its start's line gets one step"
    );
}
