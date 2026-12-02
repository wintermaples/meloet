//! Vocal tracks for the AI link: 「声の音 ▾」 presets, the voice
//! of a vocal clip as note blobs and 「音程を直す」, its pitch method, and 「ハモリを作る」.

use std::time::{Duration, Instant};

use meloet_core::ai::{AiAnswer, AiAsk, AiRefusal, AiSong, AiVoice, AiVoiceState};
use meloet_model::voice::VoicePreset;
use meloet_model::{ClipId, TempoMap, Track};
use meloet_protocol::{
    AudioCommand, Command, HarmonyKind, MixerCommand, PitchFix, PitchMethod, VoicePresetId,
};
use rmcp::model::CallToolResult;
use rmcp::{
    ErrorData as McpError, handler::server::wrapper::Parameters, schemars, tool, tool_router,
};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{Tools, closing, done, done_value, failed, refusal_text, track_of};
use crate::song::{self, Place, key_name};
use crate::trackref::{TrackRef, id_text};

/// How long a voice is waited for: a take of three minutes is found in a few seconds.
const VOICE_WAIT: Duration = Duration::from_secs(60);
/// Blobs one get_voice gives at most.
const MAX_BLOBS: usize = 2000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PresetArg {
    /// 「くっきり」: clear.
    Clear,
    /// 「やさしく」: soft.
    Gentle,
    /// 「ラジオ」: a narrow, radio-like voice.
    Radio,
    /// 「広いホール」: a wide hall.
    Hall,
    /// 「ラップ」: for rap.
    Rap,
}

fn preset_name(p: VoicePreset) -> &'static str {
    match p {
        VoicePreset::Clear => "clear",
        VoicePreset::Gentle => "gentle",
        VoicePreset::Radio => "radio",
        VoicePreset::Hall => "hall",
        VoicePreset::Rap => "rap",
    }
}

fn preset_ids(p: PresetArg) -> (VoicePreset, VoicePresetId) {
    match p {
        PresetArg::Clear => (VoicePreset::Clear, VoicePresetId::Clear),
        PresetArg::Gentle => (VoicePreset::Gentle, VoicePresetId::Gentle),
        PresetArg::Radio => (VoicePreset::Radio, VoicePresetId::Radio),
        PresetArg::Hall => (VoicePreset::Hall, VoicePresetId::Hall),
        PresetArg::Rap => (VoicePreset::Rap, VoicePresetId::Rap),
    }
}

/// A vocal track's preset in its entry of get_mixer.
pub(super) fn add_track_voice(t: &Track, v: &mut Value) {
    if !t.kind.is_vocal() {
        return;
    }
    v["voice_preset"] = match t.voice {
        Some(c) => json!({ "preset": preset_name(c.preset), "strength": c.strength }),
        None => Value::Null,
    };
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
pub struct VoicePresetArgs {
    /// A vocal track (number or id).
    pub track: TrackRef,
    /// The preset, or null for none (the preset's effects go).
    pub preset: Option<PresetArg>,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
pub struct VoiceStrengthArgs {
    /// A vocal track with a preset.
    pub track: TrackRef,
    /// How much the preset does, 0 to 100 percent.
    #[schemars(range(min = 0, max = 100))]
    pub percent: u8,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
pub struct VoiceArgs {
    /// A vocal clip's id (song_overview `clips`, kind "audio").
    pub clip: u32,
    /// Only blobs that start from here on.
    #[serde(default)]
    pub from: Option<Place>,
    /// Only blobs that start before here.
    #[serde(default)]
    pub to: Option<Place>,
}

/// What 「音程を直す」 does to the blobs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, schemars::JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum FixArg {
    /// Adds `cents` to each blob's move (each move stays within ±1200 cents).
    Move {
        #[schemars(range(min = -2400, max = 2400))]
        cents: i32,
    },
    /// Puts each blob, as it sounds, on the nearest key, then moves it by `semitones`.
    ToKey {
        #[schemars(range(min = -24, max = 24))]
        semitones: i32,
    },
    /// Flattens the wobble inside each blob, 0 to 100 percent.
    Flatten {
        #[schemars(range(min = 0, max = 100))]
        percent: u8,
    },
    /// Brings each blob to the nearest note of the song's scale (song_overview `scale`).
    ToScale,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
pub struct FixPitchArgs {
    pub clip: u32,
    /// The take get_voice gave; when the clip shows another take now, nothing is done.
    #[serde(default)]
    pub take: Option<u32>,
    /// The blobs by their `from` from get_voice. Or give `from_place` and `to_place`, or
    /// neither for every blob of the clip.
    #[serde(default)]
    #[schemars(length(min = 1, max = 2000))]
    pub blobs: Option<Vec<u64>>,
    /// The blobs that start from here on…
    #[serde(default)]
    pub from_place: Option<Place>,
    /// …and before here.
    #[serde(default)]
    pub to_place: Option<Place>,
    pub change: FixArg,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum MethodArg {
    /// 「声向き（PSOLA）」: keeps the voice's character.
    Psola,
    /// 「なめらか（Stretch）」: smooth.
    Stretch,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
pub struct PitchMethodArgs {
    pub clip: u32,
    pub method: MethodArg,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum HarmonyArg {
    /// A third above, in the chord or the scale.
    ThirdAbove,
    ThirdBelow,
    OctaveAbove,
    OctaveBelow,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
pub struct HarmonyArgs {
    pub clip: u32,
    pub kind: HarmonyArg,
}

fn method_name(m: PitchMethod) -> &'static str {
    match m {
        PitchMethod::Psola => "psola",
        PitchMethod::Stretch => "stretch",
    }
}

fn round2(x: f64) -> f64 {
    (x * 100.0).round() / 100.0
}

/// A tick of the song with a fraction, as a place (before the song's start: its start).
fn place_at(map: &TempoMap, tick: f64) -> Value {
    song::place(
        map,
        if tick.is_finite() {
            tick.max(0.0).round() as u64
        } else {
            0
        },
    )
}

fn voice_value(read: &AiSong, v: &AiVoice, from: f64, to: f64) -> Value {
    let doc = &read.song.doc;
    let map = TempoMap::new(&doc.timeline);
    let clip_move = f64::from(v.semitones) + f64::from(v.cents) / 100.0;
    let blobs: Vec<Value> = (v.blobs.iter())
        .filter(|b| b.start >= from && b.start < to)
        .take(MAX_BLOBS)
        .map(|b| {
            let sung = (!b.note.is_nan()).then(|| f64::from(b.note));
            let heard = sung.map(|n| n + clip_move + f64::from(b.cents) / 100.0);
            let name = |n: f64| key_name(n.round().clamp(0.0, 127.0) as u8);
            json!({
                "from": b.from,
                "start": place_at(&map, b.start),
                "end": place_at(&map, b.end),
                "sung_note": sung.map(round2),
                "sung_name": sung.map(name),
                "moved_cents": b.cents,
                "flatten_percent": b.flatten,
                "heard_note": heard.map(round2),
                "heard_name": heard.map(name),
                "heard_cents_off_key": heard.map(|n| ((n - n.round()) * 100.0).round()),
            })
        })
        .collect();
    let track = (doc.tracks.iter().enumerate())
        .find(|(_, t)| t.clips.iter().any(|c| c.id == ClipId(v.clip)));
    json!({
        "clip": v.clip,
        "take": v.take,
        "track": track.map(|(i, _)| i + 1),
        "track_id": track.map(|(_, t)| id_text(t.id)),
        "method": method_name(v.method),
        "psola_usable": v.psola,
        "clip_semitones": v.semitones,
        "clip_cents": v.cents,
        "total": v.blobs.len(),
        "count": blobs.len(),
        "blobs": blobs,
        "how_to_read": "sung_note is the MIDI note as sung (60 is C4, with its fraction); \
            moved_cents is the fix on the blob; heard_note adds the fix and the clip's own \
            semitones and cents. A blob with no pitch (breath, noise) has null notes.",
    })
}

impl Tools {
    /// The voice of the clip, waited for while meloet looks for it. `Ok(None)`: inside a
    /// batch, where nothing may be waited for (a voice is not asked for then).
    async fn voice(&self, clip: u32) -> Result<Option<AiVoice>, CallToolResult> {
        let until = Instant::now() + VOICE_WAIT;
        loop {
            match self.answer(AiAsk::Voice { clip }).await? {
                AiAnswer::Voice(v) => match v.state {
                    AiVoiceState::Ready => return Ok(Some(*v)),
                    AiVoiceState::Unreadable => {
                        return Err(failed(format!(
                            "the audio of clip {clip} is missing or does not read, so its voice \
                             cannot be found"
                        )));
                    }
                    AiVoiceState::Listening if Instant::now() < until => {}
                    AiVoiceState::Listening => {
                        return Err(failed(format!(
                            "meloet is still listening to the voice of clip {clip}; call again \
                             in a moment"
                        )));
                    }
                },
                AiAnswer::Refused(AiRefusal::NotInBatch) => return Ok(None),
                AiAnswer::Refused(r) => return Err(failed(refusal_text(&r))),
                _ => return Err(closing()),
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }

    /// The clip's shown take, inside a batch where the voice is not read.
    async fn shown_take(&self, clip: u32) -> Result<u32, CallToolResult> {
        let read = self.read().await?;
        let found = read.song.doc.clip(ClipId(clip));
        let Some((_, c)) = found else {
            return Err(failed(refusal_text(&AiRefusal::NoSuchClip(clip))));
        };
        (c.active_audio().map(|t| t.take.id.0))
            .ok_or_else(|| failed("that is a keys clip; only a vocal clip has a voice"))
    }
}

#[tool_router(router = vocal_router, vis = "pub(super)")]
impl Tools {
    /// Chooses a vocal track's voice preset (「声の音」), or none, as one undo step: its chain
    /// of built-in effects goes into the first insert slots, before the track's own effects.
    /// get_mixer shows `voice_preset`.
    #[tool(annotations(
        title = "Set voice preset",
        read_only_hint = false,
        destructive_hint = false,
        idempotent_hint = true,
        open_world_hint = false
    ))]
    async fn set_voice_preset(
        &self,
        Parameters(a): Parameters<VoicePresetArgs>,
    ) -> Result<CallToolResult, McpError> {
        check!(self.allowed());
        let read = check!(self.read().await);
        let t = check!(track_of(&read, a.track));
        if !t.kind.is_vocal() {
            return Ok(failed("only a vocal track has a voice preset"));
        }
        let (model, preset) = match a.preset.map(preset_ids) {
            Some((m, p)) => (Some(m), Some(p)),
            None => (None, None),
        };
        if t.voice.map(|c| c.preset) == model {
            return Ok(self.no_change().await);
        }
        let command = Command::Mixer(MixerCommand::SetVoicePreset {
            track: t.id.0,
            preset,
        });
        Ok(self.screen(command).await)
    }

    /// Sets how much a vocal track's voice preset does (「強さ」, 0 to 100 percent), as one
    /// undo step. Parameters changed by hand, or moved by a lane, stay.
    #[tool(annotations(
        title = "Set voice strength",
        read_only_hint = false,
        destructive_hint = false,
        idempotent_hint = true,
        open_world_hint = false
    ))]
    async fn set_voice_strength(
        &self,
        Parameters(a): Parameters<VoiceStrengthArgs>,
    ) -> Result<CallToolResult, McpError> {
        check!(self.allowed());
        if a.percent > meloet_protocol::VOICE_STRENGTH_MAX {
            return Ok(failed("the strength is 0 to 100"));
        }
        let read = check!(self.read().await);
        let t = check!(track_of(&read, a.track));
        let Some(choice) = t.voice.filter(|_| t.kind.is_vocal()) else {
            return Ok(failed(
                "the track has no voice preset; choose one with set_voice_preset first",
            ));
        };
        if choice.strength == a.percent {
            return Ok(self.no_change().await);
        }
        let command = Command::Mixer(MixerCommand::SetVoiceStrength {
            track: t.id.0,
            strength: a.percent,
            commit: true,
        });
        Ok(self.screen(command).await)
    }

    /// The voice of a vocal clip's shown take as note blobs, as the piano roll shows it for
    /// 「音程を直す」: each blob's `from` (its name for fix_pitch), places, the note sung and as
    /// heard. meloet may first listen for a few seconds.
    #[tool(annotations(title = "Get voice", read_only_hint = true, open_world_hint = false))]
    async fn get_voice(
        &self,
        Parameters(a): Parameters<VoiceArgs>,
    ) -> Result<CallToolResult, McpError> {
        check!(self.allowed());
        let read = check!(self.read().await);
        let map = TempoMap::new(&read.song.doc.timeline);
        let from = match &a.from {
            Some(p) => check!(p.tick(&map).map_err(failed)) as f64,
            None => f64::NEG_INFINITY,
        };
        let to = match &a.to {
            Some(p) => check!(p.tick(&map).map_err(failed)) as f64,
            None => f64::INFINITY,
        };
        let Some(voice) = check!(self.voice(a.clip).await) else {
            return Ok(failed("get_voice cannot be in a batch"));
        };
        let read = check!(self.read().await);
        let value = voice_value(&read, &voice, from, to);
        Ok(done(
            format!(
                "Clip {} shows take {} with {} blob(s).\n{value}",
                voice.clip,
                voice.take,
                voice.blobs.len()
            ),
            value,
        ))
    }

    /// 「音程を直す」 on blobs of a vocal clip (by `from` from get_voice, by place, or all), as
    /// one undo step: move by cents, put on keys, flatten the wobble, or bring to the scale.
    /// The clip then shows a new take over the same audio. Answers the blobs changed.
    #[tool(annotations(
        title = "Fix pitch",
        read_only_hint = false,
        destructive_hint = false,
        idempotent_hint = false,
        open_world_hint = false
    ))]
    async fn fix_pitch(
        &self,
        Parameters(a): Parameters<FixPitchArgs>,
    ) -> Result<CallToolResult, McpError> {
        check!(self.allowed());
        let read = check!(self.read().await);
        let map = TempoMap::new(&read.song.doc.timeline);
        let range = match (&a.from_place, &a.to_place) {
            (None, None) => None,
            (Some(f), Some(t)) => Some((
                check!(f.tick(&map).map_err(failed)) as f64,
                check!(t.tick(&map).map_err(failed)) as f64,
            )),
            _ => return Ok(failed("give `from_place` and `to_place` together")),
        };
        if a.blobs.is_some() && range.is_some() {
            return Ok(failed("give `blobs` or a range, not both"));
        }
        let change = match a.change {
            FixArg::Move { cents } => PitchFix::Move { cents },
            FixArg::ToKey { semitones } => PitchFix::ToKey { semitones },
            FixArg::Flatten { percent } => PitchFix::Flatten {
                percent: percent.min(100),
            },
            FixArg::ToScale => PitchFix::ToScale,
        };
        let voice = check!(self.voice(a.clip).await);
        let take = match &voice {
            Some(v) => v.take,
            None => check!(self.shown_take(a.clip).await),
        };
        if let Some(asked) = a.take.filter(|&t| t != take) {
            return Ok(failed(format!(
                "clip {} shows take {take} now, not {asked} (the song changed since it was \
                 read); nothing was done. Call get_voice again",
                a.clip
            )));
        }
        let blobs: Vec<u64> = match (&voice, a.blobs, range) {
            (_, Some(blobs), _) if blobs.is_empty() => {
                return Ok(failed("give 1 or more blobs"));
            }
            (Some(v), Some(blobs), _) => {
                if let Some(gone) = blobs
                    .iter()
                    .find(|f| !v.blobs.iter().any(|b| b.from == **f))
                {
                    return Ok(failed(format!(
                        "clip {} has no blob from {gone}; call get_voice",
                        a.clip
                    )));
                }
                blobs
            }
            (None, Some(blobs), _) => blobs,
            (Some(v), None, Some((from, to))) => (v.blobs.iter())
                .filter(|b| b.start >= from && b.start < to)
                .map(|b| b.from)
                .collect(),
            (Some(v), None, None) => v.blobs.iter().map(|b| b.from).collect(),
            (None, None, _) => {
                return Ok(failed(
                    "inside a batch give the blobs by `from`: get_voice them before the batch",
                ));
            }
        };
        if blobs.is_empty() {
            return Ok(failed("no blob of the clip starts in that range"));
        }
        let command = Command::Audio(AudioCommand::FixPitch {
            clip: a.clip,
            take,
            blobs: blobs.clone(),
            change,
        });
        let d = check!(self.ask_screen(command).await);
        let mut value = done_value(&d);
        if voice.is_some()
            && let Ok(Some(now)) = self.voice(a.clip).await
        {
            let read = check!(self.read().await);
            let mut shown = voice_value(&read, &now, f64::NEG_INFINITY, f64::INFINITY);
            if let Some(list) = shown["blobs"].as_array_mut() {
                list.retain(|b| b["from"].as_u64().is_some_and(|f| blobs.contains(&f)));
            }
            value["take"] = json!(now.take);
            value["blobs"] = shown["blobs"].take();
        }
        Ok(done(
            format!("Done: fix the pitch of {} blob(s).\n{value}", blobs.len()),
            value,
        ))
    }

    /// Chooses how a vocal clip's pitch is moved: "psola" (keeps the voice's character) or
    /// "stretch" (smooth), as one undo step.
    #[tool(annotations(
        title = "Set pitch method",
        read_only_hint = false,
        destructive_hint = false,
        idempotent_hint = true,
        open_world_hint = false
    ))]
    async fn set_pitch_method(
        &self,
        Parameters(a): Parameters<PitchMethodArgs>,
    ) -> Result<CallToolResult, McpError> {
        check!(self.allowed());
        let read = check!(self.read().await);
        let Some((_, c)) = read.song.doc.clip(ClipId(a.clip)) else {
            return Ok(failed(refusal_text(&AiRefusal::NoSuchClip(a.clip))));
        };
        let Some(shape) = c.takes.shape() else {
            return Ok(failed(
                "that is a keys clip; only a vocal clip has a pitch method",
            ));
        };
        let (model, method) = match a.method {
            MethodArg::Psola => (meloet_model::PitchMethod::Psola, PitchMethod::Psola),
            MethodArg::Stretch => (meloet_model::PitchMethod::Stretch, PitchMethod::Stretch),
        };
        if shape.method == model {
            return Ok(self.no_change().await);
        }
        Ok(self
            .screen(Command::Audio(AudioCommand::SetPitchMethod {
                clip: a.clip,
                method,
            }))
            .await)
    }

    /// 「ハモリを作る」: a new vocal track right below the clip's, with the same audio, each
    /// blob moved a third (in the chord, or the song's scale) or an octave away, as one undo
    /// step. Answers the new track.
    #[tool(annotations(
        title = "Make harmony",
        read_only_hint = false,
        destructive_hint = false,
        idempotent_hint = false,
        open_world_hint = false
    ))]
    async fn make_harmony(
        &self,
        Parameters(a): Parameters<HarmonyArgs>,
    ) -> Result<CallToolResult, McpError> {
        check!(self.allowed());
        let voice = check!(self.voice(a.clip).await);
        let take = match &voice {
            Some(v) => v.take,
            None => check!(self.shown_take(a.clip).await),
        };
        let kind = match a.kind {
            HarmonyArg::ThirdAbove => HarmonyKind::ThirdAbove,
            HarmonyArg::ThirdBelow => HarmonyKind::ThirdBelow,
            HarmonyArg::OctaveAbove => HarmonyKind::OctaveAbove,
            HarmonyArg::OctaveBelow => HarmonyKind::OctaveBelow,
        };
        let before = check!(self.read().await);
        let ids: Vec<_> = before.song.doc.tracks.iter().map(|t| t.id).collect();
        let command = Command::Audio(AudioCommand::MakeHarmony {
            clip: a.clip,
            take,
            kind,
        });
        let d = check!(self.ask_screen(command).await);
        let after = check!(self.read().await);
        let mut value = done_value(&d);
        let made = (after.song.doc.tracks.iter().enumerate()).find(|(_, t)| !ids.contains(&t.id));
        value["track"] = json!(made.map(|(i, _)| i + 1));
        value["track_id"] = json!(made.map(|(_, t)| id_text(t.id)));
        value["track_name"] = json!(made.map(|(_, t)| t.name.clone()));
        Ok(done(format!("Done: make a harmony.\n{value}"), value))
    }
}
