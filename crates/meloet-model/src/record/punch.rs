//! 「パンチ」: of a recording, only what was played inside 「録音の範囲」 is kept (spec 3, V4).
//!
//! A take of the recording is made to fill its place: from the range's start, or from the
//! take's own start when it began inside the range, to the range's end.
//!
//! - A note is kept when its key was pressed inside the place (on the start is inside, on
//!   the end is not). It ends at the place's end at the latest.
//! - A key pressed up to `catch` ticks before the place and still down at its start was a
//!   first note played early, as in the last half beat of a count-in: it is kept, from the
//!   start. Keys pressed before that are not, however long they are held.
//! - A controller keeps its moves inside the place; the value it had at the start is written
//!   there as a recording writes it at the head of a take.
//!
//! A take left with no note is no take.

use super::{Recorded, set_start};
use crate::edit::NewTake;
use crate::song::{ControlPoint, Note};
use crate::time::TickRange;

impl Recorded {
    /// What of the recording lies inside `range` (see the module). `None` when no note does.
    pub fn punched(self, range: TickRange, catch: u64) -> Option<Recorded> {
        let takes: Vec<NewTake> = (self.takes.into_iter())
            .filter_map(|t| punched_take(t, range, catch))
            .collect();
        (!takes.is_empty()).then(|| Recorded {
            active: takes.len() - 1,
            takes,
        })
    }
}

fn punched_take(take: NewTake, range: TickRange, catch: u64) -> Option<NewTake> {
    let start = range.start().max(take.origin);
    let end = range.end();
    if start >= end {
        return None;
    }
    let mut notes: Vec<Note> = (take.notes.iter())
        .filter_map(|n| {
            let (s, e) = (take.origin + n.start, take.origin + n.end());
            let early = s < start && s.saturating_add(catch) >= start && e > start;
            ((start..end).contains(&s) || early).then(|| {
                let s = s.max(start);
                Note {
                    start: s - start,
                    length: e.min(end) - s,
                    ..*n
                }
            })
        })
        .collect();
    if notes.is_empty() {
        return None;
    }
    // Early keys now start together with the ones pressed on the start.
    notes.sort_by_key(|n| (n.start, n.key));
    let mut head = Vec::new();
    let mut inside = Vec::new();
    for c in &take.controls {
        let at = take.origin + c.tick;
        if at < start {
            set_start(&mut head, c.value);
        } else if at < end {
            inside.push(ControlPoint {
                tick: at - start,
                value: c.value,
            });
        }
    }
    let mut controls: Vec<ControlPoint> = (head.into_iter())
        .map(|value| ControlPoint { tick: 0, value })
        .collect();
    controls.append(&mut inside);
    Some(NewTake {
        origin: start,
        length: end - start,
        notes,
        controls,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::record::{HeldControls, RecEvent, RecEventKind, Recorder};
    use crate::song::{CC_SUSTAIN, ControlValue};

    const BAR: u64 = 7_680;
    const CATCH: u64 = 960;

    fn on(tick: i64, lap: u32, key: u8) -> RecEvent {
        RecEvent {
            tick,
            lap,
            kind: RecEventKind::NoteOn { key, velocity: 100 },
        }
    }

    fn off(tick: i64, lap: u32, key: u8) -> RecEvent {
        RecEvent {
            tick,
            lap,
            kind: RecEventKind::NoteOff { key },
        }
    }

    fn cc(tick: i64, number: u8, value: u8) -> RecEvent {
        RecEvent {
            tick,
            lap: 0,
            kind: RecEventKind::Cc { number, value },
        }
    }

    fn range(a: u64, b: u64) -> TickRange {
        TickRange::new(a, b).unwrap()
    }

    /// Recorded from 0 without a loop, stopped at `stop`.
    fn recorded(events: &[RecEvent], stop: i64) -> Recorded {
        let mut r = Recorder::new(0, None, HeldControls::default());
        for e in events {
            r.push(*e);
        }
        r.finish(stop, 0).expect("notes")
    }

    fn keys(take: &NewTake) -> Vec<(u64, u64, u8)> {
        (take.notes.iter())
            .map(|n| (n.start, n.length, n.key))
            .collect()
    }

    #[test]
    fn a_note_on_the_start_is_inside_and_one_on_the_end_is_not() {
        let (a, b) = (BAR as i64, 2 * BAR as i64);
        let got = recorded(
            &[
                on(a - 1_000, 0, 59),
                off(a - 961, 0, 59),
                on(a, 0, 60),
                off(a + 100, 0, 60),
                on(b - 1, 0, 61),
                off(b + 500, 0, 61),
                on(b, 0, 62),
                off(b + 100, 0, 62),
            ],
            3 * BAR as i64,
        )
        .punched(range(BAR, 2 * BAR), CATCH)
        .unwrap();
        assert_eq!(got.takes.len(), 1);
        let take = &got.takes[0];
        // The take fills the range, whatever was played around it.
        assert_eq!((take.origin, take.length), (BAR, BAR));
        // The key pressed one tick before the end is cut at the end.
        assert_eq!(keys(take), [(0, 100, 60), (BAR - 1, 1, 61)]);
        assert!(take.is_valid());
    }

    #[test]
    fn a_key_held_over_the_start_is_kept_only_when_pressed_just_before_it() {
        let a = BAR as i64;
        let got = recorded(
            &[
                // Long before the range, held into it: not the range's.
                on(a - CATCH as i64 - 1, 0, 48),
                // Within the catch, held into it: a first note played early.
                on(a - CATCH as i64, 0, 50),
                on(a - 10, 0, 52),
                // Within the catch, let go before the start: not played inside.
                on(a - 20, 0, 55),
                off(a - 5, 0, 55),
                // Let go exactly on the start: it did not sound inside.
                on(a - 30, 0, 57),
                off(a, 0, 57),
                off(a + 200, 0, 48),
                off(a + 300, 0, 50),
                off(a + 400, 0, 52),
            ],
            2 * BAR as i64,
        )
        .punched(range(BAR, 2 * BAR), CATCH)
        .unwrap();
        assert_eq!(keys(&got.takes[0]), [(0, 300, 50), (0, 400, 52)]);
        assert!(got.takes[0].is_valid());
    }

    #[test]
    fn nothing_played_inside_is_no_take() {
        let got = recorded(&[on(100, 0, 60), off(200, 0, 60)], BAR as i64);
        assert_eq!(got.punched(range(BAR, 2 * BAR), CATCH), None);
        // A range that ended before the recording began.
        let late = recorded(&[on(3 * BAR as i64, 0, 60)], 4 * BAR as i64);
        assert_eq!(late.punched(range(BAR, 2 * BAR), CATCH), None);
    }

    #[test]
    fn stopped_inside_the_range_the_take_still_fills_it() {
        let a = BAR as i64;
        let got = recorded(&[on(a + 10, 0, 60)], a + 500)
            .punched(range(BAR, 2 * BAR), CATCH)
            .unwrap();
        let take = &got.takes[0];
        assert_eq!((take.origin, take.length), (BAR, BAR));
        assert_eq!(keys(take), [(10, 490, 60)]);
    }

    #[test]
    fn a_recording_begun_inside_the_range_fills_it_from_where_it_began() {
        let from = BAR + 1_920;
        let mut r = Recorder::new(from, None, HeldControls::default());
        r.push(on(from as i64 + 5, 0, 60));
        let got = (r.finish(2 * BAR as i64 + 99, 0).unwrap())
            .punched(range(BAR, 2 * BAR), CATCH)
            .unwrap();
        let take = &got.takes[0];
        assert_eq!((take.origin, take.length), (from, 2 * BAR - from));
        assert_eq!(keys(take), [(5, 2 * BAR - from - 5, 60)]);
    }

    #[test]
    fn a_controller_keeps_its_moves_inside_and_the_value_it_came_in_with() {
        let a = BAR as i64;
        let got = recorded(
            &[
                cc(a - 500, CC_SUSTAIN, 127),
                cc(a - 400, 7, 90),
                cc(a - 300, 7, 80),
                on(a + 10, 0, 60),
                cc(a + 100, CC_SUSTAIN, 0),
                off(a + 200, 0, 60),
                cc(2 * a, CC_SUSTAIN, 127),
            ],
            3 * a,
        )
        .punched(range(BAR, 2 * BAR), CATCH)
        .unwrap();
        let point = |tick, number, value| ControlPoint {
            tick,
            value: ControlValue::Cc { number, value },
        };
        assert_eq!(
            got.takes[0].controls,
            [
                point(0, CC_SUSTAIN, 127),
                point(0, 7, 80),
                point(100, CC_SUSTAIN, 0)
            ]
        );
        assert!(got.takes[0].is_valid());

        // A pedal let go again before the range is at rest there: nothing is written.
        let rest = recorded(
            &[
                cc(a - 500, CC_SUSTAIN, 127),
                cc(a - 400, CC_SUSTAIN, 0),
                on(a, 0, 60),
            ],
            2 * a,
        )
        .punched(range(BAR, 2 * BAR), CATCH)
        .unwrap();
        assert_eq!(rest.takes[0].controls, []);
    }

    #[test]
    fn with_the_loop_each_pass_inside_the_range_is_a_take() {
        // The loop is bars 1 to 4, the range bar 2.
        let (l, a) = (range(0, 4 * BAR), BAR as i64);
        let mut r = Recorder::new(0, Some(l), HeldControls::default());
        // Pass 0: only outside. Pass 1: inside. Pass 2: inside, held past the range's end.
        r.push(on(100, 0, 40));
        r.push(off(200, 0, 40));
        r.push(on(a + 10, 1, 60));
        r.push(off(a + 20, 1, 60));
        r.push(on(a - 100, 2, 62));
        r.push(on(2 * a - 50, 2, 64));
        r.push(off(3 * a, 2, 62));
        r.push(off(3 * a, 2, 64));
        let got = r.finish(3 * a + 5, 2).unwrap();
        assert_eq!(got.takes.len(), 3);
        let got = got.punched(range(BAR, 2 * BAR), CATCH).unwrap();
        assert_eq!((got.takes.len(), got.active), (2, 1));
        for take in &got.takes {
            assert_eq!((take.origin, take.length), (BAR, BAR));
            assert!(take.is_valid());
        }
        assert_eq!(keys(&got.takes[0]), [(10, 10, 60)]);
        assert_eq!(keys(&got.takes[1]), [(0, BAR, 62), (BAR - 50, 50, 64)]);
    }
}
