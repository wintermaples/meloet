use meloet_model::mixer::{self, Bus, Gain};
use meloet_model::{InstrumentRef, PluginPlace, PluginRef, edit};

use super::*;
use crate::settings::temp_dir;

const SURGE: &str = "vst3:0123456789ABCDEF0123456789ABCDEF";
const COMP: &str = "lv2:urn:zamaudio:ZamComp";
const T1: TrackId = TrackId(1);

fn plugin(key: &str, state: &[u8]) -> Arc<PluginRef> {
    Arc::new(PluginRef::new(key, "Plug", "Maker", "/usr/lib/plug").with_state(state.into()))
}

/// Track 1 sounds with Surge XT (state "S\0\xff"), has a compressor plugin (state "C0") in
/// slot 1 and a reverb in slot 3, its fader at −6 dB.
fn song() -> Song {
    let strip = StripId::Track(T1);
    let mut song = Song::new_default();
    let doc = &song.doc;
    let surge = InstrumentRef::Plugin(plugin(SURGE, b"S\0\xff"));
    let doc = edit::set_instrument(doc, T1, surge).unwrap().doc;
    let doc = mixer::add_plugin_effect(&doc, strip, 1, plugin(COMP, b"C0"));
    let doc = doc.unwrap().doc;
    let doc = mixer::add_effect(&doc, strip, 3, meloet_model::effects::EffectKind::Reverb);
    let doc = doc.unwrap().doc;
    let doc = mixer::set_gain(&doc, strip, Gain::from_db(-6.0))
        .unwrap()
        .doc;
    song.doc = doc;
    song
}

fn kept() -> Templates {
    let s = song();
    let mut t = Templates::default();
    let track = of_track(&s.doc, T1, Language::Ja).unwrap();
    t.keep("いつもの".into(), TemplateKind::Track, track);
    let chain = of_chain(&s.doc, StripId::Track(T1), Language::Ja).unwrap();
    t.keep("並び".into(), TemplateKind::Chain, chain);
    t.keep(
        "バンド".into(),
        TemplateKind::Song,
        of_song(&s, Language::Ja),
    );
    t
}

#[test]
fn names_are_trimmed_and_at_most_forty_characters() {
    assert_eq!(name_of("  歌  ").as_deref(), Some("歌"));
    assert_eq!(name_of(" \t "), None);
    let long = "あ".repeat(TEMPLATE_NAME_MAX + 3);
    assert_eq!(
        name_of(&long).map(|n| n.chars().count()),
        Some(TEMPLATE_NAME_MAX)
    );
}

#[test]
fn a_track_template_holds_the_track_and_a_chain_its_effects_from_slot_one() {
    let t = kept();
    let track = t.get(1).unwrap().track().unwrap();
    assert_eq!(track.channel.gain, Gain::from_db(-6.0));
    assert!(t.get(1).unwrap().chain().is_none());
    let chain = t.get(2).unwrap().chain().unwrap();
    assert_eq!(chain.len(), 2);
    assert_eq!(&*chain[0].plugin_ref().unwrap().state, b"C0");
    let view = t.view();
    let effects: Vec<_> = view.list.iter().map(|v| (v.kind, v.effects)).collect();
    assert_eq!(
        effects,
        [
            (TemplateKind::Track, 0),
            (TemplateKind::Chain, 2),
            (TemplateKind::Song, 0)
        ]
    );
}

#[test]
fn the_same_name_of_the_same_kind_is_written_over_in_its_place() {
    let mut t = kept();
    let s = song();
    let again = of_chain(&s.doc, StripId::Master, Language::Ja).unwrap();
    assert_eq!(t.keep("並び".into(), TemplateKind::Chain, again), 2);
    assert_eq!(t.get(2).unwrap().chain().unwrap().len(), 1);
    let other = of_chain(&s.doc, StripId::Master, Language::Ja).unwrap();
    assert_eq!(t.keep("いつもの".into(), TemplateKind::Chain, other), 4);
    assert!(t.remove(4));
    assert!(!t.remove(4));
    assert_eq!(t.list().len(), 3);
}

#[test]
fn no_chain_of_a_strip_with_no_effect_and_no_track_that_is_not_there() {
    let s = Song::new_default();
    assert!(of_chain(&s.doc, StripId::Track(T1), Language::Ja).is_none());
    assert!(of_track(&s.doc, TrackId(77), Language::Ja).is_none());
    assert!(of_chain(&s.doc, StripId::Return(Bus::A), Language::Ja).is_some());
}

#[test]
fn the_file_reads_back_with_the_plugin_states() {
    let dir = temp_dir("templates");
    let t = kept();
    save(&dir, &t).unwrap();
    let read = load(&dir);
    assert_eq!(read.view(), t.view());
    for (a, b) in read.list().iter().zip(t.list()) {
        assert_eq!(a.song.doc.tracks, b.song.doc.tracks);
        assert_eq!(a.song.doc.master, b.song.doc.master);
        assert_eq!(a.song.doc.timeline, b.song.doc.timeline);
    }
    let track = read.get(1).unwrap().track().unwrap();
    let place = PluginPlace::Instrument(track.id);
    let doc = &read.get(1).unwrap().song.doc;
    assert_eq!(&*doc.plugin(place).unwrap().state, b"S\0\xff");
    let names: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten().collect();
    assert_eq!(names.len(), 1, "no temporary file left");
}

#[test]
fn a_template_that_does_not_read_is_left_out() {
    let mut value = to_value(&kept()).unwrap();
    let list = value["templates"].as_array_mut().unwrap();
    list[0]["song"]["version"] = serde_json::json!(99);
    list[1]["name"] = serde_json::json!("  ");
    list.push(serde_json::json!({"name": "x", "kind": "song", "song": "not a song"}));
    let read = from_value(value).unwrap();
    let names: Vec<_> = read.list().iter().map(|t| t.name.as_str()).collect();
    assert_eq!(names, ["バンド"]);
    assert!(from_value(serde_json::json!({"version": 2, "templates": []})).is_none());
    assert_eq!(load(&temp_dir("templates-none")), Templates::default());
}

#[test]
fn a_template_this_meloet_does_not_read_is_written_back_as_it_was() {
    let dir = temp_dir("templates-newer");
    let mut value = to_value(&kept()).unwrap();
    let list = value["templates"].as_array_mut().unwrap();
    list[0]["song"]["version"] = serde_json::json!(99);
    let newer = list[0].clone();
    list.push(serde_json::json!({"name": "型", "kind": "patternOfLater", "song": {}}));
    let later_kind = list.last().unwrap().clone();
    std::fs::write(dir.join(FILE_NAME), value.to_string()).unwrap();
    let mut read = load(&dir);
    let names = |t: &Templates| t.list().iter().map(|t| t.name.clone()).collect::<Vec<_>>();
    assert_eq!(names(&read), ["並び", "バンド"]);
    read.keep("足した".into(), TemplateKind::Song, song());
    save(&dir, &read).unwrap();

    let text = std::fs::read_to_string(dir.join(FILE_NAME)).unwrap();
    let written: serde_json::Value = serde_json::from_str(&text).unwrap();
    let list = written["templates"].as_array().unwrap();
    assert!(list.contains(&newer) && list.contains(&later_kind));
    assert_eq!(list.len(), 5);
    assert_eq!(names(&load(&dir)), ["並び", "バンド", "足した"]);
}

#[test]
fn the_settings_file_carries_them() {
    let t = kept();
    let text = crate::settings_file::to_text(
        &crate::settings::Settings::default(),
        &Default::default(),
        &Default::default(),
        &t,
        &Default::default(),
    )
    .unwrap();
    let read = crate::settings_file::from_text(&text).unwrap();
    assert_eq!(read.templates.map(|r| r.view()), Some(t.view()));
}
