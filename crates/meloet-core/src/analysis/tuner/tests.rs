use meloet_engine::{InputEnds, InputTap, input_ends};

use super::*;

const RATE: u32 = 48_000;
const TRACK: TrackId = TrackId(6);

/// `hz` on each channel (0 for silence), interleaved, `seconds` long, from frame `from`.
fn tones(hz: &[f64], from: usize, seconds: f64) -> Vec<f32> {
    let frames = (f64::from(RATE) * seconds) as usize;
    (from..from + frames)
        .flat_map(|i| {
            let t = i as f64 / f64::from(RATE);
            hz.iter().map(move |&f| {
                // A few harmonics, falling: near enough to a sung vowel.
                ((1..=6)
                    .map(|h| (std::f64::consts::TAU * f * f64::from(h) * t).sin() / f64::from(h))
                    .sum::<f64>()
                    * 0.3) as f32
            })
        })
        .collect()
}

/// The input as its callback brings it, 256 frames at a time, the tuner taking what came
/// every 10 ms as the analysis thread does. Returns the last reading.
fn hear(tap: &mut InputTap, tuner: &mut Tuner, channels: usize, data: &[f32]) -> TunerReading {
    let mut reading = tuner.pump();
    for (i, block) in data.chunks(256 * channels).enumerate() {
        tap.block(block, 0, 0);
        if i % 2 == 1 {
            reading = tuner.pump();
        }
    }
    tuner.pump().or(reading)
}

fn rig(channels: u16) -> (InputTap, Arc<InputMeters>, Tuner) {
    let InputEnds {
        mut tap, meters, ..
    } = input_ends(channels, RATE);
    let reader = tap.take_tuner().unwrap();
    let mut tuner = Tuner::default();
    tuner.set_input(Some(TunerInput {
        reader,
        meters: meters.clone(),
    }));
    (tap, meters, tuner)
}

fn cents_up(note: f64, cents: f64) -> f64 {
    440.0 * 2f64.powf((note - 69.0 + cents / 100.0) / 12.0)
}

#[test]
fn a_steady_voice_reads_its_note_and_cents_from_the_tracks_channels() {
    let (mut tap, _, mut tuner) = rig(2);
    let sung = tones(&[cents_up(69.0, 12.0), cents_up(57.0, -30.0)], 0, 0.3);
    tuner.want(Some((TRACK, VocalInput::Mono1)));
    let got = hear(&mut tap, &mut tuner, 2, &sung);
    assert_eq!(
        got,
        Some((
            TRACK,
            Some(MicPitch {
                note: 69,
                cents: 12
            })
        ))
    );

    tuner.want(Some((TRACK, VocalInput::Mono2)));
    let got = hear(&mut tap, &mut tuner, 2, &sung);
    assert_eq!(
        got,
        Some((
            TRACK,
            Some(MicPitch {
                note: 57,
                cents: -30
            })
        ))
    );

    let both = tones(&[cents_up(64.0, -4.0), cents_up(64.0, -4.0)], 0, 0.3);
    tuner.want(Some((TrackId(7), VocalInput::Stereo12)));
    let got = hear(&mut tap, &mut tuner, 2, &both);
    assert_eq!(
        got,
        Some((
            TrackId(7),
            Some(MicPitch {
                note: 64,
                cents: -4
            })
        ))
    );
}

#[test]
fn silence_has_no_pitch_and_a_stopped_input_lets_go_of_the_last() {
    let (mut tap, _, mut tuner) = rig(1);
    tuner.want(Some((TRACK, VocalInput::Mono1)));
    assert_eq!(tuner.pump(), Some((TRACK, None)), "listening, nothing yet");
    let got = hear(&mut tap, &mut tuner, 1, &vec![0.0; RATE as usize / 4]);
    assert_eq!(got, Some((TRACK, None)));

    let got = hear(&mut tap, &mut tuner, 1, &tones(&[220.0], 0, 0.3));
    assert_eq!(got, Some((TRACK, Some(MicPitch { note: 57, cents: 0 }))));
    for _ in 0..STALLED_WAKES - 1 {
        assert!(tuner.pump().unwrap().1.is_some());
    }
    assert_eq!(tuner.pump(), Some((TRACK, None)));
}

#[test]
fn the_input_is_fed_only_while_a_track_is_listened_to() {
    let (mut tap, meters, mut tuner) = rig(1);
    assert!(!meters.tuning());
    assert_eq!(tuner.pump(), None);

    tuner.want(Some((TRACK, VocalInput::Mono1)));
    assert!(meters.tuning());
    // A track whose channel the input does not have.
    tuner.want(Some((TRACK, VocalInput::Mono2)));
    assert!(!meters.tuning());
    assert_eq!(tuner.pump(), None);

    tuner.want(Some((TRACK, VocalInput::Mono1)));
    hear(&mut tap, &mut tuner, 1, &tones(&[330.0], 0, 0.2));
    tuner.want(None);
    assert!(!meters.tuning());
    assert_eq!(tuner.pump(), None);

    // The input closes: its switch goes off with it.
    tuner.want(Some((TRACK, VocalInput::Mono1)));
    assert!(meters.tuning());
    tuner.set_input(None);
    assert!(!meters.tuning());
    assert_eq!(tuner.pump(), None);
}

#[test]
fn what_was_heard_before_a_pause_or_for_another_track_is_not_heard_after_it() {
    let (mut tap, meters, mut tuner) = rig(2);
    tuner.want(Some((TRACK, VocalInput::Mono1)));
    // Heard, but not taken before the switch goes off.
    tap.block(&tones(&[110.0, 110.0], 0, 0.2), 0, 0);
    tuner.want(None);
    tuner.want(Some((TRACK, VocalInput::Mono1)));
    assert!(meters.tuning());
    assert_eq!(tuner.pump(), Some((TRACK, None)));
}

#[test]
fn blocks_lost_while_the_thread_was_away_start_it_again() {
    let (mut tap, _, mut tuner) = rig(1);
    tuner.want(Some((TRACK, VocalInput::Mono1)));
    // A second without a wake: the ring holds half of it, the rest is lost.
    for piece in tones(&[220.0], 0, 1.0).chunks(480) {
        tap.block(piece, 0, 0);
    }
    let got = hear(&mut tap, &mut tuner, 1, &tones(&[220.0], 48_000, 0.2));
    assert_eq!(got, Some((TRACK, Some(MicPitch { note: 57, cents: 0 }))));
}

#[test]
fn the_middle_of_the_points_with_a_pitch() {
    let nan = f32::NAN;
    assert_eq!(heard(&[nan; POINTS]), None);
    assert_eq!(heard(&[60.0, 60.1, nan, nan, nan]), None, "too few");
    assert_eq!(
        heard(&[60.0, 72.1, nan, 60.2, nan]),
        Some(MicPitch {
            note: 60,
            cents: 20
        }),
        "an octave off is left out"
    );
    assert_eq!(
        heard(&[60.0, 60.1, 60.3, 60.2, nan]),
        Some(MicPitch {
            note: 60,
            cents: 15
        })
    );
}

#[test]
fn a_reading_goes_through_one_word_whole() {
    use crate::analysis::{tuner_reading, tuner_word};
    for reading in [
        None,
        Some((TrackId(0), None)),
        Some((TrackId(u32::MAX), None)),
        Some((TRACK, Some(MicPitch { note: 0, cents: 0 }))),
        Some((
            TRACK,
            Some(MicPitch {
                note: 127,
                cents: -50,
            }),
        )),
        Some((
            TrackId(0x8000_0001),
            Some(MicPitch {
                note: 69,
                cents: 50,
            }),
        )),
    ] {
        assert_eq!(tuner_reading(tuner_word(reading, None)), reading);
    }
    assert_eq!(tuner_word(None, None), 0, "what the readings start with");
}

#[test]
fn the_thread_hears_the_input_and_lets_go_of_it_when_it_closes() {
    use std::time::{Duration, Instant};

    use crate::analysis::{Analysis, Wants};

    let mut analysis = Analysis::spawn(None);
    let readings = analysis.readings().clone();
    let InputEnds {
        mut tap, meters, ..
    } = input_ends(1, RATE);
    analysis.set_input(Some(TunerInput {
        reader: tap.take_tuner().unwrap(),
        meters: meters.clone(),
    }));
    analysis.want(Wants {
        tuner: Some((TRACK, VocalInput::Mono1)),
        ..Wants::default()
    });
    let until = Instant::now() + Duration::from_secs(10);
    while !meters.tuning() && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(2));
    }
    let sung = tones(&[cents_up(62.0, 21.0)], 0, 2.0);
    let want = Some((
        TRACK,
        Some(MicPitch {
            note: 62,
            cents: 21,
        }),
    ));
    for piece in sung.chunks(480) {
        tap.block(piece, 0, 0);
        std::thread::sleep(Duration::from_millis(1));
        if readings.tuner() == want {
            break;
        }
    }
    assert_eq!(readings.tuner(), want);

    analysis.set_input(None);
    while meters.tuning() && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(2));
    }
    assert!(!meters.tuning());
    while readings.tuner().is_some() && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(readings.tuner(), None);
}

/// Round 14 R9: the first reading of a new note is stamped with about the time the note came
/// in, on the clock the input's blocks are stamped with, less `x_us`.
#[test]
fn a_reading_is_stamped_with_when_its_voice_was_sung() {
    let (mut tap, _, mut tuner) = rig(1);
    tuner.want(Some((TRACK, VocalInput::Mono1)));
    tuner.set_x_us(4_000);
    let start_us = 5_000_000.0;
    let change = 0.4;
    let mut sung = tones(&[cents_up(57.0, 0.0)], 0, change);
    sung.extend(tones(&[cents_up(64.0, 0.0)], sung.len(), 0.3));
    let mut first_high: Option<f64> = None;
    for (i, block) in sung.chunks(256).enumerate() {
        let at = start_us + (i * 256) as f64 * 1e6 / f64::from(RATE);
        tap.block(block, at as u64, at as u64);
        if i % 2 == 1
            && let Some((_, Some(p))) = tuner.pump()
            && p.note == 64
            && first_high.is_none()
        {
            first_high = tuner.heard_us();
        }
    }
    let heard = first_high.expect("the new note is read");
    let want = start_us + change * 1e6 - 4_000.0;
    assert!((heard - want).abs() <= 25_000.0, "{heard} for {want}");
}

#[test]
fn the_word_holds_when_the_voice_was_sung() {
    use crate::analysis::{Readings, tuner_word};
    let reading = Some((TRACK, Some(MicPitch { note: 69, cents: 3 })));
    let readings = Readings::default();
    let at_us = 1_234_567.0;
    readings.tuner.store(
        tuner_word(reading, Some(at_us)),
        std::sync::atomic::Ordering::Relaxed,
    );
    let now = |ms: u64| 1_234_000 + ms * 1000;
    assert_eq!(readings.tuner_heard(now(70)), (reading, Some(70)));
    assert_eq!(readings.tuner_heard(now(254)), (reading, Some(254)));
    assert_eq!(readings.tuner_heard(now(255)), (reading, None), "too old");
    // Over the wrap of the stamp.
    let wrap = 8_191_000.0 + 500.0;
    readings.tuner.store(
        tuner_word(reading, Some(wrap)),
        std::sync::atomic::Ordering::Relaxed,
    );
    assert_eq!(
        readings.tuner_heard(8_192_000 + 20_000),
        (reading, Some(21))
    );
    // No pitch, or no time: no age.
    let quiet = Some((TRACK, None));
    readings.tuner.store(
        tuner_word(quiet, Some(at_us)),
        std::sync::atomic::Ordering::Relaxed,
    );
    assert_eq!(readings.tuner_heard(now(10)), (quiet, None));
    readings.tuner.store(
        tuner_word(reading, None),
        std::sync::atomic::Ordering::Relaxed,
    );
    assert_eq!(readings.tuner_heard(now(10)), (reading, None));
}
