//! The shapes protocol 40 changed (2026-11-28): the drum patterns moved from the shelf into the
//! piano roll's 「パターン ▾」, with the notes they leave out on a kit that lacks their keys.

use serde_json::{Value, json};

use super::*;

fn to_json<T: serde::Serialize>(v: &T) -> Value {
    serde_json::to_value(v).unwrap()
}

fn both_ways<T>(v: T, json: Value)
where
    T: serde::Serialize + serde::de::DeserializeOwned + PartialEq + std::fmt::Debug,
{
    assert_eq!(to_json(&v), json);
    assert_eq!(serde_json::from_value::<T>(json).unwrap(), v);
}

#[test]
fn the_version() {
    assert_eq!(PROTOCOL_VERSION, 40);
}

#[test]
fn the_patterns_of_the_piano_roll() {
    both_ways(
        Command::PlayPattern {
            id: "shuffle".into(),
            track: Some(3),
        },
        json!({"type": "playPattern", "id": "shuffle", "track": 3}),
    );
    both_ways(
        Command::PlayPattern {
            id: "shuffle".into(),
            track: None,
        },
        json!({"type": "playPattern", "id": "shuffle", "track": null}),
    );
    both_ways(
        Command::AddPattern {
            take: Some(6),
            id: "tomFill".into(),
            start: 7680,
        },
        json!({"type": "addPattern", "take": 6, "id": "tomFill", "start": 7680}),
    );
    both_ways(
        Command::AddPattern {
            take: None,
            id: "breakbeat".into(),
            start: 0,
        },
        json!({"type": "addPattern", "take": null, "id": "breakbeat", "start": 0}),
    );
    for gone in ["shelfSelectPattern", "placePattern"] {
        assert!(
            serde_json::from_value::<Command>(json!({"type": gone, "id": "eightBeat"})).is_err(),
            "{gone}"
        );
    }
    assert_eq!(
        to_json(&PatternGroup::ALL),
        json!(["basic", "rockPop", "dance", "funkHipHop", "world", "fill"])
    );
    let state = to_json(&tests::sample_state());
    assert_eq!(
        state["pianoRoll"]["patterns"],
        json!([{"id": "eightBeat", "group": "basic", "bars": 1}])
    );
    assert_eq!(
        state["pianoRoll"]["patternSample"],
        json!({"id": "eightBeat", "playing": null})
    );
    for gone in ["patterns", "selectedPattern", "patternSample"] {
        assert!(state["shelf"].get(gone).is_none(), "{gone}");
    }
    // The step keeps its name.
    both_ways(StepName::PlacePattern, json!({"kind": "placePattern"}));
}

#[test]
fn the_keys_a_kit_does_not_have() {
    both_ways(
        StatusMessage::PatternKeysMissing { count: 8 },
        json!({"id": "patternKeysMissing", "count": 8}),
    );
}
