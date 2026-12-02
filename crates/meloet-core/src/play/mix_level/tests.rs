//! The whole-mix level match: the two mixes are measured in turn by jobs of the
//! export, the louder is brought down after the master's inserts while it is heard, and the
//! song, its history and what the engine is told of the song never change. The jobs are not
//! run here: their news are made up (the rendering and its loudness: `state/mix_match`).

use meloet_model::mix_snapshots::{Mix, mix_diff};
use meloet_model::{Doc, Gain, TickRange};
use meloet_protocol::{
    BarSpan, Command, ExportTail, MixFrom, MixLevelState, MixLevelView, MixMatchOver, MixerCommand,
    StripRef, TimelineCommand, TransportCommand,
};

use meloet_model::record::HeldControls;

use crate::ai::PassLevels;
use crate::exporting::{ExportAsk, ExportJob, ExportNews};
use crate::feed::EngineOp;
use crate::instruments;
use crate::play::RecordReport;
use crate::play::mix::tests::three_tracks;
use crate::play::seats::tests::FakeEngine;
use crate::play::tests::ready;
use crate::state::{Effect, Input, Model};

const T1: StripRef = StripRef::Track { id: 1 };
const T2: StripRef = StripRef::Track { id: 2 };
const BAR: u64 = 7_680;

fn go(m: &mut Model, engine: &mut FakeEngine, input: Input) -> Vec<Effect> {
    let ctx = format!("{input:?}");
    let effects = m.handle(input);
    engine.take(&effects);
    engine.check(m, &ctx);
    effects
}

fn cmd(m: &mut Model, e: &mut FakeEngine, command: impl Into<Command>) -> Vec<Effect> {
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

/// Three tracks; step 1 the fader of track 1 at −6, step 2 the fader of track 2 at −3. Also
/// the song after step 1.
fn rig() -> (Model, FakeEngine, Doc) {
    instruments::tests::EVERY_SOUND.set(true);
    let mut m = ready();
    let mut engine = FakeEngine::new(&mut m);
    engine.take(&three_tracks(&mut m));
    gain(&mut m, &mut engine, T1, -6.0);
    let after_first = song(&m);
    gain(&mut m, &mut engine, T2, -3.0);
    assert_eq!(m.view().song.undo_count, 2);
    (m, engine, after_first)
}

fn song(m: &Model) -> Doc {
    m.play().song().doc.clone()
}

fn step(m: &Model, index: u32) -> MixFrom {
    let row = m.history_rows(index, index).pop().expect("the row");
    MixFrom::Step {
        index,
        step: row.step,
    }
}

fn level(m: &Model) -> MixLevelView {
    m.view().workspace.mix_listen.expect("a mix is heard").level
}

fn jobs(effects: &[Effect]) -> Vec<ExportJob> {
    (effects.iter())
        .filter_map(|e| match e {
            Effect::Export(ExportAsk::Render(job)) => Some(*job.clone()),
            _ => None,
        })
        .collect()
}

fn dropped(effects: &[Effect]) -> Vec<u64> {
    (effects.iter())
        .filter_map(|e| match e {
            Effect::Export(ExportAsk::Drop { job }) => Some(*job),
            _ => None,
        })
        .collect()
}

fn one_job(effects: &[Effect]) -> ExportJob {
    let mut jobs = jobs(effects);
    assert_eq!(jobs.len(), 1, "{effects:?}");
    jobs.pop().unwrap()
}

fn measured(job: u64, lufs: Option<f32>) -> Input {
    Input::Export(ExportNews::Measured {
        job,
        passes: vec![PassLevels {
            lufs,
            ..PassLevels::default()
        }],
        analysis: None,
        captured: None,
        clash: None,
    })
}

fn counted(job: u64, percent: u8) -> Input {
    Input::Export(ExportNews::Counted {
        job,
        percent,
        peak_db: None,
        over: 0,
        length_s: 0,
        remaining_s: None,
        lufs: None,
        true_peak_db: None,
        done: false,
    })
}

fn trims(effects: &[Effect]) -> Vec<Gain> {
    (effects.iter())
        .filter_map(|e| match e {
            Effect::Engine(EngineOp::ListenTrim { gain }) => Some(*gain),
            _ => None,
        })
        .collect()
}

/// The mix of step 1 heard and measured: the song's own mix at `own`, the mix heard at
/// `then` (LUFS).
fn measure(m: &mut Model, e: &mut FakeEngine, own: Option<f32>, then: Option<f32>) {
    let from = step(m, 1);
    let first = one_job(&cmd(m, e, Command::Mixer(MixerCommand::ListenMix { from })));
    let second = jobs(&go(m, e, measured(first.id, own)));
    if let Some(second) = second.first() {
        go(m, e, measured(second.id, then));
    }
}

#[test]
fn the_two_mixes_are_measured_in_turn_and_the_louder_comes_down_while_heard() {
    let (m, e, after_first) = &mut rig();
    let before = song(m);
    let from = step(m, 1);

    let effects = cmd(
        m,
        e,
        Command::Mixer(MixerCommand::ListenMix { from: from.clone() }),
    );
    let first = one_job(&effects);
    // The song as it is, over 8 bars from the head of the bar the play line is in; for its
    // loudness only, with no tail.
    assert_eq!(*first.doc, before);
    assert_eq!(first.span, TickRange::new(0, 8 * BAR).unwrap());
    assert_eq!(first.tail, ExportTail::Off);
    assert!(!first.per_track && first.measure.is_some());
    assert_eq!(
        level(m),
        MixLevelView {
            matched: true,
            over: MixMatchOver::Here,
            bars: Some(BarSpan { from: 1, to: 9 }),
            louder_db: None,
            state: MixLevelState::Measuring { percent: 0 },
        }
    );
    go(m, e, counted(first.id, 40));
    assert_eq!(level(m).state, MixLevelState::Measuring { percent: 20 });

    // The song's own mix measured: the song with the mix heard comes next.
    let second = one_job(&go(m, e, measured(first.id, Some(-20.0))));
    assert_eq!(level(m).state, MixLevelState::Measuring { percent: 50 });
    assert_eq!(second.span, first.span);
    assert_eq!(Mix::of(&second.doc), Mix::of(after_first));
    assert!(
        mix_diff(&second.doc, &Mix::of(after_first), None)
            .changes
            .is_empty()
    );
    assert_eq!(second.doc.tracks.len(), before.tracks.len());
    assert_eq!(second.doc.timeline, before.timeline);
    go(m, e, counted(second.id, 60));
    assert_eq!(level(m).state, MixLevelState::Measuring { percent: 80 });

    // 「この時」 is 2.5 dB louder: it comes down by 2.5 dB while it is heard.
    let effects = go(m, e, measured(second.id, Some(-17.5)));
    assert_eq!(trims(&effects), [Gain::from_db(-2.5)]);
    let shown = level(m);
    assert_eq!(shown.louder_db, Some(2.5));
    assert_eq!(shown.state, MixLevelState::Measured);
    assert_eq!(e.trim, Gain::from_db(-2.5));

    // 「今」 is the quieter: nothing comes down.
    cmd(
        m,
        e,
        Command::Mixer(MixerCommand::SetListenMixThen { then: false }),
    );
    assert_eq!(e.trim, Gain::UNITY);
    cmd(
        m,
        e,
        Command::Mixer(MixerCommand::SetListenMixThen { then: true }),
    );
    assert_eq!(e.trim, Gain::from_db(-2.5));
    // 「音量をそろえる」 off: as they are; the number is still shown.
    cmd(
        m,
        e,
        Command::Mixer(MixerCommand::SetListenMixMatch { on: false }),
    );
    assert_eq!(e.trim, Gain::UNITY);
    assert_eq!((level(m).matched, level(m).louder_db), (false, Some(2.5)));
    cmd(
        m,
        e,
        Command::Mixer(MixerCommand::SetListenMixMatch { on: true }),
    );
    assert_eq!(e.trim, Gain::from_db(-2.5));

    // Leaving puts the sound back; the song and its history are as they were.
    let effects = cmd(m, e, Command::Mixer(MixerCommand::EndListenMix));
    assert_eq!(trims(&effects), [Gain::UNITY]);
    assert_eq!(e.trim, Gain::UNITY);
    assert_eq!(song(m), before);
    assert_eq!(m.view().song.undo_count, 2);
    assert_eq!(m.view().song.redo_count, 0);
    // Nothing is measured once the hearing is over.
    assert!(
        jobs(&cmd(
            m,
            e,
            Command::Mixer(MixerCommand::MeasureListenMix {
                over: MixMatchOver::Song
            })
        ))
        .is_empty()
    );
}

#[test]
fn the_songs_own_mix_when_louder_comes_down_while_it_is_heard() {
    let (m, e, _) = &mut rig();
    measure(m, e, Some(-14.0), Some(-20.34));
    assert_eq!(level(m).louder_db, Some(-6.3));
    assert_eq!(e.trim, Gain::UNITY);
    cmd(
        m,
        e,
        Command::Mixer(MixerCommand::SetListenMixThen { then: false }),
    );
    assert_eq!(e.trim, Gain::from_db(-6.3));
}

#[test]
fn at_most_24_db_is_taken_away_and_the_number_is_shown_as_it_is() {
    let (m, e, _) = &mut rig();
    measure(m, e, Some(-50.0), Some(-19.0));
    assert_eq!(level(m).louder_db, Some(31.0));
    assert_eq!(e.trim, Gain::from_db(-24.0));
}

#[test]
fn silence_or_a_failed_rendering_brings_nothing_down() {
    // The song's own mix silent over the stretch: the mix heard is not rendered.
    let (m, e, _) = &mut rig();
    let from = step(m, 1);
    let first = one_job(&cmd(m, e, Command::Mixer(MixerCommand::ListenMix { from })));
    assert!(jobs(&go(m, e, measured(first.id, None))).is_empty());
    assert_eq!(level(m).state, MixLevelState::Silent);
    assert_eq!((level(m).louder_db, e.trim), (None, Gain::UNITY));

    // The mix heard silent.
    let (m, e, _) = &mut rig();
    measure(m, e, Some(-20.0), None);
    assert_eq!(level(m).state, MixLevelState::Silent);
    assert_eq!((level(m).louder_db, e.trim), (None, Gain::UNITY));

    // A measured number, then a rendering that fails: nothing comes down any more.
    let (m, e, _) = &mut rig();
    measure(m, e, Some(-20.0), Some(-18.0));
    assert_eq!(e.trim, Gain::from_db(-2.0));
    let job = one_job(&cmd(
        m,
        e,
        Command::Mixer(MixerCommand::MeasureListenMix {
            over: MixMatchOver::Here,
        }),
    ))
    .id;
    // The number and the gain stay while it is measured anew.
    assert_eq!(level(m).louder_db, Some(2.0));
    assert_eq!(e.trim, Gain::from_db(-2.0));
    let failed = ExportNews::Failed {
        job,
        reason: meloet_protocol::ExportFailure::CannotWrite,
    };
    go(m, e, Input::Export(failed));
    assert_eq!(level(m).state, MixLevelState::Failed);
    assert_eq!((level(m).louder_db, e.trim), (None, Gain::UNITY));
}

#[test]
fn a_change_of_the_song_measures_anew_and_an_earlier_number_is_not_taken() {
    let (m, e, _) = &mut rig();
    measure(m, e, Some(-20.0), Some(-18.0));
    // The loop range is a step that leaves the mix as it was: the mix is still heard, and
    // measured again over its 8 bars.
    let effects = cmd(
        m,
        e,
        Command::Transport(TransportCommand::SetLoop {
            from_bar: 3,
            to_bar: 5,
        }),
    );
    let again = one_job(&effects);
    assert_eq!(again.span, TickRange::new(0, 8 * BAR).unwrap());
    assert_eq!(*again.doc, song(m));
    assert_eq!(level(m).state, MixLevelState::Measuring { percent: 0 });
    assert_eq!(
        (level(m).louder_db, e.trim),
        (Some(2.0), Gain::from_db(-2.0))
    );

    // Over the loop now: the job under way is given up.
    let effects = cmd(
        m,
        e,
        Command::Mixer(MixerCommand::MeasureListenMix {
            over: MixMatchOver::Loop,
        }),
    );
    assert_eq!(dropped(&effects), [again.id]);
    let looped = one_job(&effects);
    assert_eq!(looped.span, TickRange::new(2 * BAR, 4 * BAR).unwrap());
    assert_eq!(level(m).bars, Some(BarSpan { from: 3, to: 5 }));
    assert_eq!(level(m).over, MixMatchOver::Loop);
    // What the job given up says is not taken.
    go(m, e, measured(again.id, Some(-30.0)));
    go(m, e, counted(again.id, 90));
    assert_eq!(level(m).state, MixLevelState::Measuring { percent: 0 });
    let second = one_job(&go(m, e, measured(looped.id, Some(-21.0))));
    go(m, e, measured(second.id, Some(-21.04)));
    assert_eq!(level(m).louder_db, Some(0.0));
    assert_eq!(e.trim, Gain::UNITY);

    // The song's own mix changed: the hearing ends, and the measuring with it.
    let running = one_job(&cmd(
        m,
        e,
        Command::Mixer(MixerCommand::MeasureListenMix {
            over: MixMatchOver::Here,
        }),
    ))
    .id;
    let effects = cmd(
        m,
        e,
        Command::Mixer(MixerCommand::SetGain {
            strip: T1,
            db: Some(-1.0),
            commit: true,
        }),
    );
    assert!(m.view().workspace.mix_listen.is_none());
    assert_eq!(dropped(&effects), [running]);
    assert_eq!(e.trim, Gain::UNITY);
}

#[test]
fn the_stretch_is_the_loop_while_it_is_on_else_8_bars_from_the_bar_of_the_play_line() {
    let (m, e, _) = &mut rig();
    cmd(
        m,
        e,
        Command::Transport(TransportCommand::SetLoop {
            from_bar: 2,
            to_bar: 4,
        }),
    );
    assert!(m.view().song.loop_on);
    let from = step(m, 1);
    let job = one_job(&cmd(
        m,
        e,
        Command::Mixer(MixerCommand::ListenMix { from: from.clone() }),
    ));
    assert_eq!(job.span, TickRange::new(BAR, 3 * BAR).unwrap());
    assert_eq!(level(m).over, MixMatchOver::Loop);
    cmd(m, e, Command::Mixer(MixerCommand::EndListenMix));

    cmd(m, e, Command::Transport(TransportCommand::ToggleLoop));
    cmd(
        m,
        e,
        Command::Transport(TransportCommand::Locate {
            tick: 5 * BAR + 700,
        }),
    );
    let job = one_job(&cmd(m, e, Command::Mixer(MixerCommand::ListenMix { from })));
    assert_eq!(job.span, TickRange::new(5 * BAR, 13 * BAR).unwrap());
    assert_eq!(level(m).bars, Some(BarSpan { from: 6, to: 14 }));

    // 「曲ぜんぶ」 of a song with no clips: nothing to measure.
    let effects = cmd(
        m,
        e,
        Command::Mixer(MixerCommand::MeasureListenMix {
            over: MixMatchOver::Song,
        }),
    );
    assert_eq!(dropped(&effects), [job.id]);
    assert!(jobs(&effects).is_empty());
    assert_eq!(level(m).state, MixLevelState::Idle);
    assert_eq!(level(m).bars, None);
    // A section: from its marker to the next.
    cmd(
        m,
        e,
        Command::Timeline(TimelineCommand::AddMarker {
            name: "A".into(),
            tick: Some(2 * BAR),
        }),
    );
    cmd(
        m,
        e,
        Command::Timeline(TimelineCommand::AddMarker {
            name: "B".into(),
            tick: Some(6 * BAR),
        }),
    );
    let marker = m.view().timeline.markers[0].id;
    let job = one_job(&cmd(
        m,
        e,
        Command::Mixer(MixerCommand::MeasureListenMix {
            over: MixMatchOver::Section { marker },
        }),
    ));
    assert_eq!(job.span, TickRange::new(2 * BAR, 6 * BAR).unwrap());
}

#[test]
fn the_mix_that_is_the_songs_is_not_measured_and_nothing_starts_while_recording() {
    let (m, e, _) = &mut rig();
    let now = step(m, 2);
    assert!(
        jobs(&cmd(
            m,
            e,
            Command::Mixer(MixerCommand::ListenMix { from: now })
        ))
        .is_empty()
    );
    assert_eq!(level(m).state, MixLevelState::Idle);
    cmd(m, e, Command::Mixer(MixerCommand::EndListenMix));

    cmd(
        m,
        e,
        Command::Transport(TransportCommand::SetCountIn { bars: 0 }),
    );
    cmd(m, e, Command::Transport(TransportCommand::Record));
    go(
        m,
        e,
        Input::Record(RecordReport::Started {
            from: 0,
            held: HeldControls::default(),
            also_held: Default::default(),
        }),
    );
    assert!(m.play().busy());
    let from = step(m, 1);
    assert!(jobs(&cmd(m, e, Command::Mixer(MixerCommand::ListenMix { from }))).is_empty());
    assert_eq!(level(m).state, MixLevelState::Measuring { percent: 0 });
    cmd(m, e, Command::Transport(TransportCommand::Record));
    let stopped = RecordReport::Stopped {
        t_us: 100,
        tick: 0.0,
        lap: 0,
    };
    let effects = go(m, e, Input::Record(stopped));
    assert!(!m.play().busy());
    assert_eq!(jobs(&effects).len(), 1, "{effects:?}");
}
