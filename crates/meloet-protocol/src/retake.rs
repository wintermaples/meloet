//! The guide line for singing and 「歌い直しリスト」 (docs/architecture.md 27-21;
//! `WorkspaceView::sing_guide`, `WorkspaceView::retake`, `AudioCommand::SetSingGuide`,
//! `OpenRetakeList`, `CloseRetakeList`, `RetakeLine`).
//!
//! 「お手本」 is a keys track whose notes are the melody to sing. While the piano roll shows a
//! vocal clip its notes are drawn faintly behind the voice, and while the song plays or
//! records the pitch of what comes in is drawn over them (`MicMeter::pitch_ago_ms` places
//! it). The list measures what a vocal track sings, lyric line by lyric line, against it:
//! notes sung off, entries sung late, clipped places (the rules are
//! `meloet_model::retake`). Nothing here is a step or part of the song.

use serde::{Deserialize, Serialize};

/// A guide note this many cents or more off is listed.
pub const RETAKE_OFF_CENTS: i32 = 35;
/// An entry this many ms or more late is listed.
pub const RETAKE_LATE_MS: u32 = 60;

/// 「お手本」 (`AudioCommand::SetSingGuide`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum GuideChoice {
    /// 「自動」 (at first): of the keys tracks that are neither drums nor bass, the melody
    /// (notes mostly one at a time) whose notes are highest.
    Auto,
    /// 「なし」.
    Off,
    /// A keys track, by `TrackView::id`.
    Track { track: u32 },
}

/// `WorkspaceView::sing_guide`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct SingGuideView {
    pub choice: GuideChoice,
    /// The keys track the guide is now: the one chosen, or the one 「自動」 picks. `None`:
    /// no guide (then the list finds only clipped places).
    pub track: Option<u32>,
}

impl Default for SingGuideView {
    fn default() -> SingGuideView {
        SingGuideView {
            choice: GuideChoice::Auto,
            track: None,
        }
    }
}

/// How far the list is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum RetakeState {
    /// The voice of a clip of the track is still looked for: `rows` waits.
    Listening,
    Ready,
    /// The song has no lyric lines.
    NoLyrics,
    /// The track sings over no lyric line (no clip there).
    NothingSung,
}

/// The note sung furthest off in a line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct RetakeOff {
    /// Where the guide note starts.
    pub tick: u64,
    /// The guide note's key.
    pub key: u8,
    /// How far the voice was; below 0 when lower.
    pub cents: i32,
}

/// The latest entry of a line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct RetakeLate {
    pub tick: u64,
    pub key: u8,
    pub ms: u32,
}

/// A line of the list: a lyric line where something was found.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct RetakeRow {
    /// `LyricView::id`: `AudioCommand::RetakeLine` names the line by it.
    pub line: u32,
    /// The line's ticks (to the next line; the last one four bars).
    pub start: u64,
    pub end: u64,
    /// The bar the line starts in, from 1.
    pub bar: u64,
    pub text: String,
    /// The guide note sung furthest off, and how many more are off.
    pub off: Option<RetakeOff>,
    pub off_more: u32,
    /// The latest entry, and how many more are late.
    pub late: Option<RetakeLate>,
    pub late_more: u32,
    /// How many clipped places.
    pub clipped: u32,
}

/// `WorkspaceView::retake`: 「歌い直しリスト」 while it is open.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct RetakeView {
    /// `TrackView::id` of the vocal track it is about.
    pub track: u32,
    pub state: RetakeState,
    /// The lyric lines the track sings over.
    pub sung: u32,
    /// The lines with something found, in the order of the song.
    pub rows: Vec<RetakeRow>,
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::{AudioCommand, Command};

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
            Command::Audio(AudioCommand::SetSingGuide {
                guide: GuideChoice::Track { track: 3 },
            }),
            json!({"type": "setSingGuide", "guide": {"kind": "track", "track": 3}}),
        );
        both_ways(
            Command::Audio(AudioCommand::SetSingGuide {
                guide: GuideChoice::Auto,
            }),
            json!({"type": "setSingGuide", "guide": {"kind": "auto"}}),
        );
        both_ways(
            Command::Audio(AudioCommand::SetSingGuide {
                guide: GuideChoice::Off,
            }),
            json!({"type": "setSingGuide", "guide": {"kind": "off"}}),
        );
        both_ways(
            Command::Audio(AudioCommand::OpenRetakeList { track: 6 }),
            json!({"type": "openRetakeList", "track": 6}),
        );
        both_ways(
            Command::Audio(AudioCommand::CloseRetakeList),
            json!({"type": "closeRetakeList"}),
        );
        both_ways(
            Command::Audio(AudioCommand::RetakeLine {
                line: 12,
                record: true,
            }),
            json!({"type": "retakeLine", "line": 12, "record": true}),
        );
    }

    #[test]
    fn the_views() {
        both_ways(
            SingGuideView::default(),
            json!({"choice": {"kind": "auto"}, "track": null}),
        );
        both_ways(
            RetakeView {
                track: 6,
                state: RetakeState::Ready,
                sung: 3,
                rows: vec![RetakeRow {
                    line: 12,
                    start: 30_720,
                    end: 38_400,
                    bar: 5,
                    text: "きみのこえが".to_owned(),
                    off: Some(RetakeOff {
                        tick: 32_640,
                        key: 64,
                        cents: -40,
                    }),
                    off_more: 1,
                    late: Some(RetakeLate {
                        tick: 30_720,
                        key: 62,
                        ms: 60,
                    }),
                    late_more: 0,
                    clipped: 2,
                }],
            },
            json!({"track": 6, "state": "ready", "sung": 3, "rows": [{
                "line": 12, "start": 30720, "end": 38400, "bar": 5, "text": "きみのこえが",
                "off": {"tick": 32640, "key": 64, "cents": -40}, "offMore": 1,
                "late": {"tick": 30720, "key": 62, "ms": 60}, "lateMore": 0, "clipped": 2}]}),
        );
        for (state, name) in [
            (RetakeState::Listening, "listening"),
            (RetakeState::NoLyrics, "noLyrics"),
            (RetakeState::NothingSung, "nothingSung"),
        ] {
            both_ways(state, json!(name));
        }
    }

    #[test]
    fn the_thresholds_are_the_models() {
        assert_eq!(RETAKE_OFF_CENTS, meloet_model::retake::OFF_CENTS);
        assert_eq!(f64::from(RETAKE_LATE_MS), meloet_model::retake::LATE_MS);
    }

    /// Writes `ui/src/bridge/generated/r14r9.ts`.
    #[test]
    fn export_retake_numbers() {
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../ui/src/bridge/generated");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("r14r9.ts"),
            format!(
                "// Written by `cargo test -p meloet-protocol`. Do not edit this file manually.\n\n\
                 /** A guide note this many cents or more off is listed. */\n\
                 export const RETAKE_OFF_CENTS = {RETAKE_OFF_CENTS};\n\
                 /** An entry this many ms or more late is listed. */\n\
                 export const RETAKE_LATE_MS = {RETAKE_LATE_MS};\n",
            ),
        )
        .unwrap();
    }
}
