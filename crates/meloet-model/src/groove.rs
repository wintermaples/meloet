//! Round 14 E1: grooves (docs/architecture.md 27-23).
//!
//! A [`Groove`] is a row of grid cells, each `step` ticks long, that says for every cell how
//! far from its line a note of that cell is played ([`GrooveSlot::shift`], in ticks) and how
//! hard ([`GrooveSlot::velocity`]). The row repeats, counted like the quantize grid: from the
//! head of the bar of each meter change. It is in ticks, so it means the same at any tempo.
//!
//! Quantize pulls notes toward a groove in place of the grid (`crate::quantize`, [`Aim`]).
//! The grooves are the ones built in ([`BuiltinGroove`]), the ones taken out of a clip and
//! kept in the song ([`GrooveBook::stored`], [`extract_groove`]), and the sounds of the track
//! marked 「ノリの親」 ([`GrooveBook::parent`], [`parent_ticks`]).
//!
//! [`Aim`]: crate::quantize::Aim

use std::sync::Arc;

use crate::TrackId;
use crate::edit::{Edit, clip_index};
use crate::history::StepKind;
use crate::notes::{lifted, song_notes};
use crate::roll::Grid;
use crate::song::{ClipId, Doc};
use crate::tempo_map::TempoMap;
use crate::time::TICKS_PER_QUARTER;

/// A groove has at most this many cells (four bars of 4/4 in thirty-seconds).
pub const GROOVE_SLOTS_MAX: usize = 128;
/// A cell is at most this long: the longest bar a meter makes is shorter.
pub const GROOVE_STEP_MAX: u64 = 64 * TICKS_PER_QUARTER;
/// Grooves one song keeps at most.
pub const MAX_GROOVES: usize = 32;
/// A kept groove's name has at most this many characters.
pub const MAX_GROOVE_NAME_CHARS: usize = 64;

/// One cell of a groove.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct GrooveSlot {
    /// How far after the cell's line (before it when negative) its note is played, in ticks:
    /// at least minus half a step and less than half a step, so the note is still nearest to
    /// its own line.
    pub shift: i32,
    /// How hard, 1..=127; `None` says nothing (the cell had no note to learn from).
    pub velocity: Option<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Groove {
    step: u64,
    slots: Vec<GrooveSlot>,
}

impl Groove {
    /// `None` for a groove that cannot be: no cell or too many, a step of 0 or too long, a
    /// shift of half a step or more, a velocity of 0 or over 127.
    pub fn new(step: u64, slots: Vec<GrooveSlot>) -> Option<Groove> {
        let fits = |s: &GrooveSlot| {
            let twice = 2 * i64::from(s.shift);
            -(step as i64) <= twice && twice < step as i64
        };
        let ok = (1..=GROOVE_STEP_MAX).contains(&step)
            && (1..=GROOVE_SLOTS_MAX).contains(&slots.len())
            && slots.iter().all(fits)
            && (slots.iter()).all(|s| s.velocity.is_none_or(|v| (1..=127).contains(&v)));
        ok.then_some(Groove { step, slots })
    }

    /// The length of one cell, in ticks.
    pub fn step(&self) -> u64 {
        self.step
    }

    pub fn slots(&self) -> &[GrooveSlot] {
        &self.slots
    }

    /// Where cell `k` puts its note, in ticks after the head the cells are counted from; not
    /// before the head.
    fn place(&self, k: u64) -> u64 {
        let slot = self.slots[(k % self.slots.len() as u64) as usize];
        (k * self.step).saturating_add_signed(i64::from(slot.shift))
    }

    /// The place of the groove nearest to `tick` (ticks after the head), and the velocity of
    /// its cell. Of two as near: the cell whose line is nearest to `tick` (as the grid, the
    /// later line of two), else the later.
    pub fn nearest(&self, tick: u64) -> (u64, Option<u8>) {
        let k = (tick + self.step / 2) / self.step;
        let mut best = k;
        for c in [k + 1, k.saturating_sub(1)] {
            if self.place(c).abs_diff(tick) < self.place(best).abs_diff(tick) {
                best = c;
            }
        }
        let slot = self.slots[(best % self.slots.len() as u64) as usize];
        (self.place(best), slot.velocity)
    }

    /// The groove of `hits` (`(ticks after the head, velocity)`) over `cells` cells of `step`
    /// ticks: every hit belongs to the cell whose line is nearest (of two as near, the later),
    /// and a cell gets the mean of its hits. A cell with no hit says nothing: no shift, no
    /// velocity. `None` with no hit at all, or when such a groove cannot be.
    pub fn of_hits(step: u64, cells: usize, hits: &[(u64, Option<u8>)]) -> Option<Groove> {
        if step == 0 || cells == 0 || cells > GROOVE_SLOTS_MAX || hits.is_empty() {
            return None;
        }
        // Per cell: the sum of the shifts and their count, the sum of the velocities and
        // theirs.
        let mut sums = vec![(0i64, 0i64, 0i64, 0i64); cells];
        for &(tick, velocity) in hits {
            let k = (tick + step / 2) / step;
            let s = &mut sums[(k % cells as u64) as usize];
            s.0 += tick as i64 - (k * step) as i64;
            s.1 += 1;
            if let Some(v) = velocity {
                s.2 += i64::from(v);
                s.3 += 1;
            }
        }
        // A hit is less than half a step after its line, so the mean (a half goes up) is too.
        let slots = (sums.into_iter())
            .map(|(shift, n, velocity, vn)| GrooveSlot {
                shift: match n {
                    0 => 0,
                    n => (2 * shift + n).div_euclid(2 * n) as i32,
                },
                velocity: (vn > 0).then(|| ((2 * velocity + vn) / (2 * vn)).clamp(1, 127) as u8),
            })
            .collect();
        Groove::new(step, slots)
    }
}

/// A groove built into meloet (own work, written for meloet): its place in [`BUILTIN`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BuiltinGroove(u8);

struct Builtin {
    /// The name the song file and the promise use; the screen has the words.
    id: &'static str,
    step: u64,
    /// `(shift, velocity)` per cell.
    slots: &'static [(i32, u8)],
}

const SIXTEENTH: u64 = TICKS_PER_QUARTER / 4;
const EIGHTH: u64 = TICKS_PER_QUARTER / 2;

/// The swing ones put the second of each pair of steps later: at 54 %, 58 % and 2/3 (a
/// triplet) of the pair. The last two lean every step but the first of two beats behind or
/// ahead of the line, the second beat the most.
const BUILTIN: &[Builtin] = &[
    Builtin {
        id: "swing16Light",
        step: SIXTEENTH,
        slots: &[(0, 104), (38, 72), (0, 92), (38, 72)],
    },
    Builtin {
        id: "swing16",
        step: SIXTEENTH,
        slots: &[(0, 104), (77, 70), (0, 92), (77, 70)],
    },
    Builtin {
        id: "swing16Heavy",
        step: SIXTEENTH,
        slots: &[(0, 106), (160, 66), (0, 94), (160, 66)],
    },
    Builtin {
        id: "swing8",
        step: EIGHTH,
        slots: &[(0, 104), (320, 76), (0, 96), (320, 76)],
    },
    Builtin {
        id: "laidBack",
        step: SIXTEENTH,
        slots: &[
            (0, 100),
            (14, 64),
            (20, 82),
            (14, 64),
            (36, 108),
            (14, 64),
            (20, 82),
            (14, 64),
        ],
    },
    Builtin {
        id: "pushed",
        step: SIXTEENTH,
        slots: &[
            (0, 106),
            (-12, 70),
            (-20, 90),
            (-12, 70),
            (-30, 100),
            (-12, 70),
            (-20, 92),
            (-12, 70),
        ],
    },
];

impl BuiltinGroove {
    /// All of them, in the order the screen lists them.
    pub fn all() -> impl Iterator<Item = BuiltinGroove> {
        (0..BUILTIN.len() as u8).map(BuiltinGroove)
    }

    pub fn from_id(id: &str) -> Option<BuiltinGroove> {
        Self::all().find(|b| b.id() == id)
    }

    pub fn id(self) -> &'static str {
        BUILTIN[usize::from(self.0)].id
    }

    pub fn groove(self) -> Groove {
        let b = &BUILTIN[usize::from(self.0)];
        let slots = (b.slots.iter())
            .map(|&(shift, velocity)| GrooveSlot {
                shift,
                velocity: Some(velocity),
            })
            .collect();
        Groove::new(b.step, slots).expect("the built-in grooves are checked by a test")
    }
}

/// What the quantize panel's 「型」 is set to. A kept groove the song no longer has, and
/// 「ノリの親」 with no such track, quantize as the grid.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GrooveChoice {
    /// No groove: the grid and the swing.
    #[default]
    Grid,
    Builtin(BuiltinGroove),
    Stored(GrooveId),
    /// The sounds of the track marked 「ノリの親」.
    Parent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct GrooveId(pub u32);

/// A groove taken out of a clip, as the song keeps it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredGroove {
    pub id: GrooveId,
    pub name: String,
    pub groove: Arc<Groove>,
}

/// The grooves of a song.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct GrooveBook {
    /// In the order they were taken.
    pub stored: Vec<StoredGroove>,
    /// The track marked 「ノリの親」; a track the song no longer has counts as none
    /// ([`Doc::groove_parent`]).
    pub parent: Option<TrackId>,
}

impl GrooveBook {
    pub fn get(&self, id: GrooveId) -> Option<&StoredGroove> {
        self.stored.iter().find(|g| g.id == id)
    }
}

impl Doc {
    /// The track marked 「ノリの親」, when the song has it.
    pub fn groove_parent(&self) -> Option<TrackId> {
        self.grooves.parent.filter(|&id| self.track(id).is_some())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GrooveError {
    NoSuchClip,
    NoSuchTrack,
    NoSuchGroove,
    /// The clip has nothing to learn from: no note, no onset.
    NoHits,
    /// [`MAX_GROOVES`] are kept already.
    TooMany,
    /// One bar of the grid has more cells than a groove holds.
    TooFine,
    /// Every id has been given out.
    OutOfIds,
    Unchanged,
}

fn with_book(doc: &Doc, book: GrooveBook, step: StepKind) -> Edit {
    Edit {
        doc: Doc {
            grooves: Arc::new(book),
            ..doc.clone()
        },
        step,
    }
}

/// The starts and velocities of the notes of the keys clip at `(ti, ci)` that start inside
/// it, in song ticks.
fn key_hits(doc: &Doc, ti: usize, ci: usize) -> Vec<(u64, Option<u8>)> {
    let (c, l) = lifted(&doc.tracks[ti].clips[ci]);
    (song_notes(&c).iter())
        .filter(|n| (c.start..c.end).contains(&n.start))
        .map(|n| (n.start - l, Some(n.velocity)))
        .collect()
}

/// 「ノリを取り出す」: the groove of `clip` is kept in the song under `name`, one step.
///
/// The cells are those of `grid` with the meter at the clip's start, counted from the head
/// of that meter's stretch as quantize counts them, over as many whole bars as the clip
/// covers (fewer when they would not fit a groove). The hits are the notes of a keys clip's
/// shown take that start inside the clip; for a vocal clip, `onsets`: the song ticks its
/// audio's sounds begin at (the model does not hear audio), each with no velocity.
pub fn extract_groove(
    doc: &Doc,
    clip: ClipId,
    grid: Grid,
    name: &str,
    onsets: &[u64],
) -> Result<(Edit, GrooveId), GrooveError> {
    let (ti, ci) = clip_index(doc, clip).map_err(|_| GrooveError::NoSuchClip)?;
    let c = &doc.tracks[ti].clips[ci];
    if doc.grooves.stored.len() >= MAX_GROOVES {
        return Err(GrooveError::TooMany);
    }
    let map = TempoMap::new(&doc.timeline);
    let (head, meter, _) = map.meter_stretch(c.start);
    let step = grid.ticks(meter).max(1);
    let bar = meter.ticks_per_bar();
    let bars = (c.end - c.start).div_ceil(bar).max(1);
    let cells = (1..=bars)
        .rev()
        .map(|b| (b * bar).div_ceil(step))
        .find(|&n| n <= GROOVE_SLOTS_MAX as u64)
        .ok_or(GrooveError::TooFine)? as usize;
    let hits: Vec<(u64, Option<u8>)> = if c.is_keys() {
        key_hits(doc, ti, ci)
    } else {
        (onsets.iter())
            .filter(|t| (c.start..c.end).contains(t))
            .map(|&t| (t, None))
            .collect()
    };
    let hits: Vec<_> = hits.into_iter().map(|(t, v)| (t - head, v)).collect();
    let groove = Groove::of_hits(step, cells, &hits).ok_or(GrooveError::NoHits)?;
    let id = GrooveId(doc.next_id);
    let next_id = doc.next_id.checked_add(1).ok_or(GrooveError::OutOfIds)?;
    let mut book = GrooveBook::clone(&doc.grooves);
    book.stored.push(StoredGroove {
        id,
        name: name.chars().take(MAX_GROOVE_NAME_CHARS).collect(),
        groove: Arc::new(groove),
    });
    let index = book.stored.len() - 1;
    let mut edit = with_book(doc, book, StepKind::ExtractGroove { index });
    edit.doc.next_id = next_id;
    Ok((edit, id))
}

/// A kept groove leaves the song, one step. Takes quantized with it stay as they are.
pub fn delete_groove(doc: &Doc, id: GrooveId) -> Result<Edit, GrooveError> {
    let mut book = GrooveBook::clone(&doc.grooves);
    let index = (book.stored.iter())
        .position(|g| g.id == id)
        .ok_or(GrooveError::NoSuchGroove)?;
    book.stored.remove(index);
    Ok(with_book(doc, book, StepKind::DeleteGroove { index }))
}

/// Marks `track` as 「ノリの親」 (one track at most: the mark leaves the one that had it), or
/// with `None` takes the mark off. One step.
pub fn set_groove_parent(doc: &Doc, track: Option<TrackId>) -> Result<Edit, GrooveError> {
    if track.is_some_and(|id| doc.track(id).is_none()) {
        return Err(GrooveError::NoSuchTrack);
    }
    let before = doc.groove_parent();
    if before == track {
        return Err(GrooveError::Unchanged);
    }
    let book = GrooveBook {
        parent: track,
        ..GrooveBook::clone(&doc.grooves)
    };
    // The step names the track that got the mark, or the one that lost it.
    let step = StepKind::SetGrooveParent {
        track: track.or(before).expect("one of them is a track"),
        on: track.is_some(),
    };
    Ok(with_book(doc, book, step))
}

/// Where the sounds of 「ノリの親」 begin, in song ticks, in order, each once: the notes of
/// the shown takes of its keys clips that start inside their clip, and `audio`, the onsets
/// of its vocal clips (found by the caller: the model does not hear audio). Empty with no
/// parent, and for the track at `own`, which does not follow itself.
pub fn parent_ticks(doc: &Doc, own: usize, audio: &[u64]) -> Vec<u64> {
    let Some(pi) = (doc.groove_parent()).and_then(|id| doc.tracks.iter().position(|t| t.id == id))
    else {
        return Vec::new();
    };
    if pi == own {
        return Vec::new();
    }
    let mut ticks = audio.to_vec();
    for (ci, c) in doc.tracks[pi].clips.iter().enumerate() {
        if c.is_keys() {
            ticks.extend(key_hits(doc, pi, ci).into_iter().map(|(t, _)| t));
        }
    }
    ticks.sort_unstable();
    ticks.dedup();
    ticks
}

#[cfg(test)]
mod tests;
