//! Step input: the switch, the arrows, and the switch in the piano roll's view.

use serde_json::{Value, json};

use super::*;

fn both_ways<T>(v: T, json: Value)
where
    T: serde::Serialize + serde::de::DeserializeOwned + PartialEq + std::fmt::Debug,
{
    assert_eq!(serde_json::to_value(&v).unwrap(), json);
    assert_eq!(serde_json::from_value::<T>(json).unwrap(), v);
}

#[test]
fn the_switch_and_the_arrows() {
    both_ways(
        Command::Notes(NotesCommand::SetStepInput { on: true }),
        json!({"type": "setStepInput", "on": true}),
    );
    both_ways(
        Command::Notes(NotesCommand::StepPlayLine { forward: false }),
        json!({"type": "stepPlayLine", "forward": false}),
    );
}

#[test]
fn the_switch_is_in_the_piano_roll_view() {
    let view = PianoRollView {
        take: None,
        selected_notes: Vec::new(),
        selected_controls: Vec::new(),
        grid: Grid {
            division: 8,
            triplet: true,
        },
        scale: MusicalScale {
            root: 0,
            mode: ScaleMode::Major,
            lock: false,
            highlight: true,
        },
        quantize: QuantizeSettings {
            division: 16,
            triplet: false,
            strength: 100,
            swing: 0,
            align: QuantizeAlign::Start,
        },
        clipboard_notes: 0,
        patterns: Vec::new(),
        pattern_sample: None,
        voice: None,
        step_input: true,
        compare: None,
        grooves: GroovesView::default(),
        habit: crate::HabitView::default(),
        replay: None,
        pedal: crate::PedalFixView::default(),
        ear: None,
    };
    let json = serde_json::to_value(&view).unwrap();
    assert_eq!(json["stepInput"], json!(true));
    assert_eq!(serde_json::from_value::<PianoRollView>(json).unwrap(), view);
}
