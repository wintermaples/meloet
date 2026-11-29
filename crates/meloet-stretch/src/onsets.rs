//! Onsets: where the sounds of a piece of audio begin (round 14, E3), and the tempo their
//! spacing suggests.
//!
//! The audio is mixed to one channel and split into three bands (below 200 Hz, 200 Hz to
//! 2.5 kHz, above). Every 4 ms the energy of each band is taken (over the last 16, 8 and
//! 4 ms: a narrow band needs longer to have a steady energy), as a logarithm with a knee
//! near −40 dBFS so that quiet rustle counts for little. An onset is a moment where that
//! logarithm rises: a peak of the rise, summed over the bands, that stands far above what
//! is usual around it (the median of the 0.4 s around it and how far the rises there lie
//! from it: steady noise rises and falls all the time and has no onsets). Its frame is then
//! looked for in steps of 1 ms: the first one where the audio leaves the level it had
//! before.
//!
//! Nothing here knows clips or songs: warp (E3) uses it for its markers, and anything that
//! cuts audio at its hits can use the same list.

use std::sync::atomic::{AtomicBool, Ordering};

use crate::render::RenderError;

/// Another number when the same audio would give other onsets.
pub const ONSET_VERSION: u32 = 1;

/// One onset.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Onset {
    /// The frame the sound begins at, in the frames the audio was given in.
    pub frame: i64,
    /// How strong it is beside the strongest of the same audio: above 0, at most 1.
    pub strength: f32,
}

/// Fine steps a second: where an onset is, is found to one of them.
const FINE_PER_SECOND: u32 = 1000;
/// Fine steps in one hop of the bands.
const FINE_PER_HOP: usize = 4;
const LOW_HZ: f64 = 200.0;
const HIGH_HZ: f64 = 2500.0;
/// Hops the energy of each band is taken over. A narrow band needs longer: in 4 ms the
/// energy of steady noise below 200 Hz is anything.
const SMOOTH_HOPS: [usize; 3] = [4, 2, 1];
/// The knee of the logarithm: a mean square of `1 / KNEE` counts as 0.69.
const KNEE: f32 = 1.0e4;
/// A peak counts when it is this much above the median around it, plus `SPREADS` times the
/// spread around it (the median distance from the median, as a standard deviation).
const FLOOR: f32 = 0.4;
const SPREADS: f32 = 5.0;
/// Hops on each side the median is taken over (0.2 s).
const AROUND_HOPS: usize = 50;
/// Hops on each side in which a peak must be the highest (40 ms): two onsets are never
/// nearer than this.
const ALONE_HOPS: usize = 10;
/// How far the audio must have left its level before the onset, as a part of the way to
/// the loudest fine step of the onset.
const LEFT: f32 = 0.25;

/// Finds onsets in audio given piece by piece, one channel.
#[derive(Debug, Clone)]
pub struct OnsetFinder {
    fine: usize,
    low: OnePole,
    high: OnePole,
    /// Sums of the fine step being filled: the three bands and all of it.
    sums: [f32; 4],
    filled: usize,
    /// Of the hop being filled.
    hop_sums: [f32; 3],
    hop_fines: usize,
    /// Mean square of every fine step so far.
    fines: Vec<f32>,
    /// Mean square of the three bands of every hop so far.
    hops: Vec<[f32; 3]>,
}

#[derive(Debug, Clone, Copy)]
struct OnePole {
    k: f32,
    y: f32,
}

impl OnePole {
    fn new(hz: f64, rate: f64) -> OnePole {
        OnePole {
            k: (1.0 - (-std::f64::consts::TAU * hz / rate).exp()) as f32,
            y: 0.0,
        }
    }

    fn run(&mut self, x: f32) -> f32 {
        self.y += self.k * (x - self.y);
        // Denormals would slow the loop on long silence.
        if self.y.abs() < 1.0e-20 {
            self.y = 0.0;
        }
        self.y
    }
}

impl OnsetFinder {
    pub fn new(sample_rate: u32) -> OnsetFinder {
        let rate = f64::from(sample_rate.max(1));
        OnsetFinder {
            fine: ((sample_rate / FINE_PER_SECOND) as usize).max(1),
            low: OnePole::new(LOW_HZ, rate),
            high: OnePole::new(HIGH_HZ, rate),
            sums: [0.0; 4],
            filled: 0,
            hop_sums: [0.0; 3],
            hop_fines: 0,
            fines: Vec::new(),
            hops: Vec::new(),
        }
    }

    /// The next frames of the audio. A sample that is not a number counts as silence.
    pub fn push(&mut self, mono: &[f32]) {
        for &x in mono {
            let x = if x.is_finite() { x } else { 0.0 };
            let low = self.low.run(x);
            let upto = self.high.run(x);
            let (mid, high) = (upto - low, x - upto);
            self.sums[0] += low * low;
            self.sums[1] += mid * mid;
            self.sums[2] += high * high;
            self.sums[3] += x * x;
            self.filled += 1;
            if self.filled == self.fine {
                let n = self.fine as f32;
                self.fines.push(self.sums[3] / n);
                for b in 0..3 {
                    self.hop_sums[b] += self.sums[b] / n;
                }
                self.sums = [0.0; 4];
                self.filled = 0;
                self.hop_fines += 1;
                if self.hop_fines == FINE_PER_HOP {
                    self.hops
                        .push(self.hop_sums.map(|s| s / FINE_PER_HOP as f32));
                    self.hop_sums = [0.0; 3];
                    self.hop_fines = 0;
                }
            }
        }
    }

    /// The onsets of everything pushed, in order, their frames counted from the first
    /// frame pushed. The last few ms, less than a hop, are not looked at.
    pub fn finish(self) -> Vec<Onset> {
        let n = self.hops.len();
        // How much the logarithm of each band rose from the hop before; silence before
        // the audio.
        let mut rise = vec![0.0f32; n];
        let mut before = [0.0f32; 3];
        for h in 0..n {
            for b in 0..3 {
                // The mean over the band's last hops; silence before the audio.
                let over = SMOOTH_HOPS[b];
                let energy = (self.hops[h.saturating_sub(over - 1)..=h].iter())
                    .map(|bands| bands[b])
                    .sum::<f32>()
                    / over as f32;
                let now = (1.0 + KNEE * energy).ln();
                rise[h] += (now - before[b]).max(0.0);
                before[b] = now;
            }
        }
        // A rise is often spread over two or three hops.
        let at = |h: isize| -> f32 {
            match usize::try_from(h) {
                Ok(h) if h < n => rise[h],
                _ => 0.0,
            }
        };
        let novelty: Vec<f32> = (0..n as isize)
            .map(|h| at(h - 1) + at(h) + at(h + 1))
            .collect();
        let mut found: Vec<(usize, f32)> = Vec::new();
        let mut around: Vec<f32> = Vec::with_capacity(2 * AROUND_HOPS + 1);
        for h in 0..n {
            let v = novelty[h];
            if v <= FLOOR {
                continue;
            }
            let (a, b) = (h.saturating_sub(ALONE_HOPS), (h + ALONE_HOPS + 1).min(n));
            // Of equal peaks the first one.
            let alone = (a..b).all(|k| k == h || novelty[k] < v || (novelty[k] == v && k > h));
            if !alone {
                continue;
            }
            let (a, b) = (h.saturating_sub(AROUND_HOPS), (h + AROUND_HOPS + 1).min(n));
            around.clear();
            around.extend_from_slice(&novelty[a..b]);
            let middle = median(&mut around);
            for x in &mut around {
                *x = (*x - middle).abs();
            }
            let spread = 1.4826 * median(&mut around);
            if v > FLOOR + middle + SPREADS * spread {
                found.push((h, v));
            }
        }
        let most = found.iter().map(|f| f.1).fold(0.0f32, f32::max);
        (found.into_iter())
            .map(|(h, v)| Onset {
                frame: (self.fine_of(h) * self.fine) as i64,
                strength: v / most,
            })
            .collect()
    }

    /// The fine step the onset whose peak is at hop `h` begins with.
    fn fine_of(&self, h: usize) -> usize {
        let from = h.saturating_sub(2) * FINE_PER_HOP;
        let to = ((h + 2) * FINE_PER_HOP).min(self.fines.len());
        let lead = &self.fines[from.saturating_sub(10)..from];
        let level = match lead.is_empty() {
            true => 0.0,
            false => lead.iter().sum::<f32>() / lead.len() as f32,
        };
        let top = self.fines[from..to].iter().copied().fold(0.0f32, f32::max);
        let line = level + LEFT * (top - level);
        (from..to)
            .find(|&i| self.fines[i] > line)
            .unwrap_or(h * FINE_PER_HOP)
    }
}

/// The middle value of `values`, which come back in another order. 0 for none.
fn median(values: &mut [f32]) -> f32 {
    if values.is_empty() {
        return 0.0;
    }
    let mid = values.len() / 2;
    *values.select_nth_unstable_by(mid, f32::total_cmp).1
}

/// The onsets of one channel of audio held in memory, their frames counted from its first.
pub fn onsets_of(mono: &[f32], sample_rate: u32) -> Vec<Onset> {
    let mut finder = OnsetFinder::new(sample_rate);
    finder.push(mono);
    finder.finish()
}

/// The onsets of the file from frame `from` to frame `to`, their frames those of the file.
///
/// - `read(start, channels)`: as for [`crate::render`]: fills every channel with file frames
///   from `start` on, zeros outside the file. The reads go forward without gaps from `from`.
/// - `progress(part)`: 0.0..=1.0, now and then.
/// - `cancel`: looked at between reads.
pub fn find_onsets<R, E>(
    sample_rate: u32,
    channels: usize,
    from: i64,
    to: i64,
    mut read: R,
    mut progress: impl FnMut(f64),
    cancel: &AtomicBool,
) -> Result<Vec<Onset>, RenderError<E>>
where
    R: FnMut(i64, &mut [&mut [f32]]) -> Result<(), E>,
{
    const CHUNK: usize = 16_384;
    if channels == 0 || to <= from {
        return Ok(Vec::new());
    }
    let mut finder = OnsetFinder::new(sample_rate);
    let mut block: Vec<Vec<f32>> = vec![vec![0.0; CHUNK]; channels];
    let mut mono = vec![0.0f32; CHUNK];
    let gain = 1.0 / channels as f32;
    let mut at = from;
    while at < to {
        if cancel.load(Ordering::Relaxed) {
            return Err(RenderError::Cancelled);
        }
        let frames = CHUNK.min((to - at) as usize);
        {
            let mut refs: Vec<&mut [f32]> = block.iter_mut().map(|c| &mut c[..frames]).collect();
            read(at, &mut refs).map_err(RenderError::Io)?;
        }
        for (i, m) in mono[..frames].iter_mut().enumerate() {
            *m = block.iter().map(|c| c[i]).sum::<f32>() * gain;
        }
        finder.push(&mono[..frames]);
        at += frames as i64;
        progress((at - from) as f64 / (to - from) as f64);
    }
    let mut onsets = finder.finish();
    for o in &mut onsets {
        o.frame += from;
    }
    Ok(onsets)
}

/// The slowest and the fastest tempo [`guess_tempo`] answers with: one octave, so that
/// "twice as fast" and "half as fast" are one answer. Which of them is meant is for the
/// one who asks to say.
pub const GUESS_MIN_BPM: f64 = 60.0;
pub const GUESS_MAX_BPM: f64 = 120.0;

/// Bins of the octave of tempos.
const BINS: usize = 240;
/// Pairs of onsets further apart than this say nothing about the beat.
const PAIR_SECONDS: f64 = 4.0;
/// Onsets this near a line of the grid, in parts of a step of it, are fitted to.
const ON_GRID: f64 = 0.2;
/// How far from the grid's lines the onsets may be on average (by strength), in parts of a
/// step, for the tempo to be an answer. Onsets with no beat are a quarter of a step off.
const OFF_GRID_MOST: f64 = 0.12;

/// The tempo the spacing of `onsets` suggests, in quarter notes a minute within
/// `GUESS_MIN_BPM..GUESS_MAX_BPM`; `None` with fewer than four onsets and where they keep
/// no beat.
///
/// Every pair of onsets up to four seconds apart votes for the tempo its distance would
/// be a beat of, brought into the octave by halving or doubling. The tempo with the most
/// votes is then made exact: the onsets are laid on a grid of sixteenths of it, and the
/// grid's step is fitted to them, first over the head of the audio and then over more and
/// more of it.
pub fn guess_tempo(onsets: &[Onset], sample_rate: u32) -> Option<f64> {
    if onsets.len() < 4 || sample_rate == 0 {
        return None;
    }
    let rate = f64::from(sample_rate);
    let times: Vec<f64> = onsets.iter().map(|o| o.frame as f64 / rate).collect();
    let weights: Vec<f64> = (onsets.iter())
        .map(|o| f64::from(o.strength.max(0.0)))
        .collect();

    let mut votes = [0.0f64; BINS];
    for i in 0..times.len() {
        for j in i + 1..times.len() {
            let d = times[j] - times[i];
            if d > PAIR_SECONDS {
                break;
            }
            if d < 0.05 {
                continue;
            }
            let octave = (60.0 / d / GUESS_MIN_BPM).log2().rem_euclid(1.0);
            let bin = ((octave * BINS as f64) as usize).min(BINS - 1);
            votes[bin] += weights[i] * weights[j];
        }
    }
    // Smoothed around the circle the octave is.
    let smooth: Vec<f64> = (0..BINS)
        .map(|b| {
            (-3i32..=3)
                .map(|k| {
                    let w = (-f64::from(k * k) / 4.5).exp();
                    w * votes[(b as i32 + k).rem_euclid(BINS as i32) as usize]
                })
                .sum()
        })
        .collect();
    let (best, top) = (smooth.iter().copied().enumerate())
        .max_by(|a, b| a.1.total_cmp(&b.1).then(b.0.cmp(&a.0)))?;
    if top <= 0.0 {
        return None;
    }
    let bpm = GUESS_MIN_BPM * 2f64.powf((best as f64 + 0.5) / BINS as f64);

    // A sixteenth of it, fitted: time = `t0 + step * n` for whole `n`.
    let mut step = 60.0 / bpm / 4.0;
    let mut t0 = times[0];
    let last = *times.last()?;
    let mut reach = (32.0 * step).min(last - times[0]);
    loop {
        for _ in 0..3 {
            let (mut sw, mut sn, mut st, mut snn, mut snt) = (0.0, 0.0, 0.0, 0.0, 0.0);
            for (&t, &w) in times.iter().zip(&weights) {
                if t - times[0] > reach {
                    break;
                }
                let n = ((t - t0) / step).round();
                if ((t - t0) / step - n).abs() > ON_GRID {
                    continue;
                }
                sw += w;
                sn += w * n;
                st += w * t;
                snn += w * n * n;
                snt += w * n * t;
            }
            let spread = sw * snn - sn * sn;
            if spread.abs() < 1e-12 {
                return None;
            }
            step = (sw * snt - sn * st) / spread;
            t0 = (st - step * sn) / sw;
            if !(step.is_finite() && step > 0.0) {
                return None;
            }
        }
        if reach >= last - times[0] {
            break;
        }
        reach = (reach * 2.0).min(last - times[0]);
    }
    let (mut off, mut all) = (0.0, 0.0);
    for (&t, &w) in times.iter().zip(&weights) {
        let at = (t - t0) / step;
        off += w * (at - at.round()).abs();
        all += w;
    }
    if all <= 0.0 || off / all > OFF_GRID_MOST {
        return None;
    }
    let mut bpm = 60.0 / (4.0 * step);
    while bpm < GUESS_MIN_BPM {
        bpm *= 2.0;
    }
    while bpm >= GUESS_MAX_BPM {
        bpm /= 2.0;
    }
    Some(bpm)
}

#[cfg(test)]
mod tests;
