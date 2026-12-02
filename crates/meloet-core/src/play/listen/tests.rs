//! The seam: another mix heard over the song's, under the drags, and the song's
//! again once it is left. What the other arms use.

use meloet_model::effects::compressor;
use meloet_model::{Bus, Gain, InsertId, Pan, StripId, TrackId};
use meloet_protocol::{Command, EffectKind, MixerCommand, ShelfCommand, ShelfMode, StripRef};

use super::{Listen, ListenChange, Listening};
use crate::feed::{EngineOp, StripSeat};
use crate::instruments;
use crate::play::mix::tests::three_tracks;
use crate::play::seats::tests::FakeEngine;
use crate::play::tests::ready;
use crate::state::{Effect, Input, Model};

const T1: StripRef = StripRef::Track { id: 1 };
const S1: StripId = StripId::Track(TrackId(1));

fn rig() -> (Model, FakeEngine) {
    instruments::tests::EVERY_SOUND.set(true);
    let mut m = ready();
    let mut engine = FakeEngine::new(&mut m);
    engine.take(&three_tracks(&mut m));
    engine.check(&m, "three tracks");
    (m, engine)
}

/// The ops an input sends, after the engine took them and was compared with what it is to
/// hear (the song, the listen-only state over it, the drags over both).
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

fn db(db: f64) -> Gain {
    Gain::from_db(db)
}

#[test]
fn another_mix_is_heard_over_the_song_and_leaving_it_puts_the_song_back() {
    let (m, e) = &mut rig();
    let mode = ShelfMode::InsertEffect { strip: T1, slot: 1 };
    go(
        m,
        e,
        Input::Command(Command::Shelf(ShelfCommand::OpenShelf { mode })),
    );
    let effect = Some(EffectKind::Compressor);
    go(
        m,
        e,
        Input::Command(Command::Shelf(ShelfCommand::ShelfSelectEffect { effect })),
    );
    go(
        m,
        e,
        Input::Command(Command::Shelf(ShelfCommand::ShelfConfirm)),
    );
    let song = m.play().song().doc.clone();
    let steps = m.view().song.undo_count;
    let comp = song.insert(S1, 1).expect("the compressor").id;
    let limiter = song.insert(StripId::Master, 0).expect("the limiter").id;

    m.play_mut().listen_to(Listening::Fixed(Listen {
        changes: vec![
            ListenChange::Gain(S1, db(-6.0)),
            ListenChange::Pan(S1, Pan::new(30)),
            ListenChange::Send(TrackId(1), Bus::B, db(-10.0)),
            ListenChange::Bypass(StripId::Master, limiter, true),
            ListenChange::Param(S1, comp, compressor::RATIO, 8.0),
            // What names something the song does not have is passed over.
            ListenChange::Gain(StripId::Track(TrackId(99)), Gain::SILENT),
            ListenChange::Param(S1, InsertId(999), compressor::RATIO, 2.0),
        ],
        slot: None,
        trim: None,
    }));
    let ops = go(m, e, Input::Tick);
    let seat = StripSeat::Track(0);
    assert!(ops.contains(&EngineOp::Strip {
        strip: seat,
        gain: db(-6.0),
        pan: Pan::new(30),
    }));
    assert!(ops.contains(&EngineOp::Param {
        strip: seat,
        slot: 1,
        param: compressor::RATIO,
        value: 8.0,
    }));
    assert!(ops.contains(&EngineOp::Bypass {
        strip: StripSeat::Master,
        slot: 0,
        bypassed: true,
    }));
    assert!(
        ops.iter()
            .any(|op| matches!(op, EngineOp::Sends { seat: 0, .. }))
    );
    assert_eq!(ops.len(), 4, "{ops:?}");

    // A drag goes over it, and Esc goes back to it.
    let drag = Command::Mixer(MixerCommand::SetGain {
        strip: T1,
        db: Some(-3.0),
        commit: false,
    });
    let ops = go(m, e, Input::Command(drag));
    assert_eq!(
        ops,
        [EngineOp::Strip {
            strip: seat,
            gain: db(-3.0),
            pan: Pan::new(30),
        }]
    );
    go(
        m,
        e,
        Input::Command(Command::Mixer(MixerCommand::CancelMixPreview)),
    );
    assert_eq!(m.play().song().doc, song);
    assert_eq!(m.view().song.undo_count, steps);

    // Left: the song's values again, and then nothing more.
    assert!(m.play_mut().end_listening());
    assert!(!m.play_mut().end_listening());
    let ops = go(m, e, Input::Tick);
    assert_eq!(ops.len(), 4, "{ops:?}");
    assert!(go(m, e, Input::Tick).is_empty());
    assert_eq!(m.play().song().doc, song);
}
