//! Round 14 O2: 「ペダルのにごり取り」 (spec 3, round 14 O2; docs/architecture.md 27-34).
//!
//! In the shown take of a keys clip, the places where a chord changes and notes of the chord
//! before still ring by the sustain pedal alone, and the move of that pedal change to the
//! usual form: let go just after the new chord is played, pressed again as long after as the
//! person did, and not before the fingers have left the keys of the chord before.
//!
//! What sounds is counted as [`crate::playback`] plays it: only inside the clip, the pedal is
//! down from a value of 64, and at one tick a release comes before the pedal and the pedal
//! before a press.
//!
//! - **Chord changes**: the chords of the lane that sound in the clip; with none, the chords
//!   read from the clip's own notes ([`crate::chords::read`]: a bar or half a bar each). A
//!   chord the same as the one before is no change.
//! - **Where it is played** (`T`): the note start nearest to the change (the earlier of two as
//!   near), at most [`PEDAL_NEAR_TICKS`] from it, then the first start of that strike (starts
//!   [`PEDAL_STRIKE_MS`] apart or less). A change with no such start is passed over.
//! - **Notes of the chord before**: the ones that start before `T` and are no tone of the new
//!   chord and of no key played in the strike.
//! - **Muddy**: such a note, let go by the finger, rings by the pedal alone for
//!   [`PEDAL_LATE_MS`]`[0]` or more after `T`.
//! - **Late**: the pedal is let go within [`PEDAL_LATE_MOST_MS`] of `T` and nearer to `T`
//!   than to the next change. Else the pedal was not changed here ([`PedalSpotKind::NoChange`],
//!   shown only).
//! - **Caught again**: such a note is still held by a finger when the pedal is pressed again,
//!   and then rings by the pedal alone for [`PEDAL_LATE_MS`]`[0]` or more. Moving the press to
//!   just after the fingers leave puts it right, when that is within
//!   [`PEDAL_REPRESS_MOST_MS`] of `T` and lets go of no other note; else it is
//!   [`PedalSpotKind::FingerHeld`], shown only.

use crate::chords::read::{Sounding, read_bars};
use crate::chords::{Chord, chords_in, key_at};
use crate::edit::{EditError, keys_clip_index};
use crate::history::StepKind;
use crate::notes::{
    Content, NotesEdited, lifted, pick, put_take, song_controls, song_notes, unmarked,
};
use crate::song::{CC_SUSTAIN, Clip, ClipId, ControlPoint, ControlValue, Doc};
use crate::tempo_map::TempoMap;
use crate::time::TICKS_PER_QUARTER;

/// How long a note of the chord before rings by the pedal alone to count: for 「全部」,
/// 「ふつう」 and 「はっきりにごる所だけ」.
pub const PEDAL_LATE_MS: [u32; 3] = [60, 100, 150];
/// A pedal let go later than this after the chord is not a late change of that chord.
pub const PEDAL_LATE_MOST_MS: u32 = 600;
/// Where the fix lets the pedal go: this long after the new chord.
pub const PEDAL_RELEASE_AFTER_MS: u32 = 20;
/// Note starts this near are one strike (a rolled chord).
pub const PEDAL_STRIKE_MS: u32 = 50;
/// The fix does not move the second press further from the chord than this.
pub const PEDAL_REPRESS_MOST_MS: u32 = 300;
/// How far from a chord change its strike may be: a sixteenth note.
pub const PEDAL_NEAR_TICKS: u64 = TICKS_PER_QUARTER / 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PedalSpotKind {
    /// The pedal is let go late: the fix moves the change earlier.
    LateRelease,
    /// The pedal is pressed again while fingers still hold the chord before: the fix moves
    /// the press later.
    EarlyRepress,
    /// The pedal stays down over the chord change. Shown only.
    NoChange,
    /// Fingers hold the chord before so long that no move of the pedal helps. Shown only.
    FingerHeld,
}

/// One place. Positions are song ticks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PedalSpot {
    /// Where the new chord is played.
    pub at: u64,
    /// Where the last of the notes of `keys` stops ringing; of `held` when `keys` is empty.
    pub until: u64,
    pub kind: PedalSpotKind,
    /// The index in [`PEDAL_LATE_MS`] of the longest time met by `ring_ms`.
    pub grade: u8,
    /// How long after `at` the pedal is let go; 0 unless `LateRelease`.
    pub late_ms: u32,
    /// The longest a note of `keys` rings by the pedal alone; of `held` when `keys` is empty.
    pub ring_ms: u32,
    /// The keys of the muddy notes the fix clears (for `NoChange`: the muddy notes), from the
    /// lowest, each once.
    pub keys: Vec<u8>,
    /// The keys left by fingers that the fix does not clear.
    pub held: Vec<u8>,
    /// The pedal's release as played, and where the fix puts it.
    pub release: Option<(u64, u64)>,
    /// The pedal's second press as played, and where the fix puts it.
    pub repress: Option<(u64, u64)>,
}

impl PedalSpot {
    pub fn fixable(&self) -> bool {
        self.release.is_some() || self.repress.is_some()
    }
}

/// A stretch with the pedal down, in positions of the lifted clip. `up_at` is `None` when the
/// pedal is still down at the clip's end.
#[derive(Debug, Clone, Copy)]
struct Seg {
    down: u64,
    up: u64,
    down_at: usize,
    up_at: Option<usize>,
}

impl Seg {
    /// A note let go at `off` rings on by the pedal.
    fn catches(&self, off: u64) -> bool {
        self.down < off && off < self.up
    }
}

#[derive(Debug, Clone, Copy)]
struct Played {
    on: u64,
    off: u64,
    key: u8,
}

struct Found {
    spot: PedalSpot,
    /// Control points (by index in the take) and where they go, in positions of the lifted
    /// clip.
    moves: Vec<(usize, u64)>,
}

/// What [`found`] read: the spots, the take's control points and the lifted clip.
struct Read {
    spots: Vec<Found>,
    points: Vec<ControlPoint>,
    clip: Clip,
}

fn pedal_value(p: &ControlPoint) -> Option<u8> {
    match p.value {
        ControlValue::Cc {
            number: CC_SUSTAIN,
            value,
        } => Some(value),
        _ => None,
    }
}

fn segments(points: &[ControlPoint], end: u64) -> Vec<Seg> {
    let mut out: Vec<Seg> = Vec::new();
    let mut open: Option<(u64, usize)> = None;
    for (i, p) in points.iter().enumerate() {
        let Some(value) = pedal_value(p) else {
            continue;
        };
        if p.tick >= end {
            break;
        }
        match (open, value >= 64) {
            (None, true) => open = Some((p.tick, i)),
            (Some((down, down_at)), false) => {
                open = None;
                if p.tick > down {
                    out.push(Seg {
                        down,
                        up: p.tick,
                        down_at,
                        up_at: Some(i),
                    });
                }
            }
            _ => {}
        }
    }
    if let Some((down, down_at)) = open {
        out.push(Seg {
            down,
            up: end,
            down_at,
            up_at: None,
        });
    }
    out
}

/// The chord changes of the lifted clip `c`: where, and the pitch classes of the new chord.
fn changes(
    doc: &Doc,
    map: &TempoMap,
    c: &Clip,
    l: u64,
    notes: &[Played],
) -> Vec<(u64, [bool; 12])> {
    let (start, end) = (c.start - l, c.end - l);
    let mut marks: Vec<(u64, Chord)> = chords_in(doc, map, start, end)
        .into_iter()
        .map(|s| (s.tick, s.chord))
        .collect();
    if marks.is_empty() {
        let sounding: Vec<Sounding> = (notes.iter())
            .map(|n| Sounding {
                start: n.on - l,
                end: n.off - l,
                key: n.key,
            })
            .collect();
        let to = map.bar_at_or_after(end);
        // Bar by bar over only the notes that sound in the bar, so a long clip stays linear.
        let mut next = 0;
        let mut live: Vec<Sounding> = Vec::new();
        let mut bar = map.meter_at(start).bar;
        loop {
            let head = map.tick_of_bar(bar);
            if head >= to {
                break;
            }
            let tail = map.tick_of_bar(bar + 1);
            live.retain(|n| n.end > head);
            while next < sounding.len() && sounding[next].start < tail {
                live.push(sounding[next]);
                next += 1;
            }
            marks.extend(read_bars(doc, map, &live, head, tail, key_at(doc, head)));
            bar += 1;
        }
    }
    let mut out = Vec::new();
    let mut last = None;
    for (tick, chord) in marks {
        if last == Some(chord) {
            continue;
        }
        last = Some(chord);
        let mut pcs = [false; 12];
        for pc in chord.pitch_classes() {
            pcs[usize::from(pc % 12)] = true;
        }
        out.push((tick + l, pcs));
    }
    out
}

fn found(doc: &Doc, clip: &Clip) -> Read {
    let (c, l) = lifted(clip);
    let points = song_controls(&c);
    let segs = segments(&points, c.end);
    let mut out = Vec::new();
    if segs.is_empty() {
        return Read {
            spots: out,
            points,
            clip: c,
        };
    }
    let mut notes: Vec<Played> = (song_notes(&c).iter())
        .filter(|n| n.start >= c.start && n.start < c.end)
        .map(|n| Played {
            on: n.start,
            off: n.end().min(c.end),
            key: n.key,
        })
        .collect();
    notes.sort_by_key(|n| (n.on, n.key));
    let map = TempoMap::new(&doc.timeline);
    let secs = |x: u64| map.seconds_at(x.saturating_sub(l) as f64);
    let ms_between = |a: u64, b: u64| -> u32 {
        if b <= a {
            return 0;
        }
        ((secs(b) - secs(a)) * 1000.0).round() as u32
    };
    let after = |x: u64, ms: u32| -> u64 {
        map.tick_at(secs(x) + f64::from(ms) / 1000.0).round() as u64 + l
    };

    // Each change with the start of its strike and what counts as the new chord.
    let mut strikes: Vec<(u64, [bool; 12])> = Vec::new();
    for (at, mut pcs) in changes(doc, &map, &c, l, &notes) {
        let lo = at.saturating_sub(PEDAL_NEAR_TICKS);
        let hi = at.saturating_add(PEDAL_NEAR_TICKS);
        let i = notes.partition_point(|n| n.on < at);
        let later = notes.get(i).map(|n| n.on).filter(|&t| t <= hi);
        let earlier = (i.checked_sub(1).map(|i| notes[i].on)).filter(|&t| t >= lo);
        let mut t = match (earlier, later) {
            (Some(e), Some(n)) if n - at < at - e => n,
            (Some(e), _) => e,
            (None, Some(n)) => n,
            (None, None) => continue,
        };
        loop {
            let j = notes.partition_point(|n| n.on < t);
            match j.checked_sub(1).map(|j| notes[j].on) {
                Some(p) if p >= lo && ms_between(p, t) <= PEDAL_STRIKE_MS => t = p,
                _ => break,
            }
        }
        if strikes.last().is_some_and(|&(p, _)| t <= p) {
            continue;
        }
        let strike_end = after(t, PEDAL_STRIKE_MS);
        for n in &notes[notes.partition_point(|n| n.on < t)..] {
            if n.on > strike_end {
                break;
            }
            pcs[usize::from(n.key % 12)] = true;
        }
        strikes.push((t, pcs));
    }

    for (k, &(t, pcs)) in strikes.iter().enumerate() {
        let bound = strikes.get(k + 1).map_or(c.end, |s| s.0);
        let is_last = k + 1 == strikes.len();
        let before = &notes[..notes.partition_point(|n| n.on < t)];
        let old = |n: &Played| !pcs[usize::from(n.key % 12)];
        let first_later = segs.partition_point(|s| s.down <= t);
        let under = (first_later.checked_sub(1)).filter(|&i| t < segs[i].up);

        let mut spot = PedalSpot {
            at: t - l,
            until: t - l,
            kind: PedalSpotKind::FingerHeld,
            grade: 0,
            late_ms: 0,
            ring_ms: 0,
            keys: Vec::new(),
            held: Vec::new(),
            release: None,
            repress: None,
        };
        let mut moves = Vec::new();
        // How long the notes ring and where they stop: those of `keys`, those of `held`.
        let mut ring = 0u32;
        let mut until = t;
        let mut ring_held = 0u32;
        let mut until_held = t;
        // The pedal press after `t` that belongs to this chord.
        let again: Option<Seg>;
        let mut late = false;

        if let Some(si) = under {
            let s = segs[si];
            let stop = s.up.min(bound);
            let muddy: Vec<(&Played, u32)> = (before.iter())
                .filter(|n| old(n) && s.catches(n.off))
                .map(|n| (n, ms_between(n.off.max(t), stop)))
                .filter(|&(_, ms)| ms >= PEDAL_LATE_MS[0])
                .collect();
            let changed = s.up_at.is_some() && s.up < bound;
            if !muddy.is_empty() {
                ring = muddy.iter().map(|&(_, ms)| ms).max().unwrap_or(0);
                until = stop;
                spot.keys.extend(muddy.iter().map(|(n, _)| n.key));
                let lateness = ms_between(t, s.up);
                late = changed
                    && lateness <= PEDAL_LATE_MOST_MS
                    && (is_last || s.up - t < bound - s.up);
                if late {
                    spot.kind = PedalSpotKind::LateRelease;
                    spot.late_ms = lateness;
                } else {
                    spot.kind = PedalSpotKind::NoChange;
                }
            }
            again = (changed && (late || muddy.is_empty()))
                .then(|| segs.get(si + 1).copied().filter(|n| n.down < bound))
                .flatten();
            if let (true, Some(up_at)) = (late, s.up_at) {
                let to = after(t, PEDAL_RELEASE_AFTER_MS).clamp(t, s.up - 1);
                moves.push((up_at, to));
                spot.release = Some((s.up - l, to - l));
                if let Some(n) = again {
                    // The press comes as long after the release as it was played, and not
                    // before a finger that left a key in between.
                    let fingers = (before.iter())
                        .filter(|o| o.off <= n.down)
                        .map(|o| o.off + 1)
                        .max()
                        .unwrap_or(0);
                    let press = (n.down - (s.up - to)).max(fingers).max(to + 1);
                    if press < n.down {
                        moves.push((n.down_at, press));
                        spot.repress = Some((n.down - l, press - l));
                    }
                }
            }
        } else {
            again = segs.get(first_later).copied().filter(|n| n.down < bound);
        }

        if let Some(n) = again {
            let caught: Vec<(&Played, u32)> = (before.iter())
                .filter(|o| old(o) && o.off > n.down && n.catches(o.off))
                .map(|o| (o, ms_between(o.off, n.up)))
                .filter(|&(_, ms)| ms >= PEDAL_LATE_MS[0])
                .collect();
            if let Some(last_off) = caught.iter().map(|(o, _)| o.off).max() {
                let rings = caught.iter().map(|&(_, ms)| ms).max().unwrap_or(0);
                let press = last_off + 1;
                // A note that is not of the chord before would lose the pedal.
                let blocked = (notes.iter())
                    .any(|o| o.off > n.down && o.off <= press && !(o.on < t && old(o)));
                let keys = caught.iter().map(|(o, _)| o.key);
                if !blocked && ms_between(t, last_off) <= PEDAL_REPRESS_MOST_MS {
                    ring = ring.max(rings);
                    until = until.max(n.up);
                    spot.keys.extend(keys);
                    moves.retain(|&(i, _)| i != n.down_at);
                    moves.push((n.down_at, press));
                    spot.repress = Some((n.down - l, press - l));
                    if !late {
                        spot.kind = PedalSpotKind::EarlyRepress;
                    }
                } else {
                    ring_held = rings;
                    until_held = n.up;
                    spot.held.extend(keys);
                }
            }
        }

        if spot.keys.is_empty() && spot.held.is_empty() {
            continue;
        }
        spot.keys.sort_unstable();
        spot.keys.dedup();
        spot.held.sort_unstable();
        spot.held.dedup();
        if spot.keys.is_empty() {
            (ring, until) = (ring_held, until_held);
        }
        spot.ring_ms = ring;
        spot.until = until - l;
        spot.grade = PEDAL_LATE_MS.iter().filter(|&&ms| ring >= ms).count() as u8 - 1;
        out.push(Found { spot, moves });
    }
    Read {
        spots: out,
        points,
        clip: c,
    }
}

/// The places of the shown take of `clip` where the pedal makes the sound muddy, in the order
/// of the song. `NotKeys` for a vocal clip.
pub fn pedal_spots(doc: &Doc, clip: ClipId) -> Result<Vec<PedalSpot>, EditError> {
    let (ti, ci) = keys_clip_index(doc, clip)?;
    let read = found(doc, &doc.tracks[ti].clips[ci]);
    Ok(read.spots.into_iter().map(|f| f.spot).collect())
}

/// 「直す」: the pedal changes of the spots at `indexes` (of [`pedal_spots`]) moved, a new take
/// in place of the shown one, one step. A pedal point the moved one passes over goes: left
/// behind, it would press or let go the pedal again. `Unchanged` when none of the spots can
/// be put right.
pub fn fix_pedal(doc: &Doc, clip: ClipId, indexes: &[usize]) -> Result<NotesEdited, EditError> {
    let (ti, ci) = keys_clip_index(doc, clip)?;
    let Read {
        spots,
        points,
        clip: c,
    } = found(doc, &doc.tracks[ti].clips[ci]);
    let picked = pick(indexes, spots.len())?;
    let mut to: Vec<Option<u64>> = vec![None; points.len()];
    let mut count = 0;
    for (f, &p) in spots.iter().zip(&picked) {
        if p && f.spot.fixable() {
            count += 1;
            for &(i, tick) in &f.moves {
                to[i] = Some(tick);
            }
        }
    }
    if count == 0 {
        return Err(EditError::Unchanged);
    }
    let mut gone = vec![false; points.len()];
    let mut pass = |j: usize| {
        if pedal_value(&points[j]).is_some() && to[j].is_none() {
            gone[j] = true;
        }
    };
    for (i, tick) in to.iter().enumerate() {
        let Some(tick) = *tick else { continue };
        if tick < points[i].tick {
            (0..i)
                .rev()
                .take_while(|&j| points[j].tick >= tick)
                .for_each(&mut pass);
        } else {
            (i + 1..points.len())
                .take_while(|&j| points[j].tick <= tick)
                .for_each(&mut pass);
        }
    }
    let controls = (points.iter().enumerate())
        .filter(|&(i, _)| !gone[i])
        .map(|(i, p)| match to[i] {
            Some(tick) => (ControlPoint { tick, ..*p }, true),
            None => (*p, false),
        })
        .collect();
    let content = Content {
        notes: unmarked(&c),
        controls,
        origin: c.active_take().take.origin.clone(),
    };
    put_take(
        doc,
        (ti, ci),
        content,
        true,
        StepKind::FixPedal { clip, count },
    )
}

#[cfg(test)]
mod tests;
