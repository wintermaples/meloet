use meloet_model::TICKS_PER_QUARTER;
use meloet_protocol::{
    ClipView, Command, ReplayGoing, ReplayNote, SongCommand, StatusMessage, StepName, StepWhat,
    TakeNotes, TimelineCommand, TransportCommand, TransportState,
};

use super::super::recent::{HeldNow, Played, PlayedAt};
use super::super::tests::{cmd, event, off, on, ready, record_once, report, started, status};
use super::super::{Heard, RecordReport};
use crate::feed::EngineOp;
use crate::state::{Effect, Input, Model};

const Q: f64 = TICKS_PER_QUARTER as f64;
const BAR: u64 = 4 * TICKS_PER_QUARTER;
const S: u64 = 1_000_000;

/// One clip of two bars: a bass note under four melody notes, the second of them wrong
/// (D for E). The piano roll shows it.
fn two_hands() -> Model {
    let mut m = ready();
    cmd(
        &mut m,
        Command::Timeline(TimelineCommand::SetTempo { bpm: 120.0 }),
    );
    let notes = [
        (36, 0.0, 6.0 * Q),
        (72, 5.0, Q),
        (74, Q, 2.0 * Q),
        (77, 2.0 * Q, 3.0 * Q),
        (79, 3.0 * Q, 4.0 * Q),
    ];
    record_once(&mut m, &notes, 2.0 * BAR as f64);
    let c = clip(&m);
    assert_eq!((c.takes, c.note_count), (1, 5));
    assert_eq!(m.view().arrange.piano_roll_clip, Some(c.id));
    cmd(
        &mut m,
        Command::Transport(TransportCommand::Locate { tick: 0 }),
    );
    m
}

fn clip(m: &Model) -> ClipView {
    let clips = &m.view().song.tracks[0].clips;
    assert_eq!(clips.len(), 1, "{clips:?}");
    clips[0].clone()
}

/// (key, start) of the shown take, at their places in the song, in order of start.
fn notes(m: &Model) -> Vec<(u8, i64)> {
    let clip = clip(m);
    let take = TakeNotes::decode(&m.take_notes(clip.take_id).unwrap()).unwrap();
    let zero = clip.start as i64 + clip.take_offset;
    let mut notes: Vec<_> = (take.notes.iter())
        .map(|n| (n.key, zero + i64::from(n.start)))
        .collect();
    notes.sort_by_key(|&(key, start)| (start, key));
    notes
}

fn steps(m: &Model) -> u32 {
    m.view().song.undo_count
}

fn last_row(m: &Model) -> (StepName, StepWhat) {
    let n = steps(m);
    let row = m.history_rows(n, n).pop().expect("a row");
    (row.name, row.what)
}

fn going(effects: &[Effect]) -> Vec<ReplayGoing> {
    (effects.iter())
        .filter_map(|e| match e {
            Effect::ReplayGoing(g) => Some(g.clone()),
            _ => None,
        })
        .collect()
}

fn moving(run: u32, tick: f64, kind: meloet_model::record::RecEventKind) -> Played {
    Played::Key {
        kind,
        t_us: (tick * 500_000.0 / Q) as u64,
        run,
        at: Some(PlayedAt { tick, lap: 0 }),
    }
}

fn played(m: &mut Model, items: &[Played]) {
    let items = items.to_vec();
    let held = HeldNow::default();
    assert_eq!(m.handle(Input::Played { items, held }), []);
}

/// E played along with the song in place of the wrong D, in run 4; `over`: the run ended.
fn play_the_fix(m: &mut Model, over: bool) {
    played(
        m,
        &[
            moving(4, Q + 30.0, on(76)),
            moving(4, 2.0 * Q - 40.0, off(76)),
        ],
    );
    if over {
        run_over(m);
    }
}

fn run_over(m: &mut Model) {
    let at = Some(PlayedAt {
        tick: 3.0 * Q,
        lap: 0,
    });
    played(
        m,
        &[Played::RunEnded {
            run: 4,
            t_us: 5 * S,
            at,
        }],
    );
}

#[test]
fn replay_and_overdub_are_never_on_together_and_replay_is_not_kept() {
    let mut m = ready();
    assert!(!m.view().transport.replay.on);
    let saved = |e: &[Effect]| e.iter().any(|e| matches!(e, Effect::SaveSettings(_)));
    assert!(!saved(&cmd(
        &mut m,
        Command::Transport(TransportCommand::SetReplay { on: true })
    )));
    assert!(m.view().transport.replay.on && !m.view().transport.overdub);
    assert!(saved(&cmd(
        &mut m,
        Command::Transport(TransportCommand::SetOverdub { on: true })
    )));
    assert!(!m.view().transport.replay.on && m.view().transport.overdub);
    // Taking 「重ねる」 off with it changes what is kept with the PC's settings.
    assert!(saved(&cmd(
        &mut m,
        Command::Transport(TransportCommand::SetReplay { on: true })
    )));
    assert!(m.view().transport.replay.on && !m.view().transport.overdub);
    cmd(
        &mut m,
        Command::Transport(TransportCommand::SetReplay { on: false }),
    );
    assert!(!m.view().transport.replay.on && !m.view().transport.overdub);
}

#[test]
fn a_recording_with_replay_replaces_only_what_was_replayed_as_one_step() {
    let mut m = two_hands();
    let before = clip(&m);
    let old = notes(&m);
    assert_eq!(old, [(36, 0), (72, 5), (74, 1920), (77, 3840), (79, 5760)]);
    let n = steps(&m);
    cmd(
        &mut m,
        Command::Transport(TransportCommand::SetReplay { on: true }),
    );
    cmd(&mut m, Command::Transport(TransportCommand::Record));
    started(&mut m);
    let rec = m.view().transport.recording.unwrap();
    assert!(rec.overdub, "the take goes into the clip there");
    assert_eq!((rec.clip, rec.take), (Some(before.id), 1));

    // The key goes down: the wrong note is said to go, once.
    let down = event(&mut m, on(76), 10, Q + 30.0, 0);
    let wrong = ReplayGoing {
        recording: rec.id,
        take: before.take_id,
        notes: vec![2],
    };
    assert_eq!(going(&down), [wrong]);
    assert_eq!(going(&event(&mut m, off(76), 20, 2.0 * Q - 40.0, 0)), []);

    m.set_now(
        100,
        Some(Heard {
            tick: 3.0 * Q,
            state: TransportState::Recording,
            lap: 0,
        }),
    );
    cmd(&mut m, Command::Transport(TransportCommand::Record));
    report(
        &mut m,
        RecordReport::Stopped {
            t_us: 100,
            tick: 3.0 * Q,
            lap: 0,
        },
    );
    let after = clip(&m);
    assert_eq!((after.id, after.takes), (before.id, 1));
    assert_ne!(after.take_id, before.take_id);
    assert_eq!(
        notes(&m),
        [(36, 0), (72, 5), (76, 1950), (77, 3840), (79, 5760)]
    );
    assert_eq!(steps(&m), n + 1);
    assert_eq!(
        last_row(&m),
        (StepName::Replay, StepWhat::Take { number: 1 })
    );
    cmd(&mut m, Command::Song(SongCommand::Undo));
    assert_eq!(notes(&m), old);
    assert_eq!(clip(&m).take_id, before.take_id);
    cmd(&mut m, Command::Song(SongCommand::Redo));
    assert_eq!(notes(&m).len(), 5);
    assert!(notes(&m).contains(&(76, 1950)));
}

#[test]
fn what_was_played_along_is_shown_first_and_goes_in_as_one_step() {
    let mut m = two_hands();
    let old = notes(&m);
    let n = steps(&m);
    assert_eq!(m.view().piano_roll.replay, None);
    assert!(!m.view().transport.replay.can_put_played);

    // While the run goes on the button is there, and nothing is shown yet.
    play_the_fix(&mut m, false);
    assert!(m.view().transport.replay.can_put_played);
    assert_eq!(m.view().piano_roll.replay, None);

    run_over(&mut m);
    let shown = m.view().piano_roll.replay.expect("shown ahead");
    assert_eq!(shown.goes, [2]);
    assert_eq!(
        shown.comes,
        [ReplayNote {
            start: 1950,
            length: 3800 - 1950,
            key: 76,
            velocity: 100
        }]
    );
    assert_eq!(steps(&m), n, "showing is no step");
    assert_eq!(notes(&m), old);

    m.set_now(6 * S, None);
    cmd(&mut m, Command::Transport(TransportCommand::ReplayPlayed));
    assert_eq!(
        notes(&m),
        [(36, 0), (72, 5), (76, 1950), (77, 3840), (79, 5760)]
    );
    assert_eq!(steps(&m), n + 1);
    assert_eq!(clip(&m).takes, 1);
    assert_eq!(last_row(&m).0, StepName::Replay);
    let view = m.view();
    assert_eq!(view.piano_roll.replay, None);
    assert!(!view.transport.replay.can_put_played && !view.transport.can_keep_played);
    cmd(&mut m, Command::Song(SongCommand::Undo));
    assert_eq!(notes(&m), old);
}

#[test]
fn keeping_what_was_played_with_replay_on_replaces_too() {
    let mut m = two_hands();
    cmd(
        &mut m,
        Command::Transport(TransportCommand::SetReplay { on: true }),
    );
    play_the_fix(&mut m, true);
    m.set_now(6 * S, None);
    cmd(&mut m, Command::Transport(TransportCommand::KeepPlayed));
    assert_eq!(
        notes(&m),
        [(36, 0), (72, 5), (76, 1950), (77, 3840), (79, 5760)]
    );
    assert_eq!(last_row(&m).0, StepName::Replay);
}

#[test]
fn what_was_played_while_the_song_stood_still_is_not_a_replay() {
    let mut m = two_hands();
    let n = steps(&m);
    let still = |t_us, kind| Played::Key {
        kind,
        t_us,
        run: 9,
        at: None,
    };
    played(&mut m, &[still(S, on(76)), still(S + 200_000, off(76))]);
    let view = m.view();
    assert!(view.transport.can_keep_played);
    assert!(!view.transport.replay.can_put_played);
    assert_eq!(view.piano_roll.replay, None);
    m.set_now(2 * S, None);
    cmd(&mut m, Command::Transport(TransportCommand::ReplayPlayed));
    assert_eq!(status(&m), Some(StatusMessage::NothingToKeep));
    assert_eq!(steps(&m), n);
    assert!(m.view().transport.can_keep_played, "still there to keep");
}

#[test]
fn played_where_no_clip_is_it_is_kept_as_a_new_clip() {
    let mut m = two_hands();
    played(
        &mut m,
        &[
            moving(4, 4.0 * BAR as f64, on(60)),
            moving(4, 4.0 * BAR as f64 + 300.0, off(60)),
            Played::RunEnded {
                run: 4,
                t_us: 20 * S,
                at: Some(PlayedAt {
                    tick: 5.0 * BAR as f64,
                    lap: 0,
                }),
            },
        ],
    );
    assert_eq!(m.view().piano_roll.replay, None, "nothing of this clip");
    m.set_now(21 * S, None);
    cmd(&mut m, Command::Transport(TransportCommand::ReplayPlayed));
    assert_eq!(m.view().song.tracks[0].clips.len(), 2);
    assert_eq!(last_row(&m).0, StepName::KeepPlayed);
}

/// What the seat of the keys is sent: whether as `GrowSequence`.
fn sent(effects: &[Effect]) -> Vec<bool> {
    (effects.iter())
        .filter_map(|e| match e {
            Effect::Engine(EngineOp::Sequence { track: 0, .. }) => Some(false),
            Effect::Engine(EngineOp::GrowSequence { track: 0, .. }) => Some(true),
            _ => None,
        })
        .collect()
}

fn tick(m: &mut Model, t_us: u64, tick: f64, lap: u32) -> Vec<Effect> {
    m.set_now(
        t_us,
        Some(Heard {
            tick,
            state: TransportState::Recording,
            lap,
        }),
    );
    m.handle(Input::Tick)
}

#[test]
fn in_a_loop_each_pass_replaces_and_is_sent_whole_when_it_is_over() {
    let mut m = two_hands();
    cmd(
        &mut m,
        Command::Transport(TransportCommand::SetLoop {
            from_bar: 1,
            to_bar: 2,
        }),
    );
    let n = steps(&m);
    cmd(
        &mut m,
        Command::Transport(TransportCommand::SetReplay { on: true }),
    );
    cmd(&mut m, Command::Transport(TransportCommand::Record));
    started(&mut m);
    let bar = BAR as f64;

    // Pass 1: E for the wrong D. Nothing goes to the engine ahead of the pass's end.
    tick(&mut m, 1, 10.0, 0);
    event(&mut m, on(76), 2, Q + 20.0, 0);
    event(&mut m, off(76), 3, 2.0 * Q - 30.0, 0);
    assert_eq!(sent(&tick(&mut m, 4, bar - 50.0, 0)), [] as [bool; 0]);
    let lap = |lap| RecordReport::LapChanged {
        lap,
        frame: 0,
        file_frame: None,
    };
    report(&mut m, lap(1));
    assert_eq!(sent(&tick(&mut m, 5, 10.0, 1)), [false]);
    assert_eq!(steps(&m), n + 1);
    assert_eq!(
        notes(&m),
        [(36, 0), (72, 5), (76, 1940), (77, 3840), (79, 5760)]
    );

    // Pass 2: E flat after all. It replaces the E of pass 1; the old notes said to go are of
    // the take the clip shows now.
    let down = event(&mut m, on(75), 6, Q + 10.0, 1);
    let g = going(&down);
    assert_eq!(g.len(), 1);
    assert_eq!(g[0].take, clip(&m).take_id);
    assert_eq!(g[0].notes.len(), 1);
    event(&mut m, off(75), 7, 2.0 * Q - 30.0, 1);
    m.set_now(8, None);
    cmd(&mut m, Command::Transport(TransportCommand::PlayStop));
    report(
        &mut m,
        RecordReport::Stopped {
            t_us: 8,
            tick: 3.0 * Q,
            lap: 1,
        },
    );
    assert_eq!(
        notes(&m),
        [(36, 0), (72, 5), (75, 1930), (77, 3840), (79, 5760)]
    );
    assert_eq!(steps(&m), n + 2);
    assert_eq!(clip(&m).takes, 1);
    assert_eq!(last_row(&m).0, StepName::Replay);
}

#[test]
fn with_punch_on_the_range_wins_over_replay() {
    let mut m = two_hands();
    cmd(
        &mut m,
        Command::Transport(TransportCommand::SetReplay { on: true }),
    );
    cmd(&mut m, Command::Transport(TransportCommand::TogglePunch));
    if m.view().song.punch_on {
        cmd(&mut m, Command::Transport(TransportCommand::Record));
        let rec = m.view().transport.recording;
        assert!(rec.is_some_and(|r| !r.overdub));
    }
}
