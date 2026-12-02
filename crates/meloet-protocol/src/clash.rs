//! The clash map (「ぶつかり地図」, spec 3; docs/architecture.md
//! 27-27). For one chosen track, bar by bar and in four bands, how much of its sound other
//! tracks cover, and which. It is measured off the core thread through the export's engine
//! (each track rendered alone), never changes the song, and is not saved. Its own section
//! (`AppState::clash`), so that the percent of the measuring sends nothing else again.
//!
//! A fix (`MixerCommand::FixClash`) is one step of an edit that is there already: a band of the
//! other track's built-in EQ (「EQ の帯域を足す」), or a new effect in its first empty slot
//! (「エフェクトを入れる」): an EQ with that band, or a dynamic EQ that listens to the chosen
//! track.

use serde::{Deserialize, Serialize};

/// The bands of the map, from low: below `CLASH_EDGES_HZ[0]`, up to `[1]`, up to `[2]`, above.
pub const CLASH_BANDS: usize = 4;
/// Where the bands meet, in Hz: the edges of the octave bands of base 10 they are made of
/// (31.5 to 125 Hz, 250 and 500 Hz, 1 and 2 kHz, 4 to 16 kHz).
pub const CLASH_EDGES_HZ: [f32; 3] = [177.8, 707.9, 2818.4];
/// The tracks compared with the chosen one, at most: those that sound with it the longest.
pub const CLASH_PARTNERS_MAX: usize = 31;
/// `ClashView::amounts`: the chosen track does not sound in that band there.
pub const CLASH_ABSENT: u8 = 255;
/// `ClashView::firsts` and `seconds`: no track.
pub const CLASH_NOBODY: u16 = u16::MAX;
/// From this amount on a cell is shown as a clash (`color.meter.hot`)…
pub const CLASH_SOME: u8 = 30;
/// …and from this one as a strong one (`color.meter.clip`).
pub const CLASH_STRONG: u8 = 60;
/// What a cut takes away at its middle, in dB.
pub const CLASH_CUT_DB: f32 = -4.0;
/// How far a duck brings the other track's band down while the chosen track sounds, in dB.
pub const CLASH_DUCK_DB: f32 = -6.0;

/// `AppState::clash`: the map of one track, or `None`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ClashView {
    /// The chosen track (`TrackView::id`).
    pub track: u32,
    pub state: ClashState,
    /// Ticks: where each slice (a bar) begins, then where the last one ends. Empty until it
    /// is measured.
    pub edges: Vec<u64>,
    /// Slice after slice, `CLASH_BANDS` each from the low one: how much of the chosen track's
    /// sound in that band the other tracks cover there, 0 to 100; `CLASH_ABSENT` where it
    /// does not sound in it.
    pub amounts: Vec<u8>,
    /// As `amounts`: the place in `partners` of the track that covers the most there;
    /// `CLASH_NOBODY` for none.
    pub firsts: Vec<u16>,
    /// As `amounts`: the next one, when the first covers less than 60 % of what they all
    /// cover; `CLASH_NOBODY` otherwise.
    pub seconds: Vec<u16>,
    pub partners: Vec<ClashPartnerView>,
    /// Tracks that sound with the chosen one and were not compared (past
    /// `CLASH_PARTNERS_MAX`).
    pub left_out: u32,
    /// The song changed since the map was measured.
    pub stale: bool,
}

/// A track compared with the chosen one.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ClashPartnerView {
    /// `TrackView::id`.
    pub track: u32,
    /// Over the whole range, band by band: how much of the chosen track this one alone
    /// covers, 0 to 100 (`CLASH_ABSENT` where the chosen track never sounds in the band).
    pub amounts: [u8; CLASH_BANDS],
    /// Band by band, where most of that is: the middle of an octave band, in Hz. A fix
    /// works there.
    pub hz: [f32; CLASH_BANDS],
    /// Band by band: this track sounds there mostly without the chosen one, so a duck (which
    /// acts only while the chosen one sounds) is offered first.
    pub duck: [bool; CLASH_BANDS],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum ClashState {
    /// The tracks are being rendered: `percent` of the way.
    Measuring {
        percent: u8,
    },
    Ready,
    /// The chosen track has no clip, or no other track sounds with it: nothing to measure.
    Nothing,
    /// The rendering failed.
    Failed,
}

/// What `MixerCommand::FixClash` does to the other track.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum ClashFix {
    /// A band of its built-in EQ cuts `CLASH_CUT_DB` there, one octave wide.
    Cut,
    /// A dynamic EQ listening to the chosen track brings that band down by up to
    /// `CLASH_DUCK_DB` while the chosen track sounds.
    Duck,
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::{AppState, Change, Command, MixerCommand, StatusMessage};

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
            Command::Mixer(MixerCommand::ShowClash { track: 3 }),
            json!({"type": "showClash", "track": 3}),
        );
        both_ways(
            Command::Mixer(MixerCommand::CloseClash),
            json!({"type": "closeClash"}),
        );
        both_ways(
            Command::Mixer(MixerCommand::FixClash {
                partner: 5,
                band: 1,
                fix: ClashFix::Duck,
            }),
            json!({"type": "fixClash", "partner": 5, "band": 1, "fix": "duck"}),
        );
        both_ways(
            Command::Mixer(MixerCommand::FixClash {
                partner: 5,
                band: 3,
                fix: ClashFix::Cut,
            }),
            json!({"type": "fixClash", "partner": 5, "band": 3, "fix": "cut"}),
        );
    }

    #[test]
    fn the_view() {
        let view = ClashView {
            track: 2,
            state: ClashState::Ready,
            edges: vec![0, 7_680, 15_360],
            amounts: vec![0, 45, CLASH_ABSENT, 80, 10, 0, 0, CLASH_ABSENT],
            firsts: vec![
                CLASH_NOBODY,
                0,
                CLASH_NOBODY,
                1,
                0,
                CLASH_NOBODY,
                CLASH_NOBODY,
                CLASH_NOBODY,
            ],
            seconds: vec![CLASH_NOBODY, 1, CLASH_NOBODY, 0, 0, 0, 0, 0],
            partners: vec![ClashPartnerView {
                track: 7,
                amounts: [12, 40, 0, CLASH_ABSENT],
                hz: [63.1, 251.2, 1000.0, 3981.1],
                duck: [true, false, false, false],
            }],
            left_out: 0,
            stale: false,
        };
        both_ways(
            view.clone(),
            json!({
                "track": 2,
                "state": {"kind": "ready"},
                "edges": [0, 7680, 15360],
                "amounts": [0, 45, 255, 80, 10, 0, 0, 255],
                "firsts": [65535, 0, 65535, 1, 0, 65535, 65535, 65535],
                "seconds": [65535, 1, 65535, 0, 0, 0, 0, 0],
                "partners": [{
                    "track": 7,
                    "amounts": [12, 40, 0, 255],
                    "hz": [63.099998474121094, 251.1999969482422, 1000.0, 3981.10009765625],
                    "duck": [true, false, false, false],
                }],
                "leftOut": 0,
                "stale": false,
            }),
        );
        both_ways(
            ClashState::Measuring { percent: 40 },
            json!({"kind": "measuring", "percent": 40}),
        );
        both_ways(ClashState::Nothing, json!({"kind": "nothing"}));
        both_ways(ClashState::Failed, json!({"kind": "failed"}));
        let mut state = crate::tests::sample_state();
        let before = state.clone();
        state.clash = Some(view.clone());
        let changes = AppState::changes_from(&before, &state);
        assert_eq!(changes, vec![Change::Clash(Some(view))]);
        let mut back = before;
        for c in changes {
            back.apply(c);
        }
        assert_eq!(back, state);
        assert_eq!(
            serde_json::to_value(Change::Clash(None)).unwrap(),
            json!({"section": "clash", "value": null}),
        );
    }

    #[test]
    fn the_status_messages() {
        both_ways(
            StatusMessage::ClashFixed {
                track: "ベース".into(),
                fix: ClashFix::Cut,
                hz: 251,
            },
            json!({"id": "clashFixed", "track": "ベース", "fix": "cut", "hz": 251}),
        );
        both_ways(
            StatusMessage::ClashNoSlot {
                track: "ベース".into(),
            },
            json!({"id": "clashNoSlot", "track": "ベース"}),
        );
        both_ways(
            StatusMessage::ClashCannotDuck {
                track: "ベース".into(),
            },
            json!({"id": "clashCannotDuck", "track": "ベース"}),
        );
    }

    #[test]
    fn the_edges_are_those_of_the_octave_bands() {
        // Base 10: an octave is 10^(3/10); the edges lie half an octave above 125, 500 and
        // 2000 Hz (nominal), as `meloet_analysis::hearing::bands` cuts them.
        let g = 10f64.powf(0.3);
        for (edge, x) in CLASH_EDGES_HZ.iter().zip([-3, -1, 1]) {
            let mid = 1000.0 * g.powi(x);
            assert!((f64::from(*edge) - mid * g.sqrt()).abs() < 0.1, "{edge}");
        }
    }

    /// Writes `ui/src/bridge/generated/r14m12.ts`: the numbers of the clash map.
    #[test]
    fn export_clash_numbers() {
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../ui/src/bridge/generated");
        std::fs::create_dir_all(&dir).unwrap();
        let [e0, e1, e2] = CLASH_EDGES_HZ;
        std::fs::write(
            dir.join("r14m12.ts"),
            format!(
                "// Written by `cargo test -p meloet-protocol`. Do not edit this file manually.\n\n\
                 /** The clash map: its bands and where they meet (Hz), the most tracks compared. */\n\
                 export const CLASH_BANDS = {CLASH_BANDS};\n\
                 export const CLASH_EDGES_HZ = [{e0:?}, {e1:?}, {e2:?}] as const;\n\
                 export const CLASH_PARTNERS_MAX = {CLASH_PARTNERS_MAX};\n\
                 /** `ClashView.amounts`: the chosen track does not sound there; `firsts`, `seconds`: no track. */\n\
                 export const CLASH_ABSENT = {CLASH_ABSENT};\n\
                 export const CLASH_NOBODY = {CLASH_NOBODY};\n\
                 /** Amounts shown as a clash, and as a strong one. */\n\
                 export const CLASH_SOME = {CLASH_SOME};\n\
                 export const CLASH_STRONG = {CLASH_STRONG};\n\
                 /** A cut at its middle, and how far a duck goes (dB). */\n\
                 export const CLASH_CUT_DB = {CLASH_CUT_DB:?};\n\
                 export const CLASH_DUCK_DB = {CLASH_DUCK_DB:?};\n",
            ),
        )
        .unwrap();
    }
}
