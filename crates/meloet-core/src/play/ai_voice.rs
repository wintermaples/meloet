//! What the AI link reads of a vocal clip's voice.

use meloet_model::{ClipId, FileClock, WarpMap};
use meloet_protocol::{AudioClipState, PitchMethod};

use super::Play;
use super::voice::key_of;
use crate::ai::{AiBlob, AiRefusal, AiVoice, AiVoiceState};
use crate::state::Effect;
use crate::voice::VoiceAsk;

fn cannot(why: &str) -> AiRefusal {
    AiRefusal::Cannot(why.to_owned())
}

impl Play {
    /// `AiAsk::Voice`: the voice of the take `clip` shows, asked for when it is neither found
    /// nor being looked for. Another voice being looked for goes first.
    pub(crate) fn ai_voice(
        &mut self,
        clip: u32,
        effects: &mut Vec<Effect>,
    ) -> Result<AiVoice, AiRefusal> {
        let (_, c) = self
            .doc()
            .clip(ClipId(clip))
            .ok_or(AiRefusal::NoSuchClip(clip))?;
        let c = c.clone();
        let (Some(shown), Some(shape)) = (c.active_audio(), c.takes.shape()) else {
            return Err(cannot(
                "that is a keys clip; only a vocal clip (audio) has a voice",
            ));
        };
        let take = &shown.take;
        let key = key_of(take);
        let method = match shape.method {
            meloet_model::PitchMethod::Psola => PitchMethod::Psola,
            meloet_model::PitchMethod::Stretch => PitchMethod::Stretch,
        };
        let mut voice = AiVoice {
            clip,
            take: take.id.0,
            state: AiVoiceState::Listening,
            blobs: Vec::new(),
            semitones: shape.semitones,
            cents: shape.cents,
            method,
            psola: crate::made::voice_usable(&self.doc().timeline, &c),
        };
        if let Some(found) = self.voice.get(&key).cloned() {
            self.voice.touch(&key);
            let map = self.map();
            let warp = WarpMap::new(&take.warp, 1.0);
            let tick = |frame: u64| match FileClock::of_clip(&c) {
                Some(clock) => clock.tick_at(&map, warp.at_of(frame as f64)),
                None => f64::NAN,
            };
            voice.state = AiVoiceState::Ready;
            voice.blobs = (found.shown(&take.fixes).into_iter())
                .map(|b| AiBlob {
                    from: b.from,
                    to: b.to,
                    start: tick(b.from),
                    end: tick(b.to),
                    note: b.note,
                    cents: b.cents,
                    flatten: b.flatten,
                })
                .collect();
            return Ok(voice);
        }
        match self.audio_state(&take.source) {
            AudioClipState::Missing => voice.state = AiVoiceState::Unreadable,
            AudioClipState::Loading => {}
            AudioClipState::Ready if self.voice.failed(&key) => {
                voice.state = AiVoiceState::Unreadable;
            }
            AudioClipState::Ready if self.voice.asked.is_none() => {
                let source_rate = take.source.sample_rate;
                self.voice.asked = Some(key);
                effects.push(Effect::ListenVoice(VoiceAsk {
                    key,
                    source_rate,
                    sample_rate: self.audio_rate().unwrap_or(source_rate),
                }));
            }
            AudioClipState::Ready => {}
        }
        Ok(voice)
    }
}
