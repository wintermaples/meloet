use super::*;
use crate::settings::temp_dir;

const SURGE: &str = "vst3:0123456789ABCDEF0123456789ABCDEF";
const COMP: &str = "lv2:urn:zamaudio:ZamComp";

fn plugin(key: &str, state: &[u8]) -> Arc<PluginRef> {
    Arc::new(
        PluginRef::new(
            key,
            "Surge XT",
            "Surge Synth Team",
            "/usr/lib/vst3/Surge XT.vst3",
        )
        .with_state(state.into()),
    )
}

fn names(favorites: &PluginFavorites) -> Vec<(&str, Option<&str>)> {
    (favorites.list().iter())
        .map(|f| (&*f.name, f.category.as_deref()))
        .collect()
}

#[test]
fn names_and_categories_are_trimmed_and_at_most_forty_characters() {
    assert_eq!(
        name_of("  Surge XT ・ 1  ").as_deref(),
        Some("Surge XT ・ 1")
    );
    assert_eq!(name_of(" \t "), None);
    let long = "あ".repeat(PLUGIN_FAVORITE_NAME_MAX + 3);
    assert_eq!(
        name_of(&long).map(|n| n.chars().count()),
        Some(PLUGIN_FAVORITE_NAME_MAX)
    );
    assert_eq!(category_of(" ベース ").as_deref(), Some("ベース"));
    assert_eq!(category_of(""), None);
    let long = "b".repeat(PLUGIN_FAVORITE_CATEGORY_MAX + 1);
    assert_eq!(
        category_of(&long).map(|n| n.len()),
        Some(PLUGIN_FAVORITE_CATEGORY_MAX)
    );
}

#[test]
fn the_same_plugin_is_kept_any_number_of_times_and_categories_go_with_their_last_one() {
    let mut favorites = PluginFavorites::default();
    let a = favorites.add(
        "a".into(),
        Some("ベース".into()),
        PluginRole::Instrument,
        plugin(SURGE, b"1"),
    );
    let b = favorites.add(
        "b".into(),
        None,
        PluginRole::Instrument,
        plugin(SURGE, b"2"),
    );
    let c = favorites.add(
        "c".into(),
        Some("パッド".into()),
        PluginRole::Instrument,
        plugin(SURGE, b"3"),
    );
    let d = favorites.add(
        "d".into(),
        Some("ベース".into()),
        PluginRole::Effect,
        plugin(COMP, b""),
    );
    assert_eq!([a, b, c, d], [1, 2, 3, 4]);
    assert_eq!(favorites.categories(), ["ベース", "パッド"]);
    assert_eq!(&*favorites.get(b).unwrap().plugin.state, b"2");

    assert!(favorites.rename(a, "太いベース".into()));
    assert!(!favorites.rename(a, "太いベース".into()), "the name it has");
    assert!(!favorites.rename(99, "x".into()));

    assert!(favorites.set_category(c, Some("ベース".into())));
    assert_eq!(favorites.categories(), ["ベース"], "パッド has none left");
    assert!(!favorites.set_category(c, Some("ベース".into())));
    assert!(favorites.set_category(b, Some("新しい".into())));
    assert_eq!(favorites.categories(), ["ベース", "新しい"]);
    assert!(favorites.set_category(b, None));
    assert_eq!(favorites.categories(), ["ベース"]);

    assert!(favorites.remove(a));
    assert!(!favorites.remove(a));
    assert_eq!(
        names(&favorites),
        [("b", None), ("c", Some("ベース")), ("d", Some("ベース"))]
    );
    assert!(favorites.remove(c) && favorites.remove(d));
    assert!(favorites.categories().is_empty());
    let e = favorites.add("e".into(), None, PluginRole::Effect, plugin(COMP, b""));
    assert_eq!(e, 5, "an id is not used again");
}

#[test]
fn the_view_says_which_ones_this_pc_has() {
    let mut favorites = PluginFavorites::default();
    favorites.add(
        "a".into(),
        Some("歌".into()),
        PluginRole::Effect,
        plugin(COMP, b"x"),
    );
    favorites.add(
        "b".into(),
        None,
        PluginRole::Instrument,
        plugin(SURGE, b"y"),
    );
    let view = favorites.view(|key, role| key == SURGE && role == PluginRole::Instrument);
    assert_eq!(view.categories, ["歌"]);
    let rows: Vec<_> = (view.list.iter())
        .map(|f| {
            (
                f.id,
                &*f.name,
                f.category.as_deref(),
                f.role,
                f.format,
                f.there,
            )
        })
        .collect();
    assert_eq!(
        rows,
        [
            (
                1,
                "a",
                Some("歌"),
                RoleView::Effect,
                Some(meloet_protocol::PluginFormat::Lv2),
                false
            ),
            (
                2,
                "b",
                None,
                RoleView::Instrument,
                Some(meloet_protocol::PluginFormat::Vst3),
                true
            ),
        ]
    );
    assert_eq!(view.list[1].plugin, "Surge XT");
    assert_eq!(view.list[1].vendor, "Surge Synth Team");
    assert_eq!(view.list[1].key, SURGE);
}

#[test]
fn a_category_is_renamed_in_its_place_or_joins_the_one_of_that_name() {
    let mut favorites = PluginFavorites::default();
    let fav = |favorites: &mut PluginFavorites, name: &str, category: Option<&str>| {
        favorites.add(
            name.into(),
            category.map(str::to_owned),
            PluginRole::Instrument,
            plugin(SURGE, b""),
        );
    };
    fav(&mut favorites, "a", Some("ベース"));
    fav(&mut favorites, "b", Some("パッド"));
    fav(&mut favorites, "c", Some("ベース"));
    fav(&mut favorites, "d", Some("歌"));
    fav(&mut favorites, "e", Some("パッド"));
    fav(&mut favorites, "f", None);

    assert!(favorites.rename_category("パッド", "広がる音".into()));
    assert_eq!(
        favorites.categories(),
        ["ベース", "広がる音", "歌"],
        "in its place"
    );
    assert_eq!(
        names(&favorites),
        [
            ("a", Some("ベース")),
            ("b", Some("広がる音")),
            ("c", Some("ベース")),
            ("d", Some("歌")),
            ("e", Some("広がる音")),
            ("f", None),
        ]
    );
    assert!(!favorites.rename_category("広がる音", "広がる音".into()));
    assert!(
        !favorites.rename_category("パッド", "x".into()),
        "not there any more"
    );

    assert!(favorites.rename_category("ベース", "歌".into()));
    assert_eq!(favorites.categories(), ["広がる音", "歌"]);
    let of = |favorites: &PluginFavorites, c: &str| -> Vec<String> {
        (favorites.list().iter())
            .filter(|f| f.category.as_deref() == Some(c))
            .map(|f| f.name.clone())
            .collect()
    };
    assert_eq!(
        of(&favorites, "歌"),
        ["d", "a", "c"],
        "after the ones it had"
    );
    assert_eq!(of(&favorites, "広がる音"), ["b", "e"]);
    assert_eq!(
        favorites
            .list()
            .iter()
            .filter(|f| f.category.is_none())
            .count(),
        1
    );
}

#[test]
fn saved_and_read_back_as_they_were() {
    let dir = temp_dir("plugin-favorites");
    let mut favorites = PluginFavorites::default();
    let state: Vec<u8> = (0..=255).collect();
    favorites.add(
        "a".into(),
        Some("ベース".into()),
        PluginRole::Instrument,
        plugin(SURGE, &state),
    );
    favorites.add("b".into(), None, PluginRole::Effect, plugin(COMP, b""));
    favorites.add(
        "c".into(),
        Some("歌".into()),
        PluginRole::Effect,
        plugin(COMP, b"z"),
    );
    save(&dir, &favorites).unwrap();
    let read = load(&dir);
    assert_eq!(read, favorites);
    let text = std::fs::read_to_string(dir.join(FILE_NAME)).unwrap();
    let json: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(json["version"], 1);
    assert_eq!(json["categories"], serde_json::json!(["ベース", "歌"]));
    assert_eq!(json["favorites"][0]["role"], "instrument");
    assert_eq!(json["favorites"][0]["key"], SURGE);
    assert_eq!(json["favorites"][0]["path"], "/usr/lib/vst3/Surge XT.vst3");
    assert_eq!(json["favorites"][0]["state"], base64::encode(&state));
    assert!(json["favorites"][1].get("category").is_none());
    assert!(json["favorites"][1].get("state").is_none());
    assert_eq!(crate::settings::new_files_in(&dir), Vec::<String>::new());

    favorites.rename_category("ベース", "歌".into());
    favorites.rename_category("歌", "低い音".into());
    save(&dir, &favorites).unwrap();
    // Ids are given again in the order of the file.
    let read = load(&dir);
    assert_eq!(read.categories(), ["低い音"]);
    assert_eq!(
        names(&read),
        [("b", None), ("c", Some("低い音")), ("a", Some("低い音"))]
    );
}

#[test]
fn a_broken_file_has_none_and_a_broken_favorite_is_left_out() {
    let dir = temp_dir("plugin-favorites-broken");
    assert_eq!(load(&dir), PluginFavorites::default(), "no file");
    std::fs::write(dir.join(FILE_NAME), "{not json").unwrap();
    assert_eq!(load(&dir), PluginFavorites::default());
    std::fs::write(dir.join(FILE_NAME), r#"{"version": 2, "favorites": []}"#).unwrap();
    assert_eq!(load(&dir), PluginFavorites::default(), "another version");
    let text = serde_json::json!({
        "version": 1,
        "categories": ["後", " 空き ", "前"],
        "favorites": [
            {"name": "ok", "category": "前", "role": "effect", "key": COMP, "state": "eA=="},
            {"name": "  ", "role": "effect", "key": COMP},
            {"name": "no key", "role": "effect", "key": ""},
            {"name": "bad state", "role": "effect", "key": COMP, "state": "!!"},
            {"name": "no role", "key": COMP},
            {"name": "other role", "role": "midi", "key": COMP},
            {"name": "late", "category": "後", "role": "instrument", "key": SURGE},
            {"name": "unlisted", "category": "外", "role": "instrument", "key": SURGE},
            "broken",
        ],
    });
    std::fs::write(dir.join(FILE_NAME), text.to_string()).unwrap();
    let read = load(&dir);
    assert_eq!(
        names(&read),
        [
            ("ok", Some("前")),
            ("late", Some("後")),
            ("unlisted", Some("外"))
        ]
    );
    assert_eq!(read.categories(), ["後", "前", "外"]);
    assert_eq!(&*read.list()[0].plugin.state, b"x");
    assert!(read.list()[1].plugin.state.is_empty());
}
