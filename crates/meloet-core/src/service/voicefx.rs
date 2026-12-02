//! What the voice of a vocal track goes through before it is heard (「効果 ▾」).
//! The effects are made here, off the audio thread, the first time the track's values are not
//! both off, and stay on its seat after that (at 0 % and 0.0 dB they leave the voice as it
//! is); their values follow `VoiceSpec::fx`.

use meloet_engine::EngineCommand;
use meloet_model::MonitorFx;
use meloet_sound::effects::monitor::{self, BRIGHTNESS, REVERB};

use super::Audio;

impl Audio {
    /// The voice of the seat goes through `fx` (`None`: the seat has no voice any more).
    pub(super) fn voice_fx(&mut self, seat: usize, fx: Option<MonitorFx>) {
        let made = self.voice_fx.contains(&seat);
        let Some(fx) = fx else {
            if made {
                self.voice_fx.retain(|s| *s != seat);
                self.push(EngineCommand::SetVoiceEffects {
                    track: seat,
                    effects: None,
                });
            }
            return;
        };
        if !made {
            if fx.is_off() {
                return;
            }
            // Made at nothing: the values below then come in over 20 ms.
            let effects = Box::new(monitor::MonitorFx::new());
            if let Err(command) = self.handle.set_voice_effects(seat, Some(effects)) {
                self.push(command);
            }
            self.voice_fx.push(seat);
        }
        let values = [
            (REVERB, f32::from(fx.reverb_percent())),
            (BRIGHTNESS, fx.brightness_db()),
        ];
        for (index, value) in values {
            self.push(EngineCommand::SetVoiceEffectParam {
                track: seat,
                index,
                value,
            });
        }
    }

    /// An engine made anew has nothing on its voices.
    pub(super) fn voice_fx_anew(&mut self) {
        self.voice_fx.clear();
        for (seat, voice) in self.voices.clone() {
            self.voice_fx(seat, Some(voice.fx));
        }
    }
}

#[cfg(test)]
mod tests {
    use meloet_engine::{
        BlockTiming, Engine, EngineConfig, InputEnds, InputFeed, InputTap, input_ends,
    };
    use meloet_model::{MonitorFx, VocalInput};

    use super::super::{Audio, Library, MAX_TRACKS, Sf2Store};
    use crate::feed::{EngineOp, VoiceSpec};

    const BLOCK: usize = 256;

    /// The real engine with no stream, a mono input, and the voice of seat 1 monitored.
    fn rig() -> (Audio, InputTap) {
        let parts = Engine::new(EngineConfig {
            max_tracks: MAX_TRACKS,
            ..EngineConfig::default()
        });
        let mut audio = Audio::new(
            parts.engine,
            parts.handle,
            false,
            Library::open(Vec::new(), Box::new(|_, _| {})),
            Sf2Store::open(None, Box::new(|_| {})),
            Vec::new(),
            (BLOCK as u32, 48_000),
        );
        let InputEnds {
            tap,
            monitor,
            record: _,
            meters,
        } = input_ends(1, 48_000);
        assert!(
            (audio.handle)
                .set_input(Some(InputFeed::new(monitor, meters)))
                .is_ok()
        );
        (audio, tap)
    }

    fn voice(audio: &mut Audio, fx: Option<MonitorFx>) {
        let voice = fx.map(|fx| VoiceSpec {
            input: VocalInput::Mono1,
            on: true,
            fx,
        });
        audio.op(EngineOp::Voice { seat: 1, voice });
    }

    /// A short burst sung, then silence: how loud the output is 0.1 to 0.3 s after it.
    fn tail(audio: &mut Audio, tap: &mut InputTap) -> f32 {
        let burst: Vec<f32> = (0..BLOCK * 8)
            .map(|i| ((i * 7919) % 200) as f32 / 400.0 - 0.25)
            .collect();
        let silence = [0.0f32; BLOCK];
        let mut out = [0.0f32; BLOCK * 2];
        let mut level = 0.0f32;
        for round in 0..60 {
            let input = burst.chunks(BLOCK).nth(round).unwrap_or(&silence);
            tap.block(input, 0, 0);
            let engine = audio.engine.as_mut().expect("no stream has it");
            engine.process(&mut out, BlockTiming::default());
            if (13..32).contains(&round) {
                level = out.iter().fold(level, |m, x| m.max(x.abs()));
            }
        }
        level
    }

    #[test]
    fn the_effects_are_made_when_first_on_kept_after_and_let_go_with_the_voice() {
        let (mut audio, mut tap) = rig();
        voice(&mut audio, Some(MonitorFx::default()));
        assert!(audio.voice_fx.is_empty(), "nothing made for nothing");
        assert_eq!(tail(&mut audio, &mut tap), 0.0);

        voice(&mut audio, Some(MonitorFx::new(60.0, 2.0)));
        assert_eq!(audio.voice_fx, [1]);
        let rings = tail(&mut audio, &mut tap);
        assert!(rings > 0.01, "the room rings on: {rings}");

        // Off again: kept on the seat, and the voice sounds as it came.
        voice(&mut audio, Some(MonitorFx::default()));
        assert_eq!(audio.voice_fx, [1]);
        assert_eq!(tail(&mut audio, &mut tap), 0.0);

        // An engine made anew gets them again; a seat let go of has none.
        voice(&mut audio, Some(MonitorFx::new(30.0, 0.0)));
        audio.voice_fx_anew();
        assert_eq!(audio.voice_fx, [1]);
        audio.op(EngineOp::ClearSeat { seat: 1 });
        assert!(audio.voice_fx.is_empty());
        voice(&mut audio, Some(MonitorFx::new(30.0, 0.0)));
        assert_eq!(audio.voice_fx, [1]);
        voice(&mut audio, None);
        assert!(audio.voice_fx.is_empty());
    }
}
