use meloet_plugin::scan::{BundleRecord, BundleStamp};
use meloet_plugin::{PluginKey, PluginRole};

use super::*;

pub(crate) const SURGE_VST3: &str = "vst3:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA";
pub(crate) const SURGE_LV2: &str = "lv2:https://surge-synthesizer.github.io/lv2/surge-xt";
pub(crate) const COMP_LV2: &str = "lv2:urn:zam:ZamComp";
pub(crate) const COMP_VST3: &str = "vst3:BBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBB";
pub(crate) const DRUMS_LV2: &str = "lv2:urn:x:drums";

pub(crate) fn info(
    key: &str,
    name: &str,
    vendor: &str,
    kind: PluginKind,
    window: bool,
) -> PluginInfo {
    let instrument = kind.has_role(PluginRole::Instrument);
    PluginInfo {
        key: key.parse::<PluginKey>().unwrap(),
        name: name.into(),
        vendor: vendor.into(),
        version: "1".into(),
        kind,
        editor: if window {
            EditorKind::X11
        } else {
            EditorKind::Unsupported
        },
        audio_inputs: if instrument { 0 } else { 2 },
        audio_outputs: 2,
    }
}

pub(crate) fn bundle(path: &str, plugins: Vec<PluginInfo>) -> BundleRecord {
    BundleRecord {
        host: meloet_plugin::HostKind::Native,
        path: path.into(),
        format: plugins[0].key.format(),
        stamp: BundleStamp {
            modified_ns: 1,
            size: 1,
        },
        plugins,
        stopped: Vec::new(),
    }
}

/// Surge XT as VST3 (a synth) and as LV2 (LV2 says no more than "an instrument"), ZamComp as
/// LV2 (with a window meloet opens) and as VST3 (without), and a drum machine as LV2.
pub(crate) fn scanned() -> ScanCache {
    let synth = PluginKind::Instrument(InstrumentCategory::Synth);
    let other = PluginKind::Instrument(InstrumentCategory::Other);
    let drum = PluginKind::Instrument(InstrumentCategory::Drum);
    let dynamics = PluginKind::Effect(EffectCategory::Dynamics);
    let mut cache = ScanCache::default();
    for record in [
        bundle(
            "/p/lv2/Surge XT.lv2",
            vec![info(SURGE_LV2, "Surge XT", "Surge Synth Team", other, true)],
        ),
        bundle(
            "/p/vst3/Surge XT.vst3",
            vec![info(
                SURGE_VST3,
                "Surge XT",
                "Surge Synth Team",
                synth,
                true,
            )],
        ),
        bundle(
            "/p/lv2/ZamComp.lv2",
            vec![
                info(COMP_LV2, "ZamComp", "Damien Zammit", dynamics, true),
                info(DRUMS_LV2, "beat box", "x", drum, false),
            ],
        ),
        bundle(
            "/p/vst3/ZamComp.vst3",
            vec![info(COMP_VST3, "ZamComp", "Damien Zammit", dynamics, false)],
        ),
        bundle(
            "/p/vst3/Surge XT Effects.vst3",
            vec![info(
                "vst3:CCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCC",
                "Surge XT Effects",
                "Surge Synth Team",
                PluginKind::Effect(EffectCategory::Other),
                true,
            )],
        ),
    ] {
        cache.put(record);
    }
    cache
}

pub(crate) const PIANO_VST3: &str = "vst3:565354507439717069616E6F74657120";
pub(crate) const PIANO_LV2: &str = "lv2:https://www.modartt.com/lv2/Pianoteq9";

/// [`scanned`] and Pianoteq 9 in both formats, each of both lists (spec 3, 14-A, "Except"),
/// the VST3 one with `vst3` as its kind.
pub(crate) fn scanned_with_both(vst3: PluginKind) -> ScanCache {
    let both = PluginKind::Both {
        instrument: InstrumentCategory::Other,
        effect: EffectCategory::Other,
    };
    let mut cache = scanned();
    let piano = |key, kind| vec![info(key, "Pianoteq 9", "Modartt", kind, true)];
    cache.put(bundle("/p/vst3/Pianoteq 9.vst3", piano(PIANO_VST3, vst3)));
    cache.put(bundle("/p/lv2/Pianoteq 9.lv2", piano(PIANO_LV2, both)));
    cache
}

pub(crate) fn pianoteq() -> PluginKind {
    PluginKind::Both {
        instrument: InstrumentCategory::Other,
        effect: EffectCategory::Other,
    }
}

fn catalog() -> Catalog {
    let mut catalog = Catalog::new(ShelfSettings::default());
    catalog.set_plugins(&scanned());
    catalog
}

fn row<'a>(view: &'a LibraryView, name: &str) -> &'a PluginRowView {
    (view.plugins.iter().find(|r| r.name == name)).unwrap_or_else(|| panic!("no row {name}"))
}

#[test]
fn the_formats_of_a_plugin_are_one_row_in_the_order_of_their_names() {
    let view = catalog().view(&[], false);
    let names: Vec<&str> = view.plugins.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(
        names,
        ["beat box", "Surge XT", "Surge XT Effects", "ZamComp"],
        "without regard to case; a name that only starts the same is another row"
    );
    let surge = row(&view, "Surge XT");
    assert_eq!(surge.vendor, "Surge Synth Team");
    assert_eq!(
        surge.kind,
        PluginKindView::Instrument(PluginInstrumentCategory::Synth),
        "the first kind that says something"
    );
    assert_eq!(
        surge.formats,
        [
            PluginFormatView {
                format: PluginFormat::Vst3,
                key: SURGE_VST3.into()
            },
            PluginFormatView {
                format: PluginFormat::Lv2,
                key: SURGE_LV2.into()
            },
        ]
    );
    assert_eq!(surge.key, SURGE_VST3, "both open a window: VST3 before LV2");
    let comp = row(&view, "ZamComp");
    assert_eq!(comp.key, COMP_LV2, "the one whose window meloet opens");
    assert_eq!(
        comp.kind,
        PluginKindView::Effect(PluginEffectCategory::Dynamics)
    );
    assert_eq!(row(&view, "beat box").formats.len(), 1);
}

#[test]
fn the_format_a_row_uses_is_the_chosen_one_then_the_one_of_the_song() {
    let mut catalog = catalog();
    let key = |c: &Catalog, song: &[&str], name: &str| row(&c.view(song, false), name).key.clone();
    assert_eq!(key(&catalog, &[SURGE_LV2], "Surge XT"), SURGE_LV2);
    assert_eq!(key(&catalog, &[COMP_VST3], "ZamComp"), COMP_VST3);
    assert_eq!(key(&catalog, &[COMP_VST3], "Surge XT"), SURGE_VST3);

    assert!(!catalog.use_format("lv2:urn:not:there"));
    assert!(catalog.use_format(COMP_VST3));
    assert!(!catalog.use_format(COMP_VST3), "chosen already");
    assert_eq!(key(&catalog, &[], "ZamComp"), COMP_VST3);
    assert_eq!(
        key(&catalog, &[COMP_LV2], "ZamComp"),
        COMP_VST3,
        "what the person chose comes before what the song uses"
    );
    assert!(catalog.use_format(COMP_LV2));
    assert_eq!(catalog.settings().plugin_formats, [COMP_LV2]);
    assert_eq!(key(&catalog, &[], "ZamComp"), COMP_LV2);
}

#[test]
fn a_plugin_is_starred_as_a_row_and_effects_start_with_two_stars() {
    let mut catalog = catalog();
    let effect = |effect| EffectRef::Builtin { effect };
    let plugin = |key: &str| SoundRef::Plugin { key: key.into() };
    use meloet_protocol::EffectKind::{Chorus, Delay, Reverb};
    assert_eq!(
        catalog.favorite_effects(&[]),
        [effect(Reverb), effect(Delay)]
    );
    assert!(catalog.toggle_effect(effect(Reverb)));
    assert!(catalog.toggle_effect(effect(Chorus)));
    assert!(catalog.toggle_effect(EffectRef::Plugin {
        key: COMP_VST3.into()
    }));
    assert_eq!(
        catalog.favorite_effects(&[]),
        [
            effect(Delay),
            effect(Chorus),
            EffectRef::Plugin {
                key: COMP_LV2.into()
            }
        ],
        "named by the key the row uses"
    );
    // An instrument is no effect, and what the shelf does not have gets no star.
    assert!(!catalog.toggle_effect(EffectRef::Plugin {
        key: SURGE_VST3.into()
    }));
    assert!(!catalog.toggle_sound(plugin(COMP_LV2)));
    assert!(!catalog.toggle_sound(plugin("lv2:urn:not:there")));

    assert!(catalog.toggle_sound(plugin(SURGE_LV2)));
    assert_eq!(catalog.favorite_sounds(&[]), [plugin(SURGE_VST3)]);
    assert!(catalog.use_format(SURGE_LV2));
    assert_eq!(catalog.favorite_sounds(&[]), [plugin(SURGE_LV2)]);
    assert!(
        catalog.toggle_sound(plugin(SURGE_VST3)),
        "the star of the row"
    );
    assert_eq!(catalog.favorite_sounds(&[]), []);
}

#[test]
fn a_plugin_is_taken_into_a_song_with_its_bundle_and_its_phrase() {
    let catalog = catalog();
    let surge = catalog.plugin(SURGE_LV2, PluginRole::Instrument).unwrap();
    assert_eq!(&*surge.plugin.key, SURGE_LV2);
    assert_eq!(&*surge.plugin.name, "Surge XT");
    assert_eq!(&*surge.plugin.path, "/p/lv2/Surge XT.lv2");
    assert!(surge.plugin.state.is_empty());
    assert_eq!(surge.phrase, InstrumentGroup::Synth);
    assert!(catalog.plugin(SURGE_LV2, PluginRole::Effect).is_none());
    assert_eq!(
        (catalog.plugin(DRUMS_LV2, PluginRole::Instrument).unwrap()).phrase,
        InstrumentGroup::Drums
    );
    assert!(catalog.plugin(COMP_LV2, PluginRole::Effect).is_some());
    assert!(catalog.plugin(COMP_LV2, PluginRole::Instrument).is_none());
    assert!(
        catalog
            .plugin("lv2:urn:not:there", PluginRole::Instrument)
            .is_none()
    );
    // An effect is no sound for a track.
    assert!(
        catalog
            .instrument(&SoundRef::Plugin {
                key: COMP_LV2.into()
            })
            .is_none()
    );
    assert_eq!(catalog.bundles().len(), 6);
}

fn with_both(vst3: PluginKind) -> Catalog {
    let mut catalog = Catalog::new(ShelfSettings::default());
    catalog.set_plugins(&scanned_with_both(vst3));
    catalog
}

fn rows<'a>(view: &'a LibraryView, name: &str) -> Vec<&'a PluginRowView> {
    view.plugins.iter().filter(|r| r.name == name).collect()
}

#[test]
fn a_plugin_of_both_lists_is_a_row_in_each_with_its_kind_there() {
    let keys = PluginKind::Both {
        instrument: InstrumentCategory::Keys,
        effect: EffectCategory::Reverb,
    };
    let view = with_both(keys).view(&[], false);
    let piano = rows(&view, "Pianoteq 9");
    let kinds: Vec<PluginKindView> = piano.iter().map(|r| r.kind).collect();
    assert_eq!(
        kinds,
        [
            PluginKindView::Instrument(PluginInstrumentCategory::Keys),
            PluginKindView::Effect(PluginEffectCategory::Reverb),
        ],
        "each list by the first kind there that says something"
    );
    for row in &piano {
        assert_eq!(row.key, PIANO_VST3);
        let formats: Vec<&str> = row.formats.iter().map(|f| f.key.as_str()).collect();
        assert_eq!(formats, [PIANO_VST3, PIANO_LV2]);
    }
    let view = with_both(pianoteq()).view(&[], false);
    let kinds: Vec<PluginKindView> = (rows(&view, "Pianoteq 9").iter()).map(|r| r.kind).collect();
    assert_eq!(
        kinds,
        [
            PluginKindView::Instrument(PluginInstrumentCategory::Other),
            PluginKindView::Effect(PluginEffectCategory::Other),
        ]
    );
    // The other plugins stay in their one list.
    assert_eq!(rows(&view, "Surge XT").len(), 1);
    assert_eq!(rows(&view, "ZamComp").len(), 1);
}

#[test]
fn a_plugin_of_both_lists_is_taken_as_either() {
    let mut catalog = with_both(pianoteq());
    for key in [PIANO_VST3, PIANO_LV2] {
        let sound = SoundRef::Plugin { key: key.into() };
        let (made, group) = catalog.instrument(&sound).unwrap();
        assert!(matches!(made, InstrumentRef::Plugin(p) if &*p.key == key));
        assert_eq!(group, InstrumentGroup::Synth);
        let effect = catalog.plugin(key, PluginRole::Effect).unwrap();
        assert_eq!(&*effect.plugin.key, key);
        assert_eq!(&*effect.plugin.name, "Pianoteq 9");
    }
    let keys = PluginKind::Both {
        instrument: InstrumentCategory::Keys,
        effect: EffectCategory::Other,
    };
    let found = with_both(keys).plugin(PIANO_LV2, PluginRole::Instrument);
    assert_eq!(found.unwrap().phrase, InstrumentGroup::PianoKeys);

    // A star in one list is not one in the other.
    let sound = SoundRef::Plugin {
        key: PIANO_LV2.into(),
    };
    let effect = EffectRef::Plugin {
        key: PIANO_LV2.into(),
    };
    // Named by the key the row uses.
    let shown_sound = SoundRef::Plugin {
        key: PIANO_VST3.into(),
    };
    let shown_effect = EffectRef::Plugin {
        key: PIANO_VST3.into(),
    };
    assert!(catalog.toggle_sound(sound.clone()));
    assert!(catalog.toggle_effect(effect));
    assert_eq!(catalog.favorite_sounds(&[]), [shown_sound]);
    assert!(catalog.favorite_effects(&[]).contains(&shown_effect));
    assert!(catalog.toggle_sound(sound));
    assert_eq!(catalog.favorite_sounds(&[]), []);
    assert!(catalog.favorite_effects(&[]).contains(&shown_effect));

    // The format chosen is the one of both rows.
    assert!(catalog.use_format(PIANO_LV2));
    let view = catalog.view(&[], false);
    let used: Vec<&str> = (rows(&view, "Pianoteq 9").iter())
        .map(|r| r.key.as_str())
        .collect();
    assert_eq!(used, [PIANO_LV2, PIANO_LV2]);
    assert!(catalog.use_format(PIANO_VST3));
    let view = catalog.view(&[], false);
    let used: Vec<&str> = (rows(&view, "Pianoteq 9").iter())
        .map(|r| r.key.as_str())
        .collect();
    assert_eq!(used, [PIANO_VST3, PIANO_VST3]);
    assert_eq!(catalog.settings().plugin_formats, [PIANO_VST3]);

    // Each key once.
    let bundles = catalog.bundles();
    assert_eq!(bundles.len(), 8);
    let pianos = (bundles.iter()).filter(|(key, ..)| [PIANO_VST3, PIANO_LV2].contains(&&**key));
    assert_eq!(pianos.count(), 2);
}

#[test]
fn a_plugin_one_format_says_is_both_is_in_both_lists_by_that_format_only() {
    let effect = PluginKind::Effect(EffectCategory::Other);
    let view = with_both(effect).view(&[], false);
    let piano = rows(&view, "Pianoteq 9");
    assert_eq!(piano.len(), 2);
    let formats = |row: &PluginRowView| {
        row.formats
            .iter()
            .map(|f| f.key.clone())
            .collect::<Vec<_>>()
    };
    assert!(matches!(piano[0].kind, PluginKindView::Instrument(_)));
    assert_eq!(formats(piano[0]), [PIANO_LV2]);
    assert!(matches!(piano[1].kind, PluginKindView::Effect(_)));
    assert_eq!(formats(piano[1]), [PIANO_VST3, PIANO_LV2]);
}

/// A Windows plugin is one more bundle of the shelf; when the same plugin (the same key) is
/// there for this OS too, only this OS's is on the shelf and loaded (docs/architecture.md
/// 20-17).
#[test]
fn a_windows_plugin_under_wine_gives_way_to_the_same_plugin_of_this_os() {
    use meloet_plugin::HostKind;
    let windows = |path: &str, key: &str, name: &str| BundleRecord {
        host: HostKind::Wine,
        ..bundle(
            path,
            vec![info(
                key,
                name,
                "Surge Synth Team",
                PluginKind::Instrument(InstrumentCategory::Synth),
                true,
            )],
        )
    };
    let prefix = "/home/me/.local/share/meloet/wine/drive_c/Program Files/Common Files/VST3";
    let mut cache = scanned();
    // Listed before this OS's: the order of the records does not matter.
    cache.bundles.insert(
        0,
        windows(&format!("{prefix}/Surge XT.vst3"), SURGE_VST3, "Surge XT"),
    );
    let only_windows = "vst3:DDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDD";
    cache.put(windows(
        &format!("{prefix}/Windows Only.vst3"),
        only_windows,
        "Windows Only",
    ));
    let mut catalog = Catalog::new(ShelfSettings::default());
    catalog.set_plugins(&cache);

    let bundles = catalog.bundles();
    let of = |key: &str| {
        let (_, bundle, _, host) = (bundles.iter())
            .find(|(k, ..)| &**k == key)
            .unwrap_or_else(|| panic!("no {key}"));
        (bundle.to_str().unwrap().to_owned(), *host)
    };
    assert_eq!(
        of(SURGE_VST3),
        ("/p/vst3/Surge XT.vst3".to_owned(), HostKind::Native)
    );
    assert_eq!(
        of(only_windows),
        (format!("{prefix}/Windows Only.vst3"), HostKind::Wine)
    );
    assert_eq!(bundles.len(), 7);
    let surge = catalog.plugin(SURGE_VST3, PluginRole::Instrument).unwrap();
    assert_eq!(&*surge.plugin.path, "/p/vst3/Surge XT.vst3");

    // Without this OS's, the Windows one is there.
    cache.remove(std::path::Path::new("/p/vst3/Surge XT.vst3"));
    catalog.set_plugins(&cache);
    let bundles = catalog.bundles();
    let surge = (bundles.iter()).find(|(k, ..)| &**k == SURGE_VST3).unwrap();
    assert_eq!(surge.3, HostKind::Wine);
}

#[test]
fn a_loaded_plugin_that_does_not_know_its_window_leaves_the_scans_word() {
    use EditorKind::{None as NoWindow, Unknown, Unsupported, X11};
    assert_eq!(loaded_window_kind(Unknown), None);
    assert_eq!(loaded_window_kind(X11), Some(PluginWindowKind::Opens));
    assert_eq!(
        loaded_window_kind(Unsupported),
        Some(PluginWindowKind::NotYet)
    );
    assert_eq!(loaded_window_kind(NoWindow), Some(PluginWindowKind::None));
}
