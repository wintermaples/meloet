//! The pack and the sounding insurance (「箱詰めと「鳴る保険」」;
//! docs/architecture.md 27-36).
//!
//! 「ファイル ▸ 箱に詰める…」 (`ExportCommand::OpenPack`) opens the export dialog with 「範囲」 at
//! `ExportRange::Pack`. The dialog's check renders the baked sound of each keys
//! track with a plugin, as 「トラックごと」 renders a track, with the states the plugins have
//! now; 「書き出す」 writes one new folder (`ExportDialogView::place`, ending in "/") with the
//! song file, its audio files, the SF2 and SFZ files it uses, and those baked sounds, named
//! in the song file as sounds that came in a pack. Opened on another PC, a track whose plugin
//! is not there sounds from its baked sound (`StandInWhy::PluginMissing`), and the ❄ of a
//! track whose plugin is there freezes it with that sound (`FreezeView::packed`). The folder
//! is made, asked about and checked for room as the folder of `ExportRange::Handoff` is. Not
//! a step: the song does not change.

use serde::{Deserialize, Serialize};

/// `ExportDialogView::pack`: what the folder of `ExportRange::Pack` gets, for the line under
/// 「範囲」.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ExportPackView {
    /// The song's audio files (clips and sampler sounds), and the baked sounds of frozen
    /// tracks that have no plugin.
    pub audio: u32,
    /// The SF2 and SFZ files the song uses that this PC has.
    pub sounds: u32,
    /// Keys tracks with a plugin whose baked sound goes in: rendered now, or the one the song
    /// has when their plugins cannot render here.
    pub baked: u32,
    /// Keys tracks with a plugin that get no baked sound: an effect listens to another track,
    /// or a plugin is not there or has stopped and the song has no baked sound of them.
    pub unbaked: u32,
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::{
        Command, ExportChange, ExportCommand, ExportRange, FreezeState, FreezeView, StandInWhy,
        StatusMessage,
    };

    fn both_ways<T>(v: T, json: serde_json::Value)
    where
        T: serde::Serialize + for<'de> serde::Deserialize<'de> + PartialEq + std::fmt::Debug,
    {
        assert_eq!(serde_json::to_value(&v).unwrap(), json);
        assert_eq!(serde_json::from_value::<T>(json).unwrap(), v);
    }

    #[test]
    fn the_shapes() {
        both_ways(ExportRange::Pack, json!("pack"));
        both_ways(
            Command::Export(ExportCommand::OpenPack),
            json!({"type": "openPack"}),
        );
        both_ways(
            Command::Export(ExportCommand::SetExport {
                change: ExportChange::Range {
                    range: ExportRange::Pack,
                },
            }),
            json!({"type": "setExport", "change": {"kind": "range", "range": "pack"}}),
        );
        both_ways(
            ExportPackView {
                audio: 3,
                sounds: 1,
                baked: 2,
                unbaked: 0,
            },
            json!({"audio": 3, "sounds": 1, "baked": 2, "unbaked": 0}),
        );
        both_ways(StandInWhy::PluginMissing, json!("pluginMissing"));
        both_ways(
            StatusMessage::StoodIn {
                count: 1,
                why: StandInWhy::PluginMissing,
            },
            json!({"id": "stoodIn", "count": 1, "why": "pluginMissing"}),
        );
    }

    #[test]
    fn packed_is_read_as_false_when_it_is_not_there() {
        let off = FreezeView {
            state: FreezeState::Off,
            percent: None,
            stand_in: None,
            blocked: None,
            packed: false,
        };
        let without = json!({"state": "off", "percent": null, "standIn": null, "blocked": null});
        assert_eq!(serde_json::from_value::<FreezeView>(without).unwrap(), off);
        both_ways(
            FreezeView {
                packed: true,
                ..off
            },
            json!({"state": "off", "percent": null, "standIn": null, "blocked": null, "packed": true}),
        );
    }
}
