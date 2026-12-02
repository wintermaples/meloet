//! The mix of a step or of a snapshot heard over the song, the song and its
//! history as they were, the song's own mix back when it is left, and applied as one step
//! that sounds as what was heard.

use meloet_model::effects::compressor;
use meloet_model::{Doc, Gain, Pan, StripId, TrackId};
use meloet_protocol::{
    BarSpan, Command, EffectKind, EffectsCommand, InsertRef, MixFrom, MixLevelState, MixLevelView,
    MixListenView, MixMatchOver, MixerCommand, SendBus, ShelfCommand, ShelfMode, SongCommand,
    StepName, StepWhat, StripRef, WorkspaceCommand,
};

use crate::feed::{EngineOp, StripSeat};
use crate::instruments;
use crate::play::mix::tests::three_tracks;
use crate::play::seats::tests::FakeEngine;
use crate::play::tests::ready;
use crate::state::{Effect, Input, Model};

const T1: StripRef = StripRef::Track { id: 1 };
const T2: StripRef = StripRef::Track { id: 2 };
const S1: StripId = StripId::Track(TrackId(1));

fn go(m: &mut Model, engine: &mut FakeEngine, input: Input) -> Vec<EngineOp> {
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

fn cmd(m: &mut Model, e: &mut FakeEngine, command: impl Into<Command>) -> Vec<EngineOp> {
    go(m, e, Input::Command(command.into()))
}

fn gain(m: &mut Model, e: &mut FakeEngine, strip: StripRef, db: f32) {
    let command = Command::Mixer(MixerCommand::SetGain {
        strip,
        db: Some(db),
        commit: true,
    });
    cmd(m, e, command);
}

fn add_effect(m: &mut Model, e: &mut FakeEngine, strip: StripRef, slot: u8, effect: EffectKind) {
    let mode = ShelfMode::InsertEffect { strip, slot };
    cmd(m, e, Command::Shelf(ShelfCommand::OpenShelf { mode }));
    let effect = Some(effect);
    cmd(
        m,
        e,
        Command::Shelf(ShelfCommand::ShelfSelectEffect { effect }),
    );
    cmd(m, e, Command::Shelf(ShelfCommand::ShelfConfirm));
}

fn ratio(m: &mut Model, e: &mut FakeEngine, value: f32) {
    let command = Command::Effects(EffectsCommand::SetParam {
        insert: InsertRef { strip: T1, slot: 1 },
        effect: EffectKind::Compressor,
        param: compressor::RATIO,
        value,
        commit: true,
    });
    cmd(m, e, command);
}

/// Three tracks and these steps: 1 a compressor on track 1, 2 its ratio 8, 3 the fader of
/// track 1 at −6, 4 the send of track 1 to B before the fader, 5 the ratio 2, 6 the fader of
/// track 1 at −12, 7 the fader of track 2 at −3, 8 an EQ on track 2.
fn rig() -> (Model, FakeEngine) {
    instruments::tests::EVERY_SOUND.set(true);
    let mut m = ready();
    let mut engine = FakeEngine::new(&mut m);
    engine.take(&three_tracks(&mut m));
    {
        let (m, e) = (&mut m, &mut engine);
        add_effect(m, e, T1, 1, EffectKind::Compressor);
        ratio(m, e, 8.0);
        gain(m, e, T1, -6.0);
        let pre = Command::Mixer(MixerCommand::SetSendPre {
            track: 1,
            bus: SendBus::B,
            pre: true,
        });
        cmd(m, e, pre);
        ratio(m, e, 2.0);
        gain(m, e, T1, -12.0);
        gain(m, e, T2, -3.0);
        add_effect(m, e, T2, 0, EffectKind::Eq4);
        assert_eq!(m.view().song.undo_count, 8);
    }
    (m, engine)
}

/// Row `index` of the history band as `ListenMix` names it.
fn step(m: &Model, index: u32) -> MixFrom {
    let row = m.history_rows(index, index).pop().expect("the row");
    MixFrom::Step {
        index,
        step: row.step,
    }
}

/// The level match as a hearing begins with the song stopped at its start and no loop.
fn level_at_first(state: MixLevelState) -> MixLevelView {
    MixLevelView {
        matched: true,
        over: MixMatchOver::Here,
        bars: Some(BarSpan { from: 1, to: 9 }),
        louder_db: None,
        state,
    }
}

fn heard(m: &Model) -> Option<MixListenView> {
    m.view().workspace.mix_listen
}

fn song(m: &Model) -> Doc {
    m.play().song().doc.clone()
}

fn mixer_ops(ops: &[EngineOp]) -> Vec<&EngineOp> {
    (ops.iter())
        .filter(|op| {
            matches!(
                op,
                EngineOp::Strip { .. }
                    | EngineOp::Sends { .. }
                    | EngineOp::Bypass { .. }
                    | EngineOp::Param { .. }
                    | EngineOp::Insert { .. }
            )
        })
        .collect()
}

#[test]
fn the_mix_of_a_step_is_heard_and_nothing_of_the_song_changes() {
    let (m, e) = &mut rig();
    let before = song(m);
    let from = step(m, 4);
    let ops = cmd(
        m,
        e,
        Command::Mixer(MixerCommand::ListenMix { from: from.clone() }),
    );
    let seat = StripSeat::Track(0);
    assert!(ops.contains(&EngineOp::Strip {
        strip: seat,
        gain: Gain::from_db(-6.0),
        pan: Pan::CENTER,
    }));
    assert!(ops.contains(&EngineOp::Param {
        strip: seat,
        slot: 1,
        param: compressor::RATIO,
        value: 8.0,
    }));
    // Track 2: its fader as then, and the EQ it did not have passed by.
    assert!(ops.contains(&EngineOp::Strip {
        strip: StripSeat::Track(1),
        gain: Gain::UNITY,
        pan: Pan::CENTER,
    }));
    assert!(ops.contains(&EngineOp::Bypass {
        strip: StripSeat::Track(1),
        slot: 0,
        bypassed: true,
    }));
    assert_eq!(ops.len(), 4, "{ops:?}");
    assert_eq!(
        heard(m),
        Some(MixListenView {
            from,
            then: true,
            strips: 2,
            passed: 1,
            lost: 0,
            level: level_at_first(MixLevelState::Measuring { percent: 0 }),
        })
    );
    assert_eq!(song(m), before);
    assert_eq!(m.view().song.undo_count, 8);
    assert_eq!(m.view().song.redo_count, 0);

    // 「今」 and 「この時」.
    let ops = cmd(
        m,
        e,
        Command::Mixer(MixerCommand::SetListenMixThen { then: false }),
    );
    assert_eq!(ops.len(), 4, "{ops:?}");
    assert_eq!(heard(m).map(|v| v.then), Some(false));
    let ops = cmd(
        m,
        e,
        Command::Mixer(MixerCommand::SetListenMixThen { then: true }),
    );
    assert_eq!(ops.len(), 4, "{ops:?}");

    // Left: the song's values again, and then nothing more.
    let ops = cmd(m, e, Command::Mixer(MixerCommand::EndListenMix));
    assert_eq!(ops.len(), 4, "{ops:?}");
    assert!(ops.contains(&EngineOp::Strip {
        strip: seat,
        gain: Gain::from_db(-12.0),
        pan: Pan::CENTER,
    }));
    assert_eq!(heard(m), None);
    assert!(go(m, e, Input::Tick).is_empty());
    assert_eq!(song(m), before);
}

#[test]
fn a_send_taken_elsewhere_then_is_heard_so() {
    let (m, e) = &mut rig();
    let from = step(m, 3);
    let ops = cmd(m, e, Command::Mixer(MixerCommand::ListenMix { from }));
    let sends = ops.iter().find_map(|op| match op {
        EngineOp::Sends { seat: 0, pre, .. } => Some(*pre),
        _ => None,
    });
    assert_eq!(sends, Some([false; 8]));
    assert!(m.play().song().doc.tracks[0].sends_pre[1]);
}

#[test]
fn what_is_applied_is_what_was_heard_and_one_step() {
    for only in [None, Some(T1), Some(T2), Some(StripRef::Master)] {
        let (m, e) = &mut rig();
        let from = step(m, 4);
        cmd(
            m,
            e,
            Command::Mixer(MixerCommand::ListenMix { from: from.clone() }),
        );
        let listening = song(m);
        let apply = Command::Mixer(MixerCommand::ApplyMix {
            from: from.clone(),
            strip: only,
        });
        let ops = cmd(m, e, apply);
        match only {
            // The engine has the mix already: nothing of the mixer is told again.
            None => assert!(mixer_ops(&ops).is_empty(), "{ops:?}"),
            // The other strips go back to the song's values.
            Some(StripRef::Master) => {}
            Some(_) => assert_eq!(mixer_ops(&ops).len(), 2, "{only:?}: {ops:?}"),
        }
        if only == Some(StripRef::Master) {
            // The master is as it was then: no step, and the mix is heard on.
            assert_eq!(m.view().song.undo_count, 8);
            assert!(heard(m).is_some());
            continue;
        }
        assert_eq!(heard(m), None, "{only:?}");
        assert_eq!(m.view().song.undo_count, 9);
        let row = m.history_rows(9, 9).pop().unwrap();
        assert_eq!(row.name, StepName::ApplyMix);
        assert_eq!(
            matches!(row.what, StepWhat::Strip { .. }),
            only.is_some(),
            "{:?}",
            row.what
        );
        let doc = song(m);
        let t1 = &doc.tracks[0];
        let t2 = &doc.tracks[1];
        if only != Some(T2) {
            assert_eq!(t1.channel.gain, Gain::from_db(-6.0));
            assert_eq!(
                doc.insert(S1, 1).unwrap().value(compressor::RATIO),
                Some(8.0)
            );
            assert!(t1.sends_pre[1]);
        }
        if only != Some(T1) {
            assert_eq!(t2.channel.gain, Gain::UNITY);
            let eq = t2.channel.inserts[0].as_ref().expect("the EQ stays");
            assert!(eq.bypassed);
        }
        // One undo takes all of it back.
        cmd(m, e, Command::Song(SongCommand::Undo));
        assert_eq!(song(m), listening);
    }
}

#[test]
fn the_song_changing_under_the_mix_keeps_it_and_the_songs_mix_changing_ends_it() {
    let (m, e) = &mut rig();
    let from = step(m, 4);
    cmd(
        m,
        e,
        Command::Mixer(MixerCommand::ListenMix { from: from.clone() }),
    );
    // A mute is no part of a mix: a step, and the mix is heard on.
    cmd(m, e, Command::Mixer(MixerCommand::ToggleMute { track: 3 }));
    assert_eq!(m.view().song.undo_count, 9);
    assert_eq!(heard(m).map(|v| v.from), Some(from.clone()));
    cmd(m, e, Command::Song(SongCommand::Undo));
    assert!(heard(m).is_some());
    // A drag goes over the mix, and its release is the song's mix changed.
    let drag = |commit| {
        Command::Mixer(MixerCommand::SetGain {
            strip: T1,
            db: Some(-20.0),
            commit,
        })
    };
    let ops = cmd(m, e, drag(false));
    assert_eq!(ops.len(), 1, "{ops:?}");
    assert!(heard(m).is_some());
    let ops = cmd(m, e, drag(true));
    assert_eq!(heard(m), None);
    // Track 1 keeps the fader as dragged and gets its ratio of now, track 2 its two values.
    assert_eq!(ops.len(), 3, "{ops:?}");

    // An undo of a step of the mixer ends it too.
    cmd(
        m,
        e,
        Command::Mixer(MixerCommand::ListenMix { from: step(m, 4) }),
    );
    assert!(heard(m).is_some());
    cmd(m, e, Command::Song(SongCommand::Undo));
    assert_eq!(heard(m), None);
}

#[test]
fn a_row_that_is_another_step_names_nothing() {
    let (m, e) = &mut rig();
    let MixFrom::Step { step: number, .. } = step(m, 4) else {
        unreachable!()
    };
    let wrong = MixFrom::Step {
        index: 5,
        step: number,
    };
    assert!(
        cmd(
            m,
            e,
            Command::Mixer(MixerCommand::ListenMix {
                from: wrong.clone()
            })
        )
        .is_empty()
    );
    assert_eq!(heard(m), None);
    let none = MixFrom::Step { index: 0, step: 0 };
    cmd(m, e, Command::Mixer(MixerCommand::ListenMix { from: none }));
    let far = MixFrom::Step {
        index: 99,
        step: number,
    };
    cmd(m, e, Command::Mixer(MixerCommand::ListenMix { from: far }));
    assert_eq!(heard(m), None);
    let apply = Command::Mixer(MixerCommand::ApplyMix {
        from: wrong,
        strip: None,
    });
    cmd(m, e, apply);
    assert_eq!(m.view().song.undo_count, 8);

    // A step that could be redone is heard, until a new step drops it.
    cmd(m, e, Command::Mixer(MixerCommand::ToggleMute { track: 3 }));
    cmd(m, e, Command::Mixer(MixerCommand::ToggleMute { track: 2 }));
    cmd(m, e, Command::Song(SongCommand::Undo));
    let dropped = step(m, 10);
    let listen = Command::Mixer(MixerCommand::ListenMix { from: step(m, 4) });
    cmd(m, e, listen);
    assert!(heard(m).is_some());
    cmd(m, e, Command::Mixer(MixerCommand::ToggleMute { track: 3 }));
    assert!(heard(m).is_some(), "row 4 is still its step");
    cmd(m, e, Command::Song(SongCommand::Undo));
    // Row 10 is the new step now: its old number names nothing, and row 4 is heard on.
    cmd(
        m,
        e,
        Command::Mixer(MixerCommand::ListenMix { from: dropped }),
    );
    assert_eq!(heard(m).map(|v| v.from), Some(step(m, 4)));
    let redo = step(m, 10);
    cmd(
        m,
        e,
        Command::Mixer(MixerCommand::ListenMix { from: redo.clone() }),
    );
    assert_eq!(heard(m).map(|v| (v.from, v.strips)), Some((redo, 0)));
    cmd(m, e, Command::Mixer(MixerCommand::ToggleMute { track: 1 }));
    assert_eq!(heard(m), None, "the row is another step now");
}

#[test]
fn the_row_that_is_now_is_the_songs_mix() {
    let (m, e) = &mut rig();
    let from = step(m, 8);
    let ops = cmd(
        m,
        e,
        Command::Mixer(MixerCommand::ListenMix { from: from.clone() }),
    );
    assert!(ops.is_empty());
    assert_eq!(
        heard(m),
        Some(MixListenView {
            from: from.clone(),
            then: true,
            strips: 0,
            passed: 0,
            lost: 0,
            level: level_at_first(MixLevelState::Idle),
        })
    );
    cmd(
        m,
        e,
        Command::Mixer(MixerCommand::ApplyMix { from, strip: None }),
    );
    assert_eq!(m.view().song.undo_count, 8);
    assert!(heard(m).is_some());
    // Esc.
    cmd(m, e, Command::Workspace(WorkspaceCommand::Back));
    assert_eq!(heard(m), None);
}

#[test]
fn an_effect_taken_out_since_cannot_be_heard_and_is_counted() {
    let (m, e) = &mut rig();
    let remove = Command::Effects(EffectsCommand::RemoveEffect {
        insert: InsertRef { strip: T1, slot: 1 },
    });
    cmd(m, e, remove);
    let from = step(m, 4);
    cmd(m, e, Command::Mixer(MixerCommand::ListenMix { from }));
    let view = heard(m).unwrap();
    assert_eq!((view.strips, view.passed, view.lost), (2, 1, 1));
    assert!(m.play().song().doc.insert(S1, 1).is_none());
}

#[test]
fn snapshots_are_kept_heard_named_and_applied() {
    let (m, e) = &mut rig();
    let save = |name: &str, overwrite| {
        Command::Mixer(MixerCommand::SaveMixSnapshot {
            name: name.into(),
            overwrite,
        })
    };
    cmd(m, e, save(" はじめ ", false));
    assert_eq!(m.view().song.undo_count, 9);
    let names = |m: &Model| -> Vec<(String, bool)> {
        let all = m.view().song.mix_snapshots;
        all.into_iter().map(|s| (s.name, s.as_now)).collect()
    };
    assert_eq!(names(m), [("はじめ".to_owned(), true)]);
    let row = m.history_rows(9, 9).pop().unwrap();
    assert_eq!(row.name, StepName::SaveMixSnapshot);
    assert_eq!(
        row.what,
        StepWhat::Name {
            name: "はじめ".into()
        }
    );
    // The name is taken; the same mix written over is no step.
    cmd(m, e, save("はじめ", false));
    cmd(m, e, save("はじめ", true));
    assert_eq!(m.view().song.undo_count, 9);

    gain(m, e, T1, -30.0);
    assert_eq!(names(m), [("はじめ".to_owned(), false)]);
    cmd(m, e, save("二つ目", false));
    assert_eq!(
        names(m),
        [("はじめ".to_owned(), false), ("二つ目".to_owned(), true)]
    );

    let from = MixFrom::Snapshot {
        name: "はじめ".into(),
    };
    let ops = cmd(
        m,
        e,
        Command::Mixer(MixerCommand::ListenMix { from: from.clone() }),
    );
    assert_eq!(
        ops,
        [EngineOp::Strip {
            strip: StripSeat::Track(0),
            gain: Gain::from_db(-12.0),
            pan: Pan::CENTER,
        }]
    );
    assert_eq!(heard(m).map(|v| (v.from, v.strips)), Some((from, 1)));

    // Named anew while it is heard: heard on, under the new name.
    let rename = Command::Mixer(MixerCommand::RenameMixSnapshot {
        name: "はじめ".into(),
        to: "A".into(),
    });
    cmd(m, e, rename);
    let a = MixFrom::Snapshot { name: "A".into() };
    assert_eq!(heard(m).map(|v| v.from), Some(a.clone()));
    let row = m.history_rows(12, 12).pop().unwrap();
    assert_eq!(row.name, StepName::RenameMixSnapshot);
    assert_eq!(
        row.what,
        StepWhat::Renamed {
            from: "はじめ".into(),
            to: "A".into()
        }
    );

    // Applied: one step that names it, and the engine is told nothing of the mixer.
    let apply = Command::Mixer(MixerCommand::ApplyMix {
        from: a.clone(),
        strip: None,
    });
    let ops = cmd(m, e, apply);
    assert!(mixer_ops(&ops).is_empty(), "{ops:?}");
    assert_eq!(heard(m), None);
    let row = m.history_rows(13, 13).pop().unwrap();
    assert_eq!(row.name, StepName::ApplyMix);
    assert_eq!(row.what, StepWhat::Name { name: "A".into() });
    assert_eq!(
        names(m),
        [("A".to_owned(), true), ("二つ目".to_owned(), false)]
    );

    // Deleted while it is heard: the song's mix again.
    let two = MixFrom::Snapshot {
        name: "二つ目".into(),
    };
    cmd(m, e, Command::Mixer(MixerCommand::ListenMix { from: two }));
    assert!(heard(m).is_some());
    let delete = Command::Mixer(MixerCommand::DeleteMixSnapshot {
        name: "二つ目".into(),
    });
    let ops = cmd(m, e, delete);
    assert_eq!(ops.len(), 1, "{ops:?}");
    assert_eq!(heard(m), None);
    assert_eq!(names(m), [("A".to_owned(), true)]);
    let gone = MixFrom::Snapshot {
        name: "二つ目".into(),
    };
    cmd(m, e, Command::Mixer(MixerCommand::ListenMix { from: gone }));
    assert_eq!(heard(m), None);
}

#[test]
fn a_snapshot_written_over_while_it_is_heard_is_heard_as_it_is_now() {
    let (m, e) = &mut rig();
    let save = |overwrite| {
        Command::Mixer(MixerCommand::SaveMixSnapshot {
            name: "a".into(),
            overwrite,
        })
    };
    cmd(m, e, save(false));
    cmd(m, e, Command::Song(SongCommand::Undo));
    cmd(m, e, Command::Song(SongCommand::Undo));
    cmd(m, e, Command::Song(SongCommand::Redo));
    cmd(m, e, Command::Song(SongCommand::Redo));
    gain(m, e, T1, -40.0);
    let from = MixFrom::Snapshot { name: "a".into() };
    cmd(m, e, Command::Mixer(MixerCommand::ListenMix { from }));
    assert_eq!(heard(m).map(|v| v.strips), Some(1));
    let ops = cmd(m, e, save(true));
    assert_eq!(ops.len(), 1, "{ops:?}");
    assert_eq!(heard(m).map(|v| v.strips), Some(0));
}

#[test]
fn another_song_ends_it() {
    let (m, e) = &mut rig();
    let _ = &e;
    let from = step(m, 4);
    cmd(m, e, Command::Mixer(MixerCommand::ListenMix { from }));
    assert!(heard(m).is_some());
    let mut effects = Vec::new();
    let another = meloet_model::Song::new_default();
    m.play_mut().replace_song(another, false, &mut effects);
    assert_eq!(heard(m), None);
    assert!(m.view().song.mix_snapshots.is_empty());
}
