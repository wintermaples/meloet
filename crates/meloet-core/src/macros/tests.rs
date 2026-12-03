use meloet_protocol::{ClipEdge, EffectKind, InsertRef, QuantizeAlign, SendBus};
use serde_json::json;

use super::*;
use crate::settings::temp_dir;
use meloet_protocol::ArrangeCommand;
use meloet_protocol::AudioCommand;
use meloet_protocol::EffectsCommand;
use meloet_protocol::MixerCommand;
use meloet_protocol::NotesCommand;
use meloet_protocol::ShelfCommand;
use meloet_protocol::SongCommand;
use meloet_protocol::TimelineCommand;
use meloet_protocol::TracksCommand;

const MASTER: StripRef = StripRef::Master;

fn track(id: u32) -> StripRef {
    StripRef::Track { id }
}

fn target() -> Target {
    Target {
        take: Some(41),
        notes: vec![2, 5],
        clips: vec![7, 9],
        track: Some(3),
    }
}

/// The step `command` becomes, and the intents it is done with to [`target`].
fn again(command: &Command) -> Vec<Command> {
    let Some(Act::Intent { on, intent }) = shape(command) else {
        panic!("not a step of a macro: {command:?}");
    };
    aim(on, &intent, &target(), &Slots::new())
}

fn set_param(strip: StripRef, slot: u8) -> Command {
    Command::Effects(EffectsCommand::SetParam {
        insert: InsertRef { strip, slot },
        effect: EffectKind::Compressor,
        param: 0,
        value: -30.0,
        commit: true,
    })
}

#[test]
fn a_note_intent_loses_its_take_and_notes_and_gets_the_selected_ones() {
    let made = Command::Notes(NotesCommand::MoveNotes {
        take: 12,
        notes: vec![0, 1, 2],
        ticks: 0,
        keys: 12,
        copy: true,
    });
    let kept = shape(&made).unwrap();
    let blank = Command::Notes(NotesCommand::MoveNotes {
        take: 0,
        notes: vec![],
        ticks: 0,
        keys: 12,
        copy: true,
    });
    let step = Act::Intent {
        on: On::Notes,
        intent: blank,
    };
    assert_eq!(kept, step);
    assert_eq!(kept.needs(), Some(MacroOn::Notes));
    assert!(kept.makes());
    let aimed = Command::Notes(NotesCommand::MoveNotes {
        take: 41,
        notes: vec![2, 5],
        ticks: 0,
        keys: 12,
        copy: true,
    });
    assert_eq!(again(&made), vec![aimed]);
}

#[test]
fn clip_intents_go_to_the_selected_clips_one_by_one_when_they_name_one() {
    let made = Command::Arrange(ArrangeCommand::MoveClips {
        clips: vec![1],
        ticks: 7680,
        tracks: 0,
        copy: true,
    });
    let aimed = Command::Arrange(ArrangeCommand::MoveClips {
        clips: vec![7, 9],
        ticks: 7680,
        tracks: 0,
        copy: true,
    });
    assert_eq!(again(&made), vec![aimed]);
    let made = Command::Arrange(ArrangeCommand::TrimClip {
        clip: 1,
        edge: ClipEdge::End,
        ticks: -960,
    });
    let trim = |clip| {
        Command::Arrange(ArrangeCommand::TrimClip {
            clip,
            edge: ClipEdge::End,
            ticks: -960,
        })
    };
    assert_eq!(again(&made), vec![trim(7), trim(9)]);
    assert_eq!(shape(&made).unwrap().needs(), Some(MacroOn::Clips));
    assert!(!shape(&made).unwrap().makes());
}

#[test]
fn track_and_strip_intents_go_to_the_selected_track_and_the_master_stays() {
    let made = Command::Mixer(MixerCommand::SetSend {
        track: 1,
        bus: SendBus::A,
        db: Some(-12.0),
        commit: true,
    });
    let aimed = Command::Mixer(MixerCommand::SetSend {
        track: 3,
        bus: SendBus::A,
        db: Some(-12.0),
        commit: true,
    });
    assert_eq!(again(&made), vec![aimed]);
    let gain = |strip| {
        Command::Mixer(MixerCommand::SetGain {
            strip,
            db: None,
            commit: true,
        })
    };
    assert_eq!(again(&gain(track(1))), vec![gain(track(3))]);
    assert_eq!(
        shape(&gain(track(1))).unwrap().needs(),
        Some(MacroOn::Track)
    );
    assert_eq!(again(&gain(MASTER)), vec![gain(MASTER)]);
    assert_eq!(shape(&gain(MASTER)).unwrap().needs(), None);
    let bus = StripRef::Return { bus: SendBus::B };
    assert_eq!(again(&gain(bus)), vec![gain(bus)]);
    assert_eq!(again(&set_param(track(1), 2)), vec![set_param(track(3), 2)]);
    // The master is there whatever is selected.
    let nothing = Target::default();
    let Some(Act::Intent { on, intent }) = shape(&gain(MASTER)) else {
        panic!();
    };
    assert_eq!(
        aim(on, &intent, &nothing, &Slots::new()),
        vec![gain(MASTER)]
    );
    let tempo = Command::Timeline(TimelineCommand::SetTempo { bpm: 96.0 });
    assert_eq!(again(&tempo), vec![tempo.clone()]);
    assert_eq!(shape(&tempo).unwrap().needs(), None);
}

#[test]
fn with_nothing_selected_a_step_has_no_intent() {
    let nothing = Target::default();
    for made in [
        Command::Notes(NotesCommand::Legato {
            take: 1,
            notes: vec![0],
        }),
        Command::Arrange(ArrangeCommand::DuplicateClips { clips: vec![1] }),
        Command::Audio(AudioCommand::ClearComp { clip: 1 }),
        Command::Tracks(TracksCommand::DuplicateTrack { track: 1 }),
        set_param(track(1), 0),
    ] {
        let Some(Act::Intent { on, intent }) = shape(&made) else {
            panic!("{made:?}");
        };
        assert_eq!(aim(on, &intent, &nothing, &Slots::new()), vec![]);
    }
    // A take shown with no note selected is nothing to do a note step to.
    let no_notes = Target {
        notes: vec![],
        ..target()
    };
    let Some(Act::Intent { on, intent }) = shape(&Command::Notes(NotesCommand::Legato {
        take: 1,
        notes: vec![0],
    })) else {
        panic!();
    };
    assert_eq!(aim(on, &intent, &no_notes, &Slots::new()), vec![]);
}

#[test]
fn intents_of_a_place_or_a_thing_of_one_song_are_no_steps_of_a_macro() {
    let not = [
        Command::Notes(NotesCommand::AddNote {
            take: Some(1),
            start: 0,
            length: 10,
            key: 60,
            velocity: 100,
        }),
        Command::Notes(NotesCommand::PasteNotes { at: 0 }),
        Command::Audio(AudioCommand::SetClipField {
            clip: 1,
            field: ClipField::Start,
            value: 0.0,
        }),
        Command::Mixer(MixerCommand::SetGain {
            strip: StripRef::Folder { id: 4 },
            db: None,
            commit: true,
        }),
        Command::Tracks(TracksCommand::MoveTrack { track: 1, to: 3 }),
        Command::Song(SongCommand::Undo),
        Command::Song(SongCommand::RunMacro { name: "a".into() }),
        Command::Shelf(ShelfCommand::ShelfConfirm),
        Command::Arrange(ArrangeCommand::DeleteSelected),
    ];
    for command in not {
        assert_eq!(shape(&command), None, "{command:?}");
    }
    let length = Command::Audio(AudioCommand::SetClipField {
        clip: 1,
        field: ClipField::Length,
        value: 960.0,
    });
    assert!(shape(&length).is_some());
    assert_eq!(
        shape_add_effect(StripRef::Folder { id: 1 }, 0, comp()),
        None
    );
    assert_eq!(shape_quantize(Command::Song(SongCommand::Undo)), None);
}

fn comp() -> EffectRef {
    EffectRef::Builtin {
        effect: EffectKind::Compressor,
    }
}

#[test]
fn a_slot_an_effect_of_this_run_went_into_is_where_the_next_steps_go() {
    let Some(Act::Intent { on, intent }) = shape(&set_param(track(1), 0)) else {
        panic!();
    };
    let Some(Act::AddEffect { strip, slot, .. }) = shape_add_effect(track(1), 0, comp()) else {
        panic!();
    };
    assert_eq!((strip, slot), (track(0), 0));
    assert_eq!(aim_strip(strip, &target()), Some(track(3)));
    assert_eq!(aim_strip(strip, &Target::default()), None);
    assert_eq!(aim_strip(MASTER, &Target::default()), Some(MASTER));
    // Slot 0 of the macro went to slot 2 this time.
    let slots = vec![(strip, 0, 2)];
    let aimed = aim(on, &intent, &target(), &slots);
    assert_eq!(aimed, vec![set_param(track(3), 2)]);
    // Another slot, or the same slot of another strip, is not that effect's.
    let Some(Act::Intent { on, intent }) = shape(&set_param(track(1), 1)) else {
        panic!();
    };
    assert_eq!(
        aim(on, &intent, &target(), &slots),
        vec![set_param(track(3), 1)]
    );
    let Some(Act::Intent { on, intent }) = shape(&set_param(MASTER, 0)) else {
        panic!();
    };
    assert_eq!(
        aim(on, &intent, &target(), &slots),
        vec![set_param(MASTER, 0)]
    );
    // The effect put in last is the one a slot named twice means.
    let slots = vec![(strip, 0, 2), (strip, 0, 3)];
    let Some(Act::Intent { on, intent }) = shape(&set_param(track(9), 0)) else {
        panic!();
    };
    assert_eq!(
        aim(on, &intent, &target(), &slots),
        vec![set_param(track(3), 3)]
    );
}

fn quantize_settings() -> Command {
    Command::Notes(NotesCommand::SetQuantize {
        division: 16,
        triplet: false,
        strength: 80,
        swing: 0,
        align: QuantizeAlign::Start,
    })
}

fn kept() -> Macros {
    let mut macros = Macros::default();
    let up = shape(&Command::Notes(NotesCommand::MoveNotes {
        take: 12,
        notes: vec![0],
        ticks: 0,
        keys: 12,
        copy: true,
    }));
    let quantize = shape_quantize(quantize_settings());
    assert!(macros.keep("重ねる".into(), vec![up.unwrap(), quantize.unwrap()]));
    let add = shape_add_effect(track(1), 0, comp()).unwrap();
    let param = shape(&set_param(track(1), 0)).unwrap();
    let master = shape(&Command::Mixer(MixerCommand::SetPan {
        strip: MASTER,
        pan: 0,
        commit: true,
    }));
    assert!(macros.keep("歌".into(), vec![add, param, master.unwrap()]));
    macros
}

#[test]
fn names_are_kept_once_and_a_macro_has_steps() {
    let mut macros = kept();
    let act = shape(&Command::Mixer(MixerCommand::AddReturn)).unwrap();
    assert!(!macros.keep("歌".into(), vec![act.clone()]));
    assert!(!macros.keep("空".into(), vec![]));
    assert!(!macros.keep("多い".into(), vec![act.clone(); MACRO_STEPS_MAX + 1]));
    assert!(macros.keep("多い".into(), vec![act; MACRO_STEPS_MAX]));
    let view = macros.view();
    let names: Vec<_> = view.list.iter().map(|m| m.name.as_str()).collect();
    assert_eq!(names, ["重ねる", "歌", "多い"]);
    assert_eq!(view.list[0].needs, vec![MacroOn::Notes]);
    assert_eq!(view.list[1].needs, vec![MacroOn::Track]);
    assert_eq!(view.list[2].needs, vec![]);
    assert!(macros.remove("歌"));
    assert!(!macros.remove("歌"));
    assert_eq!(name_of("  a  "), Some("a".into()));
    assert_eq!(name_of("   "), None);
    let long = "あ".repeat(MACRO_NAME_MAX + 5);
    assert_eq!(name_of(&long).unwrap().chars().count(), MACRO_NAME_MAX);
}

#[test]
fn the_file_reads_back() {
    let dir = temp_dir("macros");
    let macros = kept();
    save(&dir, &macros).unwrap();
    assert_eq!(load(&dir), macros);
    let names: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten().collect();
    assert_eq!(names.len(), 1, "no temporary file left");
    let value = to_value(&macros).unwrap();
    assert_eq!(value["version"], json!(1));
    assert_eq!(
        value["macros"][0]["steps"][0],
        json!({"kind": "intent", "on": "notes",
               "intent": {"type": "moveNotes", "take": 0, "notes": [], "ticks": 0, "keys": 12,
                          "copy": true}})
    );
    assert_eq!(
        value["macros"][1]["steps"][0],
        json!({"kind": "addEffect", "strip": {"kind": "track", "id": 0}, "slot": 0,
               "effect": {"kind": "builtin", "effect": "compressor"}})
    );
    assert_eq!(load(&temp_dir("macros-none")), Macros::default());
}

#[test]
fn a_macro_with_a_step_that_does_not_read_is_left_out_whole() {
    let step =
        |intent: serde_json::Value, on: &str| json!({"kind": "intent", "on": on, "intent": intent});
    let legato = step(json!({"type": "legato", "take": 0, "notes": []}), "notes");
    let file = json!({"version": 1, "macros": [
        {"name": "いい", "steps": [legato]},
        // An intent this meloet does not know.
        {"name": "新しい", "steps": [legato, step(json!({"type": "notYetMade"}), "song")]},
        // An intent of one place.
        {"name": "場所", "steps": [step(json!({"type": "pasteNotes", "at": 0}), "song")]},
        // Done to another kind of thing than the intent is.
        {"name": "ちがう", "steps": [step(json!({"type": "legato", "take": 0, "notes": []}), "clips")]},
        // Quantize without its settings.
        {"name": "寄せる", "steps": [step(json!({"type": "quantize", "take": 0, "notes": []}), "notes")]},
        {"name": "設定", "steps": [{"kind": "quantize", "settings": {"type": "undo"}}]},
        {"name": "  ", "steps": [legato]},
        {"name": "いい", "steps": [legato, legato]},
        {"name": "空", "steps": []},
        "not a macro",
    ]});
    let read = from_value(file).unwrap();
    let names: Vec<_> = read.list().iter().map(|m| m.name.as_str()).collect();
    assert_eq!(names, ["いい"]);
    assert_eq!(read.list()[0].acts.len(), 1);
    assert!(from_value(json!({"version": 2, "macros": []})).is_none());
    assert!(from_value(json!([])).is_none());
}

#[test]
fn a_macro_this_meloet_does_not_read_is_written_back_as_it_was() {
    let dir = temp_dir("macros-newer");
    let legato = json!({"kind": "intent", "on": "notes",
                        "intent": {"type": "legato", "take": 0, "notes": []}});
    let newer = json!({"name": "新しい", "steps": [legato,
        {"kind": "intent", "on": "song", "intent": {"type": "notYetMade", "how": 3}}]});
    let later_kind = json!({"name": "別の", "steps": [{"kind": "stepOfLater"}]});
    let file =
        json!({"version": 1, "macros": [newer, {"name": "いい", "steps": [legato]}, later_kind]});
    std::fs::write(dir.join(FILE_NAME), file.to_string()).unwrap();
    let mut macros = load(&dir);
    let names = |m: &Macros| m.list().iter().map(|m| m.name.clone()).collect::<Vec<_>>();
    assert_eq!(names(&macros), ["いい"]);
    let act = shape(&Command::Mixer(MixerCommand::AddReturn)).unwrap();
    assert!(macros.keep("足した".into(), vec![act]));
    save(&dir, &macros).unwrap();

    let text = std::fs::read_to_string(dir.join(FILE_NAME)).unwrap();
    let written: Value = serde_json::from_str(&text).unwrap();
    let list = written["macros"].as_array().unwrap();
    assert!(
        list.contains(&newer) && list.contains(&later_kind),
        "{list:?}"
    );
    assert_eq!(list.len(), 4);
    assert_eq!(names(&load(&dir)), ["いい", "足した"]);
    // 「設定を書き出す…」 carries them too.
    let text = crate::settings_file::to_text(
        &crate::settings::Settings::default(),
        &Default::default(),
        &Default::default(),
        &Default::default(),
        &macros,
    )
    .unwrap();
    let carried = crate::settings_file::from_text(&text).unwrap().macros;
    assert_eq!(carried, Some(load(&dir)));
}

#[test]
fn ids_written_into_a_file_by_hand_are_taken_out() {
    let file = json!({"version": 1, "macros": [{"name": "a", "steps": [
        {"kind": "intent", "on": "notes",
         "intent": {"type": "legato", "take": 77, "notes": [1, 2]}},
        {"kind": "addEffect", "strip": {"kind": "track", "id": 5}, "slot": 1,
         "effect": {"kind": "builtin", "effect": "reverb"}},
    ]}]});
    let read = from_value(file).unwrap();
    let blank = Command::Notes(NotesCommand::Legato {
        take: 0,
        notes: vec![],
    });
    let acts = &read.list()[0].acts;
    assert_eq!(
        acts[0],
        Act::Intent {
            on: On::Notes,
            intent: blank
        }
    );
    assert!(matches!(acts[1], Act::AddEffect { strip, slot: 1, .. } if strip == track(0)));
}

#[test]
fn the_settings_file_carries_them() {
    let macros = kept();
    let text = crate::settings_file::to_text(
        &crate::settings::Settings::default(),
        &Default::default(),
        &Default::default(),
        &Default::default(),
        &macros,
    )
    .unwrap();
    let read = crate::settings_file::from_text(&text).unwrap();
    assert_eq!(read.macros, Some(macros));
    // A settings file of before has none, and leaves the PC's as they are.
    let old = text.replace("\"macros\"", "\"somethingElse\"");
    assert_eq!(crate::settings_file::from_text(&old).unwrap().macros, None);
}

/// A `macros.json` as meloet 0.7 wrote it, with every kind of step and every intent a macro can
/// hold (`tests/fixtures/macros-v1.json`; its keys are sorted, so each intent's `type` comes
/// last): every macro and every step reads back, and is written again as it was.
#[test]
fn a_file_written_before_reads_back_step_by_step() {
    const TEXT: &str = include_str!("../../tests/fixtures/macros-v1.json");
    let file: Value = serde_json::from_str(TEXT).unwrap();
    let on_disk = file["macros"].as_array().unwrap();
    let dir = temp_dir("macros-before");
    std::fs::write(dir.join(FILE_NAME), TEXT).unwrap();
    let read = load(&dir);
    let got: Vec<(&str, usize)> = (read.list().iter())
        .map(|m| (m.name.as_str(), m.acts.len()))
        .collect();
    let want: Vec<(&str, usize)> = (on_disk.iter())
        .map(|m| {
            (
                m["name"].as_str().unwrap(),
                m["steps"].as_array().unwrap().len(),
            )
        })
        .collect();
    assert_eq!(
        got, want,
        "a macro with a step that does not read is left out"
    );
    assert_eq!(&read.list()[..2], kept().list());
    for (made, disk) in read.list().iter().zip(on_disk) {
        for (act, step) in made.acts.iter().zip(disk["steps"].as_array().unwrap()) {
            assert_eq!(
                &serde_json::to_value(act).unwrap(),
                step,
                "in {}",
                made.name
            );
        }
    }
    save(&dir, &read).unwrap();
    assert_eq!(std::fs::read_to_string(dir.join(FILE_NAME)).unwrap(), TEXT);
    // 「設定を書き出す…」 carries them the same way.
    let mut part = file.clone();
    part.as_object_mut().unwrap().remove("version");
    let text = json!({"meloet": "settings", "version": 1, "macros": part}).to_string();
    assert_eq!(
        crate::settings_file::from_text(&text).unwrap().macros,
        Some(read)
    );
}
