//! Joining audio clips (user): the same intent as for keys clips, and
//! 「つなげています…」 in the section `audioWork` while the file is written.

use serde_json::{Value, json};

use super::*;

fn to_json<T: serde::Serialize>(v: &T) -> Value {
    serde_json::to_value(v).unwrap()
}

#[test]
fn joining_is_said_in_audio_work() {
    let joining = AudioWorkView {
        jobs: Vec::new(),
        bounce: None,
        joining: true,
    };
    let shape = json!({"jobs": [], "bounce": null, "joining": true});
    assert_eq!(to_json(&joining), shape);
    assert_eq!(
        serde_json::from_value::<AudioWorkView>(shape).unwrap(),
        joining
    );
    let state = to_json(&tests::sample_state());
    assert_eq!(state["audioWork"]["joining"], json!(false));
    assert_eq!(
        to_json(&Command::Arrange(ArrangeCommand::JoinClips {
            clips: vec![4, 9]
        })),
        json!({"type": "joinClips", "clips": [4, 9]})
    );
}
