//! Timing of a sung line (docs/architecture.md 27-15).
//!
//! In the piano roll of a vocal clip the blobs of the voice also move left
//! and right. There is no second map of time: every move makes warp markers on the take
//! (`AudioClipView::warp`, `crate::warp`), at the edges of blobs, so a blob of the file
//! frames `from..to` is heard from the tick whose `clipFrameAt` is `atOf(from)`. The screen
//! draws a drag with the arithmetic of `meloet_model::blobs_shifted`
//! (`ui/src/components/pianoroll/voiceTime.ts`).

use serde::{Deserialize, Serialize};

use crate::VoiceState;

/// 「主旋律にそろえる」 matches a head to a head of the lead no further away than this, in
/// milliseconds.
pub const ALIGN_REACH_MS: u32 = 150;

/// What of the chosen blobs `AudioCommand::MoveVoiceBlobs` moves.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum BlobPart {
    /// Head and end by the same distance: each blob keeps its length.
    Whole,
    /// Only the heads.
    Head,
    /// Only the ends.
    End,
}

/// `VoiceView::lead`: the track whose voice is the lead for 「主旋律にそろえる」
/// (`AudioCommand::SetVoiceLead`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct VoiceLeadView {
    /// `TrackView::id`.
    pub track: u32,
    /// Of the lead's clips under the shown clip: `ready` when the voice of each is found
    /// (`AudioCommand::AlignVoiceBlobs` works), `unreadable` when one cannot be read or there
    /// is none.
    pub state: VoiceState,
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::{AudioCommand, Command, StepName};

    fn both_ways<T>(v: T, json: serde_json::Value)
    where
        T: Serialize + serde::de::DeserializeOwned + PartialEq + std::fmt::Debug,
    {
        assert_eq!(serde_json::to_value(&v).unwrap(), json);
        assert_eq!(serde_json::from_value::<T>(json).unwrap(), v);
    }

    #[test]
    fn the_commands() {
        both_ways(
            Command::Audio(AudioCommand::MoveVoiceBlobs {
                clip: 31,
                take: 40,
                blobs: vec![4800, 96_000],
                part: BlobPart::Whole,
                anchor: 4800,
                tick: 9600.5,
            }),
            json!({"type": "moveVoiceBlobs", "clip": 31, "take": 40, "blobs": [4800, 96000],
                   "part": "whole", "anchor": 4800, "tick": 9600.5}),
        );
        both_ways(
            Command::Audio(AudioCommand::SnapVoiceBlobs {
                clip: 31,
                take: 40,
                blobs: vec![4800],
                grid: 480,
            }),
            json!({"type": "snapVoiceBlobs", "clip": 31, "take": 40, "blobs": [4800],
                   "grid": 480}),
        );
        both_ways(
            Command::Audio(AudioCommand::AlignVoiceBlobs {
                clip: 31,
                take: 40,
                blobs: vec![4800],
            }),
            json!({"type": "alignVoiceBlobs", "clip": 31, "take": 40, "blobs": [4800]}),
        );
        both_ways(
            Command::Audio(AudioCommand::SetVoiceLead { track: Some(3) }),
            json!({"type": "setVoiceLead", "track": 3}),
        );
        both_ways(
            Command::Audio(AudioCommand::SetVoiceLead { track: None }),
            json!({"type": "setVoiceLead", "track": null}),
        );
        both_ways(BlobPart::Head, json!("head"));
        both_ways(BlobPart::End, json!("end"));
    }

    #[test]
    fn the_view_and_the_steps() {
        both_ways(
            VoiceLeadView {
                track: 3,
                state: VoiceState::Ready,
            },
            json!({"track": 3, "state": "ready"}),
        );
        for (name, kind) in [
            (StepName::MoveVoiceTime, "moveVoiceTime"),
            (StepName::SnapVoice, "snapVoice"),
            (StepName::AlignVoice, "alignVoice"),
        ] {
            both_ways(name.clone(), json!({ "kind": kind }));
            assert!(StepName::every_kind().contains(&name));
        }
    }

    /// The model's dragged blobs over a spread of cases, for the screen's own arithmetic
    /// (`ui/src/components/pianoroll/voiceTime.ts`, `ui/tests/r14.r4.test.ts`), and the
    /// number of `ui/src/bridge/generated/r14r4.ts`.
    #[test]
    fn write_the_voice_time_table_for_the_ui() {
        use meloet_model::{BlobSpan, WarpMarker, blobs_shifted, warp_tidied};
        let m = |src: u64, at: u64| WarpMarker { src, at };
        let pairs =
            |list: &[WarpMarker]| -> Vec<[u64; 2]> { list.iter().map(|w| [w.src, w.at]).collect() };
        let blobs: Vec<BlobSpan> = vec![
            (10_000, 20_000),
            (30_000, 40_000),
            (50_000, 60_000),
            (60_000, 64_000),
            (64_000, 80_000),
            (90_000, 99_000),
        ];
        let lists: Vec<Vec<WarpMarker>> = vec![
            vec![],
            vec![
                m(10_000, 10_000),
                m(30_000, 31_500),
                m(40_000, 41_500),
                m(50_000, 50_000),
            ],
            vec![m(5000, 2000), m(62_000, 70_001), m(95_000, 99_000)],
            vec![m(20_000, 20_000), m(30_000, 23_000), m(40_000, 33_000)],
        ];
        let parts = [
            (meloet_model::BlobPart::Whole, "whole"),
            (meloet_model::BlobPart::Head, "head"),
            (meloet_model::BlobPart::End, "end"),
        ];
        let chosen: Vec<Vec<usize>> = vec![
            vec![0],
            vec![1],
            vec![2],
            vec![3],
            vec![5],
            vec![0, 1],
            vec![1, 3],
            vec![2, 3, 4],
            vec![0, 1, 2, 3, 4, 5],
            vec![],
            vec![6],
        ];
        let mut cases = Vec::new();
        for list in &lists {
            for (part, name) in parts {
                for chosen in &chosen {
                    for d in [
                        0, 1, -1, 701, -1333, 4000, -9000, 25_000, -25_000, 1_000_000,
                    ] {
                        let result = blobs_shifted(list, &blobs, chosen, part, d).map(
                            |(out, went)| json!({"markers": pairs(&warp_tidied(&out)), "went": went}),
                        );
                        cases.push(json!({
                            "markers": pairs(list), "chosen": chosen, "part": name, "d": d,
                            "result": result,
                        }));
                    }
                }
            }
        }
        let dir =
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../ui/tests/fixtures");
        let blobs: Vec<[u64; 2]> = blobs.iter().map(|b| [b.0, b.1]).collect();
        let mut text = serde_json::to_string(&json!({"blobs": blobs, "cases": cases})).unwrap();
        text.push('\n');
        std::fs::write(dir.join("voice-time-table.json"), text).unwrap();

        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../ui/src/bridge/generated");
        std::fs::write(
            dir.join("r14r4.ts"),
            format!(
                "// Written by `cargo test -p meloet-protocol`. Do not edit this file manually.\n\n\
                 /** 「主旋律にそろえる」: how far a head may be from the lead's and still be matched, in ms. */\n\
                 export const ALIGN_REACH_MS = {ALIGN_REACH_MS};\n",
            ),
        )
        .unwrap();
    }
}
