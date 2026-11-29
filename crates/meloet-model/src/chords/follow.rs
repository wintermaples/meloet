//! 「コードについて行く」 (round 14, E7): when a chord of the lane is changed, moved or deleted,
//! the notes of the following tracks whose chord changed move to the new chord, in the same
//! step.
//!
//! - A note's chord is the one sounding [`FOLLOW_EARLY`] after its start (a played note comes
//!   a little early), or at its last tick when it is shorter. Only notes inside their clip,
//!   whose chord was there before and after and is another one now, move.
//! - Everything moves with the root, the shorter way (a tritone goes up when the new root's
//!   number is higher, so going there and back gives the same keys). A note that is the
//!   third, the fifth or the seventh of the old chord (a sus chord's 2nd or 4th counts as the
//!   third) also takes the new chord's: the difference of the two (−3 to +3 semitones) is
//!   added. A role the new chord does not have goes to the nearest note of the new chord.
//! - A note that is no tone of the old chord moves with the root only; when it was in the key
//!   and lands outside it, it goes to the nearest note of the key (the key: [`super::key_at`],
//!   else the one given).
//! - Keys stay in 0..=127 by octaves. Two notes on one key that come to overlap in time: the
//!   one that starts first stays (of two starting together, the longer); the other goes.
//! - Start, length and velocity stay. Each clip changed gets a new take (the take rule).

use crate::edit::{EditError, track_index};
use crate::history::StepKind;
use crate::notes::{Content, lifted, put_take, song_controls, song_notes};
use crate::song::{Doc, Note};
use crate::tempo_map::TempoMap;
use crate::time::TICKS_PER_QUARTER;

use super::{Chord, ChordSpan, SongKey, chord_spans, key_at};

/// A 32nd note: how far after its start a note's chord is looked for.
pub const FOLLOW_EARLY: u64 = TICKS_PER_QUARTER / 8;

/// How far the root moves from `from` to `to`, the shorter way; a tritone goes up when `to`
/// is the higher number.
fn root_move(from: u8, to: u8) -> i32 {
    let up = (i32::from(to) - i32::from(from)).rem_euclid(12);
    match up {
        0..=5 => up,
        6 if to > from => 6,
        _ => up - 12,
    }
}

/// The key nearest to `key` that `keep` says yes to; of two as near, the lower one.
fn nearest(key: i32, keep: impl Fn(u8) -> bool) -> i32 {
    for d in 0..12 {
        for k in [key - d, key + d] {
            if keep(k.rem_euclid(12) as u8) {
                return k;
            }
        }
    }
    key
}

fn fold(key: i32) -> u8 {
    let mut k = key;
    while k < 0 {
        k += 12;
    }
    while k > 127 {
        k -= 12;
    }
    k as u8
}

/// Where `key` goes when its chord `from` becomes `to`, in `scale` (the key there, if the song
/// has one).
pub fn followed_key(key: u8, from: Chord, to: Chord, scale: Option<SongKey>) -> u8 {
    let d = root_move(from.root(), to.root());
    let k = i32::from(key);
    let moved = match from.role_of(key) {
        Some(role) => {
            let old = from.quality.roles()[role];
            match to.quality.roles().get(role) {
                Some(&new) => k + d + i32::from(new) - i32::from(old),
                None => nearest(k + d, |pc| to.has(pc)),
            }
        }
        None => {
            let shifted = k + d;
            match scale {
                Some(s) if s.contains(key) && !s.contains(fold(shifted)) => {
                    nearest(shifted, |pc| s.contains(pc))
                }
                _ => shifted,
            }
        }
    };
    fold(moved)
}

fn span_at(spans: &[ChordSpan], tick: u64) -> Option<Chord> {
    let n = spans.partition_point(|s| s.tick <= tick);
    let s = spans.get(n.checked_sub(1)?)?;
    (tick < s.end).then_some(s.chord)
}

/// The notes with the moved ones' keys; the second value marks the moved ones. Of two on one
/// key overlapping in time where one was moved, the later (or, starting together, the
/// shorter) is left out.
fn without_overlaps(notes: Vec<(Note, bool)>) -> Vec<(Note, bool)> {
    let mut order: Vec<usize> = (0..notes.len()).collect();
    order.sort_by_key(|&i| {
        let n = notes[i].0;
        (n.key, n.start, std::cmp::Reverse(n.length), i)
    });
    let mut dropped = vec![false; notes.len()];
    let mut kept: Option<usize> = None;
    for i in order {
        let n = notes[i].0;
        if let Some(k) = kept {
            let held = notes[k].0;
            if held.key == n.key && n.start < held.end() && (notes[k].1 || notes[i].1) {
                dropped[i] = true;
                continue;
            }
        }
        if kept.is_none_or(|k| notes[k].0.key != n.key || n.end() > notes[k].0.end()) {
            kept = Some(i);
        }
    }
    (notes.into_iter().zip(dropped))
        .filter_map(|(n, d)| (!d).then_some(n))
        .collect()
}

/// `after` (the lane changed from `before`) with the notes of the following tracks moved.
pub(super) fn follow(
    before: &Doc,
    after: Doc,
    scale: Option<SongKey>,
    step: StepKind,
) -> Result<Doc, EditError> {
    let map = TempoMap::new(&before.timeline);
    let old = chord_spans(before, &map);
    let new = chord_spans(&after, &map);
    let mut doc = after;
    for &track in &doc.chords.followers.clone() {
        if !super::can_follow(&doc, track) {
            continue;
        }
        let ti = track_index(&doc, track)?;
        for ci in 0..doc.tracks[ti].clips.len() {
            let clip = &doc.tracks[ti].clips[ci];
            if !clip.is_keys() {
                continue;
            }
            let (up, l) = lifted(clip);
            let mut changed = false;
            let notes: Vec<(Note, bool)> = (song_notes(&up).into_iter())
                .map(|n| {
                    let start = n.start - l;
                    if start < clip.start || start >= clip.end {
                        return (n, false);
                    }
                    let probe = (start + FOLLOW_EARLY).min(start + n.length.max(1) - 1);
                    match (span_at(&old, probe), span_at(&new, probe)) {
                        (Some(from), Some(to)) if from != to => {
                            let key = followed_key(n.key, from, to, key_at(&doc, probe).or(scale));
                            changed |= key != n.key;
                            (Note { key, ..n }, key != n.key)
                        }
                        _ => (n, false),
                    }
                })
                .collect();
            if !changed {
                continue;
            }
            let content = Content {
                notes: without_overlaps(notes)
                    .into_iter()
                    .map(|(n, _)| (n, false))
                    .collect(),
                controls: (song_controls(&up).into_iter())
                    .map(|c| (c, false))
                    .collect(),
                origin: clip.active_take().take.origin.clone(),
            };
            match put_take(&doc, (ti, ci), content, false, step) {
                Ok(edited) => doc = edited.edit.doc,
                Err(EditError::Unchanged) => {}
                Err(e) => return Err(e),
            }
        }
    }
    Ok(doc)
}

#[cfg(test)]
mod tests;
