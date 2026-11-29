//! The audio thread's rule for 「効果 ▾」 of a vocal track (round 13 V2): the voice going
//! through its effects in the engine, their values changing, the voice going off and on and
//! the input stopping never allocate or free. One test only, so nothing else runs in this
//! binary while the counts are taken.

#[path = "../../meloet-engine/tests/common/mod.rs"]
mod common;
mod support;

use meloet_engine::{
    BlockTiming, Effect, EffectContext, Engine, EngineCommand, EngineConfig, InputEnds, InputFeed,
    Voice, input_ends,
};
use meloet_sound::effects::MonitorFx;
use meloet_sound::effects::monitor::{BRIGHTNESS, REVERB};
use support::*;

#[test]
fn the_voice_through_its_effects_never_allocates() {
    // The effect alone, with every kind of value and block.
    let mut fx = MonitorFx::new();
    fx.prepare(SR, BLOCK);
    let source = noise(0.5, BLOCK, 1);
    let (mut left, mut right) = (source.clone(), source.clone());
    {
        let _block = meloet_engine::rt::enter();
        let ctx = EffectContext { tempo_bpm: TEMPO };
        for round in 0..600_usize {
            let value = [0.0, 100.0, 37.0, -20.0, 500.0, f32::NAN][round % 6];
            fx.set_param((round % 3) as u32, value);
            fx.set_param(BRIGHTNESS, [-6.0, 6.0, 0.0, 2.5][round / 7 % 4]);
            left.copy_from_slice(&source);
            right.copy_from_slice(&source);
            if round == 200 {
                left[5] = f32::NAN;
            }
            if round == 300 {
                fx.reset();
            }
            let frames = [BLOCK, 1, 64, 200][round % 4];
            fx.process(&mut left[..frames], &mut right[..frames], &ctx);
            assert!(left.iter().chain(&right).all(|x| x.is_finite()));
        }
    }
    assert_eq!(common::audio_block_counts(), (0, 0));

    // Through the engine: a mono input monitored on track 1.
    let mut parts = Engine::new(EngineConfig::default());
    let InputEnds {
        mut tap,
        monitor,
        record: _,
        meters,
    } = input_ends(1, 48_000);
    let feed = InputFeed::new(monitor, meters);
    assert!(parts.handle.set_input(Some(feed)).is_ok());
    let voice = |on: bool| EngineCommand::SetVoice {
        track: 1,
        voice: Some(Voice {
            left: 0,
            right: 0,
            on,
        }),
    };
    assert!(parts.handle.send(voice(true)).is_ok());
    let mut fx = Box::new(MonitorFx::new());
    fx.set_param(REVERB, 50.0);
    assert!(parts.handle.set_voice_effects(1, Some(fx)).is_ok());
    let data = noise(0.3, 8_192, 4);
    let sizes = [256usize, 0, 1024, 37, 512, 1, 300];
    let mut out = vec![0.0f32; BLOCK * 2];
    for round in 0..1_500_u64 {
        tap.block(&data[..sizes[round as usize % sizes.len()]], 0, 0);
        let t_us = 1_000_000 + round * 5_333;
        let timing = BlockTiming {
            callback_us: t_us,
            playback_us: t_us + 5_000,
        };
        parts.engine.process(&mut out, timing);
        let command = match round {
            300 => Some(voice(false)),
            500 => Some(voice(true)),
            r if r % 40 == 0 => Some(EngineCommand::SetVoiceEffectParam {
                track: 1,
                index: (r / 40 % 2) as u32,
                value: (r % 7) as f32 * 10.0 - 30.0,
            }),
            1_210 => Some(EngineCommand::ClearTrack { track: 1 }),
            _ => None,
        };
        if let Some(command) = command {
            assert!(parts.handle.send(command).is_ok());
        }
    }
    assert_eq!(common::audio_block_counts(), (0, 0));
    assert!(
        parts.handle.take_retired_effect().is_some(),
        "the seat gave it back"
    );
}
