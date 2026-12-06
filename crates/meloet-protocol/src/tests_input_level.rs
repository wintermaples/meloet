//! 「いまの大きさ」 of the sound settings: the input's level, last in the telemetry
//! (telemetry version 7).

use serde_json::json;

use super::*;

fn level(peak: f32, clipped: bool) -> Option<InputLevel> {
    Some(InputLevel { peak, clipped })
}

#[test]
fn the_level_comes_last_after_the_eq_bars() {
    let t = Telemetry {
        track_peaks: vec![[0.5, 0.25]],
        mics: vec![MicMeter::default()],
        folder_peaks: vec![[0.1, 0.2]],
        more_return_peaks: vec![[0.3, 0.4]],
        reference_spectrum: Some([9; SPECTRUM_BANDS]),
        eq_spectrum: Some([7; EQ_SPECTRUM_BANDS]),
        input_level: level(0.21875, true),
        ..Telemetry::default()
    };
    let mut b = Vec::new();
    t.encode_into(&mut b);
    assert_eq!(b.len(), t.encoded_len());
    let at =
        TELEMETRY_HEADER_LEN + 8 + TELEMETRY_MIC_LEN + 8 + 8 + SPECTRUM_BANDS + EQ_SPECTRUM_BANDS;
    assert_eq!(b.len(), at + TELEMETRY_INPUT_LEVEL_LEN);
    assert_eq!(b[35], 0b11_1000, "flags: reference, EQ bars, input level");
    assert_eq!(b[at - 1], 7, "the EQ's last bar just before");
    assert_eq!(b[at..at + 4], 0.21875f32.to_le_bytes(), "peak");
    assert_eq!(
        b[at + 4..at + 8],
        [0b1, 0, 0, 0],
        "clipped, then three zeros"
    );
    assert_eq!(Telemetry::decode(&b), Ok(t));
}

#[test]
fn round_trips_alone_and_says_a_change() {
    let mut b = Vec::new();
    for input_level in [None, level(0.0, false), level(0.5, false), level(1.5, true)] {
        let t = Telemetry {
            input_level,
            ..Telemetry::default()
        };
        t.encode_into(&mut b);
        let extra = input_level.map_or(0, |_| TELEMETRY_INPUT_LEVEL_LEN);
        assert_eq!(b.len(), TELEMETRY_HEADER_LEN + extra);
        assert_eq!(b[35] & (1 << 5) != 0, input_level.is_some());
        assert_eq!(Telemetry::decode(&b), Ok(t));
    }
    let a = Telemetry {
        input_level: level(0.5, false),
        ..Telemetry::default()
    };
    for other in [None, level(0.25, false), level(0.5, true)] {
        let b = Telemetry {
            input_level: other,
            ..a.clone()
        };
        assert!(!a.same_readings(&b), "{other:?}");
    }
}

#[test]
fn a_flag_without_its_bytes_is_the_wrong_length() {
    let mut b = Vec::new();
    Telemetry::default().encode_into(&mut b);
    b[35] |= 1 << 5;
    assert_eq!(
        Telemetry::decode(&b),
        Err(TelemetryError::WrongLength {
            len: TELEMETRY_HEADER_LEN,
            expected: TELEMETRY_HEADER_LEN + TELEMETRY_INPUT_LEVEL_LEN,
        })
    );
}

/// Writes `ui/tests/fixtures/telemetry-input-level.{bin,json}`: a message with the EQ's
/// bars and the input's level, for the screen's decoder.
#[test]
fn write_telemetry_fixture() {
    let t = Telemetry {
        track_peaks: vec![[0.5, 0.25]],
        eq_spectrum: Some(std::array::from_fn(|i| i as u8)),
        input_level: level(0.21875, true),
        ..Telemetry::default()
    };
    let mut bytes = Vec::new();
    t.encode_into(&mut bytes);
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../ui/tests/fixtures");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("telemetry-input-level.bin"), &bytes).unwrap();
    let expected = json!({
        "trackPeaks": [0.5, 0.25],
        "eqSpectrum": t.eq_spectrum.unwrap().to_vec(),
        "inputLevel": { "peak": 0.21875, "clipped": true },
    });
    let mut text = serde_json::to_string_pretty(&expected).unwrap();
    text.push('\n');
    std::fs::write(dir.join("telemetry-input-level.json"), text).unwrap();
}
