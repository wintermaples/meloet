//! The keys set in 「キーの一覧」, a meloet setting, not a step.

use meloet_protocol::Shortcut;

use super::*;
use meloet_protocol::WorkspaceCommand;

fn cmd(m: &mut Model, command: impl Into<Command>) -> Vec<Effect> {
    m.handle(Input::Command(command.into()))
}

fn set(id: &str, key: Option<&str>) -> Command {
    Command::Workspace(WorkspaceCommand::SetShortcut {
        id: id.into(),
        key: key.map(str::to_owned),
    })
}

fn kept(effects: &[Effect]) -> Vec<&Settings> {
    (effects.iter())
        .filter_map(|e| match e {
            Effect::SaveSettings(s) => Some(&**s),
            _ => None,
        })
        .collect()
}

fn shown(m: &Model) -> Vec<(String, String)> {
    (m.view().workspace.shortcuts.into_iter())
        .map(|Shortcut { id, key }| (id, key))
        .collect()
}

#[test]
fn a_key_is_kept_shown_and_given_back() {
    let mut m = Model::new(Settings::default());
    assert!(shown(&m).is_empty());
    let effects = cmd(&mut m, set("menu.importMidi", Some("Mod+Shift+I")));
    let [saved] = kept(&effects)[..] else {
        panic!("{effects:?}");
    };
    assert_eq!(saved.shortcuts.view().len(), 1);
    assert_eq!(
        shown(&m),
        [("menu.importMidi".into(), "Mod+Shift+I".into())]
    );
    assert!(kept(&cmd(&mut m, set("menu.importMidi", Some("Mod+Shift+I")))).is_empty());
    assert!(
        kept(&cmd(&mut m, set("menu.mixer", Some("Mod+Shift+I")))).is_empty(),
        "a key another id has"
    );
    assert_eq!(
        kept(&cmd(&mut m, set("menu.mixer", Some("Shift+X")))).len(),
        1
    );
    assert_eq!(kept(&cmd(&mut m, set("menu.importMidi", None))).len(), 1);
    assert_eq!(shown(&m), [("menu.mixer".into(), "Shift+X".into())]);
    assert_eq!(
        kept(&cmd(
            &mut m,
            Command::Workspace(WorkspaceCommand::ResetShortcuts)
        ))
        .len(),
        1
    );
    assert!(
        kept(&cmd(
            &mut m,
            Command::Workspace(WorkspaceCommand::ResetShortcuts)
        ))
        .is_empty()
    );
    assert!(shown(&m).is_empty());
    assert_eq!(m.view().history.total, 0, "no step");
}

#[test]
fn the_keys_come_from_the_settings_and_go_back_into_them() {
    let mut settings = Settings::default();
    settings.shortcuts.set("menu.loop", Some("Mod+L"));
    let mut m = Model::new(settings);
    assert_eq!(shown(&m), [("menu.loop".into(), "Mod+L".into())]);
    cmd(&mut m, set("menu.metronome", Some("Mod+M")));
    assert_eq!(m.settings().shortcuts.view().len(), 2);
}

#[test]
fn the_settings_on_disk_keep_them() {
    let dir = crate::settings::temp_dir("shortcuts");
    std::fs::write(
        dir.join("settings.json"),
        r#"{"version":1,"output":null,"scale":100,
            "shortcuts":{"menu.loop":"Mod+L","newer.shape":[1,2]}}"#,
    )
    .unwrap();
    let read = crate::settings::load(&dir);
    assert_eq!(read.shortcuts.view().len(), 1);
    crate::settings::save(&dir, &read).unwrap();
    let text = std::fs::read_to_string(dir.join("settings.json")).unwrap();
    let value: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(
        value["shortcuts"],
        serde_json::json!({"menu.loop": "Mod+L", "newer.shape": [1, 2]})
    );
    crate::settings::save(&dir, &Settings::default()).unwrap();
    let text = std::fs::read_to_string(dir.join("settings.json")).unwrap();
    assert!(!text.contains("shortcuts"), "left out when there are none");
}
