//! The take table, 「歌詞の行 × テイク」 of a vocal clip (docs/architecture.md
//! 27-33; `WorkspaceView::take_table`, `ArrangeCommand::OpenTakeTable`, `CloseTakeTable`,
//! `HearTakeLine`).
//!
//! A row is a lyric line that reaches into the clip (phrases split at silence when none
//! does), a column a take. Every take is cut at the same places, a row's `from` and `to`,
//! which are where the lines start, moved to a nearby silence (`meloet_model`'s
//! `audio::comp::table`). A cell says what was measured of that take in that row, with the
//! measures of 「歌い直しリスト」. Choosing a cell is `AudioCommand::SetComp` with the pieces the
//! clip plays and the row laid over them (one step); hearing one is `HearTakeLine`, which
//! is not a step and changes nothing of the song.

use serde::{Deserialize, Serialize};

use crate::{RetakeLate, RetakeOff};

/// How far the table is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum TakeTableState {
    /// The voice of a take is still looked for: `rows` waits.
    Listening,
    Ready,
}

/// A column of the table: a take of the clip, the oldest first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct TakeColumn {
    /// `CompPiece::take` and `HearTakeLine::take` name it.
    pub take_id: u32,
    /// 「テイク 3」: its place in the clip's takes, from 1.
    pub number: u32,
}

/// A take in a row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct TakeCell {
    /// The take sings the row. A cell that is not sung can be neither heard nor chosen, and
    /// has no marks.
    pub sung: bool,
    /// The guide note sung furthest off, and how many more are off.
    pub off: Option<RetakeOff>,
    pub off_more: u32,
    /// The latest entry, and how many more are late.
    pub late: Option<RetakeLate>,
    pub late_more: u32,
    /// How many clipped places.
    pub clipped: u32,
    /// The pitch of the take was measured against 「お手本」 in this row.
    pub measured: bool,
    /// 「おすすめで埋める」 puts this take in the row: of the takes that sing it, the one with
    /// the fewest marks. One cell of a row at most.
    pub best: bool,
}

/// A row of the table.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct TakeRow {
    /// `LyricView::id`; `None` for a phrase (a clip no lyric line reaches into).
    pub line: Option<u32>,
    /// The line's text; empty for a phrase.
    pub text: String,
    /// The bar the line (or the phrase) starts in, from 1.
    pub bar: u64,
    /// The ticks every take is cut at for this row, from the clip's start (as
    /// `CompPiece::from`). The rows follow one another and cover the clip.
    pub from: u64,
    pub to: u64,
    /// `TakeColumn::take_id` of the take that sounds all along the row now; `None` when
    /// more than one does.
    pub chosen: Option<u32>,
    /// One for each of `TakeTableView::takes`.
    pub cells: Vec<TakeCell>,
}

/// The cell that is heard (`ArrangeCommand::HearTakeLine`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct TakeHeard {
    /// `TakeRow::from` of the row.
    pub from: u64,
    /// `TakeColumn::take_id`.
    pub take: u32,
}

/// `WorkspaceView::take_table`: the take table while it is open.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct TakeTableView {
    /// `ClipView::id` of the vocal clip it is about, and its track.
    pub clip: u32,
    pub track: u32,
    pub state: TakeTableState,
    /// The rows are lyric lines (`false`: phrases).
    pub lines: bool,
    /// There is a guide (`SingGuideView::track`): the pitch and the entries are measured.
    /// Without one only clipped places are found.
    pub guide: bool,
    /// The clip's track is frozen: nothing can be heard or chosen.
    pub frozen: bool,
    pub takes: Vec<TakeColumn>,
    pub rows: Vec<TakeRow>,
    pub heard: Option<TakeHeard>,
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::{ArrangeCommand, Command};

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
            Command::Arrange(ArrangeCommand::OpenTakeTable { clip: 31 }),
            json!({"type": "openTakeTable", "clip": 31}),
        );
        both_ways(
            Command::Arrange(ArrangeCommand::CloseTakeTable),
            json!({"type": "closeTakeTable"}),
        );
        both_ways(
            Command::Arrange(ArrangeCommand::HearTakeLine {
                clip: 31,
                from: 7_587,
                take: 34,
            }),
            json!({"type": "hearTakeLine", "clip": 31, "from": 7587, "take": 34}),
        );
    }

    #[test]
    fn the_view() {
        let plain = TakeCell {
            sung: true,
            off: None,
            off_more: 0,
            late: None,
            late_more: 0,
            clipped: 0,
            measured: true,
            best: true,
        };
        let marked = TakeCell {
            off: Some(RetakeOff {
                tick: 9_600,
                key: 64,
                cents: -40,
            }),
            off_more: 1,
            late: Some(RetakeLate {
                tick: 7_680,
                key: 62,
                ms: 80,
            }),
            clipped: 2,
            best: false,
            ..plain
        };
        both_ways(
            TakeTableView {
                clip: 31,
                track: 3,
                state: TakeTableState::Ready,
                lines: true,
                guide: true,
                frozen: false,
                takes: vec![
                    TakeColumn {
                        take_id: 33,
                        number: 1,
                    },
                    TakeColumn {
                        take_id: 34,
                        number: 2,
                    },
                ],
                rows: vec![TakeRow {
                    line: Some(12),
                    text: "きみのこえが".to_owned(),
                    bar: 2,
                    from: 7_587,
                    to: 15_360,
                    chosen: Some(33),
                    cells: vec![plain, marked],
                }],
                heard: Some(TakeHeard {
                    from: 7_587,
                    take: 34,
                }),
            },
            json!({"clip": 31, "track": 3, "state": "ready", "lines": true, "guide": true,
                "frozen": false,
                "takes": [{"takeId": 33, "number": 1}, {"takeId": 34, "number": 2}],
                "rows": [{"line": 12, "text": "きみのこえが", "bar": 2, "from": 7587, "to": 15360,
                    "chosen": 33, "cells": [
                        {"sung": true, "off": null, "offMore": 0, "late": null, "lateMore": 0,
                         "clipped": 0, "measured": true, "best": true},
                        {"sung": true, "off": {"tick": 9600, "key": 64, "cents": -40}, "offMore": 1,
                         "late": {"tick": 7680, "key": 62, "ms": 80}, "lateMore": 0,
                         "clipped": 2, "measured": true, "best": false}]}],
                "heard": {"from": 7587, "take": 34}}),
        );
        both_ways(TakeTableState::Listening, json!("listening"));
    }
}
