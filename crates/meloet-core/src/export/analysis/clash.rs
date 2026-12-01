//! The clash map of round 14 M12 (docs/architecture.md 27-27): how much of one track's sound
//! the other tracks cover, slice by slice and band by band, from the octave band powers of
//! the windows each track was heard in alone (`Spectrum` with its windows kept).
//!
//! A guide, not a model of hearing: left and right are added, so panning is not seen, and a
//! window is about 0.17 s long, so a short hit counts for less than it sounds.

use meloet_protocol::CLASH_BANDS;

use super::{SILENT_BAND, window_frames};

/// The octave bands of `AiBandLayout::Octave` (31.5 Hz to 16 kHz) that make each band of the
/// map.
pub(crate) const OCTAVES_OF: [std::ops::Range<usize>; CLASH_BANDS] = [0..3, 3..5, 5..7, 7..10];
const OCTAVES: usize = 10;
/// A window of a track counts as sounding when its loudest octave band is no more than this
/// under the track's loud windows (the 95th percentile of their loudest bands).
const LOUD_RANGE_DB: f64 = 30.0;
/// An octave band of the chosen track counts the more the nearer it is to its loudest one in
/// the window, not at all this far under.
const RANGE_DB: f64 = 24.0;
/// Another sound covers the chosen one fully when it is as loud or louder in the octave
/// band, not at all when it is this far under.
const NEAR_DB: f64 = 10.0;
/// A band of a slice where the chosen track sounds in fewer of the slice's windows than this
/// counts as one where it does not sound.
const PRESENT_MIN: f64 = 0.1;
/// A second track is named when the first covers less than this of what they all cover.
const FIRST_MOST: f64 = 0.6;
/// A duck is offered first when the other track sounds with the chosen one in fewer than
/// this of the windows it sounds in (in that band).
const TOGETHER_MOST: f64 = 0.6;

/// What `Measuring::clash` asks.
#[derive(Debug, Clone, PartialEq)]
pub struct ClashAsk {
    /// The place in `Measuring::alone` of the chosen track; the others are its partners.
    pub chosen: usize,
    /// Frames from the range's start where the slices after the first begin, rising.
    pub cuts: Vec<u64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ClashFound {
    pub slices: usize,
    /// `slices × CLASH_BANDS`, slice after slice, each from the low band.
    pub cells: Vec<ClashCell>,
    /// The partners in the order of `Measuring::alone`, the chosen track left out.
    pub partners: Vec<PartnerFound>,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ClashCell {
    /// How much of the chosen track's sound the partners together cover, 0..=1; `None`: it
    /// does not sound there.
    pub amount: Option<f64>,
    /// Places in `ClashFound::partners`: the one that covers the most, and the next one when
    /// the first covers less than `FIRST_MOST` of what they all cover.
    pub first: Option<usize>,
    pub second: Option<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PartnerFound {
    pub bands: [PartnerBand; CLASH_BANDS],
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PartnerBand {
    /// How much of the chosen track this partner alone covers over the whole range, 0..=1;
    /// `None` where the chosen track never sounds in the band.
    pub amount: Option<f64>,
    /// The middle of the octave band where most of it is, in Hz.
    pub hz: f64,
    /// The chosen track's level in that octave band, the median of the windows it counts
    /// in, in dB of the band's mean square; `None` when it never counts there.
    pub level_db: Option<f64>,
    /// The partner sounds in the band mostly without the chosen track.
    pub duck: bool,
}

/// The middle of octave band `o` (base 10, 31.5 Hz for 0) in Hz.
pub(crate) fn octave_mid(o: usize) -> f64 {
    1000.0 * 10f64.powf(0.3 * (o as f64 - 5.0))
}

fn db(power: f64) -> f64 {
    10.0 * power.max(1e-30).log10()
}

/// How much `other` covers `own` in one octave band: 1 when as loud or louder, 0 when
/// `NEAR_DB` under or silent.
fn cover(other: f64, own: f64) -> f64 {
    if other < SILENT_BAND {
        return 0.0;
    }
    ((db(other) - db(own) + NEAR_DB) / NEAR_DB).clamp(0.0, 1.0)
}

/// The loudest octave band of a window in dB; `None` when it is silent.
fn loudest(window: &[f64]) -> Option<f64> {
    let most = window.iter().copied().fold(0.0, f64::max);
    (most >= SILENT_BAND).then(|| db(most))
}

/// The level from which a window of a track counts as sounding: `LOUD_RANGE_DB` under its
/// loud windows. `None` for a track that is silent all along.
fn sounding_from(windows: &[f64], count: usize) -> Option<f64> {
    let mut most: Vec<f64> = (0..count)
        .filter_map(|w| loudest(&windows[w * OCTAVES..(w + 1) * OCTAVES]))
        .collect();
    if most.is_empty() {
        return None;
    }
    most.sort_by(f64::total_cmp);
    let at = ((most.len() - 1) as f64 * 0.95).round() as usize;
    Some(most[at] - LOUD_RANGE_DB)
}

fn median(values: &mut [f64]) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    values.sort_by(f64::total_cmp);
    Some(values[values.len() / 2])
}

/// The map. `windows[i]`: the octave band powers (`OCTAVES` a window) of the rendering of
/// `alone[i]`, every window of the range.
pub(crate) fn clash(windows: &[&[f64]], ask: &ClashAsk, rate: u32) -> ClashFound {
    let slices = ask.cuts.len() + 1;
    let partners: Vec<usize> = (0..windows.len()).filter(|&i| i != ask.chosen).collect();
    let count = (windows.iter())
        .map(|w| w.len() / OCTAVES)
        .min()
        .unwrap_or(0);
    let n = window_frames(rate) as u64;
    let hop = n / 2;
    let empty = PartnerFound {
        bands: [PartnerBand::default(); CLASH_BANDS],
    };
    let (Some(own), Some(own_from)) = (
        windows.get(ask.chosen),
        windows
            .get(ask.chosen)
            .and_then(|w| sounding_from(w, count)),
    ) else {
        return ClashFound {
            slices,
            cells: vec![ClashCell::default(); slices * CLASH_BANDS],
            partners: vec![empty; partners.len()],
        };
    };
    let from: Vec<Option<f64>> = (partners.iter())
        .map(|&p| sounding_from(windows[p], count))
        .collect();
    let np = partners.len();
    let cell = |s: usize, k: usize| s * CLASH_BANDS + k;
    // Per slice and band.
    let mut windows_in = vec![0u32; slices];
    let mut present = vec![0u32; slices * CLASH_BANDS];
    let mut weight = vec![0.0f64; slices * CLASH_BANDS];
    let mut covered = vec![0.0f64; slices * CLASH_BANDS];
    // Per slice, band and partner: what it covers alone, and how loud it is (to choose
    // between two that cover as much).
    let mut by = vec![0.0f64; slices * CLASH_BANDS * np];
    let mut loud = vec![0.0f64; slices * CLASH_BANDS * np];
    // Over the whole range.
    let mut weight_all = [0.0f64; CLASH_BANDS];
    let mut weight_octave = [0.0f64; OCTAVES];
    let mut by_all = vec![[0.0f64; CLASH_BANDS]; np];
    let mut by_octave = vec![[0.0f64; OCTAVES]; np];
    let mut sounds = vec![[0u32; CLASH_BANDS]; np];
    let mut together = vec![[0u32; CLASH_BANDS]; np];
    let mut levels: [Vec<f64>; OCTAVES] = Default::default();

    for w in 0..count {
        let at = w * OCTAVES..(w + 1) * OCTAVES;
        let centre = w as u64 * hop + n / 2;
        let s = ask.cuts.partition_point(|&c| c <= centre);
        windows_in[s] += 1;
        let a = &own[at.clone()];
        // How much each octave band of the chosen track counts in this window.
        let mut imp = [0.0f64; OCTAVES];
        if let Some(most) = loudest(a).filter(|&m| m >= own_from) {
            for (o, i) in imp.iter_mut().enumerate() {
                if a[o] >= SILENT_BAND {
                    *i = ((db(a[o]) - (most - RANGE_DB)) / RANGE_DB).clamp(0.0, 1.0);
                }
            }
        }
        let mut all = [0.0f64; OCTAVES];
        for &p in &partners {
            for (sum, b) in all.iter_mut().zip(&windows[p][at.clone()]) {
                *sum += b;
            }
        }
        for (k, octaves) in OCTAVES_OF.iter().enumerate() {
            let here = octaves.clone().any(|o| imp[o] > 0.0);
            if here {
                present[cell(s, k)] += 1;
            }
            for o in octaves.clone().filter(|&o| imp[o] > 0.0) {
                let wt = a[o] * imp[o];
                weight[cell(s, k)] += wt;
                weight_all[k] += wt;
                weight_octave[o] += wt;
                covered[cell(s, k)] += wt * cover(all[o], a[o]);
                levels[o].push(db(a[o]));
                for (j, &p) in partners.iter().enumerate() {
                    let b = windows[p][w * OCTAVES + o];
                    let c = wt * cover(b, a[o]);
                    by[cell(s, k) * np + j] += c;
                    loud[cell(s, k) * np + j] += b;
                    by_all[j][k] += c;
                    by_octave[j][o] += c;
                }
            }
            for (j, &p) in partners.iter().enumerate() {
                let b = &windows[p][at.clone()];
                let Some(b_from) = from[j] else { continue };
                let Some(b_most) = loudest(b).filter(|&m| m >= b_from) else {
                    continue;
                };
                let b_sounds = octaves
                    .clone()
                    .any(|o| b[o] >= SILENT_BAND && db(b[o]) >= b_most - RANGE_DB);
                if b_sounds {
                    sounds[j][k] += 1;
                    if here {
                        together[j][k] += 1;
                    }
                }
            }
        }
    }

    let mut cells = Vec::with_capacity(slices * CLASH_BANDS);
    for (s, &heard) in windows_in.iter().enumerate() {
        for k in 0..CLASH_BANDS {
            let c = cell(s, k);
            let shown = heard > 0
                && weight[c] > 0.0
                && f64::from(present[c]) >= PRESENT_MIN * f64::from(heard);
            if !shown {
                cells.push(ClashCell::default());
                continue;
            }
            let mut order: Vec<usize> = (0..np).filter(|&j| by[c * np + j] > 0.0).collect();
            order.sort_by(|&x, &y| {
                (by[c * np + y].total_cmp(&by[c * np + x]))
                    .then(loud[c * np + y].total_cmp(&loud[c * np + x]))
                    .then(x.cmp(&y))
            });
            let total: f64 = order.iter().map(|&j| by[c * np + j]).sum();
            let first = order.first().copied();
            let second = first
                .filter(|&f| by[c * np + f] < FIRST_MOST * total)
                .and(order.get(1).copied());
            cells.push(ClashCell {
                amount: Some((covered[c] / weight[c]).clamp(0.0, 1.0)),
                first,
                second,
            });
        }
    }

    let medians: Vec<Option<f64>> = levels.iter_mut().map(|l| median(l)).collect();
    let found = (0..np)
        .map(|j| {
            let mut bands = [PartnerBand::default(); CLASH_BANDS];
            for (k, octaves) in OCTAVES_OF.iter().enumerate() {
                // Where this partner covers the most; else where the chosen track is.
                let best = |of: &dyn Fn(usize) -> f64| {
                    octaves
                        .clone()
                        .max_by(|&x, &y| of(x).total_cmp(&of(y)).then(y.cmp(&x)))
                        .filter(|&o| of(o) > 0.0)
                };
                let o = best(&|o| by_octave[j][o])
                    .or_else(|| best(&|o| weight_octave[o]))
                    .unwrap_or(octaves.start);
                bands[k] = PartnerBand {
                    amount: (weight_all[k] > 0.0)
                        .then(|| (by_all[j][k] / weight_all[k]).clamp(0.0, 1.0)),
                    hz: octave_mid(o),
                    level_db: medians[o],
                    duck: sounds[j][k] > 0
                        && f64::from(together[j][k]) < TOGETHER_MOST * f64::from(sounds[j][k]),
                };
            }
            PartnerFound { bands }
        })
        .collect();
    ClashFound {
        slices,
        cells,
        partners: found,
    }
}

#[cfg(test)]
mod tests;
