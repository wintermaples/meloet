//! Round 14 E11, the habit of a player: the part of the timing error that comes back at the
//! same place of every bar (always a little late on 2 and 4), apart from the error of one
//! note. A quantize that keeps the habit pulls a note toward `target + habit of its cell`,
//! so only the one-off part is put right.
//!
//! A **hit** is one played note against what it was aimed at: the line of its cell
//! ([`super::Target::line`]) and how far from its target it was played (later is positive).
//! Hits are kept per **cell of the bar** (the line's place after the head of its bar) and per
//! **place in the beat** (the same after the head of its click). A note's habit is the one of
//! its cell of the bar when that cell has [`HABIT_MIN_HITS`] hits, else the one of its place
//! in the beat when that has as many, else none.
//!
//! The habit of a cell is the **median** of its hits, so one wild note does not move it, and
//! only when the cell is **steady**: three of four hits or more lie on the median's side of
//! the target. A cell whose hits fall on both sides has no habit: all of its error is
//! one-off.

use std::collections::BTreeMap;

use crate::tempo_map::TempoMap;

/// A cell with fewer hits says nothing about a habit.
pub const HABIT_MIN_HITS: usize = 4;

/// Where a cell's line is in its bar and in its beat (ticks after their heads).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Place {
    pub in_bar: u64,
    pub in_beat: u64,
}

/// The place of the line at song tick `line`. The beat is the metronome's click.
pub fn place(line: u64, map: &TempoMap) -> Place {
    let (head, meter, _) = map.meter_stretch(line);
    let in_bar = (line - head) % meter.ticks_per_bar();
    Place {
        in_bar,
        in_beat: in_bar % meter.ticks_per_click(),
    }
}

/// What the hits of one cell say.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CellHabit {
    pub hits: usize,
    /// The median of the hits, in ticks; later is positive. Of an even count, the mean of the
    /// two in the middle, half away from 0.
    pub middle: i64,
    /// The mean distance of a hit from the median: the size of the one-off part.
    pub spread: u64,
    /// Enough hits, and three of four or more on the median's side of the target.
    pub steady: bool,
}

impl CellHabit {
    fn of(mut hits: Vec<i64>) -> CellHabit {
        hits.sort_unstable();
        let n = hits.len();
        let middle = match n {
            0 => 0,
            _ if n % 2 == 1 => hits[n / 2],
            _ => {
                let sum = hits[n / 2 - 1] + hits[n / 2];
                (sum + sum.signum()) / 2
            }
        };
        let far: u64 = hits.iter().map(|h| h.abs_diff(middle)).sum();
        let same = (hits.iter())
            .filter(|h| middle != 0 && h.signum() == middle.signum())
            .count();
        CellHabit {
            hits: n,
            middle,
            spread: (far + n as u64 / 2) / (n as u64).max(1),
            steady: n >= HABIT_MIN_HITS && 4 * same >= 3 * n,
        }
    }

    /// What a quantize keeps for a note of this cell.
    fn kept(&self) -> i64 {
        if self.steady { self.middle } else { 0 }
    }
}

/// The habit found in a set of hits.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Habit {
    bars: BTreeMap<u64, CellHabit>,
    beats: BTreeMap<u64, CellHabit>,
}

impl Habit {
    /// `hits`: for each played note, the place of its cell and `played − target` in ticks.
    pub fn of(hits: impl IntoIterator<Item = (Place, i64)>) -> Habit {
        let mut bars: BTreeMap<u64, Vec<i64>> = BTreeMap::new();
        let mut beats: BTreeMap<u64, Vec<i64>> = BTreeMap::new();
        for (p, d) in hits {
            bars.entry(p.in_bar).or_default().push(d);
            beats.entry(p.in_beat).or_default().push(d);
        }
        let cells = |m: BTreeMap<u64, Vec<i64>>| {
            m.into_iter()
                .map(|(at, hits)| (at, CellHabit::of(hits)))
                .collect()
        };
        Habit {
            bars: cells(bars),
            beats: cells(beats),
        }
    }

    /// How far from its target a note of the cell at `place` stays: the habit of its cell of
    /// the bar, of its place in the beat when the cell has too few hits, or 0.
    pub fn kept(&self, place: Place) -> i64 {
        let enough = |c: &&CellHabit| c.hits >= HABIT_MIN_HITS;
        (self.bars.get(&place.in_bar).filter(enough))
            .or_else(|| self.beats.get(&place.in_beat).filter(enough))
            .map_or(0, CellHabit::kept)
    }

    /// The cells of the bar that have a hit, in the order of their place.
    pub fn bar_cells(&self) -> impl Iterator<Item = (u64, &CellHabit)> {
        self.bars.iter().map(|(&at, c)| (at, c))
    }
}

/// One column of the habit chart: a cell of the bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChartCell {
    /// Ticks after the head of the bar.
    pub at: u64,
    pub hits: usize,
    pub middle: i64,
    pub spread: u64,
    /// What a quantize that keeps the habit leaves a note of this cell at, from its target.
    pub kept: i64,
}

/// The habit of a clip's notes as the screen draws it: one bar of the meter at the clip's
/// head.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HabitChart {
    /// Ticks of the bar, of the metronome's click, and of one cell.
    pub bar: u64,
    pub beat: u64,
    pub step: u64,
    /// The cells with a hit, in the order of their place; all before `bar`.
    pub cells: Vec<ChartCell>,
}

impl HabitChart {
    pub(super) fn new(habit: &Habit, bar: u64, beat: u64, step: u64) -> HabitChart {
        let cells = (habit.bar_cells())
            .filter(|&(at, _)| at < bar)
            .map(|(at, c)| ChartCell {
                at,
                hits: c.hits,
                middle: c.middle,
                spread: c.spread,
                kept: habit.kept(Place {
                    in_bar: at,
                    in_beat: at % beat,
                }),
            })
            .collect();
        HabitChart {
            bar,
            beat,
            step,
            cells,
        }
    }
}

#[cfg(test)]
#[path = "habit_tests.rs"]
mod tests;
