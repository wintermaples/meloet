//! Which period of the file each laid grain is, chosen by how alike the wave is
//! ([`super::VoiceWay::Matched`]).
//!
//! A grain is the period that came after the one laid before it, as in the file. Where the
//! pitch goes up the grains so run ahead of their places, and where it goes down they fall
//! behind; a step back (periods laid again) or on (periods left out) brings them home.
//!
//! - The step is as many marks as the wave takes to come again there: one as a rule, two or
//!   three where the wave is clearly more alike that far away (a voice whose periods take
//!   turns).
//! - It is due when the grains are half that far from home, and is made then or within the
//!   next half period of running on, at the grain where the two periods that change places
//!   are most alike: not in the middle of a change of the sound when a steadier place is near.
//!
//! So a grain is laid within one period of where it was taken (and half a period more for
//! each mark more the step has).

use super::{Mix, Syn};

/// A step back or on is this many marks at most.
const MOST_MARKS: usize = 3;
/// The step is the fewest marks at which the wave is not this many times more unlike than
/// at the best of them. Under [`FLOOR`] every wave counts as the same.
const CLEARLY: f32 = 3.0;
const FLOOR: f32 = 0.004;
/// A step may wait until the grains are this many periods further from home than where it
/// is due.
const SLACK: f64 = 0.5;
/// A grain this many periods from home takes the mark nearest to its place, whatever the
/// wave says.
const FURTHEST: f64 = 2.5;
/// The marks lie between frames, and a little off the same place of each period: the wave
/// is compared this many frames to each side as well, and the best counts.
const SLIDE: usize = 2;

/// How unlike the wave is around each mark and 1, 2, 3 marks on or back, looked at when
/// first asked for.
struct Unlikes<'a> {
    mix: &'a Mix<'a>,
    marks: &'a [f64],
    /// For each mark, back and on.
    seen: Vec<[Option<Steps>; 2]>,
}

type Steps = [Option<f32>; MOST_MARKS];

impl Unlikes<'_> {
    fn at(&mut self, mark: usize, forward: bool) -> Steps {
        let (mix, marks) = (self.mix, self.marks);
        *self.seen[mark][usize::from(forward)].get_or_insert_with(|| {
            let n = marks.len() - 1;
            let (from, to) = (mark.saturating_sub(1), (mark + 1).min(n));
            let half = ((marks[to] - marks[from]) / (to - from).max(1) as f64).round() as usize;
            let here = marks[mark].round() as usize;
            let mut steps = [None; MOST_MARKS];
            for (k, step) in steps.iter_mut().enumerate() {
                let other = match forward {
                    true => mark + k + 1,
                    false => match mark.checked_sub(k + 1) {
                        Some(other) => other,
                        None => break,
                    },
                };
                let Some(there) = marks.get(other).map(|m| m.round() as usize) else {
                    break;
                };
                *step = (there.saturating_sub(SLIDE)..=there + SLIDE)
                    .filter_map(|b| mix.unlike(here, b, half))
                    .min_by(f32::total_cmp);
            }
            steps
        })
    }

    /// How many marks on (`forward`) or back from `mark` the wave comes again: the fewest
    /// at which it is nearly as alike as at the best of [`MOST_MARKS`].
    fn step(&mut self, mark: usize, forward: bool) -> usize {
        let steps = self.at(mark, forward);
        let Some(least) = steps.iter().flatten().copied().min_by(f32::total_cmp) else {
            return 1;
        };
        let limit = (CLEARLY * least).max(FLOOR);
        let fewest = steps.iter().position(|u| u.is_some_and(|u| u <= limit));
        fewest.map_or(1, |k| k + 1)
    }
}

/// Sets `src` of every grain of `syn` that moves. The first grain of a row of moving grains
/// follows the grain that stayed before it; the last one keeps the mark nearest to its
/// place (after it comes a grain that stays, or the end of the voice).
pub(super) fn match_sources(mix: &Mix, marks: &[f64], syn: &mut [Syn]) {
    let n = marks.len() - 1;
    let mut unlikes = Unlikes {
        mix,
        marks,
        seen: vec![[None; 2]; n + 1],
    };
    let mut first = 1;
    while first < syn.len() {
        if syn[first].stays {
            first += 1;
            continue;
        }
        let end = (first..syn.len())
            .find(|&g| syn[g].stays)
            .unwrap_or(syn.len());
        let mut before = syn[first - 1].src;
        // The grain a step waits for, with how many marks it is.
        let mut due: Option<(usize, usize)> = None;
        for g in first..end {
            let next = (before + 1).min(n);
            // How many periods before its home the next period of the file would be laid.
            let ahead = next as f64 - syn[g].place;
            let back = ahead > 0.0;
            let stepped = |step: usize| match back {
                true => next.saturating_sub(step).max(1),
                false => (next + step).min(n),
            };
            let src = if g + 1 == end || ahead.abs() > FURTHEST {
                due = None;
                syn[g].src
            } else if let Some((at, step)) = due {
                if at == g {
                    due = None;
                    stepped(step)
                } else {
                    next
                }
            } else if ahead.abs() >= 0.5 {
                let step = unlikes.step(next, !back);
                if ahead.abs() < step as f64 / 2.0 {
                    next
                } else {
                    // Due now. Running on, the grains after this one are still within
                    // reach for a while: the step is made where it changes the wave least.
                    let reach = step as f64 / 2.0 + SLACK;
                    let mut best = (g, f32::MAX);
                    for (on, later) in syn[g..end - 1].iter().enumerate() {
                        let mark = next + on;
                        if mark > n || (mark as f64 - later.place).abs() > reach {
                            break;
                        }
                        let unlike = unlikes.at(mark, !back)[step - 1];
                        if let Some(unlike) = unlike.filter(|u| *u < best.1) {
                            best = (g + on, unlike);
                        }
                    }
                    if best.0 == g {
                        stepped(step)
                    } else {
                        due = Some((best.0, step));
                        next
                    }
                }
            } else {
                next
            };
            syn[g].src = src;
            before = src;
        }
        first = end;
    }
}

#[cfg(test)]
mod tests {
    use super::super::lay_out;
    use super::*;

    /// A pulse every `period` frames from frame 1000 on, `loud(k)` high, that rings for a
    /// moment.
    fn pulses(len: usize, period: f64, loud: impl Fn(usize) -> f64) -> Vec<Vec<f32>> {
        let mut x = vec![0.0f64; len];
        let mut k = 0;
        while 1000.0 + k as f64 * period < len as f64 {
            let at = 1000.0 + k as f64 * period;
            for (t, v) in (x.iter_mut().enumerate())
                .skip(at.ceil() as usize)
                .take(120)
            {
                let after = t as f64 - at;
                *v += loud(k) * (-after / 15.0).exp() * (after * 0.5).sin();
            }
            k += 1;
        }
        vec![x.into_iter().map(|v| v as f32).collect()]
    }

    /// The marks on every pulse, and the grains of a move of `semitones` over the marks
    /// 40 to 160, matched.
    fn matched(audio: &[Vec<f32>], period: f64, semitones: f64) -> (Vec<f64>, Vec<Syn>) {
        let marks: Vec<f64> = (0..200).map(|k| 1000.0 + k as f64 * period).collect();
        let (from, to) = (marks[40], marks[160]);
        let curve = move |x: f64| {
            let rise = ((x - from) / 2400.0).clamp(0.0, 1.0);
            let fall = ((to - x) / 2400.0).clamp(0.0, 1.0);
            semitones * rise.min(fall)
        };
        let (mut syn, _) = lay_out(&marks, &curve);
        match_sources(&Mix(audio), &marks, &mut syn);
        (marks, syn)
    }

    /// The steps from one grain's mark to the next grain's, over the grains that move
    /// (without the last of each row, which keeps its place).
    fn steps(syn: &[Syn]) -> Vec<i64> {
        (1..syn.len() - 1)
            .filter(|&g| !syn[g].stays && !syn[g + 1].stays)
            .map(|g| syn[g].src as i64 - syn[g - 1].src as i64)
            .collect()
    }

    #[test]
    fn a_steady_voice_is_repeated_and_dropped_a_period_at_a_time() {
        let audio = pulses(40_000, 180.0, |_| 1.0);
        for semitones in [1.0, 2.0, -2.0, -5.0, -12.0] {
            let (marks, syn) = matched(&audio, 180.0, semitones);
            // Every grain within a period of its home, on a mark that is there.
            for grain in syn.iter().filter(|g| !g.stays) {
                assert!((1..marks.len()).contains(&grain.src), "{grain:?}");
                assert!(
                    (grain.src as f64 - grain.place).abs() <= 1.0 + 1e-9,
                    "{semitones}: {grain:?}"
                );
            }
            // As in the file, but for single periods laid again (up) or left out (down).
            let steps = steps(&syn);
            let other = if semitones > 0.0 { 0 } else { 2 };
            assert!(steps.iter().all(|s| *s == 1 || *s == other), "{steps:?}");
            let asked = 120.0 * (2f64.powf(semitones / 12.0) - 1.0).abs();
            let made = steps.iter().filter(|s| **s == other).count() as f64;
            assert!(
                (made - asked).abs() < 0.2 * asked + 3.0,
                "{made} of {asked}"
            );
        }
    }

    #[test]
    fn periods_that_take_turns_are_repeated_and_dropped_in_pairs() {
        // Every second pulse lower: the wave comes again after two marks.
        let audio = pulses(40_000, 110.0, |k| if k % 2 == 0 { 1.0 } else { 0.7 });
        for (semitones, other) in [(1.0, -1), (2.0, -1), (-2.0, 3)] {
            let (_, syn) = matched(&audio, 110.0, semitones);
            let steps = steps(&syn);
            assert!(steps.iter().all(|s| *s == 1 || *s == other), "{steps:?}");
            let pairs = steps.iter().filter(|s| **s == other).count();
            assert!(pairs >= 3, "{steps:?}");
            for grain in syn.iter().filter(|g| !g.stays) {
                assert!(
                    (grain.src as f64 - grain.place).abs() <= 1.5 + 1e-9,
                    "{grain:?}"
                );
            }
        }
    }
}
