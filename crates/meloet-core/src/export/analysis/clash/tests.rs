//! The clash map against made signals: tones heard through the export's own listener.

use std::f64::consts::TAU;

use super::*;
use crate::ai::AiBandLayout;
use crate::export::analysis::{Listener, bands};

const RATE: u32 = 48_000;
const LOW_MID: usize = 1;
const MID: usize = 2;

/// Interleaved stereo: sines of (Hz, peak dBFS) on both channels, sounding from `from` to
/// `to` seconds of `seconds`.
fn tones(parts: &[(f64, f64)], seconds: f64, from: f64, to: f64) -> Vec<f32> {
    let frames = (seconds * f64::from(RATE)).round() as usize;
    (0..frames)
        .flat_map(|i| {
            let t = i as f64 / f64::from(RATE);
            let s: f64 = if t >= from && t < to {
                (parts.iter())
                    .map(|&(hz, peak)| 10f64.powf(peak / 20.0) * (TAU * hz * t).sin())
                    .sum()
            } else {
                0.0
            };
            [s as f32, s as f32]
        })
        .collect()
}

fn whole(parts: &[(f64, f64)], seconds: f64) -> Vec<f32> {
    tones(parts, seconds, 0.0, seconds)
}

/// The map of the first track against the others, with slices cut at `cuts` seconds.
fn map(tracks: &[Vec<f32>], cuts: &[f64]) -> ClashFound {
    let octaves = bands(AiBandLayout::Octave, RATE);
    let windows: Vec<Vec<f64>> = (tracks.iter())
        .map(|samples| {
            let mut listener = Listener::new(RATE, Some((&octaves, true)), &[]);
            for block in samples.chunks(2 * 301) {
                listener.feed(block);
            }
            listener.finish().windows
        })
        .collect();
    let windows: Vec<&[f64]> = windows.iter().map(Vec::as_slice).collect();
    let ask = ClashAsk {
        chosen: 0,
        cuts: cuts
            .iter()
            .map(|s| (s * f64::from(RATE)).round() as u64)
            .collect(),
    };
    clash(&windows, &ask, RATE)
}

fn amount(found: &ClashFound, slice: usize, band: usize) -> Option<f64> {
    found.cells[slice * CLASH_BANDS + band].amount
}

#[test]
fn two_tones_in_one_band_clash() {
    let a = whole(&[(250.0, -12.0)], 4.0);
    let b = whole(&[(300.0, -12.0)], 4.0);
    let found = map(&[a, b], &[2.0]);
    assert_eq!(found.slices, 2);
    assert_eq!(found.cells.len(), 2 * CLASH_BANDS);
    for s in 0..2 {
        let cell = found.cells[s * CLASH_BANDS + LOW_MID];
        assert!(cell.amount.unwrap() > 0.95, "{cell:?}");
        assert_eq!((cell.first, cell.second), (Some(0), None));
        // The chosen track does not sound in the other bands.
        for band in [0, MID, 3] {
            assert_eq!(amount(&found, s, band), None, "slice {s} band {band}");
        }
    }
    let band = found.partners[0].bands[LOW_MID];
    assert!(band.amount.unwrap() > 0.95, "{band:?}");
    assert!((band.hz - 251.19).abs() < 0.1, "{band:?}");
    // A sine of −12 dBFS has a mean square 3 dB under its peak.
    assert!((band.level_db.unwrap() + 15.05).abs() < 0.5, "{band:?}");
    assert!(!band.duck, "they always sound together");
    assert_eq!(found.partners[0].bands[0].amount, None);
}

#[test]
fn tones_in_other_bands_do_not() {
    let a = whole(&[(250.0, -12.0)], 4.0);
    let b = whole(&[(2_000.0, -6.0)], 4.0);
    let found = map(&[a, b], &[]);
    let cell = found.cells[LOW_MID];
    assert!(cell.amount.unwrap() < 0.01, "{cell:?}");
    assert_eq!(cell.first, None);
    assert_eq!(amount(&found, 0, MID), None);
    assert!(found.partners[0].bands[LOW_MID].amount.unwrap() < 0.01);
}

#[test]
fn a_quieter_track_covers_a_part_and_a_far_quieter_one_nothing() {
    let a = whole(&[(1_000.0, -12.0)], 3.0);
    let five = whole(&[(1_200.0, -17.0)], 3.0);
    let fifteen = whole(&[(1_200.0, -27.0)], 3.0);
    let found = map(&[a.clone(), five], &[]);
    let got = amount(&found, 0, MID).unwrap();
    assert!((got - 0.5).abs() < 0.05, "5 dB under covers half: {got}");
    let found = map(&[a, fifteen], &[]);
    assert!(amount(&found, 0, MID).unwrap() < 0.01);
    assert_eq!(found.cells[MID].first, None);
}

#[test]
fn the_map_follows_time() {
    let a = whole(&[(250.0, -12.0)], 4.0);
    let b = tones(&[(300.0, -12.0)], 4.0, 2.0, 4.0);
    let found = map(&[a, b], &[2.0]);
    assert!(amount(&found, 0, LOW_MID).unwrap() < 0.1);
    assert!(amount(&found, 1, LOW_MID).unwrap() > 0.9);
    assert_eq!(found.cells[CLASH_BANDS + LOW_MID].first, Some(0));
    // Over the whole range it covers about half.
    let half = found.partners[0].bands[LOW_MID].amount.unwrap();
    assert!((half - 0.5).abs() < 0.1, "{half}");
}

#[test]
fn where_the_chosen_track_is_silent_nothing_is_said() {
    let a = tones(&[(250.0, -12.0)], 4.0, 0.0, 2.0);
    let b = whole(&[(300.0, -12.0)], 4.0);
    let found = map(&[a, b], &[2.0]);
    assert!(amount(&found, 0, LOW_MID).unwrap() > 0.9);
    for band in 0..CLASH_BANDS {
        assert_eq!(found.cells[CLASH_BANDS + band], ClashCell::default());
    }
    // The other track sounds alone half of the time: the duck is offered first.
    assert!(found.partners[0].bands[LOW_MID].duck);
}

#[test]
fn several_quieter_tracks_cover_together() {
    // Each 6 dB under: alone each covers 0.4; the three add up to 1.2 dB under (0.88).
    let a = whole(&[(1_000.0, -12.0)], 3.0);
    let others: Vec<Vec<f32>> = [880.0, 1_120.0, 1_260.0]
        .iter()
        .map(|&hz| whole(&[(hz, -18.0)], 3.0))
        .collect();
    let mut tracks = vec![a];
    tracks.extend(others);
    let found = map(&tracks, &[]);
    let cell = found.cells[MID];
    let together = cell.amount.unwrap();
    assert!((together - 0.88).abs() < 0.05, "{together}");
    for p in &found.partners {
        let alone = p.bands[MID].amount.unwrap();
        assert!((alone - 0.4).abs() < 0.05, "{alone}");
    }
    // None covers most of it: a second one is named.
    assert!(cell.first.is_some() && cell.second.is_some(), "{cell:?}");
    assert_ne!(cell.first, cell.second);
}

#[test]
fn the_louder_of_two_that_cover_fully_comes_first() {
    let a = whole(&[(1_000.0, -20.0)], 3.0);
    let b = whole(&[(1_100.0, -14.0)], 3.0);
    let c = whole(&[(1_250.0, -8.0)], 3.0);
    let found = map(&[a, b, c], &[]);
    let cell = found.cells[MID];
    assert!(cell.amount.unwrap() > 0.95);
    assert_eq!((cell.first, cell.second), (Some(1), Some(0)));
}

#[test]
fn the_fix_goes_where_the_clash_is() {
    // The chosen track sounds at 63 and 125 Hz; the other only near 125 Hz.
    let a = whole(&[(63.0, -12.0), (125.0, -12.0)], 3.0);
    let b = whole(&[(140.0, -9.0)], 3.0);
    let found = map(&[a, b], &[]);
    let band = found.partners[0].bands[0];
    assert!((band.hz - 125.89).abs() < 0.1, "{band:?}");
    let got = band.amount.unwrap();
    assert!(
        (got - 0.5).abs() < 0.1,
        "half of the low band is covered: {got}"
    );
}

#[test]
fn a_silent_chosen_track_gives_an_empty_map() {
    let a = whole(&[], 2.0);
    let b = whole(&[(300.0, -12.0)], 2.0);
    let found = map(&[a, b], &[1.0]);
    assert!(found.cells.iter().all(|c| *c == ClashCell::default()));
    assert_eq!(found.partners.len(), 1);
    assert_eq!(found.partners[0].bands[LOW_MID].amount, None);
}
