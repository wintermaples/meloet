use std::path::PathBuf;
use std::sync::Arc;

use meloet_model::effects::EffectKind;
use meloet_model::{BuiltinInstrument, PluginRef};
use meloet_plugin::PluginRole;
use meloet_protocol::{ClickSound, ClickWhen, Language, RecordFormat, Theme};

use super::*;
use crate::settings::{MeasuredLatency, temp_dir};

/// Settings that differ from the defaults in every field.
pub(crate) fn mine() -> Settings {
    let mut s = Settings {
        output: Some("alsa:usb".into()),
        output_name: Some("USB の音".into()),
        scale: 125,
        theme: Theme::PinkDark,
        note_glow: false,
        export_artist: "わたし".into(),
        spectrum: false,
        language: Some(Language::En),
        metronome: true,
        count_in_bars: 2,
        velocity_fixed: true,
        fixed_velocity: 64,
        overdub: true,
        ai_link: true,
        check_updates: false,
        favorites: vec![BuiltinInstrument::Organ],
        plugin_places: vec![PathBuf::from("/home/me/Plugins")],
        pack_fetch: true,
        tuner: true,
        render_threads: crate::render_threads::RenderThreads::Count(3),
        ..Settings::default()
    };
    s.lyrics.lane = true;
    s.lyrics.big = false;
    s.click.volume_db = -6.0;
    s.click.sound = ClickSound::Cowbell;
    s.click.when = ClickWhen::RecordingOnly;
    s.sound.input = Some("alsa:mic".into());
    s.sound.buffer = 512;
    s.sound.sample_rate = 44_100;
    s.sound.record_format = RecordFormat::ALL[0];
    s.sound.manual_latency_us = Some(12_000);
    s.sound.measured = vec![MeasuredLatency {
        output: "alsa:usb".into(),
        input: "alsa:mic".into(),
        sample_rate: 48_000,
        x_us: 900,
        at_ms: 1,
    }];
    s.shelf.plugin_formats = vec!["vst3:0123".into()];
    s.shortcuts = crate::shortcuts::Shortcuts::from_disk(
        serde_json::from_str(r#"{"menu.mixer": "Shift+M", "newer.shape": {"keys": ["Mod+1"]}}"#)
            .unwrap(),
    );
    s
}

pub(crate) fn kept_favorites() -> PluginFavorites {
    let mut favorites = PluginFavorites::default();
    let plugin = PluginRef::new(
        "vst3:0123",
        "Surge XT",
        "Surge Synth Team",
        "/usr/lib/vst3/x",
    )
    .with_state(vec![1, 2, 3].into());
    favorites.add(
        "太いベース".into(),
        Some("ベース".into()),
        PluginRole::Instrument,
        Arc::new(plugin),
    );
    favorites
}

pub(crate) fn kept_presets() -> UserPresets {
    let mut presets = UserPresets::default();
    let kind = EffectKind::Compressor;
    let values = (kind.params().iter().enumerate())
        .map(|(i, p)| (i as u32, p.default))
        .collect();
    presets.keep(kind, "いつもの".into(), values);
    presets
}

/// What the file leaves out, as the defaults have it.
fn without_this_pc(mut s: Settings) -> Settings {
    let d = Settings::default();
    s.output = d.output;
    s.output_name = d.output_name;
    s.sound.input = d.sound.input;
    s.sound.measured = d.sound.measured;
    s.pack_fetch = d.pack_fetch;
    s.render_threads = d.render_threads;
    s
}

#[test]
fn what_is_written_reads_back_without_the_devices_of_this_pc() {
    let text = to_text(
        &mine(),
        &kept_favorites(),
        &kept_presets(),
        &Default::default(),
        &Default::default(),
    )
    .unwrap();
    for left_out in [
        "alsa:usb",
        "alsa:mic",
        "USB の音",
        "pack_fetch",
        "measured",
        "render_threads",
    ] {
        assert!(!text.contains(left_out), "{left_out} in {text}");
    }
    let read = from_text(&text).unwrap();
    assert_eq!(read.settings, Some(without_this_pc(mine())));
    assert_eq!(read.plugin_favorites, Some(kept_favorites()));
    assert_eq!(read.presets, Some(kept_presets()));
}

#[test]
fn it_is_written_whole_and_written_over() {
    let dir = temp_dir("settings-file");
    let path = dir.join(FILE_NAME);
    std::fs::write(&path, "old").unwrap();
    let text = to_text(
        &mine(),
        &kept_favorites(),
        &kept_presets(),
        &Default::default(),
        &Default::default(),
    )
    .unwrap();
    write(&path, &text).unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
    let names: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten().collect();
    assert_eq!(names.len(), 1, "no temporary file left");
    assert!(read(&path).is_some());
    assert!(write(&dir.join("no folder").join(FILE_NAME), &text).is_err());
}

#[test]
fn what_is_not_a_meloet_settings_file_does_not_read() {
    let dir = temp_dir("settings-file-bad");
    assert_eq!(read(&dir.join("not there.json")), None);
    for text in [
        "",
        "not json",
        "[]",
        r#"{"version": 1}"#,
        r#"{"meloet": "song", "version": 1}"#,
        r#"{"meloet": "settings"}"#,
        r#"{"meloet": "settings", "version": 0}"#,
        r#"{"meloet": "settings", "version": 1, "settings": []}"#,
        r#"{"meloet": "settings", "version": 1, "pluginFavorites": "x"}"#,
        r#"{"meloet": "settings", "version": 1, "presets": {"effects": 3}}"#,
    ] {
        assert_eq!(from_text(text), None, "{text}");
    }
}

#[test]
fn a_newer_file_gives_what_this_meloet_knows() {
    let text = r#"{
        "meloet": "settings", "version": 3, "something_new": true,
        "settings": {"scale": 125, "theme": "lightNew", "metronome": true, "later": [1],
            "output": "alsa:there", "pack_fetch": true, "count_in_bars": "two"},
        "pluginFavorites": {"categories": [], "favorites": [], "stars": 5},
        "presets": {"effects": {"compressor": [{"name": "a", "params": {}}],
            "laterEffect": [{"name": "b"}]}}
    }"#;
    let read = from_text(text).unwrap();
    let settings = read.settings.unwrap();
    assert_eq!(settings.scale, 125);
    assert!(settings.metronome);
    assert_eq!(settings.theme, Theme::default(), "a name it does not know");
    assert_eq!(settings.count_in_bars, Settings::default().count_in_bars);
    assert_eq!(settings.output, None);
    assert!(!settings.pack_fetch);
    assert_eq!(read.plugin_favorites, Some(PluginFavorites::default()));
    let presets = read.presets.unwrap();
    assert_eq!(presets.of(EffectKind::Compressor).len(), 1);
}

#[test]
fn a_part_the_file_does_not_have_is_none() {
    let read = from_text(r#"{"meloet": "settings", "version": 1}"#).unwrap();
    assert_eq!(read, SettingsFile::default());
}
