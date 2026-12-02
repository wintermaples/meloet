//! 「聞きくらべ」 through the rules: what the engine is told, that the song and its
//! history never change, and how the comparison follows the song.

use meloet_model::Gain;
use meloet_model::effects::compressor;
use meloet_protocol::{
    Band, Command, CompareView, EffectKind, EffectsCommand, InsertRef, ShelfCommand, ShelfMode,
    SongAnswer, SongCommand, StripRef, TracksCommand, WorkspaceCommand,
};

use crate::feed::{EngineOp, StripSeat};
use crate::instruments;
use crate::play::mix::tests::three_tracks;
use crate::play::seats::tests::FakeEngine;
use crate::play::tests::{cmd, ready};
use crate::state::{Effect, Input, Model};

const T1: StripRef = StripRef::Track { id: 1 };
const MASTER: StripRef = StripRef::Master;

fn rig() -> (Model, FakeEngine) {
    instruments::tests::EVERY_SOUND.set(true);
    let mut m = ready();
    let mut engine = FakeEngine::new(&mut m);
    engine.take(&three_tracks(&mut m));
    engine.check(&m, "three tracks");
    (m, engine)
}

/// The ops one command or input sends, after the engine took them and was compared with
/// what it is to hear.
fn go_input(m: &mut Model, engine: &mut FakeEngine, input: Input) -> Vec<EngineOp> {
    let ctx = format!("{input:?}");
    let effects = m.handle(input);
    engine.take(&effects);
    engine.check(m, &ctx);
    (effects.into_iter())
        .filter_map(|e| match e {
            Effect::Engine(op) => Some(op),
            _ => None,
        })
        .collect()
}

fn go(m: &mut Model, engine: &mut FakeEngine, command: impl Into<Command>) -> Vec<EngineOp> {
    go_input(m, engine, Input::Command(command.into()))
}

fn at(strip: StripRef, slot: u8) -> InsertRef {
    InsertRef { strip, slot }
}

fn add(m: &mut Model, e: &mut FakeEngine, strip: StripRef, slot: u8, effect: EffectKind) {
    let mode = ShelfMode::InsertEffect { strip, slot };
    go(m, e, Command::Shelf(ShelfCommand::OpenShelf { mode }));
    go(
        m,
        e,
        Command::Shelf(ShelfCommand::ShelfSelectEffect {
            effect: Some(effect),
        }),
    );
    go(m, e, Command::Shelf(ShelfCommand::ShelfConfirm));
}

fn compare(m: &Model) -> Option<CompareView> {
    m.view().workspace.compare
}

/// The serial of the slot the engine hears in and out.
fn serial(e: &FakeEngine) -> u32 {
    match e.listen {
        Some(EngineOp::ListenSlot { serial, .. }) => serial,
        _ => panic!("no slot is compared"),
    }
}

fn listen_slot(
    at: (StripSeat, usize),
    out: bool,
    heard: f64,
    passed: f64,
    serial: u32,
) -> EngineOp {
    EngineOp::ListenSlot {
        at: Some(at),
        out,
        heard: Gain::from_db(heard),
        passed: Gain::from_db(passed),
        serial,
    }
}

fn measured(m: &mut Model, e: &mut FakeEngine, louder_db: f32) -> Vec<EngineOp> {
    let serial = serial(e);
    go_input(m, e, Input::CompareLoudness { serial, louder_db })
}

#[test]
fn the_insert_is_heard_in_and_out_at_the_same_loudness_and_the_song_never_changes() {
    let (m, e) = &mut rig();
    add(m, e, T1, 0, EffectKind::Compressor);
    let song = m.play().song().doc.clone();
    let steps = m.view().song.undo_count;
    let file = m.view().song.file;
    let seat = (StripSeat::Track(0), 0);

    // Opened: as the song has it, nothing passed by, nothing brought down yet.
    let ops = go(
        m,
        e,
        Command::Effects(EffectsCommand::CompareInsert { insert: at(T1, 0) }),
    );
    let first = serial(e);
    assert_eq!(ops, [listen_slot(seat, false, 0.0, 0.0, first)]);
    let view = compare(m).expect("open");
    assert_eq!(
        view,
        CompareView {
            insert: at(T1, 0),
            heard_in: true,
            matched: true,
            louder_db: None,
            measuring: true,
        }
    );

    // 「切る」, then the number: the louder side (the compressor's, +1.8) comes down.
    let ops = go(
        m,
        e,
        Command::Effects(EffectsCommand::SetCompareIn { heard_in: false }),
    );
    assert_eq!(ops, [listen_slot(seat, true, 0.0, 0.0, first)]);
    let ops = measured(m, e, 1.84);
    assert_eq!(ops, [listen_slot(seat, true, -1.8, 0.0, first)]);
    let view = compare(m).expect("open");
    assert_eq!((view.louder_db, view.measuring), (Some(1.8), false));
    // A number that settles by less than 0.1 dB changes nothing.
    assert!(measured(m, e, 1.81).is_empty());

    // 「音量をそろえる」 off: both as they are; on again.
    let ops = go(
        m,
        e,
        Command::Effects(EffectsCommand::SetCompareMatch { on: false }),
    );
    assert_eq!(ops, [listen_slot(seat, true, 0.0, 0.0, first)]);
    go(
        m,
        e,
        Command::Effects(EffectsCommand::SetCompareMatch { on: true }),
    );
    // Quieter with the insert: the sound passing by comes down instead.
    let ops = measured(m, e, -3.0);
    assert_eq!(ops, [listen_slot(seat, true, 0.0, -3.0, first)]);
    // Never more than 24 dB.
    let ops = measured(m, e, 40.0);
    assert_eq!(ops, [listen_slot(seat, true, -24.0, 0.0, first)]);
    assert_eq!(compare(m).and_then(|v| v.louder_db), Some(40.0));

    // Closed: the engine hears the song again.
    let ops = go(m, e, Command::Effects(EffectsCommand::EndCompare));
    assert_eq!(
        ops,
        [EngineOp::ListenSlot {
            at: None,
            out: false,
            heard: Gain::UNITY,
            passed: Gain::UNITY,
            serial: 0,
        }]
    );
    assert_eq!(compare(m), None);
    assert!(e.listen.is_none());
    assert_eq!(m.play().song().doc, song);
    assert_eq!(m.view().song.undo_count, steps);
    assert_eq!(m.view().song.file, file);
    assert!(go(m, e, Command::Effects(EffectsCommand::EndCompare)).is_empty());
}

#[test]
fn a_passed_by_insert_is_compared_with_its_delay_counted_and_follows_its_bypass() {
    let (m, e) = &mut rig();
    add(m, e, MASTER, 1, EffectKind::Compressor);
    go(
        m,
        e,
        Command::Effects(EffectsCommand::ToggleBypass {
            insert: at(MASTER, 1),
        }),
    );
    let seat = (StripSeat::Master, 1);

    // As the song has it (「切る」), but never passed by with 「とばす」 while compared.
    let ops = go(
        m,
        e,
        Command::Effects(EffectsCommand::CompareInsert {
            insert: at(MASTER, 1),
        }),
    );
    let first = serial(e);
    assert_eq!(
        ops,
        [
            EngineOp::Bypass {
                strip: StripSeat::Master,
                slot: 1,
                bypassed: false,
            },
            listen_slot(seat, true, 0.0, 0.0, first),
        ]
    );
    assert_eq!(compare(m).map(|v| v.heard_in), Some(false));
    // 「とばす」 of the song: what is heard follows it; still the same measurement.
    let ops = go(
        m,
        e,
        Command::Effects(EffectsCommand::ToggleBypass {
            insert: at(MASTER, 1),
        }),
    );
    assert_eq!(ops, [listen_slot(seat, false, 0.0, 0.0, first)]);
    assert_eq!(compare(m).map(|v| v.heard_in), Some(true));
    go(
        m,
        e,
        Command::Effects(EffectsCommand::ToggleBypass {
            insert: at(MASTER, 1),
        }),
    );
    assert_eq!(compare(m).map(|v| v.heard_in), Some(false));

    // Closed: 「とばす」 as the song has it.
    let ops = go(m, e, Command::Effects(EffectsCommand::EndCompare));
    assert_eq!(ops.len(), 2);
    assert!(ops.contains(&EngineOp::Bypass {
        strip: StripSeat::Master,
        slot: 1,
        bypassed: true,
    }));
}

#[test]
fn a_change_of_the_insert_is_measured_anew_and_an_old_number_is_not_taken() {
    let (m, e) = &mut rig();
    add(m, e, T1, 2, EffectKind::Compressor);
    go(
        m,
        e,
        Command::Effects(EffectsCommand::CompareInsert { insert: at(T1, 2) }),
    );
    let first = serial(e);
    measured(m, e, 2.0);

    // A drag of one of its values: measured anew while it goes on, the number kept.
    let param = |value: f32, commit: bool| {
        Command::Effects(EffectsCommand::SetParam {
            insert: at(T1, 2),
            effect: EffectKind::Compressor,
            param: compressor::THRESHOLD,
            value,
            commit,
        })
    };
    go(m, e, param(-30.0, false));
    let second = serial(e);
    assert_ne!(second, first);
    let view = compare(m).expect("open");
    assert_eq!((view.louder_db, view.measuring), (Some(2.0), true));
    // The trims stay where they were meanwhile.
    assert_eq!(
        e.listen,
        Some(listen_slot(
            (StripSeat::Track(0), 2),
            false,
            -2.0,
            0.0,
            second
        ))
    );
    // Let go at the value heard last (one step of the song): what is heard did not change,
    // so neither does the measurement. A number of before is not taken.
    go(m, e, param(-30.0, true));
    let third = serial(e);
    assert_eq!(third, second);
    go_input(
        m,
        e,
        Input::CompareLoudness {
            serial: first,
            louder_db: 9.0,
        },
    );
    assert_eq!(
        compare(m).map(|v| (v.louder_db, v.measuring)),
        Some((Some(2.0), true))
    );
    measured(m, e, 4.5);
    assert_eq!(
        compare(m).map(|v| (v.louder_db, v.measuring)),
        Some((Some(4.5), false))
    );

    // Moved to another slot: it follows, and what it hears is another sound, so anew.
    go(
        m,
        e,
        Command::Effects(EffectsCommand::MoveInsert {
            insert: at(T1, 2),
            to: 0,
        }),
    );
    assert_eq!(compare(m).map(|v| v.insert), Some(at(T1, 0)));
    let fourth = serial(e);
    assert_ne!(fourth, third);
    assert_eq!(
        e.listen,
        Some(listen_slot(
            (StripSeat::Track(0), 0),
            false,
            -4.5,
            0.0,
            fourth
        ))
    );
    // Undo moves it back, and the comparison with it.
    go(m, e, Command::Song(SongCommand::Undo));
    assert_eq!(compare(m).map(|v| v.insert), Some(at(T1, 2)));
}

#[test]
fn the_comparison_ends_when_its_insert_goes_and_with_another_song() {
    let (m, e) = &mut rig();
    add(m, e, T1, 1, EffectKind::Compressor);
    add(m, e, MASTER, 2, EffectKind::Compressor);
    go(
        m,
        e,
        Command::Effects(EffectsCommand::CompareInsert { insert: at(T1, 1) }),
    );
    // Another insert: in its place.
    go(
        m,
        e,
        Command::Effects(EffectsCommand::CompareInsert {
            insert: at(MASTER, 2),
        }),
    );
    assert_eq!(compare(m).map(|v| v.insert), Some(at(MASTER, 2)));
    assert!(matches!(
        e.listen,
        Some(EngineOp::ListenSlot {
            at: Some((StripSeat::Master, 2)),
            ..
        })
    ));
    // The same one again: nothing changes.
    assert!(
        go(
            m,
            e,
            Command::Effects(EffectsCommand::CompareInsert {
                insert: at(MASTER, 2)
            })
        )
        .is_empty()
    );
    // An empty slot: nothing.
    assert!(
        go(
            m,
            e,
            Command::Effects(EffectsCommand::CompareInsert {
                insert: at(MASTER, 3)
            })
        )
        .is_empty()
    );
    assert_eq!(compare(m).map(|v| v.insert), Some(at(MASTER, 2)));

    go(
        m,
        e,
        Command::Effects(EffectsCommand::RemoveEffect {
            insert: at(MASTER, 2),
        }),
    );
    assert_eq!(compare(m), None);
    assert!(e.listen.is_none());
    go(m, e, Command::Song(SongCommand::Undo));
    assert_eq!(
        compare(m),
        None,
        "taking it back does not open the box again"
    );

    // A track that goes takes the comparison of its insert along.
    go(
        m,
        e,
        Command::Effects(EffectsCommand::CompareInsert { insert: at(T1, 1) }),
    );
    go(
        m,
        e,
        Command::Tracks(TracksCommand::DeleteTrack { track: 1 }),
    );
    assert_eq!(compare(m), None);

    // Another song.
    go(
        m,
        e,
        Command::Effects(EffectsCommand::CompareInsert {
            insert: at(MASTER, 2),
        }),
    );
    assert!(compare(m).is_some());
    let mut effects = cmd(m, Command::Song(SongCommand::NewSong));
    if let Some(dialog) = m.view().workspace.song_dialog {
        effects.extend(cmd(
            m,
            Command::Song(SongCommand::AnswerSongDialog {
                dialog: dialog.id,
                answer: SongAnswer::DontSave,
            }),
        ));
    }
    e.take(&effects);
    assert_eq!(compare(m), None);
}

#[test]
fn esc_closes_the_box_in_its_turn() {
    let (m, e) = &mut rig();
    add(m, e, T1, 0, EffectKind::Compressor);
    go(
        m,
        e,
        Command::Workspace(WorkspaceCommand::ToggleBand { band: Band::Mixer }),
    );
    go(
        m,
        e,
        Command::Effects(EffectsCommand::CompareInsert { insert: at(T1, 0) }),
    );
    let bands = m.view().workspace.layout.lower.clone();
    go(m, e, Command::Workspace(WorkspaceCommand::Back));
    assert_eq!(compare(m), None);
    assert_eq!(m.view().workspace.layout.lower, bands, "the box first");
}

#[test]
fn an_engine_made_anew_is_told_the_slot_heard_in_and_out_where_it_is_now() {
    let mut book = crate::feed::mixbook::MixBook::default();
    let seat = StripSeat::Track(2);
    let heard = listen_slot((seat, 3), true, -1.5, 0.0, 7);
    assert!(book.note(&heard));
    assert_eq!(book.ops(), std::slice::from_ref(&heard));
    book.note(&EngineOp::MoveInsert {
        strip: seat,
        from: 3,
        to: 0,
    });
    assert_eq!(book.ops(), [listen_slot((seat, 0), true, -1.5, 0.0, 7)]);
    let command = crate::feed::mixbook::command(&book.ops()[0]);
    assert!(matches!(
        command,
        Some(meloet_engine::EngineCommand::SetListenSlot {
            at: Some((meloet_engine::MixStrip::Track(2), 0)),
            out: true,
            passed: 1.0,
            serial: 7,
            ..
        })
    ));
    // The strip made new in the engine has no slot heard in and out.
    book.note(&EngineOp::ClearSeat { seat: 2 });
    assert!(book.ops().is_empty());
    book.note(&heard);
    book.note(&EngineOp::ListenSlot {
        at: None,
        out: false,
        heard: Gain::UNITY,
        passed: Gain::UNITY,
        serial: 0,
    });
    assert!(book.ops().is_empty());
}
