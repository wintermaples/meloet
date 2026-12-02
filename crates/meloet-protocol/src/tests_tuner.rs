//! The tuner: its switch, and its reading in the telemetry's mic meters
//! (telemetry version 6).

use serde_json::{Value, json};

use super::*;

fn to_json<T: serde::Serialize>(v: &T) -> Value {
    serde_json::to_value(v).unwrap()
}

#[test]
fn the_switch() {
    let on = Command::Workspace(WorkspaceCommand::SetTuner { on: true });
    assert_eq!(to_json(&on), json!({"type": "setTuner", "on": true}));
    assert_eq!(
        serde_json::from_value::<Command>(json!({"type": "setTuner", "on": false})).unwrap(),
        Command::Workspace(WorkspaceCommand::SetTuner { on: false })
    );
    let state = to_json(&tests::sample_state());
    assert_eq!(state["workspace"]["tuner"], json!(false));
}

#[test]
fn the_nearest_note_and_its_cents() {
    let of = |note: f64| MicPitch::of_note(note).map(|p| (p.note, p.cents));
    assert_eq!(of(69.0), Some((69, 0)));
    assert_eq!(of(69.12), Some((69, 12)));
    assert_eq!(of(68.88), Some((69, -12)));
    // Half way: the note above, 50 under it.
    assert_eq!(of(60.5), Some((61, -50)));
    assert_eq!(of(60.4949), Some((60, 49)));
    assert_eq!(of(127.4), Some((127, 40)));
    assert_eq!(of(-0.4), Some((0, -40)));
    assert_eq!(of(127.6), None);
    assert_eq!(of(f64::NAN), None);
}

#[test]
fn a_mic_meter_carries_the_pitch_in_its_last_bytes() {
    let mic = |pitch| MicMeter {
        track: 9,
        peak: [0.5, 0.5],
        clipped: true,
        stereo: false,
        pitch,
        pitch_ago_ms: None,
    };
    let mut b = Vec::new();
    for (pitch, bytes) in [
        (None, [0b001, 0, 0, 0xFF]),
        (
            Some(MicPitch {
                note: 69,
                cents: 12,
            }),
            [0b101, 69, 12, 0xFF],
        ),
        (
            Some(MicPitch {
                note: 40,
                cents: -50,
            }),
            [0b101, 40, 0xCE, 0xFF],
        ),
        (Some(MicPitch { note: 0, cents: 0 }), [0b101, 0, 0, 0xFF]),
    ] {
        let t = Telemetry {
            mics: vec![mic(pitch)],
            ..Telemetry::default()
        };
        t.encode_into(&mut b);
        assert_eq!(b.len(), TELEMETRY_HEADER_LEN + TELEMETRY_MIC_LEN);
        let at = TELEMETRY_HEADER_LEN + 12;
        assert_eq!(b[at..at + 4], bytes, "{pitch:?}");
        assert_eq!(Telemetry::decode(&b).unwrap(), t);
    }
    // A change of the reading alone is sent.
    let a = Telemetry {
        mics: vec![mic(Some(MicPitch {
            note: 69,
            cents: 12,
        }))],
        ..Telemetry::default()
    };
    let b = Telemetry {
        mics: vec![mic(Some(MicPitch {
            note: 69,
            cents: 13,
        }))],
        ..Telemetry::default()
    };
    assert!(!a.same_readings(&b));
}
