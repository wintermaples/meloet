//! The loudness of two whole mixes matched (user): while a mix is heard
//! in place of the song's (`MixListenView`), the song is rendered over one stretch twice, once
//! with its own mix and once with the mix heard, faster than it plays and with no sound, and the
//! integrated loudness of both (BS.1770, gated) is measured at the master. With 「音量をそろえる」
//! the louder of the two is brought down by the difference, by a listen-only gain after the
//! master's inserts (never anything brought up, at most `COMPARE_MATCH_MOST_DB`). Nothing of it
//! is a step or is saved; leaving the mix puts the sound back as it was.

use serde::{Deserialize, Serialize};

use crate::BarSpan;

/// `MixMatchOver::Here` is this many bars long.
pub const MIX_MATCH_HERE_BARS: u32 = 8;

/// Where the two mixes are measured.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum MixMatchOver {
    /// The song's loop range (whether the loop is on or not).
    Loop,
    /// `MIX_MATCH_HERE_BARS` bars from the head of the bar the play line was in when this
    /// was chosen.
    Here,
    /// The box of the section lane its marker (`SectionBoxView::marker`) starts.
    Section { marker: u32 },
    /// 「曲ぜんぶ」: from the start to where the last clip ends.
    Song,
}

/// How far the measuring is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum MixLevelState {
    /// Nothing to measure: the mix is the song's as it is now, or the stretch is not there
    /// (no loop range, nothing in the song, the section gone).
    Idle,
    /// The two mixes are being rendered, one after the other; `percent` of both together.
    /// `MixLevelView::louder_db` is the number from before, when there is one.
    Measuring { percent: u8 },
    /// `MixLevelView::louder_db` is the song as it is now over the stretch.
    Measured,
    /// One of the two (or both) had no sound over the gates of BS.1770 in the stretch: nothing
    /// is brought down.
    Silent,
    /// The stretch could not be rendered (a plugin stopped, the disk): nothing is brought down.
    Failed,
}

/// The loudness of the mix heard against the song's own (`MixListenView::level`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct MixLevelView {
    /// 「音量をそろえる」: the louder of the two is brought down to the other's loudness. On at
    /// first.
    pub matched: bool,
    pub over: MixMatchOver,
    /// The stretch as bar lines (from 1); `None`: not there.
    pub bars: Option<BarSpan>,
    /// How many dB louder the mix heard (「この時」) is than the song's own (「今」), integrated
    /// loudness over the stretch, to 0.1 dB; below 0: quieter. `None` until measured.
    pub louder_db: Option<f32>,
    pub state: MixLevelState,
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::{Command, MixFrom, MixListenView, MixerCommand};

    fn both_ways<T>(v: T, json: serde_json::Value)
    where
        T: serde::Serialize + serde::de::DeserializeOwned + PartialEq + std::fmt::Debug,
    {
        assert_eq!(serde_json::to_value(&v).unwrap(), json);
        assert_eq!(serde_json::from_value::<T>(json).unwrap(), v);
    }

    #[test]
    fn the_commands() {
        both_ways(
            Command::Mixer(MixerCommand::SetListenMixMatch { on: false }),
            json!({"type": "setListenMixMatch", "on": false}),
        );
        for (over, json) in [
            (MixMatchOver::Loop, json!({"kind": "loop"})),
            (MixMatchOver::Here, json!({"kind": "here"})),
            (
                MixMatchOver::Section { marker: 4 },
                json!({"kind": "section", "marker": 4}),
            ),
            (MixMatchOver::Song, json!({"kind": "song"})),
        ] {
            both_ways(
                Command::Mixer(MixerCommand::MeasureListenMix { over }),
                json!({"type": "measureListenMix", "over": json}),
            );
        }
    }

    #[test]
    fn the_view() {
        both_ways(
            MixListenView {
                from: MixFrom::Step { index: 3, step: 9 },
                then: true,
                strips: 2,
                passed: 0,
                lost: 0,
                level: MixLevelView {
                    matched: true,
                    over: MixMatchOver::Loop,
                    bars: Some(BarSpan { from: 5, to: 9 }),
                    louder_db: Some(1.5),
                    state: MixLevelState::Measuring { percent: 40 },
                },
            },
            json!({
                "from": {"kind": "step", "index": 3, "step": 9},
                "then": true, "strips": 2, "passed": 0, "lost": 0,
                "level": {
                    "matched": true, "over": {"kind": "loop"}, "bars": {"from": 5, "to": 9},
                    "louderDb": 1.5, "state": {"kind": "measuring", "percent": 40},
                },
            }),
        );
        for (state, kind) in [
            (MixLevelState::Idle, "idle"),
            (MixLevelState::Measured, "measured"),
            (MixLevelState::Silent, "silent"),
            (MixLevelState::Failed, "failed"),
        ] {
            both_ways(state, json!({ "kind": kind }));
        }
    }
}
