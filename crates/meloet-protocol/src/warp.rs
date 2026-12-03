//! Warp of a vocal clip (docs/architecture.md 27-6).
//!
//! A warp marker `{src, at}`, in frames of the clip's file at the file's own rate, says
//! that the audio of frame `src` sounds at the moment frame `at` would sound with no warp.
//! Between two markers the audio is stretched evenly; before the first and after the last
//! it runs at its own speed. So the frame of the file at a tick of the song is
//! `srcAt(clipFrameAt(tick))`, and an onset of frame `src` sounds at the tick whose
//! `clipFrameAt` is `atOf(src)` (`ui/src/features/arrange/warp.ts`, the same arithmetic
//! as `meloet_model::WarpMap`).
//!
//! The markers are the song's (`AudioClipView::warp`). The onsets are found in the audio
//! when 「ワープ」 is on (`AudioCommand::ShowWarp`) and come with the panel 「選んだクリップ」
//! (`SelectedClip::warp`).

use serde::{Deserialize, Serialize};

/// The most a stretch between two markers is faster or slower than the file: a dragged
/// marker stops there (`meloet_model::WARP_SPEED_MOST`).
pub const WARP_SPEED_MOST: u64 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct WarpMarkerView {
    pub src: u64,
    pub at: u64,
}

/// Whether the onsets of the shown take are there.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum OnsetsState {
    /// They are being looked for: 「音の頭をさがしています」.
    #[default]
    Listening,
    Ready,
    /// The file is not there or does not read.
    Unreadable,
}

/// `SelectedClip::warp`: 「ワープ」 is on for the clip of the panel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct WarpView {
    /// The shown take (`ClipView::take_id`): what `AudioCommand::MoveWarpMarker`,
    /// `AudioCommand::SnapOnsets` and `AudioCommand::ClearWarp` take.
    pub take: u32,
    pub state: OnsetsState,
    /// The onsets of the take's audio, in frames of the file at its own rate, in order;
    /// none until `state` is `ready`. `AudioCommand::MoveWarpMarker` names an onset by its frame.
    pub onsets: Vec<u64>,
    /// 「テンポの見立て 92.40」: the tempo the spacing of the onsets suggests, in hundredths
    /// of a quarter note a minute, of "twice as fast" and "half as fast" the one nearer the
    /// song's tempo. `None` while the onsets are not there and where they keep no beat.
    /// 「さがす」 (`AudioCommand::FindSourceTempo`) takes it.
    pub tempo_guess_centi: Option<u32>,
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

    /// The model's map and its dragged markers over a spread of cases, for the screen's own
    /// arithmetic (`ui/src/time/warpMap.ts`, `ui/tests/features/arrange/warp.test.ts`).
    #[test]
    fn write_the_warp_table_for_the_ui() {
        use meloet_model::{WarpMap, WarpMarker, WarpMove, warp_moved};
        let m = |src: u64, at: u64| WarpMarker { src, at };
        let pairs =
            |list: &[WarpMarker]| -> Vec<[u64; 2]> { list.iter().map(|w| [w.src, w.at]).collect() };
        let lists: Vec<Vec<WarpMarker>> = vec![
            vec![],
            vec![m(1000, 1300)],
            vec![m(0, 0), m(1000, 1200), m(2000, 2000)],
            vec![m(500, 100), m(900, 700), m(4000, 2500), m(4100, 2700)],
            vec![m(10_000, 10_000), m(20_000, 22_000), m(30_000, 30_000)],
        ];
        let mut maps = Vec::new();
        for list in &lists {
            let map = WarpMap::new(list, 1.0);
            let samples: Vec<[f64; 3]> = (-4..=60)
                .map(|i| {
                    let x = f64::from(i) * 87.25;
                    [x, map.src_at(x), map.at_of(x)]
                })
                .chain(
                    [20_000.0, 22_000.0, 25_000.5, 31_000.0]
                        .map(|x| [x, map.src_at(x), map.at_of(x)]),
                )
                .collect();
            maps.push(json!({"markers": pairs(list), "samples": samples}));
        }
        let mut moves = Vec::new();
        for list in &lists {
            for (before, src, after) in [
                (1000, 2000, 3000),
                (0, 101, 100_000),
                (900, 1500, 4000),
                (10_000, 20_000, 30_000),
                (20_000, 25_000, 30_000),
                (3000, 2000, 1000),
                (2000, 2000, 3000),
            ] {
                for at in [
                    0, 51, 1100, 1700, 2300, 2500, 9000, 22_000, 26_000, 1_000_000,
                ] {
                    let mv = WarpMove {
                        src,
                        at,
                        before,
                        after,
                    };
                    moves.push(json!({
                        "markers": pairs(list),
                        "move": {"src": src, "at": at, "before": before, "after": after},
                        "result": warp_moved(list, mv).map(|out| pairs(&out)),
                    }));
                }
            }
        }
        let dir =
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../ui/tests/fixtures");
        let mut text = serde_json::to_string(&json!({"maps": maps, "moves": moves})).unwrap();
        text.push('\n');
        std::fs::write(dir.join("warp-table.json"), text).unwrap();
    }

    #[test]
    fn the_commands() {
        both_ways(
            Command::Audio(AudioCommand::ShowWarp { on: true }),
            json!({"type": "showWarp", "on": true}),
        );
        both_ways(
            Command::Audio(AudioCommand::MoveWarpMarker {
                clip: 31,
                take: 40,
                onset: 48_000,
                tick: 9600.5,
            }),
            json!({"type": "moveWarpMarker", "clip": 31, "take": 40, "onset": 48000,
                   "tick": 9600.5}),
        );
        both_ways(
            Command::Audio(AudioCommand::SnapOnsets {
                clip: 31,
                take: 40,
                grid: 960,
            }),
            json!({"type": "snapOnsets", "clip": 31, "take": 40, "grid": 960}),
        );
        both_ways(
            Command::Audio(AudioCommand::ClearWarp { clip: 31, take: 40 }),
            json!({"type": "clearWarp", "clip": 31, "take": 40}),
        );
    }

    #[test]
    fn the_views() {
        both_ways(
            WarpView {
                take: 40,
                state: OnsetsState::Ready,
                onsets: vec![0, 24_000, 47_990],
                tempo_guess_centi: Some(9240),
            },
            json!({"take": 40, "state": "ready", "onsets": [0, 24000, 47990],
                   "tempoGuessCenti": 9240}),
        );
        both_ways(
            WarpView {
                take: 40,
                state: OnsetsState::Listening,
                onsets: vec![],
                tempo_guess_centi: None,
            },
            json!({"take": 40, "state": "listening", "onsets": [], "tempoGuessCenti": null}),
        );
        both_ways(OnsetsState::Unreadable, json!("unreadable"));
        both_ways(
            WarpMarkerView {
                src: 1000,
                at: 1200,
            },
            json!({"src": 1000, "at": 1200}),
        );
    }

    #[test]
    fn the_steps_and_the_numbers() {
        for (name, kind) in [
            (StepName::WarpAudio, "warpAudio"),
            (StepName::SnapOnsets, "snapOnsets"),
            (StepName::ClearWarp, "clearWarp"),
        ] {
            both_ways(name.clone(), json!({ "kind": kind }));
            assert!(StepName::every_kind().contains(&name));
        }
        assert_eq!(WARP_SPEED_MOST, meloet_model::WARP_SPEED_MOST);
    }
}
