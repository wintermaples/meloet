use meloet_model::{Bus, Gain, OutTo};
use meloet_protocol::{
    Command, MixerCommand, OutputName, OutputRef, SendBus, ShelfCommand, SongCommand,
    StatusMessage, StepName, StepWhat, StripName, StripRef, TracksCommand, TransportCommand,
};

use crate::feed::{EngineOp, StripSeat};
use crate::instruments;
use crate::play::mix::tests::three_tracks;
use crate::play::seats::tests::FakeEngine;
use crate::play::tests::{cmd, ready, started, status};
use crate::seen::StripSeen;
use crate::state::{Effect, Model};

fn rig() -> (Model, FakeEngine) {
    instruments::tests::EVERY_SOUND.set(true);
    let mut m = ready();
    let mut engine = FakeEngine::new(&mut m);
    engine.take(&three_tracks(&mut m));
    engine.check(&m, "three tracks");
    (m, engine)
}

/// The ops one command sends, after the engine took them and was compared with the song.
fn go(m: &mut Model, engine: &mut FakeEngine, command: impl Into<Command>) -> Vec<EngineOp> {
    let command: Command = command.into();
    let ctx = format!("{command:?}");
    let effects = cmd(m, command);
    engine.take(&effects);
    engine.check(m, &ctx);
    (effects.into_iter())
        .filter_map(|e| match e {
            Effect::Engine(op) => Some(op),
            _ => None,
        })
        .collect()
}

fn steps(m: &Model) -> u32 {
    m.view().song.undo_count
}

fn last_row(m: &Model) -> (StepName, StepWhat) {
    let n = steps(m);
    let row = m.play().history_rows(n, n).pop().unwrap();
    (row.name, row.what)
}

fn letters(m: &Model) -> Vec<SendBus> {
    m.view().song.returns.iter().map(|r| r.bus).collect()
}

fn send(track: u32, bus: SendBus, db: f32) -> Command {
    Command::Mixer(MixerCommand::SetSend {
        track,
        bus,
        db: Some(db),
        commit: true,
    })
}

fn folder_ids(m: &Model) -> Vec<u32> {
    m.view().song.folders.iter().map(|f| f.id).collect()
}

fn to_folder(id: u32) -> OutputRef {
    OutputRef::Folder { id }
}

#[test]
fn a_return_is_added_and_taken_away_as_one_step_each() {
    let (mut m, mut e) = rig();
    let (m, e) = (&mut m, &mut e);
    assert_eq!(letters(m), [SendBus::A, SendBus::B]);
    let before = steps(m);
    go(m, e, Command::Mixer(MixerCommand::AddReturn));
    assert_eq!(steps(m), before + 1);
    assert_eq!(letters(m), [SendBus::A, SendBus::B, SendBus::C]);
    let strip = StripName::Return { bus: SendBus::C };
    assert_eq!(
        last_row(m),
        (StepName::AddReturn, StepWhat::Strip { strip })
    );
    let c = &m.view().song.returns[2];
    assert_eq!((c.gain_db, c.pan, c.muted), (Some(0.0), 0, false));
    assert!(c.slots.iter().all(Option::is_none));

    // Something sent to it, heard in the engine on its strip.
    let ops = go(m, e, send(2, SendBus::C, -6.0));
    assert!(matches!(&ops[..], [EngineOp::Sends { seat: 1, sends, .. }]
        if sends[Bus::C.index()] == Gain::from_db(-6.0)));
    assert_eq!(m.view().song.tracks[1].sends[2], Some(-6.0));
    let gain = Command::Mixer(MixerCommand::SetGain {
        strip: StripRef::Return { bus: SendBus::C },
        db: Some(-3.0),
        commit: true,
    });
    let ops = go(m, e, gain);
    assert!(matches!(
        ops[..],
        [EngineOp::Strip {
            strip: StripSeat::Return(Bus::C),
            ..
        }]
    ));

    // Taken away: the strip and the send go in the one step, and come back with undo.
    let before = steps(m);
    let ops = go(
        m,
        e,
        Command::Mixer(MixerCommand::RemoveReturn { bus: SendBus::C }),
    );
    assert_eq!(steps(m), before + 1);
    assert_eq!(last_row(m).0, StepName::RemoveReturn);
    assert_eq!(letters(m), [SendBus::A, SendBus::B]);
    assert_eq!(m.view().song.tracks[1].sends[2], None);
    assert!(
        ops.iter()
            .any(|op| matches!(op, EngineOp::Sends { seat: 1, sends, .. }
        if sends[Bus::C.index()] == Gain::SILENT))
    );
    go(m, e, Command::Song(SongCommand::Undo));
    assert_eq!(letters(m).len(), 3);
    assert_eq!(m.view().song.tracks[1].sends[2], Some(-6.0));
    assert_eq!(m.view().song.returns[2].gain_db, Some(-3.0));
    go(m, e, Command::Song(SongCommand::Redo));
    assert_eq!(letters(m).len(), 2);

    // A and B stay; a return that is not there takes nothing.
    let before = steps(m);
    go(
        m,
        e,
        Command::Mixer(MixerCommand::RemoveReturn { bus: SendBus::A }),
    );
    go(
        m,
        e,
        Command::Mixer(MixerCommand::RemoveReturn { bus: SendBus::F }),
    );
    go(m, e, send(2, SendBus::F, -6.0));
    let preview = Command::Mixer(MixerCommand::SetSend {
        track: 2,
        bus: SendBus::F,
        db: Some(0.0),
        commit: false,
    });
    assert!(go(m, e, preview).is_empty(), "not even heard");
    let mute = Command::Mixer(MixerCommand::ToggleReturnMute { bus: SendBus::F });
    go(m, e, mute);
    assert_eq!(steps(m), before);
    assert_eq!(letters(m), [SendBus::A, SendBus::B]);
}

#[test]
fn the_ninth_return_is_refused_with_a_word() {
    let (mut m, mut e) = rig();
    let (m, e) = (&mut m, &mut e);
    for _ in 0..6 {
        go(m, e, Command::Mixer(MixerCommand::AddReturn));
        assert_ne!(status(m), Some(StatusMessage::TooManyReturns));
    }
    assert_eq!(letters(m).len(), 8);
    let before = steps(m);
    go(m, e, Command::Mixer(MixerCommand::AddReturn));
    assert_eq!(steps(m), before);
    assert_eq!(status(m), Some(StatusMessage::TooManyReturns));
    // A letter given back is the next one given out.
    go(
        m,
        e,
        Command::Mixer(MixerCommand::RemoveReturn { bus: SendBus::D }),
    );
    go(m, e, Command::Mixer(MixerCommand::AddReturn));
    assert_eq!(letters(m)[3], SendBus::D);
    // A new engine is told all eight.
    FakeEngine::new(m).check(m, "a new engine");
}

#[test]
fn a_send_goes_before_the_fader_as_one_step() {
    let (mut m, mut e) = rig();
    let (m, e) = (&mut m, &mut e);
    let pre = |on: bool| {
        Command::Mixer(MixerCommand::SetSendPre {
            track: 2,
            bus: SendBus::B,
            pre: on,
        })
    };
    let before = steps(m);
    let ops = go(m, e, pre(true));
    assert_eq!(steps(m), before + 1);
    assert!(matches!(&ops[..], [EngineOp::Sends { seat: 1, pre, .. }] if pre[1] && !pre[0]));
    assert_eq!(m.view().song.tracks[1].sends_pre[..2], [false, true]);
    let (name, what) = last_row(m);
    assert_eq!(name, StepName::SendBeforeFader);
    assert!(matches!(what, StepWhat::SendOf { bus: SendBus::B, track } if track.number == 2));
    // The same again is nothing; back is another step.
    assert!(go(m, e, pre(true)).is_empty());
    assert_eq!(steps(m), before + 1);
    go(m, e, pre(false));
    assert_eq!(last_row(m).0, StepName::SendAfterFader);
    go(m, e, Command::Song(SongCommand::Undo));
    assert!(m.view().song.tracks[1].sends_pre[1]);
    // Also while recording, as the send's level.
    cmd(m, Command::Transport(TransportCommand::Record));
    started(m);
    let effects = cmd(m, pre(false));
    e.take(&effects);
    assert!(!m.view().song.tracks[1].sends_pre[1]);
}

#[test]
fn a_track_goes_where_the_person_put_it() {
    let (mut m, mut e) = rig();
    let (m, e) = (&mut m, &mut e);
    go(
        m,
        e,
        Command::Tracks(TracksCommand::GroupTracks { tracks: vec![2] }),
    );
    let f = folder_ids(m)[0];
    let out = |m: &Model, at: usize| m.view().song.tracks[at].output;
    assert_eq!(out(m, 0), OutputRef::Master);
    assert_eq!(out(m, 1), to_folder(f));

    // Track 3 into the folder's bus: its row stays where it is.
    let before = steps(m);
    let set =
        |track: u32, to: OutputRef| Command::Mixer(MixerCommand::SetTrackOutput { track, to });
    let ops = go(m, e, set(3, to_folder(f)));
    assert_eq!(steps(m), before + 1);
    assert!(matches!(
        ops[..],
        [EngineOp::TrackFolder {
            seat: 2,
            folder: Some(_)
        }]
    ));
    assert_eq!(out(m, 2), to_folder(f));
    assert_eq!(m.view().song.folders[0].tracks, [2]);
    let (name, what) = last_row(m);
    assert_eq!(name, StepName::SetOutput);
    let StepWhat::Output { strip, to } = what else {
        panic!("{what:?}");
    };
    assert!(matches!(strip, StripName::Track { track } if track.number == 3));
    assert!(matches!(to, OutputName::Folder { folder } if folder.name == "フォルダ"));

    // Track 2 past its folder; where it goes already is nothing.
    go(m, e, set(2, OutputRef::Master));
    assert_eq!(out(m, 1), OutputRef::Master);
    let before = steps(m);
    assert!(go(m, e, set(2, OutputRef::Master)).is_empty());
    assert!(go(m, e, set(1, OutputRef::Master)).is_empty());
    assert!(go(m, e, set(1, to_folder(9_999))).is_empty());
    assert_eq!(steps(m), before);

    // The folder ungrouped: the choices that named it go with it, in that step.
    go(
        m,
        e,
        Command::Tracks(TracksCommand::UngroupFolder { folder: f }),
    );
    assert_eq!(out(m, 2), OutputRef::Master);
    assert_eq!(m.play().song().doc.tracks[2].output, None);
    go(m, e, Command::Song(SongCommand::Undo));
    assert_eq!(out(m, 2), to_folder(f));
    go(m, e, Command::Song(SongCommand::Undo));
    go(m, e, Command::Song(SongCommand::Undo));
    assert_eq!((out(m, 1), out(m, 2)), (to_folder(f), OutputRef::Master));
    FakeEngine::new(m).check(m, "a new engine");
}

#[test]
fn a_bus_goes_into_another_and_a_ring_is_refused_with_a_word() {
    let (mut m, mut e) = rig();
    let (m, e) = (&mut m, &mut e);
    for track in [1, 2, 3] {
        go(
            m,
            e,
            Command::Tracks(TracksCommand::GroupTracks {
                tracks: vec![track],
            }),
        );
    }
    let f = folder_ids(m);
    let set =
        |folder: u32, to: OutputRef| Command::Mixer(MixerCommand::SetFolderOutput { folder, to });
    let view = |m: &Model, at: usize| {
        let folder = &m.view().song.folders[at];
        (folder.output, folder.output_blocked.clone())
    };
    assert_eq!(view(m, 0), (OutputRef::Master, vec![f[0]]));

    let before = steps(m);
    let ops = go(m, e, set(f[0], to_folder(f[1])));
    assert_eq!(steps(m), before + 1);
    assert!(matches!(ops[..], [EngineOp::FolderOut { to: Some(_), .. }]));
    assert_eq!(view(m, 0), (to_folder(f[1]), vec![f[0]]));
    // The second cannot go back into the first.
    assert_eq!(view(m, 1), (OutputRef::Master, vec![f[0], f[1]]));
    let (name, what) = last_row(m);
    assert_eq!(name, StepName::SetOutput);
    assert!(matches!(
        what,
        StepWhat::Output {
            strip: StripName::Folder { .. },
            ..
        }
    ));

    go(m, e, set(f[1], to_folder(f[2])));
    assert_eq!(view(m, 2).1, f);
    let before = steps(m);
    for (folder, to) in [(f[2], f[0]), (f[2], f[1]), (f[1], f[0]), (f[0], f[0])] {
        assert!(go(m, e, set(folder, to_folder(to))).is_empty());
        assert_eq!(status(m), Some(StatusMessage::OutputLoop));
    }
    assert_eq!(steps(m), before);

    // The folder in the middle goes: what went into it goes to the master, in that step.
    go(
        m,
        e,
        Command::Tracks(TracksCommand::UngroupFolder { folder: f[1] }),
    );
    assert_eq!(view(m, 0).0, OutputRef::Master);
    go(m, e, Command::Song(SongCommand::Undo));
    assert_eq!(view(m, 0).0, to_folder(f[1]));
    assert_eq!(view(m, 1).0, to_folder(f[2]));
    FakeEngine::new(m).check(m, "a new engine");

    // Not while counting in or recording.
    cmd(m, Command::Transport(TransportCommand::Record));
    started(m);
    let before = steps(m);
    cmd(m, set(f[0], OutputRef::Master));
    cmd(m, Command::Mixer(MixerCommand::AddReturn));
    cmd(
        m,
        Command::Mixer(MixerCommand::SetTrackOutput {
            track: 1,
            to: to_folder(f[2]),
        }),
    );
    assert_eq!(steps(m), before);
}

#[test]
fn a_chain_turned_around_in_one_jump_is_told_without_a_ring() {
    // 1 → 2 → 3 in the song, then (many steps later) 3 → 2 → 1: a jump through the history
    // goes from one to the other at once, and no op may close a ring on the way.
    let (mut m, mut e) = rig();
    let (m, e) = (&mut m, &mut e);
    for track in [1, 2, 3] {
        go(
            m,
            e,
            Command::Tracks(TracksCommand::GroupTracks {
                tracks: vec![track],
            }),
        );
    }
    let f = folder_ids(m);
    let set =
        |folder: u32, to: OutputRef| Command::Mixer(MixerCommand::SetFolderOutput { folder, to });
    go(m, e, set(f[0], to_folder(f[1])));
    go(m, e, set(f[1], to_folder(f[2])));
    let chained = steps(m);
    go(m, e, set(f[0], OutputRef::Master));
    go(m, e, set(f[1], to_folder(f[0])));
    go(m, e, set(f[2], to_folder(f[1])));
    let turned = steps(m);
    for _ in 0..3 {
        let ops = go(m, e, jump(m, chained));
        assert_eq!(m.view().song.folders[0].output, to_folder(f[1]));
        assert!(
            ops.iter()
                .any(|op| matches!(op, EngineOp::FolderOut { .. }))
        );
        go(m, e, jump(m, turned));
        assert_eq!(m.view().song.folders[2].output, to_folder(f[1]));
    }
}

/// 「ここまで戻す」 on row `index`.
fn jump(m: &Model, index: u32) -> Command {
    let step = m.history_rows(index, index).pop().map_or(0, |r| r.step);
    Command::Song(SongCommand::HistoryJump { index, step })
}

#[test]
fn a_return_that_goes_takes_its_effect_and_what_was_chosen_on_it() {
    let (mut m, mut e) = rig();
    let (m, e) = (&mut m, &mut e);
    go(m, e, Command::Mixer(MixerCommand::AddReturn));
    let strip = StripRef::Return { bus: SendBus::C };
    let mode = meloet_protocol::ShelfMode::InsertEffect { strip, slot: 1 };
    go(m, e, Command::Shelf(ShelfCommand::OpenShelf { mode }));
    let effect = Some(meloet_protocol::EffectKind::Chorus);
    go(
        m,
        e,
        Command::Shelf(ShelfCommand::ShelfSelectEffect { effect }),
    );
    go(m, e, Command::Shelf(ShelfCommand::ShelfConfirm));
    let slots = |m: &Model| m.view().song.returns.get(2).map(|r| r.inserts());
    assert_eq!(slots(m).unwrap()[1], effect);
    assert!(
        m.view().params.selected.is_some(),
        "the new effect is chosen"
    );

    // The return goes: the engine's strip is a new one, and nothing is chosen.
    go(
        m,
        e,
        Command::Mixer(MixerCommand::RemoveReturn { bus: SendBus::C }),
    );
    assert_eq!(slots(m), None);
    assert_eq!(m.view().params.selected, None);
    assert!(
        (e.strip(m, meloet_model::StripId::Return(Bus::C))
            .inserts
            .iter())
        .all(Option::is_none)
    );
    // No effect goes into a return that is not there.
    go(m, e, Command::Shelf(ShelfCommand::OpenShelf { mode }));
    go(
        m,
        e,
        Command::Shelf(ShelfCommand::ShelfSelectEffect { effect }),
    );
    go(m, e, Command::Shelf(ShelfCommand::ShelfConfirm));
    assert_eq!(slots(m), None);
    // Back with undo, its effect made again.
    let steps = steps(m);
    while m.view().song.returns.len() < 3 {
        go(m, e, Command::Song(SongCommand::Undo));
        assert!(m.view().song.undo_count < steps);
    }
    assert_eq!(slots(m).unwrap()[1], effect);
}

struct Rng(u64);

impl Rng {
    fn below(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) % n.max(1)
    }
}

/// What every `Doc` keeps of sends and buses.
fn check_doc(m: &Model, ctx: &str) {
    let doc = &m.play().song().doc;
    for t in &doc.tracks {
        for bus in Bus::ALL {
            let sent = t.sends[bus.index()] != Gain::SILENT || t.sends_pre[bus.index()];
            assert!(doc.returns.has(bus) || !sent, "{ctx}: a send to no return");
        }
        if let Some(OutTo::Folder(id)) = t.output {
            assert!(doc.folder(id).is_some(), "{ctx}: an output to no folder");
        }
    }
    for f in &doc.folders {
        let mut at = f.output;
        for _ in 0..=doc.folders.len() {
            let Some(id) = at else {
                break;
            };
            assert_ne!(id, f.id, "{ctx}: a ring of buses");
            at = doc.folder(id).expect("an output to a folder").output;
        }
        assert!(at.is_none(), "{ctx}: a ring of buses");
    }
    assert_eq!(doc.check_lanes(), Ok(()), "{ctx}");
    assert!(meloet_model::folders::folders_ok(doc), "{ctx}");
}

#[test]
fn random_routing_with_undo_redo_and_jumps_keeps_the_engine_with_the_song() {
    let buses = [
        SendBus::A,
        SendBus::B,
        SendBus::C,
        SendBus::D,
        SendBus::E,
        SendBus::F,
        SendBus::G,
        SendBus::H,
    ];
    let mut made = [0u32; 12];
    for seed in 1..=10u64 {
        let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let (mut m, mut e) = rig();
        let (m, e) = (&mut m, &mut e);
        for round in 0..300 {
            let ctx = format!("seed {seed}, round {round}");
            let tracks: Vec<u32> = m.view().song.tracks.iter().map(|t| t.id).collect();
            let folders = folder_ids(m);
            let track = |rng: &mut Rng| match tracks.len() {
                0 => 9_999,
                n => tracks[rng.below(n as u64) as usize],
            };
            let to = |rng: &mut Rng| match (folders.len(), rng.below(4)) {
                (0, _) | (_, 0) => OutputRef::Master,
                (n, _) => to_folder(folders[rng.below(n as u64) as usize]),
            };
            let folder = |rng: &mut Rng| match folders.len() {
                0 => 9_999,
                n => folders[rng.below(n as u64) as usize],
            };
            let bus = |rng: &mut Rng| buses[rng.below(8) as usize];
            let action = rng.below(12) as usize;
            let before = steps(m);
            let command = match action {
                0 => Command::Mixer(MixerCommand::AddReturn),
                1 => Command::Mixer(MixerCommand::RemoveReturn { bus: bus(&mut rng) }),
                2 => send(track(&mut rng), bus(&mut rng), -12.0 + rng.below(12) as f32),
                3 => Command::Mixer(MixerCommand::SetSendPre {
                    track: track(&mut rng),
                    bus: bus(&mut rng),
                    pre: rng.below(2) == 0,
                }),
                4 => Command::Tracks(TracksCommand::GroupTracks {
                    tracks: vec![track(&mut rng)],
                }),
                5 => Command::Tracks(TracksCommand::UngroupFolder {
                    folder: folder(&mut rng),
                }),
                6 => Command::Mixer(MixerCommand::SetTrackOutput {
                    track: track(&mut rng),
                    to: to(&mut rng),
                }),
                7 | 8 => Command::Mixer(MixerCommand::SetFolderOutput {
                    folder: folder(&mut rng),
                    to: to(&mut rng),
                }),
                9 => Command::Song(SongCommand::Undo),
                10 => Command::Song(SongCommand::Redo),
                _ => {
                    let total = before + m.view().song.redo_count;
                    jump(m, 1 + rng.below(u64::from(total)) as u32)
                }
            };
            let effects = cmd(m, command);
            e.take(&effects);
            e.check(m, &ctx);
            check_doc(m, &ctx);
            if steps(m) > before && action < 9 {
                made[action] += 1;
            }
        }
        FakeEngine::new(m).check(m, "a new engine at the end");
    }
    // Every kind of step was really made, many times.
    for (action, count) in made.iter().enumerate().take(9) {
        assert!(*count >= 10, "action {action} made {count} steps");
    }
}

#[test]
fn the_book_tells_a_new_engine_the_sends_and_the_ways_of_the_buses() {
    let (mut m, mut e) = rig();
    let (m, e) = (&mut m, &mut e);
    let book = &mut crate::feed::mixbook::MixBook::default();
    fn note(book: &mut crate::feed::mixbook::MixBook, ops: Vec<EngineOp>) {
        for op in &ops {
            book.note(op);
        }
    }
    note(book, m.engine_seats());
    for track in [1, 2, 3] {
        note(
            book,
            go(
                m,
                e,
                Command::Tracks(TracksCommand::GroupTracks {
                    tracks: vec![track],
                }),
            ),
        );
    }
    let f = folder_ids(m);
    let pre = Command::Mixer(MixerCommand::SetSendPre {
        track: 1,
        bus: SendBus::A,
        pre: true,
    });
    note(book, go(m, e, pre));
    for (folder, to) in [(f[2], f[1]), (f[1], f[0])] {
        let to = to_folder(to);
        note(
            book,
            go(
                m,
                e,
                Command::Mixer(MixerCommand::SetFolderOutput { folder, to }),
            ),
        );
    }
    let ops = book.ops();
    let outs: Vec<_> = (ops.iter())
        .filter(|op| matches!(op, EngineOp::FolderOut { .. }))
        .collect();
    assert_eq!(outs.len(), 2);
    assert!(
        ops.iter()
            .any(|op| matches!(op, EngineOp::Sends { pre, .. } if pre[0]))
    );
    // Each becomes a command of the engine.
    for op in outs {
        assert!(crate::feed::mixbook::command(op).is_some());
    }
    // A folder that goes takes its way out of the book.
    note(
        book,
        go(
            m,
            e,
            Command::Tracks(TracksCommand::UngroupFolder { folder: f[2] }),
        ),
    );
    let left = (book.ops().iter())
        .filter(|op| matches!(op, EngineOp::FolderOut { .. }))
        .count();
    assert_eq!(left, 1);
}
