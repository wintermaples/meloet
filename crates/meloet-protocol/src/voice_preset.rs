//! 「声の音 ▾」 of a vocal track's strip: a preset puts a chain of built-in effects
//! into the inserts (`meloet_model::voice`), and 「強さ」 scales how much it does
//! (`MixerCommand::SetVoicePreset`, `MixerCommand::SetVoiceStrength`). The screen gets the list as
//! `VOICE_PRESETS` (`ui/src/bridge/generated/voice.ts`) and names a preset `voice.preset.<id>`.

use serde::{Deserialize, Serialize};

/// A preset of 「声の音 ▾」.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum VoicePresetId {
    /// 「くっきり」.
    Clear,
    /// 「やさしく」.
    Gentle,
    /// 「ラジオ」.
    Radio,
    /// 「広いホール」.
    Hall,
    /// 「ラップ」.
    Rap,
}

impl VoicePresetId {
    /// In the order of the menu, after 「なし」.
    pub const ALL: [VoicePresetId; 5] = [
        VoicePresetId::Clear,
        VoicePresetId::Gentle,
        VoicePresetId::Radio,
        VoicePresetId::Hall,
        VoicePresetId::Rap,
    ];
}

/// 「強さ」 when a preset is chosen while none was (`Home` on the bar).
pub const VOICE_STRENGTH_DEFAULT: u8 = 60;
/// 「強さ」 is 0..=this, in percent.
pub const VOICE_STRENGTH_MAX: u8 = 100;

/// `TrackView::voice` of a vocal track.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct VoicePresetView {
    /// `None` is 「なし」: the button reads 「声の音 ▾」 and 「強さ」 is not shown.
    pub preset: Option<VoicePresetId>,
    /// 「強さ」 in percent, 0..=`VOICE_STRENGTH_MAX`; a drag (`commit: false`) is not in here.
    /// `VOICE_STRENGTH_DEFAULT` while none is chosen.
    pub strength: u8,
    /// A parameter of one of the preset's inserts was changed by hand, or one of them was
    /// taken out or replaced: 「くっきり（変えてあります）」. Their order and 「とばす」 do not
    /// count.
    pub changed: bool,
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;
    use crate::{Command, MixerCommand, StatusMessage, StepName, StepWhat, TrackRef};

    fn both_ways<T>(v: T, json: Value)
    where
        T: Serialize + serde::de::DeserializeOwned + PartialEq + std::fmt::Debug,
    {
        assert_eq!(serde_json::to_value(&v).unwrap(), json);
        assert_eq!(serde_json::from_value::<T>(json).unwrap(), v);
    }

    #[test]
    fn the_shapes_of_voice_presets() {
        both_ways(
            Command::Mixer(MixerCommand::SetVoicePreset {
                track: 6,
                preset: Some(VoicePresetId::Hall),
            }),
            json!({"type": "setVoicePreset", "track": 6, "preset": "hall"}),
        );
        both_ways(
            Command::Mixer(MixerCommand::SetVoicePreset {
                track: 6,
                preset: None,
            }),
            json!({"type": "setVoicePreset", "track": 6, "preset": null}),
        );
        both_ways(
            Command::Mixer(MixerCommand::SetVoiceStrength {
                track: 6,
                strength: 80,
                commit: false,
            }),
            json!({"type": "setVoiceStrength", "track": 6, "strength": 80, "commit": false}),
        );
        both_ways(
            VoicePresetView {
                preset: Some(VoicePresetId::Clear),
                strength: 60,
                changed: true,
            },
            json!({"preset": "clear", "strength": 60, "changed": true}),
        );
        both_ways(
            StatusMessage::VoiceNoRoom { free: 1 },
            json!({"id": "voiceNoRoom", "free": 1}),
        );
        let track = TrackRef {
            number: 6,
            name: "歌".into(),
        };
        both_ways(
            StepWhat::Voice {
                track: track.clone(),
                preset: Some(VoicePresetId::Rap),
            },
            json!({"kind": "voice", "track": {"number": 6, "name": "歌"}, "preset": "rap"}),
        );
        both_ways(
            StepWhat::VoiceStrength {
                track,
                from: 60,
                to: 85,
            },
            json!({"kind": "voiceStrength", "track": {"number": 6, "name": "歌"}, "from": 60, "to": 85}),
        );
        assert!(StepName::every_kind().contains(&StepName::SetVoicePreset));
        assert!(StepName::every_kind().contains(&StepName::SetVoiceStrength));
    }

    /// The model's list and numbers are the protocol's.
    #[test]
    fn the_model_agrees() {
        use meloet_model::voice;
        let names: Vec<Value> = VoicePresetId::ALL
            .iter()
            .map(|p| serde_json::to_value(p).unwrap())
            .collect();
        let model: Vec<Value> = (voice::VoicePreset::ALL.iter())
            .map(|p| json!(p.name()))
            .collect();
        assert_eq!(names, model);
        assert_eq!(VOICE_STRENGTH_DEFAULT, voice::STRENGTH_DEFAULT);
        assert_eq!(VOICE_STRENGTH_MAX, voice::STRENGTH_MAX);
    }

    /// Writes `ui/src/bridge/generated/voice.ts`: the presets in the order of the menu, each
    /// with the effects of its chain (for the fake), and the numbers of 「強さ」.
    #[test]
    fn export_voice_presets() {
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../ui/src/bridge/generated");
        std::fs::create_dir_all(&dir).unwrap();
        let presets: Vec<Value> = (meloet_model::voice::VoicePreset::ALL.iter())
            .map(|p| {
                let effects: Vec<&str> = p.chain().iter().map(|l| l.kind.name()).collect();
                json!({"id": p.name(), "effects": effects})
            })
            .collect();
        std::fs::write(
            dir.join("voice.ts"),
            format!(
                "// Written by `cargo test -p meloet-protocol`. Do not edit this file manually.\n\
                 import type {{ EffectKind }} from \"./EffectKind\";\n\
                 import type {{ VoicePresetId }} from \"./VoicePresetId\";\n\n\
                 /** 「声の音 ▾」 after 「なし」, in the order of the menu, with the effects each puts into the inserts, first first. Its name is `voice.preset.<id>`. */\n\
                 export const VOICE_PRESETS: readonly {{ readonly id: VoicePresetId; readonly effects: readonly EffectKind[] }}[] = {};\n\n\
                 /** 「強さ」 at first, and its top, in percent. */\n\
                 export const VOICE_STRENGTH_DEFAULT = {VOICE_STRENGTH_DEFAULT};\n\
                 export const VOICE_STRENGTH_MAX = {VOICE_STRENGTH_MAX};\n",
                serde_json::to_string_pretty(&presets).unwrap()
            ),
        )
        .unwrap();
    }
}
