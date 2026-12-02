//! The section lane of the arrange (`TimelineView::sections`,
//! `TimelineCommand::MoveSection`, `ReorderSections`, `SetSectionColor`, `JumpToSection`,
//! `HearSections`, `EndHearSections`).
//!
//! A section is what a marker starts: from it to the next later marker, or to the song's
//! end. The lane has one box for every tick with a marker (the first there names it); what
//! is before the first marker is no section and stays at the head.

use serde::{Deserialize, Serialize};

/// The most sections `TimelineCommand::ReorderSections` and `TimelineCommand::HearSections` take.
pub const SECTION_ORDER_MAX: usize = 256;

/// A box of the lane.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct SectionBoxView {
    /// `MarkerView::id` of the marker that starts it: commands name the box by it.
    pub marker: u32,
    /// The marker's name.
    pub name: String,
    /// 1..=5 (`color.track.1` to `color.track.5`); `None`: no color of its own.
    pub color: Option<u8>,
    pub from: u64,
    pub to: u64,
    /// How many bars long, when both ends are heads of bars. `None`: it cannot be moved,
    /// copied or put in another order.
    pub bars: Option<u32>,
}

/// A stretch of the song as it is heard in 「並べかえの試し聞き」: `[from, to)` of the song
/// sounds from `at` of what is heard.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct HeardPieceView {
    pub at: u64,
    pub from: u64,
    /// `None`: to the end (what comes after the last box).
    pub to: Option<u64>,
    /// Which entry of `SectionsHeardView::order` this is; `None` for what is before the
    /// first box and after the last.
    pub entry: Option<u32>,
}

/// 「並べかえの試し聞き」 while it plays: another order of the sections is heard. Listening
/// only: the song, the history and the export do not change.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct SectionsHeardView {
    /// As `TimelineCommand::HearSections` gave it.
    pub order: Vec<u32>,
    /// What is heard, in the order of `at`. The position the transport tells
    /// (`Telemetry::position`) is counted in what is heard: the screen shows it at
    /// `from + (position − at)` of the piece it is in.
    pub pieces: Vec<HeardPieceView>,
}

/// A box pressed while the song plays: at `at` the song goes on from the head of the box.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct SectionJumpView {
    pub marker: u32,
    pub at: u64,
}

/// The section lane. Shown while the song has a box.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct SectionLaneView {
    /// In the order of the song.
    pub boxes: Vec<SectionBoxView>,
    pub heard: Option<SectionsHeardView>,
    pub jump: Option<SectionJumpView>,
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::{Command, StepName, TimelineCommand};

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
            Command::Timeline(TimelineCommand::MoveSection {
                marker: 7,
                before: Some(3),
                copy: false,
            }),
            json!({"type": "moveSection", "marker": 7, "before": 3, "copy": false}),
        );
        both_ways(
            Command::Timeline(TimelineCommand::MoveSection {
                marker: 7,
                before: None,
                copy: true,
            }),
            json!({"type": "moveSection", "marker": 7, "before": null, "copy": true}),
        );
        both_ways(
            Command::Timeline(TimelineCommand::ReorderSections {
                order: vec![3, 7, 3],
            }),
            json!({"type": "reorderSections", "order": [3, 7, 3]}),
        );
        both_ways(
            Command::Timeline(TimelineCommand::SetSectionColor {
                marker: 7,
                color: Some(2),
            }),
            json!({"type": "setSectionColor", "marker": 7, "color": 2}),
        );
        both_ways(
            Command::Timeline(TimelineCommand::JumpToSection { marker: 7 }),
            json!({"type": "jumpToSection", "marker": 7}),
        );
        both_ways(
            Command::Timeline(TimelineCommand::HearSections {
                order: vec![3, 7],
                from: 1,
            }),
            json!({"type": "hearSections", "order": [3, 7], "from": 1}),
        );
        both_ways(
            Command::Timeline(TimelineCommand::EndHearSections),
            json!({"type": "endHearSections"}),
        );
    }

    #[test]
    fn the_lane() {
        both_ways(
            SectionLaneView {
                boxes: vec![SectionBoxView {
                    marker: 3,
                    name: "サビ".to_owned(),
                    color: Some(4),
                    from: 7_680,
                    to: 23_040,
                    bars: Some(2),
                }],
                heard: Some(SectionsHeardView {
                    order: vec![3],
                    pieces: vec![
                        HeardPieceView {
                            at: 0,
                            from: 7_680,
                            to: Some(23_040),
                            entry: Some(0),
                        },
                        HeardPieceView {
                            at: 15_360,
                            from: 23_040,
                            to: None,
                            entry: None,
                        },
                    ],
                }),
                jump: Some(SectionJumpView {
                    marker: 3,
                    at: 7_680,
                }),
            },
            json!({
                "boxes": [{"marker": 3, "name": "サビ", "color": 4, "from": 7680, "to": 23040,
                           "bars": 2}],
                "heard": {"order": [3], "pieces": [
                    {"at": 0, "from": 7680, "to": 23040, "entry": 0},
                    {"at": 15360, "from": 23040, "to": null, "entry": null}]},
                "jump": {"marker": 3, "at": 7680},
            }),
        );
        both_ways(
            SectionLaneView::default(),
            json!({"boxes": [], "heard": null, "jump": null}),
        );
    }

    #[test]
    fn the_limit_is_the_models() {
        assert_eq!(SECTION_ORDER_MAX, meloet_model::sections::ORDER_MAX);
    }

    /// Writes `ui/src/bridge/generated/r14k1.ts`.
    #[test]
    fn export_section_numbers() {
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../ui/src/bridge/generated");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("r14k1.ts"),
            format!(
                "// Written by `cargo test -p meloet-protocol`. Do not edit this file manually.\n\n\
                 /** The most sections `reorderSections` and `hearSections` take. */\n\
                 export const SECTION_ORDER_MAX = {SECTION_ORDER_MAX};\n",
            ),
        )
        .unwrap();
    }

    #[test]
    fn four_step_names() {
        for (name, kind) in [
            (StepName::MoveSection, "moveSection"),
            (StepName::CopySection, "copySection"),
            (StepName::ReorderSections, "reorderSections"),
            (StepName::SetSectionColor, "setSectionColor"),
        ] {
            assert_eq!(serde_json::to_value(name.clone()).unwrap()["kind"], kind);
            assert!(StepName::every_kind().contains(&name));
        }
    }
}
