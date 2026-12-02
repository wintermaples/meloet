//! 「作り方」 of the pitch of a vocal clip (user): what makes its
//! 「音程を寄せる」 and 「音程を直す」. The right panel of the piano roll shows it while the roll
//! shows a vocal clip (`VoiceView::method`, `VoiceView::psola`); `AudioCommand::SetPitchMethod`
//! changes it.

use serde::{Deserialize, Serialize};

/// `AudioCommand::SetPitchMethod`, `VoiceView::method`: the clip's choice as the song has it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum PitchMethod {
    /// 「声向き（PSOLA）」, at first: the voice's own engine while `VoiceView::psola`, else the
    /// stretcher.
    #[default]
    Psola,
    /// 「なめらか（Stretch）」: always the stretcher.
    Stretch,
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::{AudioCommand, Command, StepName, VoiceState, VoiceView};

    fn both_ways<T>(v: T, json: serde_json::Value)
    where
        T: Serialize + serde::de::DeserializeOwned + PartialEq + std::fmt::Debug,
    {
        assert_eq!(serde_json::to_value(&v).unwrap(), json);
        assert_eq!(serde_json::from_value::<T>(json).unwrap(), v);
    }

    #[test]
    fn the_command_the_view_and_the_step() {
        both_ways(
            Command::Audio(AudioCommand::SetPitchMethod {
                clip: 7,
                method: PitchMethod::Stretch,
            }),
            json!({"type": "setPitchMethod", "clip": 7, "method": "stretch"}),
        );
        both_ways(PitchMethod::Psola, json!("psola"));
        assert_eq!(PitchMethod::default(), PitchMethod::Psola);
        both_ways(
            VoiceView {
                clip: 7,
                take: 41,
                state: VoiceState::Ready,
                method: PitchMethod::Psola,
                psola: false,
                lead: Some(crate::VoiceLeadView {
                    track: 2,
                    state: VoiceState::Listening,
                }),
            },
            json!({"clip": 7, "take": 41, "state": "ready", "method": "psola", "psola": false,
                   "lead": {"track": 2, "state": "listening"}}),
        );
        both_ways(StepName::SetPitchMethod, json!({"kind": "setPitchMethod"}));
        assert!(StepName::every_kind().contains(&StepName::SetPitchMethod));
    }
}
