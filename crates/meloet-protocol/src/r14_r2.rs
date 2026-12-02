//! 「ハモリを作る」 (round 14 R2; docs/architecture.md 27-20).
//!
//! From the vocal clip the piano roll shows (round 13 V5), a second voice on a new vocal
//! track right below: the same audio at the same moments, each blob of the voice moved to the
//! note of the chord (round 14 E7) or of the scale a third away, or the whole clip moved by
//! an octave. The rules are `meloet_model::audio::harmony`.

use serde::{Deserialize, Serialize};

/// Which voice `Command::MakeHarmony` makes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum HarmonyKind {
    /// 「3 度上」.
    ThirdAbove,
    /// 「3 度下」.
    ThirdBelow,
    /// 「オクターブ上」.
    OctaveAbove,
    /// 「オクターブ下」.
    OctaveBelow,
}

impl HarmonyKind {
    /// In the order of the list the screen shows.
    pub const ALL: [HarmonyKind; 4] = [
        HarmonyKind::ThirdAbove,
        HarmonyKind::ThirdBelow,
        HarmonyKind::OctaveAbove,
        HarmonyKind::OctaveBelow,
    ];
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::{Command, StepName};

    fn both_ways<T>(v: T, json: serde_json::Value)
    where
        T: Serialize + serde::de::DeserializeOwned + PartialEq + std::fmt::Debug,
    {
        assert_eq!(serde_json::to_value(&v).unwrap(), json);
        assert_eq!(serde_json::from_value::<T>(json).unwrap(), v);
    }

    #[test]
    fn the_command_the_kinds_and_the_step() {
        both_ways(
            Command::MakeHarmony {
                clip: 31,
                take: 40,
                kind: HarmonyKind::ThirdAbove,
            },
            json!({"type": "makeHarmony", "clip": 31, "take": 40, "kind": "thirdAbove"}),
        );
        let names = ["thirdAbove", "thirdBelow", "octaveAbove", "octaveBelow"];
        for (kind, name) in HarmonyKind::ALL.into_iter().zip(names) {
            both_ways(kind, json!(name));
        }
        both_ways(StepName::MakeHarmony, json!({"kind": "makeHarmony"}));
        assert!(StepName::every_kind().contains(&StepName::MakeHarmony));
    }
}
