//! What the callers of the FFT read, pinned to fixed numbers: the band levels and the kept
//! windows of `hearing` (the export's and the AI link's), the clash map made from those windows,
//! and the bars of the master's spectrum and of the drawn EQ.
//!
//! Two FFTs that are both right differ only by rounding: |X| by at most a few units in the
//! last place of the largest |X| (7.4e-16 of it measured, f64), so a bin's power by about
//! 1.5e-16 of the whole power and a band of up to 32768 bins by under 5e-12 of it. Powers are
//! held to 1e-11 of the whole, far below what callers show (0.01 dB, 0.1 %); the clash map's
//! numbers come from ratios and dB of sounding bands (within 30 dB of the loudest), so they
//! move by under 1e-7 and are held to 1e-6. The bars are steps of 0.28 dB and must be equal.

use std::f64::consts::TAU;

use meloet_analysis::hearing::clash::{ClashAsk, ClashFound, clash};
use meloet_analysis::hearing::{BandLayout, Heard, Listener, bands};
use meloet_analysis::live::spectrum::Spectrum;
use meloet_protocol::{EQ_SPECTRUM_BANDS, EQ_SPECTRUM_HIGHEST_HZ, EQ_SPECTRUM_LOWEST_HZ};

/// A small xorshift, so that the noise is the same every time. Even in −1..1.
struct Noise(u64);

impl Noise {
    fn next(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0
    }
}

fn amplitude(dbfs: f64) -> f64 {
    10f64.powf(dbfs / 20.0)
}

/// `seconds` of stereo at `rate`: on each side sines of (Hz, peak dBFS), sounding from `from`
/// to `to` seconds, and white noise of `noise` dBFS.
fn sound(
    rate: u32,
    seconds: f64,
    sides: [&[(f64, f64)]; 2],
    (from, to): (f64, f64),
    noise: f64,
) -> Vec<[f32; 2]> {
    let mut hiss = Noise(11);
    let frames = (seconds * f64::from(rate)).round() as usize;
    (0..frames)
        .map(|i| {
            let t = i as f64 / f64::from(rate);
            let on = t >= from && t < to;
            sides.map(|tones| {
                let s: f64 = (tones.iter())
                    .filter(|_| on)
                    .map(|&(hz, peak)| amplitude(peak) * (TAU * hz * t).sin())
                    .sum();
                (s + amplitude(noise) * hiss.next()) as f32
            })
        })
        .collect()
}

const LEFT: &[(f64, f64)] = &[(100.0, -12.0), (1234.5, -20.0)];
const RIGHT: &[(f64, f64)] = &[(3000.0, -18.0), (9000.7, -30.0)];

fn hear(rate: u32, frames: &[[f32; 2]], layout: BandLayout) -> Heard {
    let bands = bands(layout, rate);
    let mut listener = Listener::new(rate, Some((&bands, true)), &[]);
    // In blocks of an odd size, as the export's blocks need not line up with anything.
    for block in frames.as_flattened().chunks(2 * 301) {
        listener.feed(block);
    }
    listener.finish()
}

#[track_caller]
fn within(got: &[f64], want: &[f64], tolerance: f64, what: &str) {
    let off =
        got.len() != want.len() || (got.iter().zip(want)).any(|(g, w)| (g - w).abs() > tolerance);
    assert!(!off, "{what}: got {got:?}");
}

/// Band powers, shares, and the kept windows summed band by band.
fn pinned_heard(heard: &Heard, want: [&[f64]; 3], what: &str) {
    let powers: Vec<f64> = heard.bands.iter().map(|b| b.power).collect();
    let whole: f64 = powers.iter().sum();
    within(&powers, want[0], 1e-11 * whole, &format!("{what} powers"));
    let shares: Vec<f64> = heard.bands.iter().map(|b| b.share).collect();
    within(&shares, want[1], 1e-11, &format!("{what} shares"));
    let count = heard.bands.len();
    let mut sums = vec![0.0; count];
    for window in heard.windows.chunks(count) {
        sums.iter_mut().zip(window).for_each(|(s, w)| *s += w);
    }
    sums.push((heard.windows.len() / count) as f64);
    let all: f64 = sums[..count].iter().sum();
    within(&sums, want[2], 1e-11 * all, &format!("{what} windows"));
}

#[test]
fn band_levels_and_windows() {
    for (rate, five, octave) in [
        (48_000, FIVE_48K, OCTAVE_48K),
        (96_000, FIVE_96K, OCTAVE_96K),
    ] {
        let frames = sound(rate, 3.0, [LEFT, RIGHT], (0.0, 3.0), -40.0);
        pinned_heard(
            &hear(rate, &frames, BandLayout::Five),
            five,
            &format!("five, {rate}"),
        );
        let what = format!("octave, {rate}");
        pinned_heard(&hear(rate, &frames, BandLayout::Octave), octave, &what);
    }
    // Shorter than one window: one window of its length.
    let frames = sound(48_000, 0.1, [LEFT, RIGHT], (0.0, 0.1), -40.0);
    pinned_heard(&hear(48_000, &frames, BandLayout::Five), SHORT_48K, "short");
}

const FIVE_48K: [&[f64]; 3] = [
    &[
        0.015776588477890208,
        5.552482291379557e-7,
        0.002499540418398891,
        0.003967546553431379,
        0.00027472979298155074,
    ],
    &[
        0.70059132988149,
        2.465692096940109e-5,
        0.11099714924254625,
        0.17618693167605076,
        0.012199932278942881,
    ],
    &[
        0.5364040082482671,
        1.8878439790690493e-5,
        0.08498437422556229,
        0.13489658281666686,
        0.009340812961372725,
        34.0,
    ],
];
const OCTAVE_48K: [&[f64]; 3] = [
    &[
        3.34642427769529e-8,
        1.132927477156651e-6,
        0.01577549634378554,
        2.433433612653465e-7,
        4.851561659068645e-7,
        0.002498442424145165,
        1.987655575589057e-6,
        0.003965865090237374,
        0.00025756636721481566,
        1.5419460781998382e-5,
    ],
    &[
        1.4860474039389872e-6,
        5.030993671368191e-5,
        0.7005428314570132,
        1.0806154278895136e-5,
        2.1544341094352303e-5,
        0.11094839058629444,
        8.826586717399876e-5,
        0.1761122629010564,
        0.011437755633460195,
        0.0006847323520198944,
    ],
    &[
        1.1377842544163986e-6,
        3.8519534223326134e-5,
        0.5363668756887084,
        8.27367428302178e-6,
        1.6495309640833394e-5,
        0.08494704242093562,
        6.758028957002795e-5,
        0.1348394130680707,
        0.008757256485303733,
        0.000524261666587945,
        34.0,
    ],
];
const FIVE_96K: [&[f64]; 3] = [
    &[
        0.015768612433075688,
        2.868597872596069e-7,
        0.002500862311591477,
        0.003965761441044605,
        0.0002791121505934702,
    ],
    &[
        0.7003716602884332,
        1.2741036430800915e-5,
        0.1110771855644151,
        0.1761414922562405,
        0.01239692085448097,
    ],
    &[
        0.5361328227245734,
        9.753232766826634e-6,
        0.08502931859411021,
        0.13483588899551657,
        0.009489813120177987,
        34.0,
    ],
];
const OCTAVE_96K: [&[f64]; 3] = [
    &[
        1.628603556882844e-8,
        1.1374152091195758e-6,
        0.01576750728362019,
        1.1877262077420365e-7,
        2.434936625701857e-7,
        0.0025003134157135596,
        9.743969606574074e-7,
        0.003964928750782585,
        0.0002538891445901352,
        7.748464944440896e-6,
    ],
    &[
        7.233532956223492e-7,
        5.0518926876371464e-5,
        0.7003225744628858,
        5.2753517762889245e-6,
        1.0814905968915946e-5,
        0.11105280604979555,
        4.327838102509066e-5,
        0.17610450785677023,
        0.01127662706407958,
        0.00034415236475986415,
    ],
    &[
        5.537252093401669e-7,
        3.8672117110065574e-5,
        0.5360952476430865,
        4.038269106322924e-6,
        8.278784527386314e-6,
        0.08501065613426102,
        3.312949666235185e-5,
        0.13480757752660788,
        0.008632230916064597,
        0.0002634478081109905,
        34.0,
    ],
];
const SHORT_48K: [&[f64]; 3] = [
    &[
        0.01575058765632852,
        5.308025507757055e-6,
        0.0024990280086809027,
        0.003965424916558779,
        0.0002779818580933363,
    ],
    &[
        0.700078064935211,
        0.00023592975114196542,
        0.11107615351947027,
        0.1762541857360422,
        0.01235566605814128,
    ],
    &[
        0.01575058765632852,
        5.308025507757055e-6,
        0.0024990280086809027,
        0.003965424916558779,
        0.0002779818580933363,
        1.0,
    ],
];

/// Per cell `amount`, then per partner and band `amount` and `level_db` (NaN for none).
fn clash_numbers(found: &ClashFound) -> Vec<f64> {
    let none = |v: Option<f64>| v.unwrap_or(f64::NAN);
    let cells = found.cells.iter().map(|c| none(c.amount));
    let partners = (found.partners.iter()).flat_map(|p| {
        p.bands
            .iter()
            .flat_map(|b| [none(b.amount), none(b.level_db)])
    });
    cells.chain(partners).collect()
}

/// Per cell `first`, `second`, then per partner and band `hz` and `duck` (−1 for none).
fn clash_marks(found: &ClashFound) -> Vec<f64> {
    let place = |v: Option<usize>| v.map_or(-1.0, |p| p as f64);
    let cells = (found.cells.iter()).flat_map(|c| [place(c.first), place(c.second)]);
    let partners = (found.partners.iter()).flat_map(|p| {
        p.bands
            .iter()
            .flat_map(|b| [b.hz, f64::from(u8::from(b.duck))])
    });
    cells.chain(partners).collect()
}

#[test]
fn the_clash_map() {
    const RATE: u32 = 48_000;
    let tracks = [
        sound(RATE, 4.0, [LEFT, LEFT], (0.0, 4.0), -60.0),
        sound(
            RATE,
            4.0,
            [&[(100.0, -16.0)], &[(1250.0, -24.0)]],
            (1.0, 3.5),
            -70.0,
        ),
        sound(
            RATE,
            4.0,
            [&[(55.0, -10.0)], &[(1300.0, -28.0)]],
            (0.0, 4.0),
            -70.0,
        ),
    ];
    let windows: Vec<Vec<f64>> = (tracks.iter())
        .map(|frames| hear(RATE, frames, BandLayout::Octave).windows)
        .collect();
    let windows: Vec<&[f64]> = windows.iter().map(Vec::as_slice).collect();
    let ask = ClashAsk {
        chosen: 0,
        cuts: vec![u64::from(RATE) * 2],
    };
    let found = clash(&windows, &ask, RATE);
    let numbers = clash_numbers(&found);
    let off = numbers.len() != CLASH_NUMBERS.len()
        || (numbers.iter().zip(CLASH_NUMBERS))
            .any(|(g, w)| !(g.is_nan() && w.is_nan() || (g - w).abs() <= 1e-6));
    assert!(!off, "numbers: got {numbers:?}");
    assert_eq!(clash_marks(&found), CLASH_MARKS, "{found:?}");
}

const CLASH_NUMBERS: &[f64] = &[
    0.15155746288180766,
    f64::NAN,
    0.22948237501972524,
    f64::NAN,
    0.23102573162553006,
    f64::NAN,
    0.3553575578863915,
    f64::NAN,
    0.19040720700766323,
    -15.010542927875012,
    f64::NAN,
    f64::NAN,
    0.1911636268421085,
    -23.010614174188603,
    f64::NAN,
    f64::NAN,
    0.0,
    -15.010542927875012,
    f64::NAN,
    f64::NAN,
    0.0,
    -23.010614174188603,
    f64::NAN,
    f64::NAN,
];
const CLASH_MARKS: &[f64] = &[
    0.0,
    -1.0,
    -1.0,
    -1.0,
    0.0,
    -1.0,
    -1.0,
    -1.0,
    0.0,
    -1.0,
    -1.0,
    -1.0,
    0.0,
    -1.0,
    -1.0,
    -1.0,
    125.89254117941675,
    0.0,
    251.188643150958,
    1.0,
    1000.0,
    0.0,
    3981.0717055349724,
    0.0,
    125.89254117941675,
    0.0,
    251.188643150958,
    0.0,
    1000.0,
    0.0,
    3981.0717055349724,
    0.0,
];

fn bars<const N: usize>(mut spectrum: Spectrum<N>, rate: u32) -> [u8; N] {
    let frames = sound(rate, 0.5, [LEFT, RIGHT], (0.0, 0.5), -50.0);
    // In pieces of 10 ms, as the analysis thread takes them.
    for piece in frames.chunks(rate as usize / 100) {
        spectrum.push(piece);
    }
    spectrum.bars()
}

#[test]
fn the_bars_of_the_spectrum() {
    assert_eq!(bars(Spectrum::new(48_000), 48_000), BARS_48K);
    assert_eq!(bars(Spectrum::new(96_000), 96_000), BARS_96K);
    let eq = Spectrum::<EQ_SPECTRUM_BANDS>::with(
        48_000,
        (EQ_SPECTRUM_LOWEST_HZ, EQ_SPECTRUM_HIGHEST_HZ),
        4096,
    );
    assert_eq!(bars(eq, 48_000), EQ_BARS_48K);
}

const BARS_48K: [u8; 24] = [
    98, 108, 169, 194, 174, 113, 63, 46, 25, 0, 0, 15, 36, 173, 58, 33, 52, 180, 28, 28, 29, 137,
    37, 40,
];
const BARS_96K: [u8; 24] = [
    164, 177, 189, 195, 190, 160, 79, 61, 30, 5, 5, 25, 44, 173, 66, 43, 63, 180, 35, 15, 20, 137,
    27, 30,
];
const EQ_BARS_48K: [u8; EQ_SPECTRUM_BANDS] = [
    70, 70, 70, 71, 71, 71, 72, 72, 73, 73, 74, 76, 77, 79, 81, 83, 85, 91, 101, 128, 167, 187,
    192, 182, 145, 92, 73, 66, 55, 48, 40, 45, 27, 21, 25, 9, 13, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 4, 13, 22, 34, 73, 170, 52, 28, 19, 11, 7, 5, 6, 11, 16, 26, 46, 177, 57, 25, 9, 0,
    3, 2, 4, 8, 12, 6, 6, 6, 8, 9, 135, 23, 13, 17, 16, 18, 18, 23, 23, 20, 25, 22,
];
