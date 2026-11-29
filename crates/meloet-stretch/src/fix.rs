//! 「音程を直す」: the move of the pitch along a clip whose notes were moved or made flat by
//! hand, one by one. Numbers only: no FFI, no audio.
//!
//! A [`Fix`] is a range of the file with two numbers: how far the whole range moves, and how
//! much of its wobble around its own mean is taken away. The curve is the sum of two parts:
//!
//! - the step: the range's move, the same for the whole note. Where two notes that moved by
//!   different amounts touch, the edge is a slide of [`SLIDE_POINTS`] (80 ms), half in each
//!   note, and from its ends on each note has its own move exactly, however large the
//!   difference. Where no voice sounds between them (longer than a blob reaches over), the
//!   slide lies in that gap and every point with a pitch has its note's move. So does a note
//!   that starts from silence or ends in it: the move comes and goes outside the voice;
//! - when the clip is also tuned, the move of 「音程を寄せる」 from where the voice is after the
//!   fix, smoothed exactly as [`tune_curve`] does;
//! - the flattening: at each point, from the measured pitch back toward the range's mean,
//!   times the amount. It is not smoothed (a smoothed curve could not follow a vibrato); it
//!   fades in and out over [`EDGE_POINTS`] at the range's ends so that it starts from nothing.
//!
//! [`tune_curve`]: crate::tune_curve

use crate::blobs::{BRIDGE, mean_note};
use crate::pitch::PitchTrack;
use crate::tune::{MOST_SEMITONES, NOTHING, POINT_SECONDS, Tune, TuneCurve, held, smooth};

/// Goes into the key of made sounds: another number when the same points and fixes may give
/// another curve.
pub const FIX_VERSION: u32 = 2;

/// The slide between two notes that touch, in points (80 ms). It has an end: a smoothing
/// whose tail dies away slowly bends a note a long way in when the move is large (an octave
/// under `exp(−|t| / 25 ms)` is still 20 cents off 85 ms from the edge).
const SLIDE_POINTS: usize = 8;

/// The flattening comes in over this many points from each end of a range (30 ms).
const EDGE_POINTS: usize = 3;
/// A fix never moves a note further than this, in semitones.
pub const FIX_MOST_SEMITONES: f32 = 12.0;

/// One note moved by hand.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fix {
    /// The file frames `from..to`.
    pub from: f64,
    pub to: f64,
    /// How far the note moves, in semitones.
    pub semitones: f32,
    /// 0.0 (the wobble as sung) ..= 1.0 (the note at its mean all along).
    pub flatten: f32,
}

/// The curve for a clip of `out_frames` frames at `sample_rate` whose frame `j` plays file
/// frame `p(j)` (as for [`crate::render`]), from the pitch of the file and `fixes` (in the
/// order of `from`, none over another). `tune`: the clip is also tuned; its `transpose` is
/// what the clip is transposed by in the same run.
pub fn fix_curve(
    track: &PitchTrack,
    fixes: &[Fix],
    tune: Option<&Tune>,
    sample_rate: u32,
    out_frames: u64,
    p: impl Fn(u64) -> f64,
) -> TuneCurve {
    let step = f64::from(sample_rate) * POINT_SECONDS;
    let count = if out_frames == 0 {
        0
    } else {
        (out_frames as f64 / step).ceil() as usize + 1
    };
    let unit = |x: f32| if x.is_nan() { 0.0 } else { x.clamp(0.0, 1.0) };
    let means: Vec<Option<f32>> = (fixes.iter())
        .map(|f| mean_note(track, f.from, f.to))
        .collect();
    let strength = tune.map_or(0.0, |t| unit(t.strength));

    // For each point: the fix it is in, and the pitch measured there.
    let mut inside: Vec<Option<usize>> = Vec::with_capacity(count);
    let mut notes: Vec<Option<f32>> = Vec::with_capacity(count);
    let mut at = 0usize;
    for k in 0..count {
        let frame = ((k as f64 * step).round() as u64).min(out_frames);
        let file = p(frame);
        // `p` never goes backwards, and neither do the fixes.
        while at < fixes.len() && fixes[at].to <= file {
            at += 1;
        }
        inside.push((at < fixes.len() && fixes[at].from <= file).then_some(at));
        notes.push(track.note_at(file));
    }

    // The flattening, before its fade.
    let flat: Vec<f32> = (0..count)
        .map(|k| {
            let Some(i) = inside[k] else { return 0.0 };
            match (means[i], notes[k]) {
                (Some(mean), Some(note)) => (mean - note) * unit(fixes[i].flatten),
                _ => 0.0,
            }
        })
        .collect();

    let moved = |k: usize| {
        inside[k].map(|i| {
            let s = fixes[i].semitones;
            if s.is_nan() {
                0.0
            } else {
                s.clamp(-FIX_MOST_SEMITONES, FIX_MOST_SEMITONES)
            }
        })
    };
    // A voice that is not fixed is to stay where it is.
    let steps: Vec<Option<f32>> = (0..count)
        .map(|k| moved(k).or(notes[k].map(|_| 0.0)))
        .collect();
    let voiced: Vec<bool> = notes.iter().map(Option::is_some).collect();
    let mut points = slid(&held(&steps), &voiced);
    if let Some(t) = tune {
        let wanted: Vec<Option<f32>> = (0..count)
            .map(|k| {
                let heard = notes[k]? + t.transpose + moved(k).unwrap_or(0.0) + flat[k];
                Some((t.off_by(heard) * strength).clamp(-MOST_SEMITONES, MOST_SEMITONES))
            })
            .collect();
        let mut tuned = held(&wanted);
        smooth(&mut tuned);
        for (point, tuned) in points.iter_mut().zip(&tuned) {
            *point += tuned;
        }
    }

    // How many points each point is from the nearest end of its range, counting from 1.
    let mut depth = vec![0usize; count];
    for k in 0..count {
        let before = k.checked_sub(1).filter(|&j| inside[j] == inside[k]);
        depth[k] = before.map_or(1, |j| depth[j] + 1);
    }
    for k in (0..count).rev() {
        let after = Some(k + 1).filter(|&j| j < count && inside[j] == inside[k]);
        depth[k] = depth[k].min(after.map_or(1, |j| depth[j] + 1));
    }
    for k in 0..count {
        let fade = (depth[k] as f32 / (EDGE_POINTS + 1) as f32).min(1.0);
        points[k] += flat[k] * fade;
        if points[k].abs() < NOTHING {
            points[k] = 0.0;
        }
    }
    TuneCurve { step, points }
}

/// The moves of `held` (one value for each stretch of points) with a slide at each change.
///
/// A change between two points with a voice is a slide of [`SLIDE_POINTS`] around it. A
/// change beside a gap (points without a voice, more of them than a blob reaches over) is a
/// slide inside the gap, as long as the gap has room for and no longer than
/// [`SLIDE_POINTS`]: the voice on both sides keeps its own move to its last point. Outside
/// the slides the points are those of `held`, bit for bit.
fn slid(held: &[f32], voiced: &[bool]) -> Vec<f32> {
    let n = held.len();
    // For each point: how many points of a gap lie in a row up to it, and from it on.
    let mut gap_to = vec![0usize; n];
    let mut gap_from = vec![0usize; n];
    let mut k = 0;
    while k < n {
        if voiced[k] {
            k += 1;
            continue;
        }
        let first = k;
        while k < n && !voiced[k] {
            k += 1;
        }
        if k - first > BRIDGE {
            for i in first..k {
                gap_to[i] = i - first + 1;
                gap_from[i] = k - i;
            }
        }
    }
    let half = SLIDE_POINTS / 2;
    let mut out = held.to_vec();
    for e in 1..n {
        let change = held[e] - held[e - 1];
        if change == 0.0 {
            continue;
        }
        // Points of the slide before the change and after it.
        let (before, after) = match (gap_to[e - 1], gap_from[e]) {
            (0, 0) => (half, half),
            (b, a) if b.min(a) >= half => (half, half),
            (b, a) if b < a => (b, a.min(SLIDE_POINTS - b)),
            (b, a) => (b.min(SLIDE_POINTS - a), a),
        };
        // The change lies half a point before point `e`.
        let start = e as f64 - 0.5 - before as f64;
        let length = (before + after) as f64;
        for (i, point) in (out.iter_mut().enumerate())
            .take(e + after)
            .skip(e - before.min(e))
        {
            let part = ((i as f64 - start) / length).clamp(0.0, 1.0);
            let done = 0.5 - 0.5 * (std::f64::consts::PI * part).cos();
            let had = if i < e { 0.0 } else { 1.0 };
            *point += change * (done - had) as f32;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tune_curve;

    const C_MAJOR: [bool; 12] = [
        true, false, true, false, true, true, false, true, false, true, false, true,
    ];

    /// A track at 48 kHz with one point every 480 frames.
    fn track(notes: Vec<f32>) -> PitchTrack {
        PitchTrack {
            first: 0,
            hop: 480,
            notes,
        }
    }

    /// The fix of the points `first..end`.
    fn fix(first: usize, end: usize, semitones: f32, flatten: f32) -> Fix {
        Fix {
            from: first as f64 * 480.0 - 240.0,
            to: end as f64 * 480.0 - 240.0,
            semitones,
            flatten,
        }
    }

    fn curve(notes: &[f32], fixes: &[Fix], tune: Option<&Tune>) -> TuneCurve {
        let frames = (notes.len() as u64 - 1) * 480;
        fix_curve(&track(notes.to_vec()), fixes, tune, 48_000, frames, |j| {
            j as f64
        })
    }

    fn heard(notes: &[f32], c: &TuneCurve) -> Vec<f32> {
        notes.iter().zip(c.points()).map(|(n, p)| n + p).collect()
    }

    #[test]
    fn no_fix_moves_nothing() {
        let notes = vec![59.7f32; 80];
        assert!(curve(&notes, &[], None).is_flat());
        assert_eq!(curve(&notes, &[], None).points().len(), 80);
        let nothing = fix(10, 60, 0.0, 0.0);
        assert!(curve(&notes, &[nothing], None).is_flat());
    }

    #[test]
    fn a_moved_note_moves_whole_and_its_neighbours_stay() {
        let mut notes = vec![60.0f32; 60];
        notes.extend(vec![62.0f32; 60]);
        notes.extend(vec![64.0f32; 60]);
        let c = curve(&notes, &[fix(60, 120, -1.0, 0.0)], None);
        let p = c.points();
        // From 40 ms off its edges the note has the whole move and the others none, exactly.
        assert!(p[..56].iter().all(|v| *v == 0.0), "{:?}", &p[..56]);
        assert!(p[124..].iter().all(|v| *v == 0.0));
        assert!(p[64..116].iter().all(|v| *v == -1.0));
        // The edges are slides: no jump from one point to the next, half way at the edge.
        for w in p.windows(2) {
            assert!((w[1] - w[0]).abs() < 0.2, "{w:?}");
        }
        assert!(((p[59] + p[60]) / 2.0 + 0.5).abs() < 1e-6);
        assert!(p[56..64].windows(2).all(|w| w[1] < w[0]));
    }

    #[test]
    fn a_large_move_is_as_near_its_edges_as_a_small_one() {
        let notes = vec![60.0f32; 180];
        let small = curve(&notes, &[fix(60, 120, -1.0, 0.0)], None);
        let large = curve(&notes, &[fix(60, 120, -12.0, 0.0)], None);
        for (s, l) in small.points().iter().zip(large.points()) {
            assert!((l - 12.0 * s).abs() < 1e-4, "{s} {l}");
        }
    }

    #[test]
    fn a_short_note_between_two_that_stay_bends_them_only_at_its_edges() {
        // 70 ms, an octave down, sung between two notes without a break.
        let notes = vec![60.0f32; 100];
        let c = curve(&notes, &[fix(40, 47, -12.0, 0.0)], None);
        let p = c.points();
        assert!(p[..36].iter().all(|v| *v == 0.0));
        assert!(p[51..].iter().all(|v| *v == 0.0));
        // Its middle is within a semitone and a half of where it was put.
        assert!(p[43] < -10.5 && p[43] >= -12.0, "{}", p[43]);
        assert!(p.iter().all(|v| (-12.0..=0.0).contains(v)));
    }

    #[test]
    fn between_two_notes_with_a_gap_the_slide_is_in_the_gap() {
        for gap in [4usize, 5, 6, 9, 12, 13, 30] {
            let mut notes = vec![60.0f32; 50];
            notes.extend(vec![f32::NAN; gap]);
            notes.extend(vec![62.0f32; 50]);
            let second = 50 + gap;
            // Only the first moves; only the second; both, by different amounts.
            for (a, b) in [(-12.0f32, 0.0f32), (0.0, 5.0), (2.0, -12.0), (-5.0, -5.0)] {
                let mut fixes = Vec::new();
                if a != 0.0 {
                    fixes.push(fix(0, 50, a, 0.0));
                }
                if b != 0.0 {
                    fixes.push(fix(second, second + 50, b, 0.0));
                }
                let c = curve(&notes, &fixes, None);
                let p = c.points();
                // Every point with a pitch has its note's move, to the first and the last.
                assert!(p[..50].iter().all(|v| *v == a), "{gap} {a} {b}: {p:?}");
                assert!(p[second..].iter().all(|v| *v == b), "{gap} {a} {b}: {p:?}");
                // In the gap the curve goes from the one to the other and nowhere else,
                // unless the gap is long enough to come to rest at nothing.
                let (low, high) = (a.min(b).min(0.0), a.max(b).max(0.0));
                assert!(p[50..second].iter().all(|v| (low..=high).contains(v)));
                if gap <= 12 {
                    let (low, high) = (a.min(b), a.max(b));
                    assert!(p[50..second].iter().all(|v| (low..=high).contains(v)));
                }
            }
        }
    }

    #[test]
    fn a_note_from_silence_into_silence_moves_from_its_first_point_to_its_last() {
        let mut notes = vec![f32::NAN; 40];
        notes.extend(vec![60.0f32; 30]);
        notes.extend(vec![f32::NAN; 40]);
        let c = curve(&notes, &[fix(40, 70, -12.0, 0.0)], None);
        let p = c.points();
        // The note and 20 ms around it (where a voice starts before a pitch is heard).
        assert!(p[38..72].iter().all(|v| *v == -12.0), "{p:?}");
        // The move comes and goes within 110 ms of the note.
        assert!(p[..29].iter().all(|v| *v == 0.0));
        assert!(p[81..].iter().all(|v| *v == 0.0));
        assert!(p[29..38].windows(2).all(|w| w[1] <= w[0]));
    }

    #[test]
    fn a_point_or_two_without_a_pitch_between_two_notes_is_no_gap() {
        // The detector was unsure for 30 ms where the voice went from one note to the next:
        // a slide as between notes that touch, not a jump.
        let mut notes = vec![60.0f32; 50];
        notes.extend(vec![f32::NAN; 3]);
        notes.extend(vec![62.0f32; 50]);
        let c = curve(&notes, &[fix(0, 53, -12.0, 0.0)], None);
        let p = c.points();
        for w in p.windows(2) {
            assert!((w[1] - w[0]).abs() < 2.4, "{w:?}");
        }
        assert!(p[..49].iter().all(|v| *v == -12.0));
        assert!(p[57..].iter().all(|v| *v == 0.0));
    }

    #[test]
    fn two_notes_side_by_side_each_take_their_own_move() {
        let notes = vec![60.0f32; 200];
        let fixes = [fix(0, 100, 2.0, 0.0), fix(100, 200, -3.0, 0.0)];
        let c = curve(&notes, &fixes, None);
        let p = c.points();
        assert!(p[..96].iter().all(|v| *v == 2.0));
        assert!(p[104..].iter().all(|v| *v == -3.0));
        assert!(p.windows(2).all(|w| w[1] <= w[0] + 1e-5));
    }

    #[test]
    fn the_move_reaches_over_the_silence_inside_and_just_around_the_note() {
        let mut notes = vec![f32::NAN; 40];
        notes.extend(vec![60.0f32; 20]);
        notes.extend(vec![f32::NAN; 10]);
        notes.extend(vec![60.0f32; 20]);
        notes.extend(vec![f32::NAN; 40]);
        let c = curve(&notes, &[fix(40, 90, 1.0, 1.0)], None);
        let p = c.points();
        // The consonant in the middle moves with the note.
        assert!(p[40..90].iter().all(|v| *v == 1.0), "{p:?}");
        // 110 ms away nothing moves, exactly.
        assert!(p[..29].iter().all(|v| *v == 0.0));
        assert!(p[101..].iter().all(|v| *v == 0.0));
    }

    #[test]
    fn flattening_takes_the_wobble_away_by_its_amount_and_keeps_the_mean() {
        // Whole turns of a vibrato of ±40 cents at 5 Hz around 63.8.
        let notes: Vec<f32> = (0..200)
            .map(|i| 63.8 + 0.4 * (std::f32::consts::TAU * 5.0 * i as f32 * 0.01).sin())
            .collect();
        for (amount, depth) in [(1.0f32, 0.0f32), (0.5, 0.2), (0.0, 0.4)] {
            let c = curve(&notes, &[fix(0, 200, 0.0, amount)], None);
            let h = heard(&notes, &c);
            let inner = &h[10..190];
            let mean = inner.iter().sum::<f32>() / inner.len() as f32;
            let most = inner.iter().map(|x| (x - mean).abs()).fold(0.0, f32::max);
            assert!((mean - 63.8).abs() < 0.01, "{amount}: mean {mean}");
            assert!((most - depth).abs() < 0.01, "{amount}: depth {most}");
        }
        // Moved and made flat: the note sits where it was put.
        let c = curve(&notes, &[fix(0, 200, 0.2, 1.0)], None);
        let h = heard(&notes, &c);
        assert!(h[10..190].iter().all(|x| (x - 64.0).abs() < 0.01));
    }

    #[test]
    fn flattening_starts_from_nothing_at_the_ends_of_the_note() {
        // A note that falls a semitone over its length, between two steady ones.
        let mut notes = vec![60.0f32; 50];
        notes.extend((0..100).map(|i| 62.5 - i as f32 / 100.0));
        notes.extend(vec![60.0f32; 50]);
        let c = curve(&notes, &[fix(50, 150, 0.0, 1.0)], None);
        let p = c.points();
        assert!(p[..50].iter().all(|v| *v == 0.0));
        assert!(p[150..].iter().all(|v| *v == 0.0));
        // The first point of the note has a quarter of what flattening asks there.
        assert!((p[50] - (-0.495) * 0.25).abs() < 0.01, "{}", p[50]);
        assert!((p[53] + 0.465).abs() < 0.01, "{}", p[53]);
        assert!((p[149] - 0.495 * 0.25).abs() < 0.01, "{}", p[149]);
        let h = heard(&notes, &c);
        assert!(h[54..146].iter().all(|x| (x - 62.005).abs() < 0.01));
    }

    #[test]
    fn with_a_tune_the_voice_is_tuned_from_where_the_fix_put_it() {
        let t = Tune {
            scale: C_MAJOR,
            strength: 1.0,
            transpose: 0.0,
        };
        // Sung at 59.7 (a C, 30 cents under). Not fixed, the tune brings it to 60.
        let notes = vec![59.7f32; 100];
        let alone = tune_curve(&track(notes.clone()), &t, 48_000, 99 * 480, |j| j as f64);
        assert_eq!(curve(&notes, &[], Some(&t)), alone);
        // Moved up two semitones it is at 61.7: the tune brings it to D (62).
        let c = curve(&notes, &[fix(0, 100, 2.0, 0.0)], Some(&t));
        assert!(c.points().iter().all(|p| (p - 2.3).abs() < 1e-4));
        // At half strength, half of the way from 61.7.
        let half = Tune { strength: 0.5, ..t };
        let c = curve(&notes, &[fix(0, 100, 2.0, 0.0)], Some(&half));
        assert!(c.points().iter().all(|p| (p - 2.15).abs() < 1e-4));
    }

    #[test]
    fn the_curve_is_laid_on_what_is_heard() {
        // The clip plays the file at half speed from frame 4800: the fix of the file frames
        // 14400..24000 is heard from clip frame 19200 to 38400.
        let notes = vec![60.0f32; 61];
        let f = Fix {
            from: 14_400.0,
            to: 24_000.0,
            semitones: 1.0,
            flatten: 0.0,
        };
        let c = fix_curve(&track(notes), &[f], None, 48_000, 48_000, |j| {
            4800.0 + j as f64 / 2.0
        });
        assert_eq!(c.points().len(), 101);
        assert_eq!(c.at(4800.0), 0.0);
        assert!((c.at(28_800.0) - 1.0).abs() < 0.01);
        assert!((c.at(19_200.0) - 0.5).abs() < 0.15);
        assert!(c.at(47_000.0) < 0.01);
    }

    #[test]
    fn wrong_numbers_do_no_harm() {
        let notes = vec![60.0f32; 100];
        let c = curve(&notes, &[fix(0, 100, f32::NAN, f32::NAN)], None);
        assert!(c.is_flat());
        let c = curve(&notes, &[fix(0, 100, 40.0, 7.0)], None);
        assert!(c.points().iter().all(|p| (p - 12.0).abs() < 1e-4));
        // A fix over no voice at all only moves.
        let c = curve(&vec![f32::NAN; 100], &[fix(20, 80, 1.0, 1.0)], None);
        assert!((c.points()[50] - 1.0).abs() < 0.01);
        let c = fix_curve(&track(Vec::new()), &[], None, 48_000, 0, |_| 0.0);
        assert!(c.points().is_empty());
    }
}
