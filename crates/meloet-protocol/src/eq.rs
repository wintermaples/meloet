//! The drawn view of the built-in EQ (docs/architecture.md 27-17).
//!
//! The EQ (`EffectKind::Eq4`) has eight bands, numbered 0 to 7 here (「帯域 1」 to 「帯域 8」):
//! 0 「低い音」 (a shelf, or a cut with its slope), 1 「中の低い音」 and 2 「中の高い音」 (peaks),
//! 3 「高い音」 (as 0), 4 to 7 four more peaks, heard only while in use. Which rows of the
//! table each band has is `meloet_model::effects::eq4::band`; the screen's copy is
//! `ui/src/components/params/eq.ts`, and the line it draws is the model's
//! (`ui/tests/fixtures/eq-curve-table.json`).
//!
//! Behind the line, the sound that comes out of the EQ: `Telemetry::eq_spectrum`, while the
//! panel shows a built-in EQ and 「スペクトル」 is on (`WorkspaceView::eq_spectrum`).

/// Bands of `Telemetry::eq_spectrum`, low to high.
pub const EQ_SPECTRUM_BANDS: usize = 96;
/// The lower edge of its lowest band and the upper edge of its highest, in Hz: the x axis of
/// the drawn view.
pub const EQ_SPECTRUM_LOWEST_HZ: f64 = 20.0;
pub const EQ_SPECTRUM_HIGHEST_HZ: f64 = 20_000.0;
/// The bands of the EQ.
pub const EQ_BANDS: u8 = 8;

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::{
        Command, EffectKind, EffectsCommand, InsertRef, StepName, StripRef, WorkspaceCommand,
    };

    fn both_ways<T>(v: T, json: serde_json::Value)
    where
        T: serde::Serialize + serde::de::DeserializeOwned + PartialEq + std::fmt::Debug,
    {
        assert_eq!(serde_json::to_value(&v).unwrap(), json);
        assert_eq!(serde_json::from_value::<T>(json).unwrap(), v);
    }

    const INSERT: InsertRef = InsertRef {
        strip: StripRef::Track { id: 3 },
        slot: 1,
    };

    #[test]
    fn the_commands() {
        both_ways(
            Command::Effects(EffectsCommand::SetEqBand {
                insert: INSERT,
                band: 2,
                freq: 2400.0,
                gain: -4.5,
                width: 1.25,
                commit: false,
            }),
            json!({"type": "setEqBand", "insert": {"strip": {"kind": "track", "id": 3}, "slot": 1},
                "band": 2, "freq": 2400.0, "gain": -4.5, "width": 1.25, "commit": false}),
        );
        both_ways(
            Command::Effects(EffectsCommand::AddEqBand {
                insert: INSERT,
                at: Some([300.0, 3.0]),
            }),
            json!({"type": "addEqBand", "insert": {"strip": {"kind": "track", "id": 3}, "slot": 1},
                "at": [300.0, 3.0]}),
        );
        both_ways(
            Command::Effects(EffectsCommand::AddEqBand {
                insert: INSERT,
                at: None,
            }),
            json!({"type": "addEqBand", "insert": {"strip": {"kind": "track", "id": 3}, "slot": 1},
                "at": null}),
        );
        both_ways(
            Command::Effects(EffectsCommand::RemoveEqBand {
                insert: INSERT,
                band: 5,
            }),
            json!({"type": "removeEqBand", "insert": {"strip": {"kind": "track", "id": 3}, "slot": 1},
                "band": 5}),
        );
        both_ways(
            Command::Workspace(WorkspaceCommand::SetEqSpectrum { on: false }),
            json!({"type": "setEqSpectrum", "on": false}),
        );
    }

    #[test]
    fn the_step_names() {
        both_ways(
            StepName::MoveEqBand { band: 2 },
            json!({"kind": "moveEqBand", "band": 2}),
        );
        both_ways(
            StepName::AddEqBand { band: 4 },
            json!({"kind": "addEqBand", "band": 4}),
        );
        both_ways(
            StepName::RemoveEqBand { band: 7 },
            json!({"kind": "removeEqBand", "band": 7}),
        );
        let every = StepName::every_kind();
        for kind in ["moveEqBand", "addEqBand", "removeEqBand"] {
            assert!(
                (every.iter()).any(|n| serde_json::to_value(n).unwrap()["kind"] == kind),
                "{kind}"
            );
        }
    }

    #[test]
    fn a_telemetry_with_the_eq_spectrum_reads_back() {
        let mut t = crate::Telemetry {
            track_peaks: vec![[0.5, 0.25]],
            folder_peaks: vec![[0.1, 0.2]],
            more_return_peaks: vec![[0.3, 0.4]],
            reference_spectrum: Some([9; crate::SPECTRUM_BANDS]),
            eq_spectrum: Some(std::array::from_fn(|i| i as u8)),
            ..crate::Telemetry::default()
        };
        let mut bytes = Vec::new();
        t.encode_into(&mut bytes);
        assert_eq!(bytes.len(), t.encoded_len());
        assert_eq!(crate::Telemetry::decode(&bytes), Ok(t.clone()));
        // The bands come last, after the reference's.
        assert_eq!(bytes[bytes.len() - EQ_SPECTRUM_BANDS..][5], 5);
        let other = crate::Telemetry {
            eq_spectrum: None,
            ..t.clone()
        };
        assert!(!t.same_readings(&other));
        t.reference_spectrum = None;
        t.encode_into(&mut bytes);
        assert_eq!(crate::Telemetry::decode(&bytes), Ok(t));
    }

    /// Writes `ui/tests/fixtures/telemetry-r14m5.{bin,json}`: a message with the reference's
    /// bars and the EQ's, for the screen's decoder.
    #[test]
    fn write_telemetry_fixture() {
        let t = crate::Telemetry {
            track_peaks: vec![[0.5, 0.25]],
            more_return_peaks: vec![[0.25, 0.125]],
            reference_spectrum: Some(std::array::from_fn(|i| (i * 10 + 1) as u8)),
            eq_spectrum: Some(std::array::from_fn(|i| (255 - i * 2) as u8)),
            ..crate::Telemetry::default()
        };
        let mut bytes = Vec::new();
        t.encode_into(&mut bytes);
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../ui/tests/fixtures");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("telemetry-r14m5.bin"), &bytes).unwrap();
        let expected = json!({
            "referenceSpectrum": t.reference_spectrum.unwrap().to_vec(),
            "eqSpectrum": t.eq_spectrum.unwrap().to_vec(),
            "trackPeaks": [0.5, 0.25],
            "moreReturnPeaks": [0.25, 0.125],
        });
        let mut text = serde_json::to_string_pretty(&expected).unwrap();
        text.push('\n');
        std::fs::write(dir.join("telemetry-r14m5.json"), text).unwrap();
    }

    /// Writes `ui/src/bridge/generated/r14m5.ts`, the numbers of the drawn view, and
    /// `ui/tests/fixtures/eq-curve-table.json`: the model's line for several settings at
    /// many frequencies and three rates, for the screen's own arithmetic
    /// (`ui/src/components/params/eq.ts`).
    #[test]
    fn export_eq_numbers_and_curve_table() {
        use meloet_model::effects::eq_curve::{band_db, eq_db};
        use meloet_model::effects::{EffectKind as Model, eq4};
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../ui");
        let dir = root.join("src/bridge/generated");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("r14m5.ts"),
            format!(
                "// Written by `cargo test -p meloet-protocol`. Do not edit this file manually.\n\n\
                 /** The bands of the telemetry's `eqSpectrum`, and the edges of their range in Hz (the x axis of the drawn EQ). */\n\
                 export const EQ_SPECTRUM_BANDS = {EQ_SPECTRUM_BANDS};\n\
                 export const EQ_SPECTRUM_LOWEST_HZ = {EQ_SPECTRUM_LOWEST_HZ:?};\n\
                 export const EQ_SPECTRUM_HIGHEST_HZ = {EQ_SPECTRUM_HIGHEST_HZ:?};\n\
                 /** The bands of the EQ. */\n\
                 export const EQ_BANDS = {EQ_BANDS};\n",
            ),
        )
        .unwrap();
        let defaults: Vec<f32> = Model::Eq4.params().iter().map(|p| p.default).collect();
        let with = |sets: &[(u32, f32)]| {
            let mut v = defaults.clone();
            for &(param, value) in sets {
                v[param as usize] = value;
            }
            v
        };
        let x = |e: u32, p: u32| eq4::extra(e, p);
        let settings = [
            defaults.clone(),
            with(&[
                (eq4::LOW_GAIN, -6.0),
                (eq4::LOW_MID_GAIN, 4.5),
                (eq4::LOW_MID_WIDTH, 0.3),
                (eq4::HIGH_MID_FREQ, 2400.0),
                (eq4::HIGH_MID_GAIN, -12.0),
                (eq4::HIGH_GAIN, 18.0),
                (eq4::HIGH_FREQ, 16000.0),
            ]),
            with(&[
                (eq4::LOW_CUT, 1.0),
                (eq4::LOW_SLOPE, 3.0),
                (eq4::LOW_FREQ, 80.0),
                (eq4::LOW_GAIN, 9.0),
                (eq4::HIGH_CUT, 1.0),
                (eq4::HIGH_SLOPE, 0.0),
                (eq4::HIGH_FREQ, 7000.0),
                (x(0, eq4::ON), 1.0),
                (x(0, eq4::GAIN), 6.0),
                (x(2, eq4::ON), 1.0),
                (x(2, eq4::FREQ), 19000.0),
                (x(2, eq4::GAIN), -18.0),
                (x(2, eq4::WIDTH), 4.0),
                (x(3, eq4::GAIN), 12.0),
            ]),
            with(&[
                (eq4::LOW_CUT, 1.0),
                (eq4::LOW_SLOPE, 1.0),
                (eq4::LOW_FREQ, 1000.0),
                (eq4::HIGH_CUT, 1.0),
                (eq4::HIGH_SLOPE, 2.0),
                (eq4::HIGH_FREQ, 1000.0),
                (x(1, eq4::ON), 1.0),
                (x(1, eq4::FREQ), 20.0),
                (x(1, eq4::GAIN), 18.0),
                (x(1, eq4::WIDTH), 0.2),
            ]),
        ];
        let freqs: Vec<f64> = (0..=60)
            .map(|i| 20.0 * 1000f64.powf(f64::from(i) / 60.0))
            .chain([21_000.0, 23_000.0])
            .collect();
        let rates = [44_100.0, 48_000.0, 96_000.0];
        let table: Vec<serde_json::Value> = (settings.iter())
            .map(|values| {
                let curves: Vec<serde_json::Value> = (rates.iter())
                    .map(|&rate| {
                        json!({
                            "rate": rate,
                            "db": freqs.iter().map(|&f| eq_db(values, f, rate)).collect::<Vec<_>>(),
                            "bands": (0..eq4::BANDS)
                                .map(|b| freqs.iter().map(|&f| band_db(values, b, f, rate)).collect::<Vec<_>>())
                                .collect::<Vec<_>>(),
                        })
                    })
                    .collect();
                json!({ "values": values, "curves": curves })
            })
            .collect();
        let mut text =
            serde_json::to_string(&json!({ "freqs": freqs, "settings": table })).unwrap();
        text.push('\n');
        std::fs::write(root.join("tests/fixtures/eq-curve-table.json"), text).unwrap();
        assert_eq!(EffectKind::ALL[0], EffectKind::Eq4);
    }
}
