//! The audio thread's rule for a sound made of the song's own audio (round 14, E4): its keys,
//! loops, envelopes and slices never allocate or free. One test only, so nothing else runs in
//! this binary while the counts are taken.

#[path = "../../meloet-engine/tests/common/mod.rs"]
mod common;
mod support;

use std::sync::Arc;

use meloet_engine::{Instrument, InstrumentEvent};
use meloet_model::{KeysForm, SamplerForm, SliceBy, SlicesForm};
use meloet_sound::sampler::{OwnAudio, SampleBank, Sampler};
use support::pack::Storm;

#[test]
fn playing_a_sound_of_the_songs_audio_does_not_allocate() {
    let frames = 48_000;
    let data: Vec<i16> = (0..frames * 2)
        .map(|i| (((i * 37) % 2000) as i16 - 1000) * 10)
        .collect();
    let audio = OwnAudio {
        sample_rate: 44_100,
        channels: 2,
        data,
    };
    let keys = SamplerForm::Keys(KeysForm {
        looped: Some((10_000, 30_000)),
        sustain: 40,
        ..KeysForm::new(frames as u64)
    });
    let cuts: Vec<u64> = (0..40).map(|i| i * 1_100).collect();
    let slices = SamplerForm::Slices(SlicesForm {
        by: SliceBy::Onsets,
        cuts: cuts.into(),
    });
    let mut samplers: Vec<Sampler> = [keys, slices]
        .iter()
        .map(|form| {
            let mut s = Sampler::new(Arc::new(SampleBank::from_own("rt", &audio, form)));
            s.prepare(48_000.0, 256);
            s
        })
        .collect();
    let mut storm = Storm::new(11);
    let (mut left, mut right) = (vec![0.0_f32; 256], vec![0.0_f32; 256]);
    assert_eq!(common::audio_block_counts(), (0, 0));

    let mut most_voices = [0, 0];
    {
        let _block = meloet_engine::rt::enter();
        for block in 0..6000_usize {
            for (i, sampler) in samplers.iter_mut().enumerate() {
                for _ in 0..block % 4 {
                    sampler.event(storm.next());
                }
                if block % 1500 == 1499 {
                    sampler.reset();
                }
                if block % 50 == 0 {
                    sampler.event(InstrumentEvent::NoteOn {
                        note: 36 + (block / 50 % 40) as u8,
                        velocity: 100,
                    });
                }
                let frames = [256, 1, 64, 200, 33][block % 5];
                sampler.render(&mut left[..frames], &mut right[..frames]);
                most_voices[i] = most_voices[i].max(sampler.active_voices());
            }
        }
    }
    assert_eq!(common::audio_block_counts(), (0, 0));
    assert!(most_voices.iter().all(|&n| n > 8), "{most_voices:?}");
}
