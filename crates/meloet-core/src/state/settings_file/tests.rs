//! 「設定を書き出す…」 and 「設定を読み込む…」 as the rules see them.

use std::path::PathBuf;

use meloet_protocol::{Command, StatusMessage, WorkspaceCommand};
use meloet_testkit::absolute;

use super::super::tests::{HP_NODE, playing};
use super::super::{Effect, Input, Model};
use crate::settings::Settings;
use crate::settings_file::tests::{kept_favorites, kept_presets, mine};
use crate::settings_file::{SettingsFile, from_text, to_text};

fn cmd(m: &mut Model, command: impl Into<Command>) -> Vec<Effect> {
    m.handle(Input::Command(command.into()))
}

fn status(m: &Model) -> Option<StatusMessage> {
    m.view().status.message
}

fn saved(effects: &[Effect]) -> Vec<Settings> {
    (effects.iter())
        .filter_map(|e| match e {
            Effect::SaveSettings(s) => Some((**s).clone()),
            _ => None,
        })
        .collect()
}

fn file_of_mine() -> SettingsFile {
    let text = to_text(
        &mine(),
        &kept_favorites(),
        &kept_presets(),
        &Default::default(),
        &Default::default(),
    )
    .unwrap();
    from_text(&text).unwrap()
}

#[test]
fn export_asks_for_a_place_and_writes_the_file_with_no_step() {
    let mut m = playing();
    assert_eq!(
        cmd(&mut m, Command::Workspace(WorkspaceCommand::ExportSettings)),
        [Effect::PickSettingsExport { again: None }]
    );
    assert!(m.handle(Input::SettingsExportPicked(None)).is_empty());
    let effects = m.handle(Input::SettingsExportPicked(Some("/home/me/mine".into())));
    let [Effect::WriteSettingsFile { path, text }] = effects.as_slice() else {
        panic!("{effects:?}");
    };
    assert_eq!(path, &PathBuf::from("/home/me/mine.json"));
    let read = from_text(text).unwrap();
    assert_eq!(read.settings.unwrap().scale, m.settings().scale);
    assert!(!text.contains(HP_NODE), "the output chosen is not in it");
    m.handle(Input::SettingsExportWritten(true));
    assert_eq!(status(&m), Some(StatusMessage::SettingsExported));
    m.handle(Input::SettingsExportWritten(false));
    assert_eq!(status(&m), Some(StatusMessage::SettingsNotExported));
    assert_eq!(m.view().history.total, 0, "no step");
}

/// A name typed without its ending (GTK's window puts none on) whose `.json` is there: the
/// window asked only about the name typed, so it is shown again with the ending, to ask.
#[test]
fn a_settings_file_there_under_the_ending_added_is_not_written_over_unasked() {
    let dir = meloet_testkit::temp_dir("settings-export-again");
    let there = dir.join("mine.json");
    std::fs::write(&there, "{}").unwrap();
    let mut m = playing();
    let effects = m.handle(Input::SettingsExportPicked(Some(dir.join("mine"))));
    assert_eq!(
        effects,
        [Effect::PickSettingsExport {
            again: Some(there.clone())
        }]
    );
    // Asked by the window and agreed to: written over.
    let effects = m.handle(Input::SettingsExportPicked(Some(there.clone())));
    assert!(
        matches!(effects.as_slice(), [Effect::WriteSettingsFile { path, .. }] if *path == there),
        "{effects:?}"
    );
    // Another name with no file of it: written at once.
    let effects = m.handle(Input::SettingsExportPicked(Some(dir.join("other"))));
    assert!(
        matches!(effects.as_slice(), [Effect::WriteSettingsFile { path, .. }]
            if *path == dir.join("other.json")),
        "{effects:?}"
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn import_takes_the_file_keeps_it_once_and_leaves_the_output() {
    let mut m = playing();
    let output = m.settings().output.clone();
    assert!(output.is_some());
    assert_eq!(
        cmd(&mut m, Command::Workspace(WorkspaceCommand::ImportSettings)),
        [Effect::PickSettingsImport]
    );
    assert!(m.handle(Input::SettingsImportPicked(None)).is_empty());
    let place = PathBuf::from("/home/me/meloet-settings.json");
    assert_eq!(
        m.handle(Input::SettingsImportPicked(Some(place.clone()))),
        [Effect::ReadSettingsFile(place)]
    );

    let effects = m.handle(Input::SettingsFileRead(Some(Box::new(file_of_mine()))));
    assert!(
        matches!(effects.first(), Some(Effect::SaveSettings(_))),
        "kept before the stream opens again: {effects:?}"
    );
    let kept = saved(&effects);
    assert_eq!(kept.len(), 1, "kept once");
    let now = m.settings();
    assert_eq!(*now, kept[0]);
    let wanted = mine();
    assert_eq!(now.output, output, "the output chosen stays");
    assert_eq!(now.sound.input, crate::settings::InputChoice::Pc);
    assert!(!now.pack_fetch);
    assert_eq!(now.scale, wanted.scale);
    assert_eq!(now.theme, wanted.theme);
    assert_eq!(now.note_glow, wanted.note_glow);
    assert_eq!(now.export_artist, wanted.export_artist);
    assert_eq!(now.spectrum, wanted.spectrum);
    assert_eq!(now.lyrics, wanted.lyrics);
    assert_eq!(now.language, wanted.language);
    assert_eq!(now.metronome, wanted.metronome);
    assert_eq!(now.click, wanted.click);
    assert_eq!(now.count_in_bars, wanted.count_in_bars);
    assert_eq!(now.velocity_fixed, wanted.velocity_fixed);
    assert_eq!(now.fixed_velocity, wanted.fixed_velocity);
    assert_eq!(now.overdub, wanted.overdub);
    assert_eq!(now.ai_link, wanted.ai_link);
    assert_eq!(now.check_updates, wanted.check_updates);
    assert_eq!(now.favorites, wanted.favorites);
    assert_eq!(now.plugin_places, wanted.plugin_places);
    assert_eq!(now.shelf, wanted.shelf);
    assert_eq!(now.tuner, wanted.tuner);
    assert_eq!(
        now.shortcuts, wanted.shortcuts,
        "with what a newer meloet wrote"
    );
    assert_eq!(now.sound.buffer, wanted.sound.buffer);
    assert_eq!(now.sound.sample_rate, wanted.sound.sample_rate);
    assert_eq!(now.sound.record_format, wanted.sound.record_format);
    assert_eq!(now.sound.manual_latency_us, wanted.sound.manual_latency_us);

    assert!(effects.contains(&Effect::AiLink(true)));
    assert!(
        (effects.iter())
            .any(|e| matches!(e, Effect::OpenOutput { node_name } if node_name == HP_NODE)),
        "the buffer and the rate asked for again"
    );
    assert!(effects.contains(&Effect::SavePluginFavorites(Box::new(kept_favorites()))));
    assert!(effects.contains(&Effect::SavePresets(Box::new(kept_presets()))));
    assert_eq!(status(&m), Some(StatusMessage::SettingsImported));

    let view = m.view();
    assert_eq!(view.workspace.theme, wanted.theme);
    assert_eq!(view.library.favorites.list.len(), 1);
    assert_eq!(view.presets.user.len(), 1);
    assert_eq!(view.history.total, 0, "no step");
}

#[test]
fn a_file_that_does_not_read_changes_nothing() {
    let mut m = playing();
    let before = m.settings();
    let effects = m.handle(Input::SettingsFileRead(None));
    assert!(effects.is_empty(), "{effects:?}");
    assert_eq!(m.settings(), before);
    assert_eq!(status(&m), Some(StatusMessage::SettingsUnreadable));
}

#[test]
fn a_part_the_file_does_not_have_stays() {
    let mut m = playing();
    let before = m.settings();
    let file = SettingsFile {
        presets: Some(kept_presets()),
        ..SettingsFile::default()
    };
    let effects = m.handle(Input::SettingsFileRead(Some(Box::new(file))));
    assert_eq!(saved(&effects), [(*before).clone()]);
    assert!(effects.contains(&Effect::SavePresets(Box::new(kept_presets()))));
    assert!(
        !(effects.iter()).any(|e| matches!(e, Effect::SavePluginFavorites(_))),
        "{effects:?}"
    );
}

#[test]
fn places_come_as_added_by_hand_and_places_that_go_are_taken_away() {
    let mut m = playing();
    m.handle(Input::PluginPlacePicked(Some(absolute("/home/me/Plugins"))));
    m.handle(Input::PluginPlacePicked(Some(absolute("/home/me/Old"))));
    let mut file = file_of_mine();
    file.settings.as_mut().unwrap().plugin_places = vec![
        absolute("/opt/more"),
        absolute("/home/me/Plugins"),
        "relative".into(),
    ];
    m.handle(Input::SettingsFileRead(Some(Box::new(file))));
    let places = vec![absolute("/home/me/Plugins"), absolute("/opt/more")];
    assert_eq!(m.settings().plugin_places, places);
    let shown: Vec<_> = (m.view().plugins.places.into_iter())
        .filter(|p| p.added)
        .map(|p| p.path)
        .collect();
    let places: Vec<_> = places.iter().map(|p| p.display().to_string()).collect();
    assert_eq!(shown, places);
}

#[test]
fn the_pane_sizes_of_the_file_are_taken() {
    let mut s = mine();
    s.panes.right = Some(400.0);
    let text = to_text(
        &s,
        &kept_favorites(),
        &kept_presets(),
        &Default::default(),
        &Default::default(),
    )
    .unwrap();
    let file = from_text(&text).unwrap();
    let mut m = playing();
    assert_eq!(m.settings().panes.right, None);
    m.handle(Input::SettingsFileRead(Some(Box::new(file))));
    assert_eq!(m.settings().panes.right, Some(400.0));
}
