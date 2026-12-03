//! 「弾き直し」: a recording played over a keys clip replaces only the old notes
//! it covers, and goes in like 「重ねる」 ([`super::overdub`]) for the rest.
//!
//! Which old notes go is one pure rule, [`replaced`], over notes at song positions:
//!
//! - **The replayed time.** The new notes are cut into phrases: a note starts a new phrase
//!   when it starts more than [`REPLAY_JOIN`] after everything before it was let go. A phrase
//!   covers from [`REPLAY_WINDOW`] before its first note to the last release, less
//!   `REPLAY_WINDOW` (a key held a little into the next old note does not take it), and at
//!   least `REPLAY_WINDOW` past each start. An old note counts by its start; one that starts
//!   outside every phrase stays.
//! - **The same hand** (keys). Around the old note's start, the new notes of the phrase that
//!   sound or start within `REPLAY_JOIN` are the hand as it is there. Their keys, in order,
//!   are split where two neighbours are more than [`HAND_GAP`] apart; the old note goes when
//!   its key lies inside one of the groups (between two keys of it, or on one). So the other
//!   hand, a held bass and an inner part between two hands far apart stay.
//! - **A wrong key played right** (keys). A new note with no old note of its own key within
//!   `REPLAY_WINDOW` of its start takes one old note that starts within `REPLAY_WINDOW` of it
//!   and is at most [`NEAR_MISS`] keys away: the nearest in key, then in time.
//! - **Drums.** An old note goes when its start is in a phrase in which its own key was
//!   struck; no other key is touched.
//! - **A key struck again.** An old note that stays and still sounds where a new note of its
//!   key starts is cut there.

use crate::TrackId;
use crate::edit::{Edit, EditError, NewTake, RecordingAdded};
use crate::song::{Clip, Doc};

/// How far the start of an old note may be from the start of the note played in its place.
pub const REPLAY_WINDOW: i64 = 240;
/// The longest rest inside one replayed phrase, and how far around a place the hand is read.
pub const REPLAY_JOIN: i64 = 3840;
/// Keys further apart than this are two hands.
pub const HAND_GAP: u8 = 12;
/// How far off a wrong key may be to go with the right one played alone.
pub const NEAR_MISS: u8 = 2;

/// A note at song positions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Heard {
    pub start: i64,
    /// After `start`.
    pub end: i64,
    pub key: u8,
}

/// What [`replaced`] says of the old notes, by their index in the list given.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Replaced {
    /// The notes that go, in order.
    pub goes: Vec<usize>,
    /// The notes that stay and end earlier, with their new end, in order.
    pub cut: Vec<(usize, i64)>,
}

struct Phrase {
    from: i64,
    to: i64,
    /// Its notes in `new`, sorted by start.
    notes: std::ops::Range<usize>,
    /// The keys struck in it, one bit each.
    keys: u128,
}

/// The old notes that the new ones replace (see the module). `old` and `new` may come in any
/// order.
pub fn replaced(old: &[Heard], new: &[Heard], drums: bool) -> Replaced {
    let mut out = Replaced::default();
    let mut new: Vec<Heard> = new.iter().copied().filter(|n| n.key <= 127).collect();
    if new.is_empty() || old.is_empty() {
        return out;
    }
    new.sort_by_key(|n| (n.start, n.key));
    let reach = |n: &Heard| (n.start + REPLAY_WINDOW).max(n.end - REPLAY_WINDOW);

    let mut phrases: Vec<Phrase> = Vec::new();
    // The latest end among the notes up to each one, within its phrase.
    let mut ends: Vec<i64> = Vec::with_capacity(new.len());
    for (i, n) in new.iter().enumerate() {
        match phrases.last_mut() {
            Some(p) if n.start <= p.to + REPLAY_JOIN => {
                p.to = p.to.max(reach(n));
                p.notes.end = i + 1;
                p.keys |= 1 << n.key;
                ends.push(ends[i - 1].max(n.end));
            }
            _ => {
                phrases.push(Phrase {
                    from: n.start - REPLAY_WINDOW,
                    to: reach(n),
                    notes: i..i + 1,
                    keys: 1 << n.key,
                });
                ends.push(n.end);
            }
        }
    }

    // The starts of the notes of each key, in order.
    let by_key = |notes: &[Heard]| {
        let mut starts: Vec<Vec<i64>> = vec![Vec::new(); 128];
        for n in notes.iter().filter(|n| n.key <= 127) {
            starts[usize::from(n.key)].push(n.start);
        }
        starts.iter_mut().for_each(|s| s.sort_unstable());
        starts
    };
    let new_starts = by_key(&new);
    let old_starts = if drums { Vec::new() } else { by_key(old) };
    let has_near = |starts: &[i64], at: i64| {
        let i = starts.partition_point(|&s| s < at - REPLAY_WINDOW);
        starts.get(i).is_some_and(|&s| s <= at + REPLAY_WINDOW)
    };

    // A wrong key played right: each new note with no old note of its key takes the old
    // note nearest to it in key, then in time.
    let mut wrong = vec![false; old.len()];
    if !drums {
        let mut order: Vec<usize> = (0..old.len()).filter(|&i| old[i].key <= 127).collect();
        order.sort_by_key(|&i| old[i].start);
        for n in new.iter() {
            if has_near(&old_starts[usize::from(n.key)], n.start) {
                continue;
            }
            let first = order.partition_point(|&i| old[i].start < n.start - REPLAY_WINDOW);
            let best = (order[first..].iter())
                .take_while(|&&i| old[i].start <= n.start + REPLAY_WINDOW)
                .filter(|&&i| old[i].key.abs_diff(n.key) <= NEAR_MISS)
                .min_by_key(|&&i| {
                    let o = &old[i];
                    (o.key.abs_diff(n.key), (o.start - n.start).abs(), o.key)
                });
            if let Some(&i) = best {
                wrong[i] = true;
            }
        }
    }

    for (index, o) in old.iter().enumerate() {
        if o.key > 127 {
            continue;
        }
        let at = phrases.partition_point(|p| p.to < o.start);
        let phrase = phrases.get(at).filter(|p| p.from <= o.start);
        let goes = phrase.is_some_and(|p| {
            if drums {
                return p.keys & (1 << o.key) != 0;
            }
            // The hand around the old note: the nearest key at or below it and at or above.
            let (mut below, mut above): (Option<u8>, Option<u8>) = (None, None);
            let notes = &new[p.notes.clone()];
            let upto = notes.partition_point(|n| n.start <= o.start + REPLAY_JOIN);
            for (i, n) in notes[..upto].iter().enumerate().rev() {
                #[cfg(test)]
                tests::STEPS.with(|steps| steps.set(steps.get() + 1));
                if ends[p.notes.start + i] < o.start - REPLAY_JOIN {
                    break;
                }
                if n.end < o.start - REPLAY_JOIN {
                    continue;
                }
                if n.key <= o.key && below.is_none_or(|b| b < n.key) {
                    below = Some(n.key);
                }
                if n.key >= o.key && above.is_none_or(|a| a > n.key) {
                    above = Some(n.key);
                }
            }
            matches!((below, above), (Some(b), Some(a)) if a - b <= HAND_GAP)
        });
        if goes || wrong[index] {
            out.goes.push(index);
            continue;
        }
        let again = &new_starts[usize::from(o.key)];
        let i = again.partition_point(|&s| s <= o.start);
        if let Some(&s) = again.get(i).filter(|&&s| s < o.end) {
            out.cut.push((index, s));
        }
    }
    out
}

/// The notes of `take` at song positions.
pub fn heard_new(take: &NewTake) -> Vec<Heard> {
    let origin = take.origin as i64;
    (take.notes.iter())
        .map(|n| Heard {
            start: origin + n.start as i64,
            end: origin + n.end() as i64,
            key: n.key,
        })
        .collect()
}

/// [`replaced`] for the shown take of a keys clip: only its notes that start inside the clip
/// count, cut at the clip's end as they sound. The indexes are the shown take's.
pub fn replaced_in(clip: &Clip, new: &[Heard], drums: bool) -> Replaced {
    let shown = clip.active_take();
    let zero = clip.zero(shown);
    let mut index: Vec<usize> = Vec::new();
    let mut old: Vec<Heard> = Vec::new();
    for (i, n) in shown.take.notes.iter().enumerate() {
        if clip.holds(n.start) {
            let start = zero + n.start as i64;
            index.push(i);
            old.push(Heard {
                start,
                end: (start + n.length as i64).min(clip.end as i64),
                key: n.key,
            });
        }
    }
    let r = replaced(&old, new, drums);
    Replaced {
        goes: r.goes.into_iter().map(|i| index[i]).collect(),
        cut: r.cut.into_iter().map(|(i, end)| (index[i], end)).collect(),
    }
}

/// As [`super::overdub_recording`], with the old notes that `take` replays gone (see the
/// module). `drums`: the track plays a kit. The step is a `StepKind::Replay` when the notes
/// went into a clip, and a `StepKind::Record` when they made a new one.
pub fn replay_recording(
    doc: &Doc,
    track: TrackId,
    take: NewTake,
    drums: bool,
) -> Result<(Edit, RecordingAdded), EditError> {
    super::overdub::layered(doc, track, take, Some(drums))
}

#[cfg(test)]
mod tests;
