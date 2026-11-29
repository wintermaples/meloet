//! The notes of a sung line: a [`PitchTrack`] cut into blobs, each a stretch of voice that
//! stays near one pitch. Numbers only.
//!
//! The rule, on the points of the track (one every 10 ms):
//!
//! 1. A run is voiced points in a row; a gap of up to [`BRIDGE`] points without a pitch does
//!    not end it. A longer gap does: a blob never reaches over silence.
//! 2. Inside a run the pitch is averaged over 150 ms (about one turn of a vibrato), and the
//!    run is walked from its start: a blob goes on while the averaged pitch stays within
//!    [`APART`] semitones of the blob's own mean so far; where it leaves, the next blob
//!    starts. A vibrato stays one blob, a step to another note starts a new one, and a slow
//!    slide becomes a row of blobs, each a little over a semitone wide.
//! 3. A blob shorter than [`SHORTEST`] points joins the neighbour of its run whose pitch is
//!    nearer; a run that is shorter as a whole is no blob. So does a blob shorter than the
//!    150 ms of the average whose pitch lies between its two neighbours' (within
//!    [`BETWEEN`]): that is the way from one note to the next, which the average spreads
//!    out, and not a note. A short note that goes up and comes back stays.
//! 4. The edge between two blobs of a run is then put where the measured pitch itself
//!    crosses from nearer the one's mean to nearer the other's.
//!
//! A blob's note is the mean of its measured points, in semitones.

use crate::pitch::PitchTrack;

/// Goes into what is kept of blobs: another number when the same points may give other blobs.
pub const BLOB_VERSION: u32 = 1;

/// A gap of this many points without a pitch, or fewer, does not end a run (30 ms: a
/// consonant inside a syllable, a point the detector was unsure of).
pub(crate) const BRIDGE: usize = 3;
/// Half the width of the average of step 2, in points (the whole is 150 ms).
const SMOOTH_HALF: usize = 7;
/// How far the averaged pitch may be from a blob's mean, in semitones.
const APART: f32 = 0.6;
/// The shortest blob, in points (60 ms).
const SHORTEST: usize = 6;
/// How far outside its neighbours' pitches a short blob may be and still count as the way
/// between them, in semitones.
const BETWEEN: f32 = 0.3;
/// How far an edge is moved in step 4 at most, in points.
const EDGE_REACH: usize = 10;

/// One note of the voice.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Blob {
    /// The points `first..end` of the track.
    pub first: usize,
    pub end: usize,
    /// The mean pitch as a MIDI note number with its fraction.
    pub note: f32,
}

impl Blob {
    /// The file frames the blob covers, `from..to`: each point stands for the frames nearest
    /// to it.
    pub fn frames(&self, track: &PitchTrack) -> (i64, i64) {
        let at = |i: usize| track.first + (i * track.hop) as i64 - (track.hop / 2) as i64;
        (at(self.first), at(self.end))
    }
}

/// The mean of the measured notes of the file frames `from..to`; `None` when no point there
/// has a pitch.
pub fn mean_note(track: &PitchTrack, from: f64, to: f64) -> Option<f32> {
    if track.hop == 0 || track.notes.is_empty() {
        return None;
    }
    let hop = track.hop as f64;
    let half = (track.hop / 2) as f64;
    // Point `i` stands for the frames `first + i·hop − hop/2 ..` (as `Blob::frames`). An end
    // of the range counts as the nearest edge between two points, so a range that went
    // through another rate and back is still the points it was.
    let index = |frame: f64| ((frame - track.first as f64 + half) / hop).round().max(0.0);
    let (a, b) = (index(from), index(to));
    if b <= a {
        return None;
    }
    let a = (a as usize).min(track.notes.len());
    let b = (b.min(track.notes.len() as f64)) as usize;
    mean(&track.notes[a..b])
}

fn mean(notes: &[f32]) -> Option<f32> {
    let (sum, n) = (notes.iter().filter(|n| !n.is_nan()))
        .fold((0.0f64, 0usize), |(s, n), v| (s + f64::from(*v), n + 1));
    (n > 0).then(|| (sum / n as f64) as f32)
}

/// The blobs of `track`, in order, none over another.
pub fn blobs(track: &PitchTrack) -> Vec<Blob> {
    let notes = &track.notes;
    let mut out = Vec::new();
    let mut i = 0;
    while i < notes.len() {
        if notes[i].is_nan() {
            i += 1;
            continue;
        }
        // The run from `i`: to the last voiced point before a gap longer than `BRIDGE`.
        let mut end = i + 1;
        let mut gap = 0;
        for (j, n) in notes.iter().enumerate().skip(i + 1) {
            if n.is_nan() {
                gap += 1;
                if gap > BRIDGE {
                    break;
                }
            } else {
                gap = 0;
                end = j + 1;
            }
        }
        if end - i >= SHORTEST {
            for (first, last) in cut(&notes[i..end]) {
                if let Some(note) = mean(&notes[i + first..i + last]) {
                    out.push(Blob {
                        first: i + first,
                        end: i + last,
                        note,
                    });
                }
            }
        }
        i = end;
    }
    out
}

/// One run (it starts and ends with a voiced point, and is `SHORTEST` or longer) as the
/// ranges of its blobs, which cover it.
fn cut(run: &[f32]) -> Vec<(usize, usize)> {
    let n = run.len();
    let smooth: Vec<f32> = (0..n)
        .map(|i| {
            let (a, b) = (i.saturating_sub(SMOOTH_HALF), (i + SMOOTH_HALF + 1).min(n));
            // A run has no gap longer than `BRIDGE`, so the window always has a voiced point.
            mean(&run[a..b]).unwrap_or(0.0)
        })
        .collect();

    // Step 2.
    let mut starts = vec![0usize];
    let (mut sum, mut count) = (0.0f64, 0usize);
    for (i, s) in smooth.iter().enumerate() {
        if count > 0 && (f64::from(*s) - sum / count as f64).abs() > f64::from(APART) {
            starts.push(i);
            (sum, count) = (0.0, 0);
        }
        sum += f64::from(*s);
        count += 1;
    }

    // Step 3: the shortest blob first, the earliest of those as short.
    let level = |starts: &[usize], k: usize| -> f32 {
        let end = starts.get(k + 1).copied().unwrap_or(n);
        mean(&run[starts[k]..end]).unwrap_or(smooth[starts[k]])
    };
    loop {
        let len = |k: usize| starts.get(k + 1).copied().unwrap_or(n) - starts[k];
        let on_the_way = |k: usize| {
            if k == 0 || k + 1 >= starts.len() || len(k) > 2 * SMOOTH_HALF {
                return false;
            }
            let (a, b) = (level(&starts, k - 1), level(&starts, k + 1));
            let own = level(&starts, k);
            own >= a.min(b) - BETWEEN && own <= a.max(b) + BETWEEN
        };
        let Some(k) = (0..starts.len())
            .filter(|&k| len(k) < SHORTEST || on_the_way(k))
            .min_by_key(|&k| len(k))
        else {
            break;
        };
        if starts.len() == 1 {
            break;
        }
        let own = level(&starts, k);
        let before = (k > 0).then(|| (level(&starts, k - 1) - own).abs());
        let after = (k + 1 < starts.len()).then(|| (level(&starts, k + 1) - own).abs());
        // Joining the one before takes this blob's start away; joining the one after, the
        // next one's.
        let gone = match (before, after) {
            (Some(b), Some(a)) if a < b => k + 1,
            (Some(_), _) => k,
            (None, _) => k + 1,
        };
        starts.remove(gone);
    }

    // Step 4.
    for k in 1..starts.len() {
        let (m1, m2) = (level(&starts, k - 1), level(&starts, k));
        let at = starts[k];
        let low = (starts[k - 1] + SHORTEST).max(at.saturating_sub(EDGE_REACH));
        let high = (starts.get(k + 1).copied().unwrap_or(n))
            .saturating_sub(SHORTEST)
            .min(at + EDGE_REACH);
        if low > high {
            continue;
        }
        // The edge with the fewest points on the wrong side; of those as good, the one
        // nearest to where the edge was.
        let wrong = |edge: usize| {
            (low.saturating_sub(1)..(high + 1).min(n))
                .filter(|&i| !run[i].is_nan())
                .filter(|&i| {
                    let nearer_second = (run[i] - m2).abs() < (run[i] - m1).abs();
                    nearer_second != (i >= edge)
                })
                .count()
        };
        if let Some(best) = (low..=high).min_by_key(|&e| (wrong(e), e.abs_diff(at))) {
            starts[k] = best;
        }
    }

    (0..starts.len())
        .map(|k| (starts[k], starts.get(k + 1).copied().unwrap_or(n)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(notes: Vec<f32>) -> PitchTrack {
        PitchTrack {
            first: 1000,
            hop: 480,
            notes,
        }
    }

    fn vibrato(centre: f32, depth: f32, points: usize) -> Vec<f32> {
        (0..points)
            .map(|i| centre + depth * (std::f32::consts::TAU * 5.5 * i as f32 * 0.01).sin())
            .collect()
    }

    #[test]
    fn nothing_gives_nothing() {
        assert!(blobs(&track(Vec::new())).is_empty());
        assert!(blobs(&track(vec![f32::NAN; 200])).is_empty());
    }

    #[test]
    fn a_steady_note_is_one_blob_with_its_pitch() {
        let mut notes = vec![f32::NAN; 20];
        notes.extend(vec![59.7f32; 100]);
        notes.extend(vec![f32::NAN; 20]);
        let t = track(notes);
        let b = blobs(&t);
        assert_eq!(b.len(), 1);
        assert_eq!((b[0].first, b[0].end), (20, 120));
        assert!((b[0].note - 59.7).abs() < 1e-4);
        assert_eq!(
            b[0].frames(&t),
            (1000 + 20 * 480 - 240, 1000 + 120 * 480 - 240)
        );
    }

    #[test]
    fn a_vibrato_is_one_blob_at_its_centre() {
        for depth in [0.3, 0.5, 1.0] {
            // Whole turns of the vibrato, so that its mean is its centre.
            let b = blobs(&track(vibrato(64.2, depth, 200)));
            assert_eq!(b.len(), 1, "depth {depth}: {b:?}");
            assert_eq!((b[0].first, b[0].end), (0, 200));
            assert!((b[0].note - 64.2).abs() < 0.05, "{}", b[0].note);
        }
    }

    #[test]
    fn a_step_to_another_note_is_two_blobs_cut_at_the_step() {
        for (a, b) in [(60.0f32, 62.0f32), (62.0, 60.0), (60.1, 61.2), (57.0, 69.0)] {
            let mut notes = vec![a; 80];
            notes.extend(vec![b; 70]);
            let got = blobs(&track(notes));
            assert_eq!(got.len(), 2, "{a} to {b}: {got:?}");
            assert_eq!((got[0].first, got[0].end), (0, 80));
            assert_eq!((got[1].first, got[1].end), (80, 150));
            assert!((got[0].note - a).abs() < 1e-4 && (got[1].note - b).abs() < 1e-4);
        }
    }

    #[test]
    fn a_quick_slide_between_two_notes_is_cut_in_its_middle() {
        // 60 for 0.6 s, up to 63 in 80 ms, 63 for 0.6 s.
        let mut notes = vec![60.0f32; 60];
        notes.extend((0..8).map(|i| 60.0 + 3.0 * (i as f32 + 0.5) / 8.0));
        notes.extend(vec![63.0f32; 60]);
        let got = blobs(&track(notes));
        assert_eq!(got.len(), 2, "{got:?}");
        assert_eq!(got[0].end, got[1].first);
        assert!((63..=65).contains(&got[0].end), "{got:?}");
        assert!((got[0].note - 60.0).abs() < 0.15 && (got[1].note - 63.0).abs() < 0.15);
    }

    #[test]
    fn two_notes_with_vibrato_are_two_blobs() {
        let mut notes = vibrato(60.0, 0.4, 100);
        notes.extend(vibrato(62.0, 0.4, 100));
        let got = blobs(&track(notes));
        assert_eq!(got.len(), 2, "{got:?}");
        assert!(got[0].end.abs_diff(100) <= 3, "{got:?}");
        assert!((got[0].note - 60.0).abs() < 0.1 && (got[1].note - 62.0).abs() < 0.1);
    }

    #[test]
    fn a_slow_slide_is_a_row_of_blobs_side_by_side() {
        // From 60 to 64 in two seconds.
        let notes: Vec<f32> = (0..200).map(|i| 60.0 + 4.0 * i as f32 / 200.0).collect();
        let got = blobs(&track(notes.clone()));
        assert!((3..=5).contains(&got.len()), "{got:?}");
        assert_eq!(got[0].first, 0);
        assert_eq!(got.last().unwrap().end, 200);
        for w in got.windows(2) {
            assert_eq!(w[0].end, w[1].first);
            assert!(w[1].note > w[0].note);
        }
        for b in &got {
            assert!(b.end - b.first >= SHORTEST);
            let width = notes[b.end - 1] - notes[b.first];
            assert!(width < 1.6, "{b:?} is {width} wide");
        }
    }

    #[test]
    fn silence_ends_a_blob_and_a_short_gap_does_not() {
        let mut notes = vec![60.0f32; 50];
        notes.extend(vec![f32::NAN; 3]);
        notes.extend(vec![60.1f32; 50]);
        notes.extend(vec![f32::NAN; 4]);
        notes.extend(vec![60.0f32; 50]);
        let got = blobs(&track(notes));
        assert_eq!(got.len(), 2, "{got:?}");
        assert_eq!((got[0].first, got[0].end), (0, 103));
        assert_eq!((got[1].first, got[1].end), (107, 157));
        assert!((got[0].note - 60.05).abs() < 1e-3);
    }

    #[test]
    fn a_voice_too_short_is_no_blob_and_a_short_piece_joins_its_neighbour() {
        let mut notes = vec![f32::NAN; 10];
        notes.extend(vec![60.0f32; SHORTEST - 1]);
        notes.extend(vec![f32::NAN; 10]);
        notes.extend(vec![62.0f32; SHORTEST]);
        notes.extend(vec![f32::NAN; 10]);
        let got = blobs(&track(notes));
        assert_eq!(got.len(), 1, "{got:?}");
        assert_eq!(got[0].end - got[0].first, SHORTEST);

        // A scoop of 40 ms from below is part of the note it leads to.
        let mut notes = vec![58.0f32, 58.5, 59.0, 59.5];
        notes.extend(vec![60.0f32; 80]);
        let got = blobs(&track(notes));
        assert_eq!(got.len(), 1, "{got:?}");
        assert_eq!((got[0].first, got[0].end), (0, 84));
    }

    #[test]
    fn a_short_note_that_goes_up_and_comes_back_stays() {
        let mut notes = vec![60.0f32; 60];
        notes.extend(vec![62.0f32; 10]);
        notes.extend(vec![60.0f32; 60]);
        let got = blobs(&track(notes));
        assert_eq!(got.len(), 3, "{got:?}");
        assert_eq!((got[1].first, got[1].end), (60, 70));
        assert!((got[1].note - 62.0).abs() < 1e-4);
    }

    #[test]
    fn the_mean_of_a_range_of_frames() {
        let mut notes = vec![60.0f32; 10];
        notes.extend(vec![62.0f32; 10]);
        notes.push(f32::NAN);
        let t = track(notes);
        let b = blobs(&t);
        let (from, to) = b[0].frames(&t);
        assert_eq!(mean_note(&t, from as f64, to as f64), Some(b[0].note));
        // The points 8, 9, 10 and 11.
        let at = |i: f64| 1000.0 + i * 480.0;
        assert_eq!(mean_note(&t, at(7.4), at(11.4)), Some(61.0));
        assert_eq!(mean_note(&t, at(19.6), at(30.0)), None);
        assert_eq!(mean_note(&t, at(-50.0), at(-20.0)), None);
        assert_eq!(mean_note(&t, at(5.0), at(5.0)), None);
        assert_eq!(mean_note(&t, at(-5.0), at(500.0)), Some(61.0));
    }
}
