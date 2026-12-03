//! The drawn EQ through the rules: a band dragged is heard and is one step on
//! release, bands 5 to 8 come and go, and the slot whose sound is watched follows the panel.

use meloet_model::effects::eq4;
use meloet_protocol::{
    Band, Command, EffectKind, EffectsCommand, InsertRef, MixerCommand, SelectedParams,
    ShelfCommand, ShelfMode, SongCommand, StepName, StripRef, WorkspaceCommand,
};

use crate::feed::{EngineOp, StripSeat};
use crate::instruments;
use crate::play::mix::tests::three_tracks;
use crate::play::seats::tests::FakeEngine;
use crate::play::tests::ready;
use crate::state::{Effect, Input, Model};

const T1: StripRef = StripRef::Track { id: 1 };

fn rig() -> (Model, FakeEngine) {
    instruments::tests::EVERY_SOUND.set(true);
    let mut m = ready();
    let mut engine = FakeEngine::new(&mut m);
    engine.take(&three_tracks(&mut m));
    engine.check(&m, "three tracks");
    (m, engine)
}

fn go(m: &mut Model, engine: &mut FakeEngine, command: impl Into<Command>) -> Vec<EngineOp> {
    let command: Command = command.into();
    let ctx = format!("{command:?}");
    let effects = m.handle(Input::Command(command));
    engine.take(&effects);
    engine.check(m, &ctx);
    (effects.into_iter())
        .filter_map(|e| match e {
            Effect::Engine(op) => Some(op),
            _ => None,
        })
        .collect()
}

fn at(strip: StripRef, slot: u8) -> InsertRef {
    InsertRef { strip, slot }
}

fn add(m: &mut Model, e: &mut FakeEngine, strip: StripRef, slot: u8, effect: EffectKind) {
    let mode = ShelfMode::InsertEffect { strip, slot };
    go(m, e, Command::Shelf(ShelfCommand::OpenShelf { mode }));
    let effect = Some(effect);
    go(
        m,
        e,
        Command::Shelf(ShelfCommand::ShelfSelectEffect { effect }),
    );
    go(m, e, Command::Shelf(ShelfCommand::ShelfConfirm));
}

fn values(m: &Model) -> Vec<f32> {
    match m.view().params.selected {
        Some(SelectedParams::Builtin(sel)) => sel.values,
        other => panic!("no built-in effect in the panel: {other:?}"),
    }
}

fn band(insert: InsertRef, band: u8, freq: f32, gain: f32, width: f32, commit: bool) -> Command {
    Command::Effects(EffectsCommand::SetEqBand {
        insert,
        band,
        freq,
        gain,
        width,
        commit,
    })
}

fn watched(ops: &[EngineOp]) -> Option<Option<(StripSeat, usize)>> {
    ops.iter().rev().find_map(|op| match op {
        EngineOp::WatchSlot { at, .. } => Some(*at),
        _ => None,
    })
}

fn newest_step(m: &Model) -> StepName {
    let total = m.view().history.total;
    m.history_rows(total, total)[0].name.clone()
}

#[test]
fn a_band_dragged_is_heard_and_is_one_step_when_let_go() {
    let (m, e) = &mut rig();
    add(m, e, T1, 0, EffectKind::Eq4);
    go(
        m,
        e,
        Command::Effects(EffectsCommand::SelectInsert {
            insert: Some(at(T1, 0)),
        }),
    );
    let steps = m.view().history.total;
    let before = values(m);
    for (freq, gain) in [(2000.0, -2.0), (2400.0, -4.5)] {
        let ops = go(m, e, band(at(T1, 0), 2, freq, gain, 1.2, false));
        assert!(
            ops.iter().any(|op| matches!(op, EngineOp::Param { .. })),
            "the engine hears it: {ops:?}"
        );
    }
    assert_eq!(values(m), before, "the song is as it was");
    assert_eq!(m.view().history.total, steps);
    assert_eq!(m.play().mix_previews().len(), 3, "the band's three rows");

    go(m, e, band(at(T1, 0), 2, 2400.0, -4.5, 1.2, true));
    assert!(m.play().mix_previews().is_empty());
    let v = values(m);
    assert_eq!(v[eq4::HIGH_MID_FREQ as usize], 2400.0);
    assert_eq!(v[eq4::HIGH_MID_GAIN as usize], -4.5);
    assert_eq!(v[eq4::HIGH_MID_WIDTH as usize], 1.2);
    assert_eq!(m.view().history.total, steps + 1, "one step");
    assert_eq!(newest_step(m), StepName::MoveEqBand { band: 2 });

    // Esc during a drag: the sound is the song's again.
    go(m, e, band(at(T1, 0), 1, 300.0, 6.0, 1.0, false));
    go(m, e, Command::Mixer(MixerCommand::CancelMixPreview));
    assert!(m.play().mix_previews().is_empty());
    assert_eq!(values(m), v);

    // A band not in use, a band past the eighth, a slot without an EQ: nothing.
    go(m, e, band(at(T1, 0), 4, 300.0, 6.0, 1.0, true));
    go(m, e, band(at(T1, 0), 8, 300.0, 6.0, 1.0, true));
    go(m, e, band(at(T1, 3), 1, 300.0, 6.0, 1.0, true));
    assert_eq!(m.view().history.total, steps + 1);
    go(m, e, Command::Song(SongCommand::Undo));
    assert_eq!(values(m), before);
}

#[test]
fn bands_5_to_8_come_and_go_and_the_new_one_is_chosen() {
    let (m, e) = &mut rig();
    add(m, e, T1, 1, EffectKind::Eq4);
    go(
        m,
        e,
        Command::Effects(EffectsCommand::SelectInsert {
            insert: Some(at(T1, 1)),
        }),
    );
    let add_band = |at: Option<[f32; 2]>| {
        Command::Effects(EffectsCommand::AddEqBand {
            insert: InsertRef { strip: T1, slot: 1 },
            at,
        })
    };
    go(m, e, add_band(Some([300.0, 3.0])));
    let v = values(m);
    assert_eq!(v[eq4::extra(0, eq4::ON) as usize], 1.0);
    assert_eq!(v[eq4::extra(0, eq4::FREQ) as usize], 300.0);
    assert_eq!(newest_step(m), StepName::AddEqBand { band: 4 });
    let Some(SelectedParams::Builtin(sel)) = m.view().params.selected else {
        panic!("the EQ");
    };
    assert_eq!(sel.row, Some(eq4::extra(0, eq4::FREQ)));
    for _ in 0..3 {
        go(m, e, add_band(None));
    }
    let total = m.view().history.total;
    go(m, e, add_band(None));
    assert_eq!(m.view().history.total, total, "eight in use: nothing");
    go(
        m,
        e,
        Command::Effects(EffectsCommand::RemoveEqBand {
            insert: at(T1, 1),
            band: 6,
        }),
    );
    assert_eq!(values(m)[eq4::extra(2, eq4::ON) as usize], 0.0);
    assert_eq!(newest_step(m), StepName::RemoveEqBand { band: 6 });
    go(
        m,
        e,
        Command::Effects(EffectsCommand::RemoveEqBand {
            insert: at(T1, 1),
            band: 1,
        }),
    );
    assert_eq!(m.view().history.total, total + 1, "the first four stay");
}

#[test]
fn the_watched_slot_follows_the_panel_and_its_spectrum() {
    let (m, e) = &mut rig();
    add(m, e, T1, 0, EffectKind::Compressor);
    add(m, e, T1, 2, EffectKind::Eq4);
    assert!(m.view().workspace.eq_spectrum, "on unless turned off");
    go(
        m,
        e,
        Command::Effects(EffectsCommand::SelectInsert {
            insert: Some(at(T1, 0)),
        }),
    );
    let ops = go(
        m,
        e,
        Command::Effects(EffectsCommand::SelectInsert {
            insert: Some(at(T1, 2)),
        }),
    );
    assert_eq!(m.view().workspace.layout.right_front, Some(Band::Params));
    let s = StripSeat::Track(0);
    assert_eq!(watched(&ops), Some(Some((s, 2))));
    // Moving the EQ: the engine's mark goes with its slot; nothing more is told.
    let ops = go(
        m,
        e,
        Command::Effects(EffectsCommand::MoveInsert {
            insert: at(T1, 2),
            to: 0,
        }),
    );
    assert_eq!(watched(&ops), None);
    // Another effect in the panel: none.
    let ops = go(
        m,
        e,
        Command::Effects(EffectsCommand::SelectInsert {
            insert: Some(at(T1, 1)),
        }),
    );
    assert_eq!(watched(&ops), Some(None));
    let ops = go(
        m,
        e,
        Command::Effects(EffectsCommand::SelectInsert {
            insert: Some(at(T1, 0)),
        }),
    );
    assert_eq!(watched(&ops), Some(Some((s, 0))));
    // 「スペクトル」 off: none, and it is a setting.
    let effects = m.handle(Input::Command(Command::Workspace(
        WorkspaceCommand::SetEqSpectrum { on: false },
    )));
    assert!(effects.iter().any(|e| matches!(e, Effect::SaveSettings(_))));
    e.take(&effects);
    let ops: Vec<EngineOp> = (effects.into_iter())
        .filter_map(|e| match e {
            Effect::Engine(op) => Some(op),
            _ => None,
        })
        .collect();
    assert_eq!(watched(&ops), Some(None));
    assert!(!m.view().workspace.eq_spectrum);
    let ops = go(
        m,
        e,
        Command::Workspace(WorkspaceCommand::SetEqSpectrum { on: true }),
    );
    assert_eq!(watched(&ops), Some(Some((s, 0))));
    // The panel folded: none.
    let ops = go(
        m,
        e,
        Command::Workspace(WorkspaceCommand::ToggleBand { band: Band::Params }),
    );
    assert_ne!(m.view().workspace.layout.right_front, Some(Band::Params));
    assert_eq!(watched(&ops), Some(None));
    let ops = go(
        m,
        e,
        Command::Workspace(WorkspaceCommand::ToggleBand { band: Band::Params }),
    );
    assert_eq!(watched(&ops), Some(Some((s, 0))));
    // 「選んだノート」 pressed in front of the panels: none.
    let ops = go(m, e, Command::Workspace(WorkspaceCommand::FoldRightPanels));
    assert!(m.view().workspace.layout.right_open.is_empty());
    assert_eq!(watched(&ops), Some(None));
}

#[test]
fn an_engine_made_anew_is_told_the_watched_slot_where_it_is_now() {
    let mut book = crate::feed::mixbook::MixBook::default();
    let seat = StripSeat::Track(2);
    let op = EngineOp::WatchSlot {
        at: Some((seat, 3)),
        serial: 5,
    };
    assert!(book.note(&op));
    assert_eq!(book.ops(), std::slice::from_ref(&op));
    book.note(&EngineOp::MoveInsert {
        strip: seat,
        from: 3,
        to: 1,
    });
    let moved = EngineOp::WatchSlot {
        at: Some((seat, 1)),
        serial: 5,
    };
    assert_eq!(book.ops(), std::slice::from_ref(&moved));
    assert!(matches!(
        crate::feed::mixbook::command(&moved),
        Some(meloet_engine::EngineCommand::SetWatchSlot {
            at: Some((meloet_engine::MixStrip::Track(2), 1)),
            serial: 5,
        })
    ));
    book.note(&EngineOp::ClearSeat { seat: 2 });
    assert!(book.ops().is_empty());
    book.note(&op);
    book.note(&EngineOp::WatchSlot {
        at: None,
        serial: 0,
    });
    assert!(book.ops().is_empty());
}

#[test]
fn a_band_a_frozen_track_refuses_chooses_no_row() {
    let (m, e) = &mut rig();
    add(m, e, T1, 0, EffectKind::Eq4);
    let clip = meloet_protocol::ArrangeCommand::CreateClip { track: 1, tick: 0 };
    go(m, e, Command::Arrange(clip));
    let freeze = meloet_protocol::TracksCommand::SetFrozen { track: 1, on: true };
    go(m, e, Command::Tracks(freeze));
    let insert = at(T1, 0);
    go(
        m,
        e,
        Command::Effects(EffectsCommand::SelectInsert {
            insert: Some(insert),
        }),
    );
    let before = (m.view().song.undo_count, m.view().params.selected);
    assert!(before.1.is_some());
    go(
        m,
        e,
        Command::Effects(EffectsCommand::AddEqBand { insert, at: None }),
    );
    assert_eq!((m.view().song.undo_count, m.view().params.selected), before);
}
