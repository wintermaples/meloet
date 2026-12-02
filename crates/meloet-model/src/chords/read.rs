//! 「ノートから読む」 (round 14, E7): the chords of a keys track's notes, into the lane, one
//! step.
//!
//! - The notes are those of the clips' shown takes, cut at the clips' ends. They are read from
//!   the head of the bar of the first one to the end of the bar where the last one ends; the
//!   lane's chords there are replaced, the others stay.
//! - Each bar is read whole, and when its meter has an even number of beats also as two
//!   halves. A part's weights are how many ticks each pitch class sounds in it (velocity does
//!   not count); its bass is the lowest key that sounds at least an eighth of the part (else
//!   the lowest key).
//! - A chord's score, in hundredths of the part's sounding ticks `t`: 100 × the ticks of its
//!   tones − 100 × the ticks of the others − 15 t for each tone that is missing (less than 5 %
//!   of the strongest pitch class) + 10 t when the bass is its root − 20 t for a chord of four
//!   notes. Its root must sound; a chord of four notes needs its third and its fourth tone.
//!   The best one wins; of two as good: the bass as the root, then all tones in the key, then
//!   the order of [`ChordQuality::ALL`], then the lower root. Below 30 t nothing is read.
//! - A bar is two chords when its halves give two others, each at least 50 per half's tick,
//!   and together more than 10 per bar's tick better than the whole bar. A part with nothing
//!   read writes nothing; a chord the same as the one sounding before it is left out.

use crate::TrackId;
use crate::edit::{Edit, EditError, track_index};
use crate::history::StepKind;
use crate::notes::{lifted, song_notes};
use crate::song::Doc;
use crate::tempo_map::TempoMap;

use super::{Chord, ChordQuality, SongKey, can_follow, key_at, place_chords};

/// A note of a song as it sounds: from `start` to `end`.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Sounding {
    pub(crate) start: u64,
    pub(crate) end: u64,
    pub(crate) key: u8,
}

fn sounding(doc: &Doc, ti: usize) -> Vec<Sounding> {
    let mut out = Vec::new();
    for clip in &doc.tracks[ti].clips {
        if !clip.is_keys() {
            continue;
        }
        let (up, l) = lifted(clip);
        for n in song_notes(&up) {
            let start = (n.start - l).max(clip.start);
            let end = (n.start - l + n.length).min(clip.end);
            if start < end {
                out.push(Sounding {
                    start,
                    end,
                    key: n.key,
                });
            }
        }
    }
    out
}

/// What breaks a tie of scores, larger first: the bass as the root, all tones in the key, the
/// earlier kind, the lower root.
type Rank = (bool, bool, usize, u8);

/// The best chord of the notes in `from..to` and its score; `None` when nothing is read.
fn best(notes: &[Sounding], from: u64, to: u64, key: Option<SongKey>) -> Option<(Chord, i128)> {
    let mut w = [0i128; 12];
    let mut lowest: Option<(u8, u64)> = None;
    let mut held: Vec<(u8, u64)> = Vec::new();
    for n in notes {
        let (a, b) = (n.start.max(from), n.end.min(to));
        if a >= b {
            continue;
        }
        w[usize::from(n.key % 12)] += i128::from(b - a);
        held.push((n.key, b - a));
        lowest = Some(lowest.map_or((n.key, b - a), |l| l.min((n.key, b - a))));
    }
    let total: i128 = w.iter().sum();
    if total == 0 {
        return None;
    }
    let long = (to - from) / 8;
    let mut by_key: Vec<(u8, u64)> = Vec::new();
    for (k, t) in held {
        match by_key.iter_mut().find(|(x, _)| *x == k) {
            Some(e) => e.1 += t,
            None => by_key.push((k, t)),
        }
    }
    let bass = (by_key.iter())
        .filter(|(_, t)| *t >= long)
        .map(|(k, _)| *k)
        .min()
        .or(lowest.map(|(k, _)| k))?
        % 12;
    let strongest = *w.iter().max().expect("12 of them");
    let missing = |pc: u8| w[usize::from(pc)] * 20 < strongest;
    let mut found: Option<(Chord, i128, Rank)> = None;
    for root in 0..12u8 {
        if w[usize::from(root)] == 0 {
            continue;
        }
        for (order, &quality) in ChordQuality::ALL.iter().enumerate() {
            let chord = Chord { root, quality };
            let pcs: Vec<u8> = chord.pitch_classes().collect();
            if pcs.len() == 4 && (missing(pcs[1]) || missing(pcs[3])) {
                continue;
            }
            let covered: i128 = pcs.iter().map(|&pc| w[usize::from(pc)]).sum();
            let outside = total - covered;
            let gone = pcs.iter().filter(|&&pc| missing(pc)).count() as i128;
            let score = 100 * covered - 100 * outside - 15 * gone * total
                + if bass == root { 10 * total } else { 0 }
                - if pcs.len() == 4 { 20 * total } else { 0 };
            let in_key = key.is_some_and(|k| pcs.iter().all(|&pc| k.contains(pc)));
            let rank = (bass == root, in_key, usize::MAX - order, 11 - root);
            let better = match &found {
                None => true,
                Some((_, s, r)) => (score, rank) > (*s, *r),
            };
            if better {
                found = Some((chord, score, rank));
            }
        }
    }
    let (chord, score, _) = found?;
    (score >= 30 * total).then_some((chord, score))
}

fn sounding_ticks(notes: &[Sounding], from: u64, to: u64) -> i128 {
    (notes.iter())
        .map(|n| i128::from(n.end.min(to).saturating_sub(n.start.max(from))))
        .sum()
}

/// The chords read in the bar `from..to` whose meter has `beats` beats of `per_beat` ticks.
fn bar_chords(
    notes: &[Sounding],
    from: u64,
    to: u64,
    beats: u64,
    per_beat: u64,
    key: Option<SongKey>,
) -> Vec<(u64, Chord)> {
    let whole = best(notes, from, to, key);
    if beats.is_multiple_of(2) && beats >= 2 {
        let mid = from + beats / 2 * per_beat;
        if let (Some((a, sa)), Some((b, sb))) =
            (best(notes, from, mid, key), best(notes, mid, to, key))
        {
            let ta = sounding_ticks(notes, from, mid);
            let tb = sounding_ticks(notes, mid, to);
            let gain = sa + sb - whole.map_or(i128::MIN / 4, |(_, s)| s);
            if a != b && sa >= 50 * ta && sb >= 50 * tb && gain > 10 * (ta + tb) {
                return vec![(from, a), (mid, b)];
            }
        }
    }
    whole.map(|(c, _)| vec![(from, c)]).unwrap_or_default()
}

/// The chords read from `notes` in the bars from the bar head `from` up to `to`, each at the
/// head or the middle of its bar. `key`: the key where the lane has no key change before a
/// bar.
pub(crate) fn read_bars(
    doc: &Doc,
    map: &TempoMap,
    notes: &[Sounding],
    from: u64,
    to: u64,
    key: Option<SongKey>,
) -> Vec<(u64, Chord)> {
    let mut read = Vec::new();
    let mut bar = map.meter_at(from).bar;
    loop {
        let head = map.tick_of_bar(bar);
        if head >= to {
            break;
        }
        let next = map.tick_of_bar(bar + 1);
        let meter = map.meter_at(head).meter;
        let here = key_at(doc, head).or(key);
        read.extend(bar_chords(
            notes,
            head,
            next,
            u64::from(meter.num()),
            meter.ticks_per_beat(),
            here,
        ));
        bar += 1;
    }
    read
}

/// 「ノートから読む」 of `track`. `key`: the key where the lane has no key change before a bar.
/// `NotKeys` for a vocal or drum track, `Unchanged` when no chord is read. Returns the edit
/// and how many chords went in.
pub fn read_chords(
    doc: &Doc,
    track: TrackId,
    key: Option<SongKey>,
) -> Result<(Edit, usize), EditError> {
    let ti = track_index(doc, track)?;
    if !can_follow(doc, track) {
        return Err(EditError::NotKeys);
    }
    let notes = sounding(doc, ti);
    let (Some(first), Some(last)) = (
        notes.iter().map(|n| n.start).min(),
        notes.iter().map(|n| n.end).max(),
    ) else {
        return Err(EditError::Unchanged);
    };
    let map = TempoMap::new(&doc.timeline);
    let from = map.meter_at(first).bar_tick;
    let to = map.bar_at_or_after(last);
    let read = read_bars(doc, &map, &notes, from, to, key);
    if read.is_empty() {
        return Err(EditError::Unchanged);
    }
    let (new, count) = place_chords(doc, from, to, &read)?;
    let marks = |d: &Doc| -> Vec<(u64, Chord)> {
        (d.chords.chords.iter())
            .map(|c| (c.tick, c.chord))
            .collect()
    };
    if marks(&new) == marks(doc) {
        return Err(EditError::Unchanged);
    }
    Ok((
        Edit {
            doc: new,
            step: StepKind::ReadChords { track, count },
        },
        count,
    ))
}

#[cfg(test)]
mod tests;
