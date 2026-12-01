use super::*;
use crate::edit::add_track;
use crate::instrument::{BuiltinInstrument, InstrumentRef};
use crate::lyrics::add_lyric;
use crate::notes::{WriteAt, write_notes};
use crate::song::{Note, Song};
use crate::time::TICKS_PER_QUARTER;
use crate::{Language, TrackId};

const Q: u64 = TICKS_PER_QUARTER;
const BAR: u64 = 4 * Q;

/// The default song is at 96: a quarter note is 0.625 s, a tick 0.625 / 1920 s.
fn ms(ticks: f64) -> f64 {
    ticks * 625.0 / Q as f64
}

fn ticks_of_ms(ms: f64) -> f64 {
    ms * Q as f64 / 625.0
}

fn note(start: u64, length: u64, key: u8) -> Note {
    Note {
        start,
        length,
        key,
        velocity: 100,
        from: None,
        made: crate::Made::Person,
    }
}

fn with_notes(doc: &Doc, track: TrackId, notes: &[Note]) -> Doc {
    write_notes(doc, WriteAt::Track(track), notes)
        .unwrap()
        .edit
        .doc
}

fn with_track(doc: &Doc, instrument: BuiltinInstrument) -> (Doc, TrackId) {
    let (e, id) = add_track(doc, None, InstrumentRef::Builtin(instrument), Language::Ja).unwrap();
    (e.doc, id)
}

fn map(doc: &Doc) -> TempoMap {
    TempoMap::new(&doc.timeline)
}

/// A voice held at `note` from `from` to `to` (ticks), a point every 10 ms.
fn held(from: f64, to: f64, note: f32) -> Vec<SungPoint> {
    let step = ticks_of_ms(10.0);
    let mut out = Vec::new();
    let mut t = from;
    while t < to {
        out.push(SungPoint { tick: t, note });
        t += step;
    }
    out
}

fn sung(points: Vec<SungPoint>, words: Vec<(f64, f64)>, spans: Vec<(u64, u64)>) -> Sung {
    Sung {
        points,
        words,
        clipped: Vec::new(),
        spans,
    }
}

fn line(start: u64, end: u64) -> LineSpan {
    LineSpan {
        line: LyricId(1),
        start,
        end,
    }
}

#[test]
fn a_line_lasts_to_the_next_and_the_last_four_bars() {
    let doc = Song::new_default().doc;
    let (e, a) = add_lyric(&doc, BAR, "きみのこえが").unwrap();
    let (e, b) = add_lyric(&e.doc, 3 * BAR + Q, "とどくまで").unwrap();
    let spans = line_spans(&e.doc.lyrics, &map(&e.doc));
    assert_eq!(
        spans,
        vec![
            LineSpan {
                line: a,
                start: BAR,
                end: 3 * BAR + Q
            },
            // Four bars after it, at the same place in its bar.
            LineSpan {
                line: b,
                start: 3 * BAR + Q,
                end: 7 * BAR + Q
            },
        ]
    );
}

#[test]
fn the_guide_is_the_shown_take_inside_its_clips() {
    let doc = Song::new_default().doc;
    let piano = doc.tracks[0].id;
    let doc = with_notes(
        &doc,
        piano,
        &[note(BAR, Q, 64), note(0, Q, 60), note(Q, Q, 62)],
    );
    let notes = guide_notes(doc.track(piano).unwrap());
    let keys: Vec<(u64, u8)> = notes.iter().map(|n| (n.start, n.key)).collect();
    assert_eq!(keys, vec![(0, 60), (Q, 62), (BAR, 64)]);
    assert!(notes.iter().all(|n| n.end == n.start + Q));
}

#[test]
fn auto_picks_the_highest_melody_not_chords_drums_or_bass() {
    let doc = Song::new_default().doc;
    let piano = doc.tracks[0].id;
    // Chords on the piano, high.
    let doc = with_notes(
        &doc,
        piano,
        &[note(0, BAR, 79), note(0, BAR, 83), note(0, BAR, 86)],
    );
    assert_eq!(auto_guide(&doc), None, "chords are no melody");
    let (doc, bass) = with_track(&doc, BuiltinInstrument::FingerBass);
    let doc = with_notes(&doc, bass, &[note(0, Q, 36), note(Q, Q, 38)]);
    let (doc, drums) = with_track(&doc, BuiltinInstrument::StudioKit);
    let doc = with_notes(&doc, drums, &[note(0, Q / 2, 72), note(Q, Q / 2, 72)]);
    assert_eq!(auto_guide(&doc), None, "bass and drums are not looked at");
    let (doc, low) = with_track(&doc, BuiltinInstrument::Strings);
    let doc = with_notes(&doc, low, &[note(0, Q, 55), note(Q, Q, 57)]);
    let (doc, lead) = with_track(&doc, BuiltinInstrument::Flute);
    // One overlap, shorter than half of the rest.
    let doc = with_notes(
        &doc,
        lead,
        &[note(0, Q, 67), note(Q - Q / 8, Q, 69), note(2 * Q, Q, 71)],
    );
    assert_eq!(auto_guide(&doc), Some(lead));
}

#[test]
fn a_note_sung_off_is_found_in_its_octave() {
    let doc = Song::new_default().doc;
    let guide = [GuideNote {
        start: BAR,
        end: BAR + Q,
        key: 67,
    }];
    let map = map(&doc);
    // An octave below the guide, 40 cents low, after a slide from far below.
    let slide = held(BAR as f64, BAR as f64 + ticks_of_ms(70.0), 50.0);
    let mut points = slide;
    points.extend(held(BAR as f64 + ticks_of_ms(70.0), (BAR + Q) as f64, 54.6));
    let s = sung(
        points,
        vec![(BAR as f64, (BAR + Q) as f64)],
        vec![(0, 4 * BAR)],
    );
    let marks = line_marks(&[line(BAR, 2 * BAR)], &guide, &s, &map);
    assert_eq!(marks[0].measured, 1);
    assert_eq!(
        marks[0].off,
        vec![PitchOff {
            tick: BAR,
            key: 67,
            cents: -40
        }]
    );
    assert!(marks[0].to_sing_again());
    assert!((marks[0].mean_cents - 40.0).abs() < 0.5);

    // 30 cents is not off.
    let points = held(BAR as f64, (BAR + Q) as f64, 67.3);
    let s = sung(
        points,
        vec![(BAR as f64, (BAR + Q) as f64)],
        vec![(0, 4 * BAR)],
    );
    let marks = line_marks(&[line(BAR, 2 * BAR)], &guide, &s, &map);
    assert!(marks[0].off.is_empty());
    assert!(!marks[0].to_sing_again());
}

#[test]
fn too_few_voiced_points_measure_nothing() {
    let doc = Song::new_default().doc;
    let guide = [GuideNote {
        start: BAR,
        end: BAR + Q,
        key: 67,
    }];
    // Four points with a pitch after the head that is not measured.
    let from = BAR as f64 + ticks_of_ms(80.0);
    let mut points = held(from, from + ticks_of_ms(40.0), 60.0);
    points.extend(held(from + ticks_of_ms(40.0), (BAR + Q) as f64, f32::NAN));
    let s = sung(points, vec![], vec![(0, 4 * BAR)]);
    let marks = line_marks(&[line(BAR, 2 * BAR)], &guide, &s, &map(&doc));
    assert_eq!(marks[0].measured, 0);
    assert!(marks[0].off.is_empty());
}

#[test]
fn an_entry_after_a_rest_is_late_from_sixty_ms() {
    let doc = Song::new_default().doc;
    let map = map(&doc);
    let guide = [
        GuideNote {
            start: 0,
            end: Q,
            key: 60,
        },
        // Legato: not an entry.
        GuideNote {
            start: Q,
            end: 2 * Q,
            key: 62,
        },
        // After a rest of a quarter note: an entry.
        GuideNote {
            start: 3 * Q,
            end: 4 * Q,
            key: 64,
        },
    ];
    let word = |from_ms: f64, to: u64| (3.0 * Q as f64 + ticks_of_ms(from_ms), to as f64);
    let lines = [line(0, BAR)];
    let late = |words: Vec<(f64, f64)>| {
        let s = sung(Vec::new(), words, vec![(0, BAR)]);
        line_marks(&lines, &guide, &s, &map)[0].late.clone()
    };
    let first = (0.0, 2.0 * Q as f64);
    assert_eq!(late(vec![first, word(59.0, 4 * Q)]), vec![]);
    assert_eq!(
        late(vec![first, word(80.0, 4 * Q)]),
        vec![LateEntry {
            tick: 3 * Q,
            key: 64,
            ms: 80
        }]
    );
    // Early by 200 ms, or held over from before: in time.
    assert_eq!(late(vec![first, word(-200.0, 4 * Q)]), vec![]);
    assert_eq!(late(vec![(0.0, 4.0 * Q as f64)]), vec![]);
    // A word too late to be this entry's (past 400 ms) says nothing.
    assert_eq!(late(vec![first, word(450.0, 4 * Q)]), vec![]);
    // The first note of the guide is an entry too.
    assert_eq!(
        late(vec![(ticks_of_ms(100.0), 2.0 * Q as f64), word(0.0, 4 * Q)]),
        vec![LateEntry {
            tick: 0,
            key: 60,
            ms: 100
        }]
    );
}

#[test]
fn an_entry_where_the_take_does_not_sound_says_nothing() {
    let doc = Song::new_default().doc;
    let guide = [GuideNote {
        start: BAR,
        end: BAR + Q,
        key: 64,
    }];
    // A punched take that starts after the entry: its first word is not late.
    let start = BAR + Q / 4;
    let s = sung(
        Vec::new(),
        vec![(start as f64, (BAR + Q) as f64)],
        vec![(start, 2 * BAR)],
    );
    let marks = line_marks(&[line(BAR, 2 * BAR)], &guide, &s, &map(&doc));
    assert!(marks[0].late.is_empty());
    assert!(marks[0].covered > 0.8 && marks[0].covered < 1.0);
}

#[test]
fn clipped_places_count_once_per_spot_and_need_no_guide() {
    let doc = Song::new_default().doc;
    let at = |m: f64| BAR as f64 + ticks_of_ms(m);
    let mut s = sung(Vec::new(), Vec::new(), vec![(0, 4 * BAR)]);
    s.clipped = vec![at(10.0), at(50.0), at(99.0), at(300.0), at(310.0)];
    let marks = line_marks(
        &[line(BAR, 2 * BAR), line(2 * BAR, 3 * BAR)],
        &[],
        &s,
        &map(&doc),
    );
    assert_eq!(marks[0].clipped.len(), 2);
    assert_eq!(marks[0].clipped[0], at(10.0) as u64);
    assert!(marks[0].to_sing_again());
    assert!(marks[1].clipped.is_empty());
    assert!(!marks[1].to_sing_again());
    assert!((ms(marks[0].clipped[1] as f64 - BAR as f64) - 300.0).abs() < 1.0);
}

#[test]
fn a_line_the_take_does_not_reach_is_not_measured() {
    let doc = Song::new_default().doc;
    let guide = [GuideNote {
        start: 3 * BAR,
        end: 3 * BAR + Q,
        key: 60,
    }];
    let s = sung(
        held(0.0, BAR as f64, 50.0),
        vec![(0.0, BAR as f64)],
        vec![(0, BAR)],
    );
    let marks = line_marks(&[line(3 * BAR, 4 * BAR)], &guide, &s, &map(&doc));
    assert_eq!(marks[0].covered, 0.0);
    assert_eq!(marks[0].measured, 0);
    assert!(!marks[0].to_sing_again());
}

#[test]
fn joined_takes_stay_in_order() {
    let mut a = sung(
        held(100.0, 200.0, 60.0),
        vec![(100.0, 200.0)],
        vec![(100, 200)],
    );
    let b = sung(held(0.0, 50.0, 62.0), vec![(0.0, 50.0)], vec![(0, 50)]);
    a.join(b);
    assert!(a.points.windows(2).all(|w| w[0].tick <= w[1].tick));
    assert_eq!(a.words, vec![(0.0, 50.0), (100.0, 200.0)]);
    assert_eq!(a.spans, vec![(0, 50), (100, 200)]);
}
