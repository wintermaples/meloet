use std::sync::Arc;

use meloet_engine::{Instrument, InstrumentEvent};
use meloet_model::{KeysForm, SamplerForm, SliceBy, SlicesForm};

use super::*;
use crate::sampler::Sampler;

const RATE: u32 = 48_000;

fn sine(hz: f32, frames: usize, level: f32) -> Vec<i16> {
    (0..frames)
        .map(|i| {
            let x = (std::f32::consts::TAU * hz * i as f32 / RATE as f32).sin();
            (x * level * 32767.0) as i16
        })
        .collect()
}

fn mono(data: Vec<i16>) -> OwnAudio {
    OwnAudio {
        sample_rate: RATE,
        channels: 1,
        data,
    }
}

fn played(audio: &OwnAudio, form: &SamplerForm) -> Sampler {
    let bank = Arc::new(SampleBank::from_own("test", audio, form));
    let mut s = Sampler::new(bank);
    s.prepare(RATE as f32, 256);
    s
}

/// `blocks` of 256 frames, both sides.
fn render(s: &mut Sampler, blocks: usize) -> (Vec<f32>, Vec<f32>) {
    let (mut left, mut right) = (Vec::new(), Vec::new());
    let (mut l, mut r) = ([0.0_f32; 256], [0.0_f32; 256]);
    for _ in 0..blocks {
        s.render(&mut l, &mut r);
        left.extend_from_slice(&l);
        right.extend_from_slice(&r);
    }
    (left, right)
}

fn crossings(x: &[f32]) -> usize {
    x.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count()
}

fn peak(x: &[f32]) -> f32 {
    x.iter().fold(0.0, |m, v| m.max(v.abs()))
}

fn on(s: &mut Sampler, note: u8) {
    s.event(InstrumentEvent::NoteOn {
        note,
        velocity: 127,
    });
}

#[test]
fn a_key_plays_the_piece_at_its_pitch() {
    let audio = mono(sine(1_000.0, RATE as usize, 0.5));
    let form = SamplerForm::Keys(KeysForm::new(audio.frames() as u64));
    let mut s = played(&audio, &form);
    on(&mut s, 60);
    let (left, right) = render(&mut s, 94);
    let tenth = &left[2_400..2_400 + 4_800];
    assert!(
        (99..=101).contains(&crossings(tenth)),
        "{}",
        crossings(tenth)
    );
    // At its own level on both sides.
    assert!((peak(tenth) - 0.5).abs() < 0.03, "{}", peak(tenth));
    assert!((peak(&right[2_400..7_200]) - 0.5).abs() < 0.03);
    let mut s = played(&audio, &form);
    on(&mut s, 72);
    let (left, _) = render(&mut s, 30);
    let tenth = &left[2_400..2_400 + 4_800];
    assert!(
        (198..=202).contains(&crossings(tenth)),
        "{}",
        crossings(tenth)
    );
}

#[test]
fn without_a_loop_the_piece_ends_and_with_one_it_goes_on() {
    let frames = 12_000;
    let audio = mono(sine(500.0, frames, 0.5));
    let k = KeysForm {
        release_ms: 50,
        ..KeysForm::new(frames as u64)
    };
    let mut s = played(&audio, &SamplerForm::Keys(k));
    on(&mut s, 60);
    render(&mut s, 50);
    assert_eq!(
        s.active_voices(),
        0,
        "the piece ran out while the key was down"
    );
    let looped = KeysForm {
        looped: Some((4_000, 8_000)),
        ..k
    };
    let mut s = played(&audio, &SamplerForm::Keys(looped));
    on(&mut s, 60);
    let (left, _) = render(&mut s, 200);
    assert_eq!(s.active_voices(), 1);
    assert!(peak(&left[45_000..]) > 0.4, "still sounding a second on");
    s.event(InstrumentEvent::NoteOff { note: 60 });
    render(&mut s, 20);
    assert_eq!(s.active_voices(), 0, "gone after the release");
}

#[test]
fn the_envelope_holds_the_sustain_level() {
    let audio = mono(sine(500.0, RATE as usize, 0.5));
    let k = KeysForm {
        attack_ms: 0,
        decay_ms: 100,
        sustain: 50,
        looped: Some((1_000, 47_000)),
        ..KeysForm::new(RATE as u64)
    };
    let mut s = played(&audio, &SamplerForm::Keys(k));
    on(&mut s, 60);
    let (left, _) = render(&mut s, 80);
    let top = peak(&left[..960]);
    let held = peak(&left[12_000..19_200]);
    assert!((top - 0.5).abs() < 0.05, "{top}");
    assert!((held / top - 0.5).abs() < 0.05, "{held} of {top}");
    let a_decay_in = peak(&left[4_320..4_800]) / top;
    assert!(
        a_decay_in < 0.6,
        "the decay reached the level in its time: {a_decay_in}"
    );
}

#[test]
fn each_slice_on_its_key_and_played_whole() {
    // Three parts, quiet, middle and loud.
    let mut data = sine(400.0, 6_000, 0.1);
    data.extend(sine(400.0, 6_000, 0.3));
    data.extend(sine(400.0, 6_000, 0.6));
    let audio = mono(data);
    let form = SamplerForm::Slices(SlicesForm {
        by: SliceBy::Onsets,
        cuts: Arc::from([0, 6_000, 12_000]),
    });
    for (key, level) in [(36, 0.1), (37, 0.3), (38, 0.6)] {
        let mut s = played(&audio, &form);
        on(&mut s, key);
        // Let go at once: a slice plays whole all the same.
        s.event(InstrumentEvent::NoteOff { note: key });
        let (left, _) = render(&mut s, 30);
        assert!((peak(&left[..5_000]) - level).abs() < 0.02, "{key}");
        assert!(peak(&left[6_200..]) < 1e-4, "{key} ends with its slice");
        assert_eq!(s.active_voices(), 0);
    }
    let mut s = played(&audio, &form);
    on(&mut s, 39);
    on(&mut s, 35);
    let (left, _) = render(&mut s, 4);
    assert_eq!(peak(&left), 0.0, "no slice on those keys");
    // Slices do not follow the key.
    let mut s = played(&audio, &form);
    on(&mut s, 37);
    let (left, _) = render(&mut s, 20);
    assert!(
        (19..=21).contains(&crossings(&left[..2_400])),
        "{}",
        crossings(&left[..2_400])
    );
}

#[test]
fn a_cut_does_not_click() {
    // Loud and full on the cut: the slice fades in and out.
    let audio = mono(vec![20_000; 9_600]);
    let form = SamplerForm::Slices(SlicesForm {
        by: SliceBy::Beats,
        cuts: Arc::from([0, 4_800]),
    });
    let mut s = played(&audio, &form);
    on(&mut s, 37);
    let (left, _) = render(&mut s, 30);
    let most = left
        .windows(2)
        .map(|w| (w[1] - w[0]).abs())
        .fold(0.0, f32::max);
    assert!(most < 0.02, "{most}");
}

#[test]
fn stereo_keeps_its_sides() {
    let left_only: Vec<i16> = sine(700.0, 9_600, 0.5)
        .into_iter()
        .flat_map(|x| [x, 0])
        .collect();
    let audio = OwnAudio {
        sample_rate: RATE,
        channels: 2,
        data: left_only,
    };
    assert_eq!(audio.frames(), 9_600);
    let mut s = played(&audio, &SamplerForm::Keys(KeysForm::new(9_600)));
    on(&mut s, 60);
    let (left, right) = render(&mut s, 50);
    assert_eq!(s.active_voices(), 0);
    assert!((peak(&left) - 0.5).abs() < 0.03, "{}", peak(&left));
    assert!(peak(&right) < 1e-4);
}

#[test]
fn a_piece_at_another_rate_plays_at_its_pitch() {
    let data: Vec<i16> = (0..44_100)
        .map(|i| ((std::f32::consts::TAU * 1_000.0 * i as f32 / 44_100.0).sin() * 16_000.0) as i16)
        .collect();
    let audio = OwnAudio {
        sample_rate: 44_100,
        channels: 1,
        data,
    };
    let mut s = played(&audio, &SamplerForm::Keys(KeysForm::new(44_100)));
    on(&mut s, 60);
    let (left, _) = render(&mut s, 30);
    assert!((99..=101).contains(&crossings(&left[2_400..7_200])));
}
