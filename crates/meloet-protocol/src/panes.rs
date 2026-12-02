//! Borders the person drags (user): the height of the open lower bands
//! and the width of the right panel. What is chosen belongs to the PC (settings.json), for
//! every song; it is no step, and it can be done while counting in and recording.

use serde::{Deserialize, Serialize};

use crate::Band;

/// A size of `WorkspaceCommand::SetBandSizes`, px at 100 %: the height of a lower band, or the
/// width of the right panel (`Band::Shelf` and `Band::Params` share its place and its width).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct BandSize {
    pub band: Band,
    /// `None`: the automatic size of spec 3 again (a double click on the border).
    pub size: Option<f32>,
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::{Command, LayoutView, LowerBandView, MeterSize, WorkspaceCommand};

    use super::*;

    fn both_ways<T>(v: T, json: serde_json::Value)
    where
        T: Serialize + serde::de::DeserializeOwned + PartialEq + std::fmt::Debug,
    {
        assert_eq!(serde_json::to_value(&v).unwrap(), json);
        assert_eq!(serde_json::from_value::<T>(json).unwrap(), v);
    }

    #[test]
    fn the_command() {
        both_ways(
            Command::Workspace(WorkspaceCommand::SetBandSizes {
                sizes: vec![
                    BandSize {
                        band: Band::PianoRoll,
                        size: Some(400.0),
                    },
                    BandSize {
                        band: Band::Mixer,
                        size: None,
                    },
                ],
            }),
            json!({
                "type": "setBandSizes",
                "sizes": [
                    {"band": "pianoRoll", "size": 400.0},
                    {"band": "mixer", "size": null},
                ],
            }),
        );
    }

    #[test]
    fn the_layout_says_the_limits() {
        both_ways(
            LayoutView {
                meter: MeterSize::Slim,
                arrange_height: 40.0,
                arrange_overview: true,
                lower: vec![LowerBandView {
                    band: Band::Mixer,
                    height: 616.0,
                }],
                right_open: vec![Band::Shelf],
                right_front: Some(Band::Shelf),
                show_back_hint: true,
                lyrics_lane: false,
                lyrics_strip: false,
                lower_smallest: vec![516.0],
                right_width: 400.0,
                right_width_max: 576.0,
                chords_lane: false,
            },
            json!({
                "meter": "slim",
                "arrangeHeight": 40.0,
                "arrangeOverview": true,
                "lower": [{"band": "mixer", "height": 616.0}],
                "rightOpen": ["shelf"],
                "rightFront": "shelf",
                "showBackHint": true,
                "lyricsLane": false,
                "lyricsStrip": false,
                "lowerSmallest": [516.0],
                "rightWidth": 400.0,
                "rightWidthMax": 576.0,
                "chordsLane": false,
            }),
        );
    }
}
