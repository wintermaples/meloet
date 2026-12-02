use meloet_model::{InstrumentRef, PluginPlace, StripId, TrackId};
use meloet_protocol::{
    Command, EffectRef, InsertRef, PluginFavoriteView, PluginSlotRef, PluginsCommand, ShelfCommand,
    ShelfMode, SoundRef, StatusMessage, StripRef,
};

use meloet_protocol::PLUGIN_FAVORITE_CATEGORY_MAX;

use super::*;
use crate::catalog::tests::{COMP_LV2, PIANO_VST3, SURGE_VST3, pianoteq, scanned_with_both};
use crate::play::PlugState;
use crate::play::tests::status;
use crate::play::windows::tests::{FRESH, Rig, state_of};
use crate::state::added_tests::{loads, rigged};
use crate::state::{Input, PluginSaid};

const SET: [f64; 3] = [0.9, 0.5, 1.0];

fn saved(effects: &[Effect]) -> Option<PluginFavorites> {
    effects.iter().find_map(|e| match e {
        Effect::SavePluginFavorites(f) => Some((**f).clone()),
        _ => None,
    })
}

fn favorites(rig: &Rig) -> Vec<PluginFavoriteView> {
    rig.m.view().library.favorites.list
}

fn keep(slot: PluginSlotRef, name: &str, category: Option<&str>) -> Command {
    Command::Plugins(PluginsCommand::KeepPluginFavorite {
        slot,
        name: name.into(),
        category: category.map(str::to_owned),
    })
}

/// Surge XT on the first track with `SET` in it, as its window left it (no step yet), and
/// every answer in.
fn surge_set(rig: &mut Rig) -> (u64, u32, PluginSlotRef) {
    let (ticket, track, slot) = rig.surge();
    rig.settle();
    rig.host.plugins.insert(ticket, SET);
    (ticket, track, slot)
}

#[test]
fn a_plugin_that_sounds_is_kept_with_the_state_it_says_and_no_step() {
    let mut rig = Rig::new();
    let (ticket, _, slot) = surge_set(&mut rig);
    let steps = rig.undo_count();
    let effects = rig.cmd(keep(slot, "  Surge XT ・ 1 ", Some(" ベース ")));
    let asked = (effects.iter()).any(|e| {
        matches!(e, Effect::AskPlugin { ticket: t, ask: PluginAsk::State(StateAsk::Favorite(_)) } if *t == ticket)
    });
    assert!(asked, "{effects:?}");
    assert!(saved(&effects).is_none(), "kept when it answers");
    let answer = rig.host.answers.pop_front().expect("the answer");
    let effects = rig.go(answer);
    let kept = saved(&effects).expect("written");
    assert_eq!(kept.list().len(), 1);
    let f = &kept.list()[0];
    assert_eq!(
        (&*f.name, f.category.as_deref()),
        ("Surge XT ・ 1", Some("ベース"))
    );
    assert_eq!(f.role, PluginRole::Instrument);
    assert_eq!(&*f.plugin.key, SURGE_VST3);
    assert_eq!(&*f.plugin.name, "Surge XT");
    assert_eq!(f.plugin.state, state_of(SET));
    assert_eq!(
        status(&rig.m),
        Some(StatusMessage::PluginFavoriteKept {
            name: "Surge XT ・ 1".into()
        })
    );
    assert_eq!(rig.undo_count(), steps, "not a step");
    let view = favorites(&rig);
    assert_eq!(view.len(), 1);
    assert!(view[0].there);
    assert_eq!(rig.m.view().library.favorites.categories, ["ベース"]);
}

#[test]
fn an_insert_is_kept_among_the_effects_and_one_that_cannot_say_with_the_songs_state() {
    let mut rig = Rig::new();
    let track = rig.m.view().song.tracks[0].id;
    let ticket = rig.effect(track, 1, COMP_LV2);
    rig.settle();
    let insert = InsertRef {
        strip: StripRef::Track { id: track },
        slot: 1,
    };
    let slot = PluginSlotRef::Insert { insert };
    rig.host.dead.insert(ticket);
    rig.cmd(keep(slot, "ZamComp ・ 1", None));
    rig.settle();
    let view = favorites(&rig);
    assert_eq!(view.len(), 1);
    assert_eq!(view[0].role, meloet_protocol::PluginRole::Effect);
    assert_eq!(view[0].category, None);
    let kept = rig.m.play().plugin_favorites().list()[0].plugin.clone();
    assert!(kept.state.is_empty(), "the song has it as it starts");

    // A slot with no plugin, and a name that is no name: nothing.
    let empty = PluginSlotRef::Insert {
        insert: InsertRef { slot: 2, ..insert },
    };
    assert!(saved(&rig.cmd(keep(empty, "x", None))).is_none());
    assert!(saved(&rig.cmd(keep(slot, "   ", None))).is_none());
    rig.settle();
    assert_eq!(favorites(&rig).len(), 1);
}

#[test]
fn a_kept_instrument_comes_back_on_a_new_track_with_its_state_before_it_sounds() {
    let mut rig = Rig::new();
    let (_, _, slot) = surge_set(&mut rig);
    rig.cmd(keep(slot, "Surge XT ・ 1", None));
    rig.settle();
    let id = favorites(&rig)[0].id;

    rig.cmd(Command::Shelf(ShelfCommand::OpenShelf {
        mode: ShelfMode::NewTrack,
    }));
    let effects = rig.cmd(Command::Plugins(PluginsCommand::ShelfChooseFavorite { id }));
    let loads = loads(&effects);
    assert_eq!(
        loads
            .iter()
            .map(|(_, key, state)| (key.as_str(), state))
            .collect::<Vec<_>>(),
        [(SURGE_VST3, &PlugState::Bytes(state_of(SET)))],
        "loaded with the state in one go"
    );
    let shelf = rig.m.view().shelf;
    assert_eq!(shelf.picked_favorite, Some(id));
    assert_eq!(
        shelf.loading_sound,
        Some(SoundRef::Plugin {
            key: SURGE_VST3.into()
        })
    );
    rig.go(Input::PluginLoaded { ticket: loads[0].0 });
    assert_eq!(rig.m.view().shelf.picked_favorite, Some(id));
    assert_eq!(rig.host.plugins[&loads[0].0], SET);

    let steps = rig.undo_count();
    rig.cmd(Command::Shelf(ShelfCommand::ShelfConfirm));
    rig.settle();
    assert_eq!(rig.undo_count(), steps + 1);
    let doc = &rig.m.play().song().doc;
    let new = doc.tracks.last().unwrap();
    let InstrumentRef::Plugin(p) = &new.instrument else {
        panic!("{:?}", new.instrument);
    };
    assert_eq!(p.state, state_of(SET));
    assert_eq!(rig.m.view().shelf.picked_favorite, None);

    // The song as saved has the kept state.
    let song = rig.m.play().song().clone();
    let read = meloet_songfile::decode(&meloet_songfile::encode(&song)).unwrap();
    let place = PluginPlace::Instrument(new.id);
    assert_eq!(read.doc.plugin(place).unwrap().state, state_of(SET));
}

#[test]
fn a_kept_effect_fills_the_slot_with_its_state_and_a_plain_row_is_its_own() {
    let mut rig = Rig::new();
    let track = rig.m.view().song.tracks[0].id;
    let ticket = rig.effect(track, 0, COMP_LV2);
    rig.settle();
    rig.host.plugins.insert(ticket, SET);
    let insert = InsertRef {
        strip: StripRef::Track { id: track },
        slot: 0,
    };
    rig.cmd(keep(
        PluginSlotRef::Insert { insert },
        "ZamComp ・ 1",
        Some("歌"),
    ));
    rig.settle();
    let id = favorites(&rig)[0].id;

    let strip = StripRef::Track { id: track };
    rig.cmd(Command::Shelf(ShelfCommand::OpenShelf {
        mode: ShelfMode::InsertEffect { strip, slot: 1 },
    }));
    // An effect cannot be tried among the instruments, nor an instrument among the effects.
    rig.cmd(Command::Plugins(PluginsCommand::ShelfChooseFavorite { id }));
    let shelf = rig.m.view().shelf;
    assert_eq!(shelf.picked_favorite, Some(id));
    let chosen = Some(EffectRef::Plugin {
        key: COMP_LV2.into(),
    });
    assert_eq!(shelf.chosen_effect, chosen);
    // The plugin's own row is not the favorite.
    rig.cmd(Command::Shelf(ShelfCommand::ShelfChooseEffect {
        effect: chosen.clone(),
    }));
    assert_eq!(rig.m.view().shelf.picked_favorite, None);
    rig.cmd(Command::Plugins(PluginsCommand::ShelfChooseFavorite { id }));
    let effects = rig.cmd(Command::Shelf(ShelfCommand::ShelfConfirm));
    let loads = loads(&effects);
    assert_eq!(loads.len(), 1);
    assert_eq!(loads[0].2, PlugState::Bytes(state_of(SET)));
    let doc = &rig.m.play().song().doc;
    let held = doc.plugin(PluginPlace::Insert(StripId::Track(TrackId(track)), 1));
    assert_eq!(held.unwrap().state, state_of(SET));
}

#[test]
fn a_row_of_a_plugin_this_pc_does_not_have_or_of_the_other_list_does_nothing() {
    let mut rig = Rig::new();
    let (_, _, slot) = surge_set(&mut rig);
    rig.cmd(keep(slot, "a", None));
    rig.settle();
    let id = favorites(&rig)[0].id;

    // An instrument among the effects.
    let track = rig.m.view().song.tracks[0].id;
    let strip = StripRef::Track { id: track };
    rig.cmd(Command::Shelf(ShelfCommand::OpenShelf {
        mode: ShelfMode::InsertEffect { strip, slot: 0 },
    }));
    let effects = rig.cmd(Command::Plugins(PluginsCommand::ShelfChooseFavorite { id }));
    assert!(loads(&effects).is_empty());
    let shelf = rig.m.view().shelf;
    assert_eq!((shelf.chosen_effect, shelf.picked_favorite), (None, None));

    // Gone from this PC.
    let mut kept = rig.m.play().plugin_favorites().clone();
    let gone = Arc::new(PluginRef::new("vst3:FFFF", "Gone", "x", ""));
    let gone = kept.add("gone".into(), None, PluginRole::Instrument, gone);
    let mut rig = Rig {
        m: rigged().with_plugin_favorites(kept),
        host: Default::default(),
    };
    let view = favorites(&rig);
    assert_eq!(
        view.iter().map(|f| f.there).collect::<Vec<_>>(),
        [true, false]
    );
    rig.cmd(Command::Shelf(ShelfCommand::OpenShelf {
        mode: ShelfMode::NewTrack,
    }));
    let effects = rig.cmd(Command::Plugins(PluginsCommand::ShelfChooseFavorite {
        id: gone,
    }));
    assert!(loads(&effects).is_empty());
    assert_eq!(rig.m.view().shelf.picked_favorite, None);
}

#[test]
fn a_kept_state_the_plugin_refuses_is_a_row_that_did_not_load() {
    let mut rig = Rig::new();
    let (_, _, slot) = surge_set(&mut rig);
    rig.cmd(keep(slot, "a", None));
    rig.settle();
    let id = favorites(&rig)[0].id;
    rig.cmd(Command::Shelf(ShelfCommand::OpenShelf {
        mode: ShelfMode::NewTrack,
    }));
    let effects = rig.cmd(Command::Plugins(PluginsCommand::ShelfChooseFavorite { id }));
    let ticket = loads(&effects)[0].0;
    rig.go(Input::PluginUnreadable { ticket });
    let shelf = rig.m.view().shelf;
    assert_eq!(shelf.selected_sound, None);
    assert_eq!(
        shelf.unreadable,
        Some(SoundRef::Plugin {
            key: SURGE_VST3.into()
        })
    );
    assert_eq!(
        shelf.picked_favorite,
        Some(id),
        "the notice is under its row"
    );
    let tracks = rig.m.view().song.tracks.len();
    rig.cmd(Command::Shelf(ShelfCommand::ShelfConfirm));
    assert_eq!(rig.m.view().song.tracks.len(), tracks, "no track");
    rig.cmd(Command::Shelf(ShelfCommand::ShelfCancel));
    assert_eq!(rig.m.view().shelf.picked_favorite, None);
}

#[test]
fn renaming_moving_and_removing_are_written_and_no_steps() {
    let mut rig = Rig::new();
    let (_, _, slot) = surge_set(&mut rig);
    rig.cmd(keep(slot, "a", Some("ベース")));
    rig.settle();
    rig.cmd(keep(slot, "b", Some("パッド")));
    rig.settle();
    let ids: Vec<u32> = favorites(&rig).iter().map(|f| f.id).collect();
    let steps = rig.undo_count();

    let effects = rig.cmd(Command::Plugins(PluginsCommand::RenamePluginFavorite {
        id: ids[0],
        name: " 太いベース ".into(),
    }));
    assert_eq!(saved(&effects).unwrap().list()[0].name, "太いベース");
    let unchanged = rig.cmd(Command::Plugins(PluginsCommand::RenamePluginFavorite {
        id: ids[0],
        name: "".into(),
    }));
    assert!(saved(&unchanged).is_none());

    let effects = rig.cmd(Command::Plugins(
        PluginsCommand::SetPluginFavoriteCategory {
            id: ids[1],
            category: Some("ベース".into()),
        },
    ));
    assert_eq!(saved(&effects).unwrap().categories(), ["ベース"]);
    rig.cmd(Command::Plugins(
        PluginsCommand::SetPluginFavoriteCategory {
            id: ids[0],
            category: None,
        },
    ));
    let view = rig.m.view().library.favorites;
    assert_eq!(view.categories, ["ベース"]);
    assert_eq!(view.list[0].category, None);

    let effects = rig.cmd(Command::Plugins(PluginsCommand::DeletePluginFavorite {
        id: ids[1],
    }));
    assert_eq!(saved(&effects).unwrap().list().len(), 1);
    assert!(
        saved(
            &rig.cmd(Command::Plugins(PluginsCommand::DeletePluginFavorite {
                id: ids[1]
            }))
        )
        .is_none()
    );
    assert!(rig.m.view().library.favorites.categories.is_empty());
    assert_eq!(rig.undo_count(), steps);
}

#[test]
fn a_category_renamed_is_written_and_no_step() {
    let mut rig = Rig::new();
    let (_, _, slot) = surge_set(&mut rig);
    for (name, category) in [("a", "ベース"), ("b", "パッド"), ("c", "ベース")] {
        rig.cmd(keep(slot, name, Some(category)));
        rig.settle();
    }
    let steps = rig.undo_count();
    let rename = |from: &str, to: &str| {
        Command::Plugins(PluginsCommand::RenamePluginFavoriteCategory {
            from: from.into(),
            to: to.into(),
        })
    };

    for nothing in [
        rename("ベース", "  "),
        rename("ベース", " ベース "),
        rename("ない", "x"),
    ] {
        assert!(saved(&rig.cmd(nothing)).is_none());
    }
    let long = "あ".repeat(PLUGIN_FAVORITE_CATEGORY_MAX + 5);
    let effects = rig.cmd(rename("パッド", &format!(" {long}")));
    let cut = "あ".repeat(PLUGIN_FAVORITE_CATEGORY_MAX);
    assert_eq!(saved(&effects).unwrap().categories(), ["ベース", &*cut]);

    let effects = rig.cmd(rename(&cut, "ベース"));
    assert_eq!(saved(&effects).unwrap().categories(), ["ベース"]);
    let view = rig.m.view().library.favorites;
    assert_eq!(view.categories, ["ベース"]);
    let order: Vec<&str> = view.list.iter().map(|f| &*f.name).collect();
    assert_eq!(order, ["a", "c", "b"]);
    assert_eq!(rig.undo_count(), steps);
}

#[test]
fn a_plugin_of_both_lists_is_kept_in_the_list_of_its_slot() {
    let mut m =
        crate::play::tests::ready().with_plugin_places(vec!["/p/lv2".into(), "/p/vst3".into()]);
    m.handle(Input::PluginsStart {
        cache: Box::new(scanned_with_both(pianoteq())),
        first: false,
    });
    let mut rig = Rig {
        m,
        host: Default::default(),
    };
    let track = rig.m.view().song.tracks[0].id;
    let ticket = rig.effect(track, 0, PIANO_VST3);
    rig.settle();
    rig.host.plugins.insert(ticket, SET);
    let insert = InsertRef {
        strip: StripRef::Track { id: track },
        slot: 0,
    };
    rig.cmd(keep(
        PluginSlotRef::Insert { insert },
        "Pianoteq 9 ・ 1",
        None,
    ));
    rig.settle();
    let view = favorites(&rig);
    assert_eq!(view[0].role, meloet_protocol::PluginRole::Effect);
    assert!(view[0].there);

    // Among the effects it loads as an effect.
    let strip = StripRef::Track { id: track };
    rig.cmd(Command::Shelf(ShelfCommand::OpenShelf {
        mode: ShelfMode::InsertEffect { strip, slot: 1 },
    }));
    rig.cmd(Command::Plugins(PluginsCommand::ShelfChooseFavorite {
        id: view[0].id,
    }));
    let effects = rig.cmd(Command::Shelf(ShelfCommand::ShelfConfirm));
    let roles: Vec<_> = (effects.iter())
        .filter_map(|e| match e {
            Effect::LoadPlugin { key, role, .. } => Some((key.to_string(), *role)),
            _ => None,
        })
        .collect();
    assert_eq!(roles, [(PIANO_VST3.to_owned(), PluginRole::Effect)]);
    // Not among the instruments.
    rig.cmd(Command::Shelf(ShelfCommand::OpenShelf {
        mode: ShelfMode::NewTrack,
    }));
    let effects = rig.cmd(Command::Plugins(PluginsCommand::ShelfChooseFavorite {
        id: view[0].id,
    }));
    assert!(loads(&effects).is_empty());
}

#[test]
fn the_answer_of_a_plugin_is_kept_once() {
    let mut rig = Rig::new();
    let (ticket, _, slot) = surge_set(&mut rig);
    rig.cmd(keep(slot, "a", None));
    let answer = rig.host.answers.pop_front().unwrap();
    let Input::PluginSaid { said, .. } = &answer else {
        panic!("{answer:?}");
    };
    let said = said.clone();
    rig.go(answer);
    assert!(saved(&rig.said(ticket, said)).is_none(), "said again");
    assert!(
        saved(&rig.said(
            ticket,
            PluginSaid::State {
                ask: StateAsk::Favorite(99),
                state: None,
            },
        ))
        .is_none()
    );
    assert_eq!(favorites(&rig).len(), 1);
}

#[test]
fn a_kept_instrument_replaces_one_and_goes_into_the_same_plugin_already_tried() {
    let mut rig = Rig::new();
    let (_, _, slot) = surge_set(&mut rig);
    rig.cmd(keep(slot, "a", None));
    rig.settle();
    let id = favorites(&rig)[0].id;
    // The kept one replaces the instrument of the track it was kept from.
    let track = rig.m.view().song.tracks[0].id;
    rig.cmd(Command::Shelf(ShelfCommand::OpenShelf {
        mode: ShelfMode::Replace { track },
    }));
    // The plugin's own row is tried first, then the kept one: the state goes into it.
    let effects = rig.cmd(Command::Shelf(ShelfCommand::ShelfSelectSound {
        sound: Some(SoundRef::Plugin {
            key: SURGE_VST3.into(),
        }),
    }));
    let tried = rig.loaded(&effects);
    rig.settle();
    assert_eq!(rig.host.plugins[&tried], FRESH);
    let effects = rig.cmd(Command::Plugins(PluginsCommand::ShelfChooseFavorite { id }));
    assert!(loads(&effects).is_empty(), "no new load");
    assert_eq!(rig.host.plugins[&tried], SET);
    assert_eq!(rig.m.view().shelf.picked_favorite, Some(id));
    rig.cmd(Command::Shelf(ShelfCommand::ShelfConfirm));
    rig.settle();
    let doc = &rig.m.play().song().doc;
    let held = doc.plugin(PluginPlace::Instrument(TrackId(track)));
    assert_eq!(held.unwrap().state, state_of(SET));
}
