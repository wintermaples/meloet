//! Quantize, and back to where the notes were recorded. Both are edits like the others in
//! [`crate::notes`]: a new take in place of the shown one. A quantized take keeps the recorded
//! take as its origin, and each note the index of the note it came from, so quantizing again
//! always starts from where the notes were played.

use std::sync::Arc;

use crate::edit::{EditError, keys_clip_index};
use crate::groove::{Groove, GrooveChoice, parent_ticks};
use crate::history::StepKind;
use crate::notes::{
    Content, NotesEdited, indexes_count, lifted, pick, put_take, song_controls, song_notes,
};
use crate::roll::{QuantizeAlign, QuantizeSettings};
use crate::song::{Clip, ClipId, Doc, Note, OriginIndex, TakeOrigin};
use crate::tempo_map::TempoMap;

pub mod habit;

use habit::{Habit, HabitChart, place};

/// What a quantize pulls the notes toward.
#[derive(Debug, Clone, Copy)]
pub enum Aim<'a> {
    /// The steps of the grid, odd steps later by the swing.
    Grid,
    /// The places of a groove; with `velocity`, the velocities of its cells too.
    Groove { groove: &'a Groove, velocity: bool },
    /// The sounds of 「ノリの親」: song ticks, in order. A note with none within half a step
    /// of the grid goes to the grid.
    Onsets(&'a [u64]),
}

/// Where a note is pulled toward.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Target {
    pub tick: u64,
    /// The line of the cell the note was given to: the step of the grid or of the groove
    /// without its swing or shift. This is what says which cell of the bar a note is of.
    pub line: u64,
    /// `None`: the velocity stays.
    pub velocity: Option<u8>,
}

/// The nearest step of the grid to `tick` (odd steps later by the swing), and the line of that
/// step (without the swing). The grid counts from
/// the song's tick 0 and starts again at the head of the bar of each meter change, with the
/// bar of the meter there; a step that would pass the next meter change is the head of its
/// bar.
fn grid_target(tick: u64, settings: QuantizeSettings, map: &TempoMap) -> (u64, u64) {
    let (head, meter, next) = map.meter_stretch(tick);
    let g = settings.grid.ticks(meter);
    let k = (tick - head + g / 2) / g;
    let swing = if k % 2 == 1 {
        (g * u64::from(settings.swing()) + 150) / 300
    } else {
        0
    };
    let end = next.unwrap_or(u64::MAX);
    ((head + k * g + swing).min(end), (head + k * g).min(end))
}

/// Of `ticks` (in order), the one nearest to `tick`; of two as near, the later.
fn nearest(ticks: &[u64], tick: u64) -> Option<u64> {
    let i = ticks.partition_point(|&t| t < tick);
    let after = ticks.get(i).copied();
    let before = i.checked_sub(1).map(|j| ticks[j]);
    match (before, after) {
        (Some(b), Some(a)) if tick - b < a - tick => Some(b),
        (b, a) => a.or(b),
    }
}

/// Where a note at `tick` is pulled toward: the one place that says what `aim` means. A
/// groove's cells are counted like the grid's steps, from the head of the bar of each meter
/// change, and stop at the next one.
pub fn target(tick: u64, settings: QuantizeSettings, aim: &Aim, map: &TempoMap) -> Target {
    let grid = grid_target(tick, settings, map);
    let at = |tick| Target {
        tick,
        line: grid.1,
        velocity: None,
    };
    match *aim {
        Aim::Grid => at(grid.0),
        Aim::Groove { groove, velocity } => {
            let (head, _, next) = map.meter_stretch(tick);
            let end = next.unwrap_or(u64::MAX);
            let (place, v) = groove.nearest(tick - head);
            // A shift is less than half a step, so the place's nearest line is its cell's.
            let step = groove.step();
            Target {
                tick: (head + place).min(end),
                line: (head + (place + step / 2) / step * step).min(end),
                velocity: v.filter(|_| velocity),
            }
        }
        Aim::Onsets(ticks) => {
            let g = settings.grid.ticks(map.meter_stretch(tick).1);
            match nearest(ticks, tick).filter(|o| 2 * o.abs_diff(tick) <= g) {
                Some(o) => at(o),
                None => at(grid.0),
            }
        }
    }
}

/// How far a note goes toward its target: `strength` percent of the way, half away from 0.
/// This is the one place that turns "where the target is" into "where the note goes".
pub fn pulled(from: u64, to: u64, strength: u8) -> u64 {
    let d = (i128::from(to) - i128::from(from)) * i128::from(strength);
    let moved = (d + 50 * d.signum()) / 100;
    (i128::from(from) + moved) as u64
}

/// [`pulled`] for a velocity; the result is a velocity, 1..=127.
pub fn pulled_velocity(from: u8, to: u8, strength: u8) -> u8 {
    pulled(u64::from(from), u64::from(to), strength).clamp(1, 127) as u8
}

/// Where `tick` goes with `settings` on the grid: toward the nearest step (odd steps later by
/// the swing), by the strength.
pub fn quantized_tick(tick: u64, settings: QuantizeSettings, map: &TempoMap) -> u64 {
    pulled(
        tick,
        grid_target(tick, settings, map).0,
        settings.strength(),
    )
}

/// Quantizes the notes at `indexes` of the clip's shown take with `settings`; with no indexes,
/// every note that starts inside the clip. Returns the edit and how many notes it quantized.
pub fn quantize(
    doc: &Doc,
    clip: ClipId,
    indexes: &[usize],
    settings: QuantizeSettings,
) -> Result<(NotesEdited, usize), EditError> {
    quantize_hearing(doc, clip, indexes, settings, &[])
}

/// [`quantize`], with what the model cannot find by itself: `parent_audio`, the song ticks the
/// sounds of the vocal clips of 「ノリの親」 begin at (in any order; used only when the
/// settings follow the parent).
pub fn quantize_hearing(
    doc: &Doc,
    clip: ClipId,
    indexes: &[usize],
    settings: QuantizeSettings,
    parent_audio: &[u64],
) -> Result<(NotesEdited, usize), EditError> {
    let (ti, ci) = keys_clip_index(doc, clip)?;
    with_aim(doc, ti, settings, parent_audio, |aim| {
        quantize_toward(doc, (ti, ci), clip, indexes, settings, aim)
    })
}

/// Hands `then` what `settings` aim the notes of track `ti` at.
fn with_aim<R>(
    doc: &Doc,
    ti: usize,
    settings: QuantizeSettings,
    parent_audio: &[u64],
    then: impl FnOnce(&Aim) -> R,
) -> R {
    let (builtin, parent);
    let with = |groove| Aim::Groove {
        groove,
        velocity: settings.groove_velocity,
    };
    let aim = match settings.groove {
        GrooveChoice::Grid => Aim::Grid,
        GrooveChoice::Builtin(b) => {
            builtin = b.groove();
            with(&builtin)
        }
        GrooveChoice::Stored(id) => (doc.grooves.get(id)).map_or(Aim::Grid, |g| with(&g.groove)),
        GrooveChoice::Parent => {
            parent = parent_ticks(doc, ti, parent_audio);
            Aim::Onsets(&parent)
        }
    };
    then(&aim)
}

/// One step of what `aim` aims at, with the meter at song tick `tick`.
fn step_of(aim: &Aim, settings: QuantizeSettings, tick: u64, map: &TempoMap) -> u64 {
    match aim {
        Aim::Groove { groove, .. } => groove.step(),
        _ => (settings.grid).ticks(map.meter_at(tick).meter),
    }
}

/// The habit of the notes that start inside the clip `c` (lifted by `l`), each measured where
/// it was played: at its place in the origin take when it came from there, else where it is.
fn measured(
    c: &Clip,
    l: u64,
    notes: &[Note],
    settings: QuantizeSettings,
    aim: &Aim,
    map: &TempoMap,
) -> Habit {
    let shown = c.active_take();
    let zero = c.zero(shown) as u64;
    let origin = shown.take.origin.as_ref().map(|o| &o.take);
    let hits = (notes.iter())
        .filter(|n| (c.start..c.end).contains(&n.start))
        .map(|n| {
            let played = (origin.zip(n.from))
                .and_then(|(o, j)| o.notes.get(j.get() as usize))
                .map_or(n.start, |o| zero + o.start)
                .saturating_sub(l);
            let t = target(played, settings, aim, map);
            (place(t.line, map), played as i64 - t.tick as i64)
        });
    Habit::of(hits)
}

/// 「タイミングのクセ」 of the clip's shown take with `settings`: what a quantize that keeps
/// the habit would keep, whether or not the settings ask for it. `None` when the clip is not
/// a keys clip or no note starts inside it. `parent_audio` as for [`quantize_hearing`].
pub fn habit_chart(
    doc: &Doc,
    clip: ClipId,
    settings: QuantizeSettings,
    parent_audio: &[u64],
) -> Option<HabitChart> {
    let (ti, ci) = keys_clip_index(doc, clip).ok()?;
    let (c, l) = lifted(&doc.tracks[ti].clips[ci]);
    let map = TempoMap::new(&doc.timeline);
    let head = c.start - l;
    let meter = map.meter_at(head).meter;
    with_aim(doc, ti, settings, parent_audio, |aim| {
        let habit = measured(&c, l, &song_notes(&c), settings, aim, &map);
        let chart = HabitChart::new(
            &habit,
            meter.ticks_per_bar(),
            meter.ticks_per_click(),
            step_of(aim, settings, head, &map),
        );
        (!chart.cells.is_empty()).then_some(chart)
    })
}

/// The edit of a quantize toward `aim`. Every note starts from where it was played (the origin
/// take), and so does its velocity when the aim has one.
fn quantize_toward(
    doc: &Doc,
    (ti, ci): (usize, usize),
    clip: ClipId,
    indexes: &[usize],
    settings: QuantizeSettings,
    aim: &Aim,
) -> Result<(NotesEdited, usize), EditError> {
    let (c, l) = lifted(&doc.tracks[ti].clips[ci]);
    let shown = c.active_take();
    let zero = c.zero(shown) as u64;
    let mut notes = song_notes(&c);
    let picked = if indexes.is_empty() {
        notes
            .iter()
            .map(|n| (c.start..c.end).contains(&n.start))
            .collect()
    } else {
        pick(indexes, notes.len())?
    };
    let count = indexes_count(&picked);
    if count == 0 {
        return Err(EditError::Unchanged);
    }
    let map = TempoMap::new(&doc.timeline);
    // The habit is the whole clip's, whichever notes are picked, and is measured before any
    // note moves.
    let habit = (settings.keep_habit).then(|| measured(&c, l, &notes, settings, aim, &map));
    let origin = match &shown.take.origin {
        Some(o) => o.take.clone(),
        None => {
            for (i, n) in notes.iter_mut().enumerate() {
                n.from = OriginIndex::new(i as u32);
            }
            shown.take.clone()
        }
    };
    let aimed = |tick: u64| target(tick.saturating_sub(l), settings, aim, &map);
    // `lean`: how far from the target the note is to stay.
    let q = |tick: u64, lean: i64| {
        pulled(
            tick.saturating_sub(l),
            aimed(tick).tick.saturating_add_signed(lean),
            settings.strength(),
        ) + l
    };
    // What a note that would end on its start gets as its length: one step of what it was
    // aimed at.
    let one_step = |tick: u64| step_of(aim, settings, tick.saturating_sub(l), &map);
    let mut moved = false;
    let out = notes
        .into_iter()
        .zip(&picked)
        .map(|(n, &p)| {
            if !p {
                return (n, false);
            }
            let (start, recorded, hit) =
                match n.from.and_then(|j| origin.notes.get(j.get() as usize)) {
                    Some(o) => (zero + o.start, o.length, o.velocity),
                    None => (n.start, n.length, n.velocity),
                };
            let to = aimed(start);
            let velocity = match to.velocity {
                Some(v) => pulled_velocity(hit, v, settings.strength()),
                None => n.velocity,
            };
            // Only the start has a habit: an end goes to its target.
            let lean = (habit.as_ref()).map_or(0, |h| h.kept(place(to.line, &map)));
            let (start, length) = match settings.align {
                // Only the start moves: the length is the note's own, as it is now.
                QuantizeAlign::Start => {
                    let length = n.length.min(c.end - c.start);
                    (q(start, lean).clamp(c.start, c.end - length), length)
                }
                QuantizeAlign::StartAndEnd => {
                    let s = q(start, lean).clamp(c.start, c.end - 1);
                    let e = q(start + recorded, 0);
                    let length = if e > s { e - s } else { one_step(s) };
                    (s, length.min(c.end - s))
                }
            };
            moved |= start != n.start || length != n.length || velocity != n.velocity;
            let note = Note {
                start,
                length,
                velocity,
                ..n
            };
            (note, !indexes.is_empty())
        })
        .collect();
    if !moved {
        return Err(EditError::Unchanged);
    }
    let content = Content {
        notes: out,
        controls: song_controls(&c).into_iter().map(|p| (p, false)).collect(),
        origin: Some(TakeOrigin {
            take: origin,
            settings,
        }),
    };
    let edited = put_take(
        doc,
        (ti, ci),
        content,
        false,
        StepKind::Quantize { clip, count },
    )?;
    Ok((edited, count))
}

/// "もとの位置へ戻す": the notes at `indexes` (with none, all that start inside the clip) that
/// came from the origin take go back to the start and length they have there; key and velocity
/// stay. When every such note is back, the take is no longer quantized: it loses its origin.
pub fn unquantize(doc: &Doc, clip: ClipId, indexes: &[usize]) -> Result<NotesEdited, EditError> {
    let (ti, ci) = keys_clip_index(doc, clip)?;
    let (c, _) = lifted(&doc.tracks[ti].clips[ci]);
    let shown = c.active_take();
    let Some(origin) = shown.take.origin.clone() else {
        return Err(EditError::Unchanged);
    };
    let zero = c.zero(shown) as u64;
    let notes = song_notes(&c);
    let picked = if indexes.is_empty() {
        notes
            .iter()
            .map(|n| (c.start..c.end).contains(&n.start))
            .collect()
    } else {
        pick(indexes, notes.len())?
    };
    let recorded = |n: &Note| n.from.and_then(|j| origin.take.notes.get(j.get() as usize));
    let mut count = 0;
    let mut out: Vec<(Note, bool)> = notes
        .into_iter()
        .zip(picked)
        .map(|(n, p)| match recorded(&n) {
            Some(o) if p => {
                count += 1;
                let start = (zero + o.start).clamp(c.start, c.end - 1);
                let length = o.length.min(c.end - start);
                (Note { start, length, ..n }, !indexes.is_empty())
            }
            _ => (n, false),
        })
        .collect();
    let all_back = out.iter().all(|(n, _)| {
        recorded(n).is_none_or(|o| n.start == zero + o.start && n.length == o.length)
    });
    let origin = if all_back {
        for (n, _) in &mut out {
            n.from = None;
        }
        None
    } else {
        Some(TakeOrigin {
            take: Arc::clone(&origin.take),
            settings: origin.settings,
        })
    };
    let content = Content {
        notes: out,
        controls: song_controls(&c).into_iter().map(|p| (p, false)).collect(),
        origin,
    };
    put_take(
        doc,
        (ti, ci),
        content,
        false,
        StepKind::Unquantize { clip, count },
    )
}

#[cfg(test)]
mod tests;
