//! The reference track: 「参考曲」 in the top band. The song keeps only the place
//! of the file; what is heard of it is made as loud as the song, and it is never exported
//! or recorded.

use serde::{Deserialize, Serialize};

/// What the reference of the song is now (`TransportView::reference`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum ReferenceState {
    /// The song has none: the toggle is 「使えない」, the ▾ is not.
    None,
    /// The file is being read and measured (on the PC's first use of it at this rate).
    Loading,
    /// It can be heard.
    Ready,
    /// 「参考曲が見つかりません」: the toggle is 「使えない」.
    Missing,
    /// It is there and does not read as audio: the toggle is 「使えない」.
    Unreadable,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ReferenceView {
    /// The file's name (without its folder); `None` while the song has no reference.
    pub file: Option<String>,
    pub state: ReferenceState,
    /// The toggle (`MixerCommand::SetReference`). Only while `state` is `Ready`; off with a new
    /// or another song.
    pub on: bool,
    /// What the reference is turned up (+) or down by to be as loud as the song, in dB with
    /// one decimal: `None` while the song's loudness is not measured yet (it is measured
    /// while it plays) or the reference is not ready.
    pub gain_db: Option<f32>,
}

impl Default for ReferenceView {
    fn default() -> ReferenceView {
        ReferenceView {
            file: None,
            state: ReferenceState::None,
            on: false,
            gain_db: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::{Command, MixerCommand, SPECTRUM_BANDS, StatusMessage, Telemetry};

    #[test]
    fn the_intents_and_the_lines_have_their_shape() {
        let to = |c: &Command| serde_json::to_value(c).unwrap();
        assert_eq!(
            to(&Command::Mixer(MixerCommand::ChooseReference)),
            json!({"type": "chooseReference"})
        );
        assert_eq!(
            to(&Command::Mixer(MixerCommand::RemoveReference)),
            json!({"type": "removeReference"})
        );
        assert_eq!(
            to(&Command::Mixer(MixerCommand::SetReference { on: true })),
            json!({"type": "setReference", "on": true})
        );
        let line = StatusMessage::ReferenceMatched {
            gain_db: Some(-3.1),
        };
        let v = serde_json::to_value(&line).unwrap();
        assert_eq!(v["id"], "referenceMatched");
        assert!((v["gainDb"].as_f64().unwrap() + 3.1).abs() < 1e-6);
        let view = super::ReferenceView::default();
        assert_eq!(
            serde_json::to_value(&view).unwrap(),
            json!({"file": null, "state": "none", "on": false, "gainDb": null})
        );
    }

    #[test]
    fn the_bars_of_the_reference_come_after_the_mics_with_a_flag() {
        let mut t = Telemetry {
            running: true,
            ..Telemetry::default()
        };
        let mut b = Vec::new();
        t.encode_into(&mut b);
        let plain = b.len();
        assert_eq!(b[35] & 0b1000, 0);
        let bars: [u8; SPECTRUM_BANDS] = std::array::from_fn(|i| (i * 10) as u8);
        t.reference_spectrum = Some(bars);
        t.encode_into(&mut b);
        assert_eq!(b.len(), plain + SPECTRUM_BANDS);
        assert_eq!(b[35] & 0b1000, 0b1000);
        assert_eq!(b[plain..], bars);
        assert_eq!(Telemetry::decode(&b).unwrap(), t);
        // The flag without the bytes, or the bytes without the flag, is the wrong length.
        assert!(Telemetry::decode(&b[..plain]).is_err());
        let mut no_flag = b.clone();
        no_flag[35] &= !0b1000;
        assert!(Telemetry::decode(&no_flag).is_err());
        let mut same = t.clone();
        assert!(same.same_readings(&t));
        same.reference_spectrum = None;
        assert!(!same.same_readings(&t));
    }

    /// Writes what `ui/tests/features/transport/reference.test.ts` reads with `ui/src/bridge/telemetry.ts`: a
    /// message with a track, a mic with a pitch, a folder and the reference's bars.
    #[test]
    fn write_the_fixture_for_the_ui() {
        let t = Telemetry {
            running: true,
            track_peaks: vec![[0.5, 0.25]],
            mics: vec![crate::MicMeter {
                track: 4,
                peak: [0.125, 0.125],
                clipped: false,
                stereo: false,
                pitch: Some(crate::MicPitch {
                    note: 69,
                    cents: -12,
                }),
                pitch_ago_ms: None,
            }],
            folder_peaks: vec![[0.75, 0.5]],
            spectrum: std::array::from_fn(|i| (200 - i * 5) as u8),
            reference_spectrum: Some(std::array::from_fn(|i| (i * 10 + 1) as u8)),
            ..Telemetry::default()
        };
        let mut bytes = Vec::new();
        t.encode_into(&mut bytes);
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../ui/tests/fixtures");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("telemetry-r13p3.bin"), &bytes).unwrap();
        let expected = json!({
            "spectrum": t.spectrum.to_vec(),
            "referenceSpectrum": t.reference_spectrum.unwrap().to_vec(),
            "trackPeaks": [0.5, 0.25],
            "micTrack": 4,
            "micPitch": {"note": 69, "cents": -12},
            "folderPeaks": [0.75, 0.5],
        });
        let mut text = serde_json::to_string_pretty(&expected).unwrap();
        text.push('\n');
        std::fs::write(dir.join("telemetry-r13p3.json"), text).unwrap();
    }
}
