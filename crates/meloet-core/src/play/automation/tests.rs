use meloet_model::automation::LaneId;
use meloet_model::{StepKind, TrackId};
use meloet_protocol::{
    AutoTarget, AutomationCommand, Command, IndexRange, LanePoints, LaneRef, MixerCommand,
    SongCommand, StatusMessage, StripRef, TimelineCommand, TrackRef, TransportCommand,
    TransportState,
};

use crate::play::tests::{cmd, hear, ready, status};
use crate::state::Model;

const T1: StripRef = StripRef::Track { id: 1 };
const Q: u64 = meloet_model::TICKS_PER_QUARTER;
const BAR: u64 = 4 * Q;
const VOLUME: AutoTarget = AutoTarget::Volume;

fn volume_ref() -> LaneRef {
    LaneRef {
        home: meloet_protocol::LaneHome::Track { track: 1 },
        target: VOLUME,
    }
}

fn gain(db: f32, commit: bool) -> Command {
    Command::Mixer(MixerCommand::SetGain {
        strip: T1,
        db: Some(db),
        commit,
    })
}

fn steps(m: &Model) -> Vec<StepKind> {
    m.play().steps()
}

fn last_step(m: &Model) -> StepKind {
    *steps(m).last().expect("a step")
}

fn lane_id(m: &Model, target: AutoTarget) -> u32 {
    let view = m.view();
    let lanes = &view.song.tracks[0].lanes;
    lanes
        .iter()
        .find(|l| l.target == target)
        .expect("the lane")
        .lane_id
}

fn points(m: &Model, target: AutoTarget) -> Vec<(u64, f32)> {
    let bytes = m.play().lane(lane_id(m, target)).expect("the points");
    let lane = LanePoints::decode(&bytes).unwrap();
    lane.points.iter().map(|p| (p.tick, p.value)).collect()
}

fn resting(m: &Model, target: AutoTarget) -> bool {
    let view = m.view();
    let lanes = &view.song.tracks[0].lanes;
    lanes.iter().find(|l| l.target == target).unwrap().resting
}

fn track_gain(m: &Model) -> Option<f32> {
    m.view().song.tracks[0].gain_db
}

/// A volume lane on track 1 that goes from 0.5 at the head to 0.5 at bar 9, flat.
fn with_volume_lane(m: &mut Model) {
    cmd(
        m,
        Command::Automation(AutomationCommand::AddLane {
            home: meloet_protocol::LaneHome::Track { track: 1 },
            target: VOLUME,
        }),
    );
    for tick in [0, 8 * BAR] {
        let lane = lane_id(m, VOLUME);
        cmd(
            m,
            Command::Automation(AutomationCommand::AddAutoPoint {
                lane,
                tick,
                value: Some(0.5),
            }),
        );
    }
}

fn play_at(m: &mut Model, t_us: u64, tick: f64) {
    hear(m, t_us, tick, TransportState::Playing, 0);
}

fn piano() -> TrackRef {
    TrackRef {
        number: 1,
        name: "ピアノ".into(),
    }
}

/// A lane as the engine is told of it: what it moves, and its points.
type Told = (meloet_model::AutoTarget, Vec<(u64, f32)>);

/// What the engine is told of the lanes of track 1: the lanes of each set sent.
fn sent_lanes(effects: &[crate::state::Effect]) -> Vec<Vec<Told>> {
    use crate::feed::EngineOp;
    (effects.iter())
        .filter_map(|e| match e {
            crate::state::Effect::Engine(EngineOp::Automation { lanes, .. }) => {
                Some(lanes.iter().map(|l| (l.target, l.points.clone())).collect())
            }
            _ => None,
        })
        .collect()
}

fn silent(effects: &[crate::state::Effect]) -> Vec<Vec<usize>> {
    use crate::feed::EngineOp;
    (effects.iter())
        .filter_map(|e| match e {
            crate::state::Effect::Engine(EngineOp::SilentTracks { tracks }) => Some(tracks.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn the_engine_gets_the_lanes_that_move_and_not_one_at_rest() {
    use meloet_model::AutoTarget as Target;
    let m = &mut ready();
    let effects = cmd(
        m,
        Command::Automation(AutomationCommand::AddLane {
            home: meloet_protocol::LaneHome::Track { track: 1 },
            target: VOLUME,
        }),
    );
    assert!(
        sent_lanes(&effects).is_empty(),
        "a lane with no point moves nothing"
    );
    let lane = lane_id(m, VOLUME);
    let effects = cmd(
        m,
        Command::Automation(AutomationCommand::AddAutoPoint {
            lane,
            tick: 0,
            value: Some(0.5),
        }),
    );
    assert_eq!(
        sent_lanes(&effects),
        [vec![(Target::Volume, vec![(0, 0.5)])]]
    );
    let lane = lane_id(m, VOLUME);
    let effects = cmd(
        m,
        Command::Automation(AutomationCommand::AddAutoPoint {
            lane,
            tick: BAR,
            value: Some(0.25),
        }),
    );
    assert_eq!(
        sent_lanes(&effects),
        [vec![(Target::Volume, vec![(0, 0.5), (BAR, 0.25)])]]
    );
    // A step that leaves its points tells the engine nothing of them.
    let effects = cmd(
        m,
        Command::Timeline(TimelineCommand::SetTempo { bpm: 90.0 }),
    );
    assert!(sent_lanes(&effects).is_empty());

    // The fader set by hand rests the lane: the engine plays it no more.
    cmd(m, gain(-6.0, false));
    let effects = cmd(m, gain(-6.0, true));
    assert!(resting(m, VOLUME));
    assert_eq!(sent_lanes(&effects), [vec![]]);
    let effects = cmd(m, Command::Song(SongCommand::Undo));
    assert_eq!(
        sent_lanes(&effects),
        [vec![(Target::Volume, vec![(0, 0.5), (BAR, 0.25)])]]
    );
    cmd(m, Command::Song(SongCommand::Redo));
    let effects = cmd(
        m,
        Command::Automation(AutomationCommand::RestoreLane {
            home: meloet_protocol::LaneHome::Track { track: 1 },
            target: VOLUME,
        }),
    );
    assert_eq!(sent_lanes(&effects).len(), 1);
}

#[test]
fn a_mute_lane_takes_the_place_of_the_mute_put_by_hand() {
    let m = &mut ready();
    crate::play::mix::tests::three_tracks(m);
    let seat_of = |m: &Model, id: u32| m.play().seats.of(TrackId(id)).unwrap();
    let (seat, third) = (seat_of(m, 1), seat_of(m, 3));
    let effects = cmd(m, Command::Mixer(MixerCommand::ToggleMute { track: 1 }));
    assert_eq!(silent(&effects), [vec![seat]]);
    let mute = AutoTarget::Mute;
    let effects = cmd(
        m,
        Command::Automation(AutomationCommand::AddLane {
            home: meloet_protocol::LaneHome::Track { track: 1 },
            target: mute,
        }),
    );
    assert!(
        silent(&effects).is_empty(),
        "a lane with no point moves nothing"
    );
    let lane = lane_id(m, mute);
    let effects = cmd(
        m,
        Command::Automation(AutomationCommand::AddAutoPoint {
            lane,
            tick: 0,
            value: Some(0.0),
        }),
    );
    assert_eq!(
        silent(&effects),
        [Vec::<usize>::new()],
        "the engine reads the lane now"
    );
    // Solo still counts: another track soloed leaves this one out.
    let effects = cmd(m, Command::Mixer(MixerCommand::ToggleSolo { track: 2 }));
    assert_eq!(silent(&effects), [vec![seat, third]]);
    cmd(m, Command::Mixer(MixerCommand::ToggleSolo { track: 2 }));
    // M mutes what the lane plays; at rest, the hand's mute is what counts again. The hand's
    // mute was on already, so the step is the rest alone.
    let before = steps(m).len();
    let effects = cmd(m, Command::Mixer(MixerCommand::ToggleMute { track: 1 }));
    assert!(resting(m, mute));
    assert!(m.view().song.tracks[0].muted);
    assert_eq!(silent(&effects), [vec![seat]], "{effects:?}");
    assert_eq!(steps(m).len(), before + 1);
    cmd(m, Command::Song(SongCommand::Undo));
    let effects = cmd(m, Command::Song(SongCommand::Undo));
    assert_eq!(silent(&effects), [vec![seat]], "no point: the hand's mute");
}

#[test]
fn m_on_a_mute_lane_that_mutes_lets_the_track_play() {
    let m = &mut ready();
    crate::play::mix::tests::three_tracks(m);
    let mute = AutoTarget::Mute;
    cmd(
        m,
        Command::Automation(AutomationCommand::AddLane {
            home: meloet_protocol::LaneHome::Track { track: 1 },
            target: mute,
        }),
    );
    let lane = lane_id(m, mute);
    // The engine reads the lane, which mutes the track; the hand's mute is off.
    cmd(
        m,
        Command::Automation(AutomationCommand::AddAutoPoint {
            lane,
            tick: 0,
            value: Some(1.0),
        }),
    );
    let seat = m.play().seats.of(TrackId(1)).unwrap();
    assert!(!m.view().song.tracks[0].muted);
    let before = steps(m).len();
    let effects = cmd(m, Command::Mixer(MixerCommand::ToggleMute { track: 1 }));
    assert!(resting(m, mute));
    assert!(!m.view().song.tracks[0].muted);
    assert!(silent(&effects).is_empty(), "{effects:?}");
    assert!(!m.play().silent_sent.contains(&seat));
    assert_eq!(steps(m).len(), before + 1);
    assert!(matches!(last_step(m), StepKind::RestLane { .. }));
    // Under a lane that plays the track, with the hand's mute off: a mute and the rest.
    cmd(m, Command::Song(SongCommand::Undo));
    let lane = lane_id(m, mute);
    cmd(
        m,
        Command::Automation(AutomationCommand::AddAutoPoint {
            lane,
            tick: 0,
            value: Some(0.0),
        }),
    );
    let effects = cmd(m, Command::Mixer(MixerCommand::ToggleMute { track: 1 }));
    assert!(resting(m, mute));
    assert!(m.view().song.tracks[0].muted);
    assert_eq!(silent(&effects), [vec![seat]], "{effects:?}");
    assert!(matches!(last_step(m), StepKind::Mute { muted: true, .. }));
}

#[test]
fn lanes_and_points_are_steps_and_the_selection_comes_back_with_undo() {
    let m = &mut ready();
    let before = steps(m).len();
    cmd(
        m,
        Command::Automation(AutomationCommand::AddLane {
            home: meloet_protocol::LaneHome::Track { track: 1 },
            target: VOLUME,
        }),
    );
    assert_eq!(steps(m).len(), before + 1);
    let view = m.view();
    let lane = &view.song.tracks[0].lanes[0];
    assert_eq!((lane.points, lane.step, lane.resting), (0, false, false));
    let first_id = lane.lane_id;
    // A lane that is there already is unfolded, which is no step.
    cmd(
        m,
        Command::Automation(AutomationCommand::FoldLane {
            home: meloet_protocol::LaneHome::Track { track: 1 },
            target: VOLUME,
            folded: true,
        }),
    );
    assert_eq!(m.view().automation.folded, [volume_ref()]);
    cmd(
        m,
        Command::Automation(AutomationCommand::AddLane {
            home: meloet_protocol::LaneHome::Track { track: 1 },
            target: VOLUME,
        }),
    );
    assert!(m.view().automation.folded.is_empty());
    assert_eq!(steps(m).len(), before + 1);

    // A point at the tick sent, off the piano roll's grid (the screen has snapped it: the start of a beat, ticks
    // with Shift, 7-readings A-21); the line's value without one: the hand's.
    cmd(
        m,
        Command::Automation(AutomationCommand::AddAutoPoint {
            lane: first_id,
            tick: Q / 4 + 10,
            value: None,
        }),
    );
    assert_eq!(points(m, VOLUME), [(Q / 4 + 10, 0.8)]);
    let second_id = lane_id(m, VOLUME);
    assert_ne!(second_id, first_id);
    let selected = m.view().automation.selected.unwrap();
    assert_eq!(selected.lane_id, second_id);
    assert_eq!(selected.points, [IndexRange { start: 0, end: 1 }]);
    // An old id does nothing.
    cmd(
        m,
        Command::Automation(AutomationCommand::AddAutoPoint {
            lane: first_id,
            tick: 2 * Q,
            value: Some(0.1),
        }),
    );
    assert_eq!(points(m, VOLUME).len(), 1);
    assert_eq!(m.play().lane(first_id), None);

    cmd(
        m,
        Command::Automation(AutomationCommand::AddAutoPoint {
            lane: second_id,
            tick: 2 * Q,
            value: Some(0.2),
        }),
    );
    let third_id = lane_id(m, VOLUME);
    cmd(
        m,
        Command::Automation(AutomationCommand::MoveAutoPoints {
            lane: third_id,
            points: vec![1],
            d_tick: (Q / 2) as i64,
            d_value: 0.1,
        }),
    );
    let got = points(m, VOLUME);
    assert_eq!(got[1].0, 2 * Q + Q / 2);
    assert!((got[1].1 - 0.3).abs() < 1e-6);
    assert_eq!(
        last_step(m),
        StepKind::MoveAutoPoints {
            home: TrackId(1).into(),
            target: meloet_model::AutoTarget::Volume,
            count: 1
        }
    );
    let moved = m.view().automation.selected.unwrap();
    assert_eq!(moved.points, [IndexRange { start: 1, end: 2 }]);

    // Undo: the points, their id and the selection as they were.
    cmd(m, Command::Song(SongCommand::Undo));
    assert_eq!(lane_id(m, VOLUME), third_id);
    let back = m.view().automation.selected.unwrap();
    assert_eq!(
        (back.lane_id, back.points),
        (third_id, vec![IndexRange { start: 1, end: 2 }])
    );
    cmd(m, Command::Song(SongCommand::Redo));
    let id = lane_id(m, VOLUME);
    cmd(
        m,
        Command::Automation(AutomationCommand::SelectAutoPoints {
            lane: id,
            points: vec![0, 1, 9],
        }),
    );
    assert_eq!(
        m.view().automation.selected.unwrap().points,
        [IndexRange { start: 0, end: 2 }]
    );
    cmd(
        m,
        Command::Automation(AutomationCommand::DeleteAutoPoints {
            lane: id,
            points: vec![0],
        }),
    );
    assert_eq!(points(m, VOLUME).len(), 1);
    assert_eq!(m.view().automation.selected, None);
    cmd(
        m,
        Command::Automation(AutomationCommand::DeleteLane {
            home: meloet_protocol::LaneHome::Track { track: 1 },
            target: VOLUME,
        }),
    );
    assert!(m.view().song.tracks[0].lanes.is_empty());
    cmd(m, Command::Song(SongCommand::Undo));
    assert_eq!(m.view().song.tracks[0].lanes.len(), 1);
}

#[test]
fn a_deleted_lane_leaves_the_value_where_the_line_was() {
    let m = &mut ready();
    with_volume_lane(m);
    let lane = lane_id(m, VOLUME);
    // From 0.6 (−6 dB) at the head.
    cmd(
        m,
        Command::Automation(AutomationCommand::MoveAutoPoints {
            lane,
            points: vec![0],
            d_tick: 0,
            d_value: 0.1,
        }),
    );
    cmd(
        m,
        Command::Automation(AutomationCommand::DeleteLane {
            home: meloet_protocol::LaneHome::Track { track: 1 },
            target: VOLUME,
        }),
    );
    assert_eq!(track_gain(m), Some(-6.0));
}

#[test]
fn a_hand_on_a_moving_fader_rests_its_lane_with_the_value_in_one_step() {
    let m = &mut ready();
    with_volume_lane(m);
    let before = steps(m).len();
    for db in [-2.0, -4.0, -6.0] {
        cmd(m, gain(db, false));
    }
    assert_eq!(steps(m).len(), before);
    cmd(m, gain(-6.0, true));
    assert_eq!(steps(m).len(), before + 1);
    assert_eq!(
        last_step(m),
        StepKind::SetGain {
            strip: meloet_model::StripId::Track(TrackId(1))
        }
    );
    assert!(resting(m, VOLUME));
    assert_eq!(track_gain(m), Some(-6.0));
    assert!(matches!(
        status(m),
        Some(StatusMessage::AutomationRested { track, target: meloet_protocol::LaneName::Volume })
            if track == piano()
    ));
    // At rest, a hand is a step as before, and the lane stays at rest.
    cmd(m, gain(-3.0, false));
    cmd(m, gain(-3.0, true));
    assert_eq!(steps(m).len(), before + 2);
    assert!(resting(m, VOLUME));
    // 「もどす」 is a step.
    let effects = cmd(
        m,
        Command::Automation(AutomationCommand::RestoreLane {
            home: meloet_protocol::LaneHome::Track { track: 1 },
            target: VOLUME,
        }),
    );
    drop(effects);
    assert!(!resting(m, VOLUME));
    assert!(matches!(
        status(m),
        Some(StatusMessage::AutomationRestored { .. })
    ));
    // Undo takes back the restore, the value, then the value and the rest together.
    cmd(m, Command::Song(SongCommand::Undo));
    cmd(m, Command::Song(SongCommand::Undo));
    assert!(resting(m, VOLUME));
    cmd(m, Command::Song(SongCommand::Undo));
    assert!(!resting(m, VOLUME));
    assert_eq!(track_gain(m), Some(0.0));
}

#[test]
fn esc_lets_the_lane_move_again_with_no_step() {
    let m = &mut ready();
    with_volume_lane(m);
    let before = steps(m).len();
    cmd(m, gain(-6.0, false));
    cmd(m, Command::Mixer(MixerCommand::CancelMixPreview));
    assert_eq!(steps(m).len(), before);
    assert!(!resting(m, VOLUME));
}

/// On release the engine has the lanes of the step before the hand lets go of the lane, so
/// the old line never plays in between.
#[test]
fn the_lanes_of_the_step_come_before_the_hand_lets_go() {
    use crate::feed::EngineOp;
    use crate::state::Effect;
    let order = |effects: &[Effect]| -> Vec<&str> {
        (effects.iter())
            .filter_map(|e| match e {
                Effect::Engine(EngineOp::Automation { .. }) => Some("lanes"),
                Effect::Engine(EngineOp::HoldLane { on: false, .. }) => Some("let go"),
                _ => None,
            })
            .collect()
    };
    let m = &mut ready();
    with_volume_lane(m);
    cmd(m, gain(-6.0, false));
    let effects = cmd(m, gain(-6.0, true));
    assert!(resting(m, VOLUME));
    assert_eq!(order(&effects), ["lanes", "let go"], "a rest");

    cmd(m, Command::Song(SongCommand::Undo));
    cmd(
        m,
        Command::Automation(AutomationCommand::SetLaneWrite {
            home: meloet_protocol::LaneHome::Track { track: 1 },
            target: VOLUME,
            on: true,
        }),
    );
    cmd(m, Command::Transport(TransportCommand::PlayStop));
    play_at(m, 1_000, (2 * Q) as f64);
    cmd(m, gain(-6.0, false));
    play_at(m, 2_000, (2 * Q + Q / 4) as f64);
    let effects = cmd(m, gain(0.0, true));
    assert!(matches!(last_step(m), StepKind::WriteAutomation { .. }));
    assert_eq!(order(&effects), ["lanes", "let go"], "what was written");
}

#[test]
fn a_typed_value_rests_the_lane_while_writing_too() {
    let m = &mut ready();
    with_volume_lane(m);
    cmd(
        m,
        Command::Automation(AutomationCommand::SetLaneWrite {
            home: meloet_protocol::LaneHome::Track { track: 1 },
            target: VOLUME,
            on: true,
        }),
    );
    cmd(m, Command::Transport(TransportCommand::PlayStop));
    play_at(m, 1_000, (2 * Q) as f64);
    cmd(m, gain(-6.0, true));
    assert!(resting(m, VOLUME));
    assert_eq!(track_gain(m), Some(-6.0));
    assert!(
        m.view().automation.armed.is_empty(),
        "a lane at rest is not armed"
    );
}

#[test]
fn writing_puts_what_was_heard_where_it_was_heard_and_is_one_step() {
    let m = &mut ready();
    with_volume_lane(m);
    cmd(
        m,
        Command::Automation(AutomationCommand::SetLaneWrite {
            home: meloet_protocol::LaneHome::Track { track: 1 },
            target: VOLUME,
            on: true,
        }),
    );
    assert_eq!(m.view().automation.armed, [volume_ref()]);
    cmd(m, Command::Transport(TransportCommand::PlayStop));
    play_at(m, 1_000, (2 * Q) as f64);
    assert!(matches!(
        status(m),
        Some(StatusMessage::AutomationWriting { .. })
    ));
    let before = steps(m).len();
    cmd(m, gain(-6.0, false));
    let view = m.view().automation;
    assert_eq!(view.writing.len(), 1);
    assert_eq!(view.writing[0].from_tick, 2 * Q);
    play_at(m, 2_000, (2 * Q + Q / 4) as f64);
    cmd(m, gain(-6.0, false));
    play_at(m, 3_000, (2 * Q + Q / 2) as f64);
    cmd(m, gain(0.0, false));
    play_at(m, 4_000, (2 * Q + 3 * Q / 4) as f64);
    cmd(m, gain(0.0, true));
    assert_eq!(steps(m).len(), before + 1);
    assert_eq!(
        last_step(m),
        StepKind::WriteAutomation {
            home: TrackId(1).into(),
            target: meloet_model::AutoTarget::Volume
        }
    );
    assert_eq!(track_gain(m), Some(0.0), "the hand's value stays");
    let got = points(m, VOLUME);
    let near = |a: f32, b: f32| (a - b).abs() < 1e-6;
    let want = [
        (0, 0.5),
        (2 * Q - 1, 0.5),
        (2 * Q, 0.6),
        (2 * Q + Q / 4, 0.6),
        (2 * Q + Q / 2, 0.8),
        (2 * Q + 3 * Q / 4, 0.8),
        (2 * Q + 3 * Q / 4 + 1, 0.5),
        (8 * BAR, 0.5),
    ];
    assert_eq!(got.len(), want.len(), "{got:?}");
    for (g, w) in got.iter().zip(want) {
        assert!(g.0 == w.0 && near(g.1, w.1), "{got:?}");
    }
    assert!(m.view().automation.writing.is_empty());
    assert!(!resting(m, VOLUME));
    // Undo brings the lane back as it was.
    cmd(m, Command::Song(SongCommand::Undo));
    assert_eq!(points(m, VOLUME), [(0, 0.5), (8 * BAR, 0.5)]);
}

#[test]
fn stopping_ends_the_writing_and_the_rest_of_the_drag_goes_nowhere() {
    let m = &mut ready();
    with_volume_lane(m);
    cmd(
        m,
        Command::Automation(AutomationCommand::SetLaneWrite {
            home: meloet_protocol::LaneHome::Track { track: 1 },
            target: VOLUME,
            on: true,
        }),
    );
    cmd(m, Command::Transport(TransportCommand::PlayStop));
    play_at(m, 1_000, (2 * Q) as f64);
    let before = steps(m).len();
    cmd(m, gain(-6.0, false));
    play_at(m, 2_000, (2 * Q + Q / 4) as f64);
    cmd(m, gain(-6.0, false));
    cmd(m, Command::Transport(TransportCommand::PlayStop));
    assert_eq!(
        steps(m).len(),
        before + 1,
        "what was written until the stop"
    );
    assert!(m.view().automation.armed.is_empty());
    cmd(m, gain(-12.0, false));
    cmd(m, gain(-12.0, true));
    assert_eq!(steps(m).len(), before + 1, "the rest is not in the song");
    assert_eq!(track_gain(m), Some(0.0));
    assert!(!resting(m, VOLUME));
}

#[test]
fn a_loop_written_over_is_kept_pass_by_pass() {
    let m = &mut ready();
    with_volume_lane(m);
    cmd(
        m,
        Command::Transport(TransportCommand::SetLoop {
            from_bar: 1,
            to_bar: 3,
        }),
    );
    cmd(m, Command::Transport(TransportCommand::ToggleLoop));
    cmd(
        m,
        Command::Automation(AutomationCommand::SetLaneWrite {
            home: meloet_protocol::LaneHome::Track { track: 1 },
            target: VOLUME,
            on: true,
        }),
    );
    cmd(m, Command::Transport(TransportCommand::PlayStop));
    // While the song only plays the engine counts no laps: every pass is heard as lap 0.
    play_at(m, 1_000, 3000.0);
    cmd(m, gain(-6.0, false));
    play_at(m, 2_000, 3300.0);
    cmd(m, gain(-6.0, false));
    play_at(m, 3_000, 3600.0);
    cmd(m, gain(-6.0, false));
    assert_eq!(m.view().automation.writing[0].from_tick, 3000);
    play_at(m, 4_000, 240.0);
    cmd(m, gain(0.0, false));
    assert_eq!(
        m.view().automation.writing[0].from_tick,
        0,
        "from the loop's start"
    );
    play_at(m, 5_000, 3150.0);
    cmd(m, gain(0.0, false));
    play_at(m, 6_000, 3450.0);
    let before = steps(m).len();
    cmd(m, gain(0.0, true));
    assert_eq!(steps(m).len(), before + 1, "one step for both passes");
    let got = points(m, VOLUME);
    // The second pass ran over the first from 240 to 3450: the first is left at 3600 only,
    // and nothing of it stands between the points of the second.
    let ticks: Vec<u64> = got.iter().map(|p| p.0).collect();
    assert_eq!(
        ticks,
        [0, 239, 240, 3450, 3451, 3600, 3601, 8 * BAR],
        "{got:?}"
    );
    assert!((got[2].1 - 0.8).abs() < 1e-6 && (got[3].1 - 0.8).abs() < 1e-6);
}

#[test]
fn a_recording_that_counts_its_laps_is_written_lap_by_lap() {
    let m = &mut ready();
    with_volume_lane(m);
    cmd(
        m,
        Command::Transport(TransportCommand::SetLoop {
            from_bar: 1,
            to_bar: 3,
        }),
    );
    cmd(m, Command::Transport(TransportCommand::ToggleLoop));
    cmd(
        m,
        Command::Automation(AutomationCommand::SetLaneWrite {
            home: meloet_protocol::LaneHome::Track { track: 1 },
            target: VOLUME,
            on: true,
        }),
    );
    cmd(m, Command::Transport(TransportCommand::PlayStop));
    let lap = |m: &mut Model, t: u64, tick: f64, lap: u32| {
        hear(m, t, tick, TransportState::Recording, lap);
    };
    lap(m, 1_000, 3000.0, 0);
    cmd(m, gain(-6.0, false));
    // The hand is still until the play line is past where it began, a lap on.
    lap(m, 2_000, 3600.0, 1);
    cmd(m, gain(0.0, false));
    assert_eq!(m.view().automation.writing[0].from_tick, 0);
    lap(m, 3_000, 3900.0, 1);
    cmd(m, gain(0.0, true));
    let ticks: Vec<u64> = points(m, VOLUME).iter().map(|p| p.0).collect();
    assert_eq!(
        ticks,
        [0, 2999, 3000, 3001, 3599, 3600, 3900, 3901, 8 * BAR],
        "the line between the two passes is as it was"
    );
}

#[test]
fn a_locate_back_while_writing_starts_a_pass_of_its_own() {
    let m = &mut ready();
    with_volume_lane(m);
    // A loop later in the song, which the play line never reaches.
    cmd(
        m,
        Command::Transport(TransportCommand::SetLoop {
            from_bar: 5,
            to_bar: 7,
        }),
    );
    cmd(m, Command::Transport(TransportCommand::ToggleLoop));
    cmd(
        m,
        Command::Automation(AutomationCommand::SetLaneWrite {
            home: meloet_protocol::LaneHome::Track { track: 1 },
            target: VOLUME,
            on: true,
        }),
    );
    cmd(m, Command::Transport(TransportCommand::PlayStop));
    play_at(m, 1_000, 3000.0);
    cmd(m, gain(-6.0, false));
    play_at(m, 2_000, 3300.0);
    cmd(m, gain(-6.0, false));
    play_at(m, 3_000, 3600.0);
    cmd(m, gain(-6.0, false));
    // The play line is put back to before where the hand began.
    play_at(m, 4_000, 240.0);
    cmd(m, gain(0.0, false));
    assert_eq!(
        m.view().automation.writing[0].from_tick,
        240,
        "from the earliest place written, not from a loop that did not turn"
    );
    play_at(m, 5_000, 3150.0);
    cmd(m, gain(0.0, false));
    play_at(m, 6_000, 3450.0);
    cmd(m, gain(0.0, true));
    let got = points(m, VOLUME);
    let ticks: Vec<u64> = got.iter().map(|p| p.0).collect();
    assert_eq!(
        ticks,
        [0, 239, 240, 3450, 3451, 3600, 3601, 8 * BAR],
        "{got:?}"
    );
}

#[test]
fn a_point_of_the_mute_is_on_or_off_however_it_is_dragged() {
    let m = &mut ready();
    let mute = AutoTarget::Mute;
    cmd(
        m,
        Command::Automation(AutomationCommand::AddLane {
            home: meloet_protocol::LaneHome::Track { track: 1 },
            target: mute,
        }),
    );
    for (tick, value) in [(0, 0.2), (Q, 0.96)] {
        let lane = lane_id(m, mute);
        cmd(
            m,
            Command::Automation(AutomationCommand::AddAutoPoint {
                lane,
                tick,
                value: Some(value),
            }),
        );
    }
    assert_eq!(points(m, mute), [(0, 0.0), (Q, 1.0)]);
    let before = steps(m).len();
    let drag = |m: &mut Model, d_tick: i64, d_value: f32| {
        let lane = lane_id(m, mute);
        cmd(
            m,
            Command::Automation(AutomationCommand::MoveAutoPoints {
                lane,
                points: vec![1],
                d_tick,
                d_value,
            }),
        );
    };
    drag(m, 0, -0.04);
    assert_eq!(steps(m).len(), before, "a drift of the hand is no step");
    drag(m, Q as i64, -0.3);
    assert_eq!(steps(m).len(), before + 1);
    assert_eq!(points(m, mute), [(0, 0.0), (2 * Q, 1.0)]);
    drag(m, 0, -0.7);
    assert_eq!(points(m, mute), [(0, 0.0), (2 * Q, 0.0)]);
}

#[test]
fn the_mute_writes_a_point_or_rests() {
    let m = &mut ready();
    let mute = AutoTarget::Mute;
    cmd(
        m,
        Command::Automation(AutomationCommand::AddLane {
            home: meloet_protocol::LaneHome::Track { track: 1 },
            target: mute,
        }),
    );
    let lane = lane_id(m, mute);
    cmd(
        m,
        Command::Automation(AutomationCommand::AddAutoPoint {
            lane,
            tick: 0,
            value: Some(0.0),
        }),
    );
    cmd(
        m,
        Command::Automation(AutomationCommand::SetLaneWrite {
            home: meloet_protocol::LaneHome::Track { track: 1 },
            target: mute,
            on: true,
        }),
    );
    cmd(m, Command::Transport(TransportCommand::PlayStop));
    play_at(m, 1_000, 1000.0);
    cmd(m, Command::Mixer(MixerCommand::ToggleMute { track: 1 }));
    assert_eq!(points(m, mute), [(0, 0.0), (1000, 1.0)]);
    assert!(!m.view().song.tracks[0].muted, "the mute itself stays");
    // Stopped where the lane mutes (M is lit): the press lets the track play.
    cmd(m, Command::Transport(TransportCommand::PlayStop));
    cmd(m, Command::Mixer(MixerCommand::ToggleMute { track: 1 }));
    assert!(!m.view().song.tracks[0].muted);
    assert!(resting(m, mute));
    assert!(matches!(last_step(m), StepKind::RestLane { .. }));
}

#[test]
fn a_file_with_values_between_the_steps_opens_and_keeps_them_until_they_are_moved() {
    let m = &mut ready();
    let mute = AutoTarget::Mute;
    cmd(
        m,
        Command::Automation(AutomationCommand::AddLane {
            home: meloet_protocol::LaneHome::Track { track: 1 },
            target: mute,
        }),
    );
    // As a song saved before points of steps were kept on their steps.
    let mut song = m.play().song().clone();
    let t = std::sync::Arc::make_mut(&mut song.doc.tracks[0]);
    let between = [(0, 0.6), (Q, 0.2), (2 * Q, 1.0)];
    std::sync::Arc::make_mut(&mut t.automation[0]).points = between
        .map(|(tick, value)| meloet_model::AutoPoint::new(tick, value))
        .to_vec()
        .into();
    let back = meloet_songfile::decode(&meloet_songfile::encode(&song)).unwrap();
    back.doc.check_lanes().unwrap();
    m.play_mut().replace_song(back, false, &mut Vec::new());
    assert_eq!(points(m, mute), between);
    // The last point moves along: the two others stay as the file had them.
    let lane = lane_id(m, mute);
    cmd(
        m,
        Command::Automation(AutomationCommand::MoveAutoPoints {
            lane,
            points: vec![2],
            d_tick: Q as i64,
            d_value: 0.0,
        }),
    );
    assert_eq!(points(m, mute), [(0, 0.6), (Q, 0.2), (3 * Q, 1.0)]);
    let lane = lane_id(m, mute);
    cmd(
        m,
        Command::Automation(AutomationCommand::MoveAutoPoints {
            lane,
            points: vec![0, 1],
            d_tick: 240,
            d_value: 0.0,
        }),
    );
    assert_eq!(points(m, mute), [(240, 1.0), (Q + 240, 0.0), (3 * Q, 1.0)]);
}

#[test]
fn a_song_keeps_its_lanes_and_folds_through_the_file() {
    let m = &mut ready();
    with_volume_lane(m);
    cmd(
        m,
        Command::Automation(AutomationCommand::AddLane {
            home: meloet_protocol::LaneHome::Track { track: 1 },
            target: AutoTarget::Pan,
        }),
    );
    cmd(
        m,
        Command::Automation(AutomationCommand::FoldLane {
            home: meloet_protocol::LaneHome::Track { track: 1 },
            target: AutoTarget::Pan,
            folded: true,
        }),
    );
    cmd(m, gain(-6.0, false));
    cmd(m, gain(-6.0, true));
    let song = m.play().song().clone();
    let bytes = meloet_songfile::encode(&song);
    let text = String::from_utf8(bytes.clone()).unwrap();
    assert!(
        text.contains(r#""resting":true,"step":false,"target":{"kind":"volume"}"#),
        "{text}"
    );
    let back = meloet_songfile::decode(&bytes).unwrap();
    let lanes = |s: &meloet_model::Song| {
        (s.doc.tracks[0].automation.iter())
            .map(|l| (l.target, l.step, l.resting, l.points.clone()))
            .collect::<Vec<_>>()
    };
    assert_eq!(lanes(&back), lanes(&song));
    assert_eq!(back.session.folded_lanes, song.session.folded_lanes);
    back.doc.check_lanes().unwrap();
    // The ids are given anew, above every other.
    assert!(
        back.doc.tracks[0]
            .automation
            .iter()
            .all(|l| l.id < LaneId(back.doc.next_id))
    );
}

mod curves;
mod master;

mod random {
    use std::path::PathBuf;

    use meloet_model::effects::{EffectKind, compressor};
    use meloet_model::{Song, StripId, TrackId, mixer};
    use meloet_protocol::{
        AutoTarget, AutomationCommand, Command, EffectsCommand, MixerCommand, SendBus, SongCommand,
        StripRef, TransportCommand, TransportState,
    };

    use crate::play::tests::{cmd, hear, ready};
    use crate::state::{Input, Model};

    use super::Q;

    struct Rng(u64);

    impl Rng {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 >> 12;
            self.0 ^= self.0 << 25;
            self.0 ^= self.0 >> 27;
            self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
        }

        fn below(&mut self, n: u64) -> u64 {
            self.next() % n
        }
    }

    /// A new song with a compressor in the first slot of track 1, opened.
    fn with_compressor(m: &mut Model) -> u32 {
        let mut song = Song::new_default();
        let strip = StripId::Track(TrackId(1));
        song.doc = mixer::add_effect(&song.doc, strip, 0, EffectKind::Compressor)
            .unwrap()
            .doc;
        let insert = song.doc.insert(strip, 0).unwrap().id.0;
        cmd(m, Command::Song(SongCommand::OpenSong));
        let path = PathBuf::from("/nowhere/曲/曲.meloet");
        m.handle(Input::SongFilePicked(Some(path.clone())));
        m.handle(Input::SongRead {
            path,
            song: Box::new(song),
            from_previous: false,
        });
        insert
    }

    type Held = (meloet_model::AutoTarget, bool, bool, Vec<(u64, f32)>);

    fn lanes(song: &Song) -> Vec<Held> {
        (song.doc.tracks[0].automation.iter())
            .map(|l| {
                let points = l.points.iter().map(|p| (p.tick, p.value)).collect();
                (l.target, l.step, l.resting, points)
            })
            .collect()
    }

    /// Lanes, points, hands that rest and write, the transport, undo and redo, at random:
    /// the song keeps every lane with its target, and the file gives back what it had.
    #[test]
    fn lanes_hands_and_undo_at_random_survive_the_file() {
        let m = &mut ready();
        let insert = with_compressor(m);
        let mut rng = Rng(0xa070_1a7e);
        let targets = [
            AutoTarget::Volume,
            AutoTarget::Pan,
            AutoTarget::Mute,
            AutoTarget::Send { bus: SendBus::A },
            AutoTarget::Insert {
                insert,
                param: compressor::THRESHOLD,
            },
        ];
        let mut tick = 0.0;
        let mut t_us = 1_000;
        let mut playing = false;
        let mut seen = std::collections::HashMap::new();
        for round in 0..1500 {
            let target = targets[rng.below(targets.len() as u64) as usize];
            let view = m.view();
            let lanes_now = &view.song.tracks[0].lanes;
            let lane = lanes_now.get(rng.below(lanes_now.len() as u64 + 1) as usize);
            let lane_id = lane.map_or(1, |l| l.lane_id);
            let n = lane.map_or(1, |l| l.points.max(1) as u64);
            let value = rng.below(101) as f32 / 100.0;
            let command = match rng.below(20) {
                0 | 1 => Command::Automation(AutomationCommand::AddLane {
                    home: meloet_protocol::LaneHome::Track { track: 1 },
                    target,
                }),
                2 => Command::Automation(AutomationCommand::DeleteLane {
                    home: meloet_protocol::LaneHome::Track { track: 1 },
                    target,
                }),
                3..=5 => Command::Automation(AutomationCommand::AddAutoPoint {
                    lane: lane_id,
                    tick: rng.below(64) * (Q / 4),
                    value: Some(value),
                }),
                6 => Command::Automation(AutomationCommand::MoveAutoPoints {
                    lane: lane_id,
                    points: vec![rng.below(n) as u32, rng.below(n) as u32],
                    d_tick: (rng.below(9) * (Q / 4)) as i64 - Q as i64,
                    d_value: value - 0.5,
                }),
                7 => Command::Automation(AutomationCommand::DeleteAutoPoints {
                    lane: lane_id,
                    points: vec![rng.below(n) as u32],
                }),
                8 => Command::Automation(AutomationCommand::SetLaneWrite {
                    home: meloet_protocol::LaneHome::Track { track: 1 },
                    target,
                    on: rng.below(3) > 0,
                }),
                9 => Command::Automation(AutomationCommand::RestoreLane {
                    home: meloet_protocol::LaneHome::Track { track: 1 },
                    target,
                }),
                10 => Command::Automation(AutomationCommand::FoldLane {
                    home: meloet_protocol::LaneHome::Track { track: 1 },
                    target,
                    folded: rng.below(2) == 0,
                }),
                11..=13 => Command::Mixer(MixerCommand::SetGain {
                    strip: StripRef::Track { id: 1 },
                    db: Some(-(rng.below(30) as f32)),
                    commit: rng.below(4) == 0,
                }),
                14 => Command::Effects(EffectsCommand::SetParam {
                    insert: meloet_protocol::InsertRef {
                        strip: StripRef::Track { id: 1 },
                        slot: 0,
                    },
                    effect: meloet_protocol::EffectKind::Compressor,
                    param: compressor::THRESHOLD,
                    value: -(rng.below(40) as f32),
                    commit: rng.below(3) == 0,
                }),
                15 => Command::Mixer(MixerCommand::ToggleMute { track: 1 }),
                16 => Command::Mixer(MixerCommand::CancelMixPreview),
                17 => {
                    playing = !playing;
                    Command::Transport(TransportCommand::PlayStop)
                }
                18 => Command::Song(SongCommand::Undo),
                _ => Command::Song(SongCommand::Redo),
            };
            let made = m.play().steps().len();
            cmd(m, command);
            if m.play().steps().len() > made {
                let kind = *m.play().steps().last().unwrap();
                *seen.entry(std::mem::discriminant(&kind)).or_insert(0) += 1;
            }
            if playing {
                tick += 37.0;
                t_us += 10_000;
                hear(m, t_us, tick, TransportState::Playing, 0);
            }
            (m.play().song().doc.check_lanes()).unwrap_or_else(|e| panic!("round {round}: {e}"));
        }
        if playing {
            cmd(m, Command::Transport(TransportCommand::PlayStop));
        }
        use meloet_model::{AutoTarget as T, StepKind as K};
        let (t, v) = (TrackId(1), T::Volume);
        for kind in [
            K::WriteAutomation {
                home: t.into(),
                target: v,
            },
            K::RestoreLane {
                home: t.into(),
                target: v,
            },
            K::MoveAutoPoints {
                home: t.into(),
                target: v,
                count: 1,
            },
            K::SetGain {
                strip: StripId::Track(t),
            },
        ] {
            let n = seen
                .get(&std::mem::discriminant(&kind))
                .copied()
                .unwrap_or(0);
            assert!(n > 3, "{kind:?}: {n} times");
        }
        let song = m.play().song().clone();
        assert!(!lanes(&song).is_empty(), "the test made lanes");
        let back = meloet_songfile::decode(&meloet_songfile::encode(&song)).unwrap();
        assert_eq!(lanes(&back), lanes(&song));
        assert_eq!(back.session.folded_lanes, song.session.folded_lanes);
        // Every step taken back: no lane is left.
        for _ in 0..3000 {
            cmd(m, Command::Song(SongCommand::Undo));
        }
        assert!(m.play().song().doc.tracks[0].automation.is_empty());
    }
}

mod plugins {
    use meloet_model::{AutoTarget as Target, PluginPlace, StepKind, TrackId};
    use meloet_protocol::{
        AutoTarget, AutomationCommand, Command, EffectsCommand, LaneRef, LaneView, PluginsCommand,
        SongCommand, TransportState,
    };

    use crate::feed::EngineOp;
    use crate::play::Heard;
    use crate::play::windows::tests::{FRESH, LEVEL, MODE, Rig};
    use crate::state::{Effect, PluginSaid};

    use super::Q;

    fn heard(tick: f64) -> Option<Heard> {
        Some(Heard {
            tick,
            state: TransportState::Playing,
            lap: 0,
        })
    }

    /// Surge XT on track 1, its panel showing, and a lane of its level with one point.
    fn surge_with_lane(r: &mut Rig) -> (u64, u32, meloet_protocol::PluginSlotRef) {
        let (surge, track, slot) = r.surge();
        r.cmd(Command::Effects(EffectsCommand::SelectInstrument { track }));
        r.settle();
        let target = AutoTarget::Instrument { param: LEVEL };
        r.cmd(Command::Automation(AutomationCommand::AddLane {
            home: meloet_protocol::LaneHome::Track { track },
            target,
        }));
        let lane = r.m.view().song.tracks[0].lanes[0].lane_id;
        r.cmd(Command::Automation(AutomationCommand::AddAutoPoint {
            lane,
            tick: 0,
            value: Some(0.3),
        }));
        (surge, track, slot)
    }

    fn touch(on: bool) -> PluginSaid {
        PluginSaid::ParamTouch {
            param: LEVEL,
            on,
            t_us: 0,
        }
    }

    fn moved(value: f64, heard: Option<Heard>) -> PluginSaid {
        PluginSaid::ParamMoved {
            param: LEVEL,
            value,
            heard,
        }
    }

    /// The person turns the level in the window: the plugin takes it, and says so.
    fn turn(r: &mut Rig, surge: u64, value: f64, heard: Option<Heard>) {
        let turned = r.host.turn(surge, LEVEL, value);
        r.go(turned);
        r.said(surge, moved(value, heard));
    }

    fn holds(effects: &[Effect]) -> Vec<bool> {
        (effects.iter())
            .filter_map(|e| match e {
                Effect::Engine(EngineOp::HoldLane { on, .. }) => Some(*on),
                _ => None,
            })
            .collect()
    }

    fn automation(effects: &[Effect]) -> Vec<Vec<crate::feed::SeatLane>> {
        (effects.iter())
            .filter_map(|e| match e {
                Effect::Engine(EngineOp::Automation { lanes, .. }) => Some(lanes.clone()),
                _ => None,
            })
            .collect()
    }

    fn level_lane(r: &Rig) -> LaneView {
        r.m.view().song.tracks[0].lanes[0].clone()
    }

    #[test]
    fn a_lane_of_a_plugin_is_named_by_the_panel() {
        let mut r = Rig::new();
        let (_, track, _) = surge_with_lane(&mut r);
        let lane = level_lane(&r);
        assert!(!lane.step);
        assert_eq!(
            lane.name,
            meloet_protocol::LaneName::Plugin {
                plugin: "Surge XT".into(),
                param: Some("Level".into()),
            }
        );
        let target = AutoTarget::Instrument { param: MODE };
        r.cmd(Command::Automation(AutomationCommand::AddLane {
            home: meloet_protocol::LaneHome::Track { track },
            target,
        }));
        assert!(
            r.m.view().song.tracks[0].lanes[1].step,
            "the mode comes in steps"
        );
    }

    #[test]
    fn a_hand_in_the_window_rests_the_lane_with_the_visits_step() {
        let mut r = Rig::new();
        let (surge, track, _) = surge_with_lane(&mut r);
        let place = PluginPlace::Instrument(TrackId(track));
        let steps = r.undo_count();
        r.said(surge, PluginSaid::WindowEntered);
        r.settle();
        let effects = r.said(surge, touch(true));
        assert_eq!(
            holds(&effects),
            [true],
            "the engine lets go of the lane at once"
        );
        let held = LaneRef {
            home: meloet_protocol::LaneHome::Track { track },
            target: AutoTarget::Instrument { param: LEVEL },
        };
        assert_eq!(r.m.view().automation.held, [held]);
        turn(&mut r, surge, 0.9, None);
        let effects = r.said(surge, touch(false));
        assert!(holds(&effects).is_empty(), "held until the visit's step");
        r.said(surge, PluginSaid::WindowTouches { touches: 1 });
        let mut effects = r.said(surge, PluginSaid::WindowLeft);
        while let Some(input) = r.host.answers.pop_front() {
            effects.extend(r.go(input));
        }
        assert_eq!(holds(&effects), [false]);
        assert_eq!(
            r.undo_count(),
            steps + 1,
            "one step for the window and the rest"
        );
        let last = r.m.play().steps().last().copied();
        assert_eq!(last, Some(StepKind::PluginWindow { place }));
        assert!(level_lane(&r).resting);
        assert!(r.m.view().automation.held.is_empty());
        r.cmd(Command::Song(SongCommand::Undo));
        r.settle();
        assert!(!level_lane(&r).resting);
        assert_eq!(r.host.plugins[&surge], FRESH);
    }

    #[test]
    fn a_lane_held_from_the_window_rests_with_the_visits_step_of_a_plugin_loaded_again() {
        let mut r = Rig::new();
        let (surge, track, _) = surge_with_lane(&mut r);
        let place = PluginPlace::Instrument(TrackId(track));
        r.said(surge, PluginSaid::WindowEntered);
        r.settle();
        r.said(surge, touch(true));
        turn(&mut r, surge, 0.9, None);
        r.said(surge, touch(false));
        let steps = r.undo_count();

        // The stream runs at another rate: the plugin is loaded again with what it has.
        let mut effects = Vec::new();
        r.m.play_mut().set_plug_rate(44_100, &mut effects);
        r.host.take(&effects);
        let again = crate::state::added_tests::loads(&effects)[0].0;
        let effects = r.go(crate::state::Input::Tick);
        assert!(holds(&effects).is_empty(), "held until the visit's step");
        assert_eq!(r.m.view().automation.held.len(), 1);
        let mut effects = r.go(crate::state::Input::PluginLoaded { ticket: again });
        while let Some(input) = r.host.answers.pop_front() {
            effects.extend(r.go(input));
        }
        assert_eq!(r.undo_count(), steps + 1, "the window and the rest");
        let last = r.m.play().steps().last().copied();
        assert_eq!(last, Some(StepKind::PluginWindow { place }));
        assert!(level_lane(&r).resting, "else the lane takes the level back");
        assert_eq!(holds(&effects), [false]);
        assert!(r.m.view().automation.held.is_empty());
        r.cmd(Command::Song(SongCommand::Undo));
        r.settle();
        assert!(!level_lane(&r).resting);
        assert_eq!(r.host.plugins[&again], FRESH);
    }

    #[test]
    fn a_lane_held_from_the_window_rests_with_the_step_of_a_visit_that_waited_for_its_process() {
        let mut r = Rig::new();
        let (surge, _, slot) = surge_with_lane(&mut r);
        r.said(surge, PluginSaid::WindowEntered);
        r.settle();
        r.said(surge, touch(true));
        turn(&mut r, surge, 0.9, None);
        let steps = r.undo_count();
        r.host.dead.insert(surge);
        r.go(crate::state::Input::PluginStopped { ticket: surge });
        r.settle();
        assert_eq!(r.m.view().automation.held.len(), 1, "the visit waits");
        r.cmd(Command::Plugins(PluginsCommand::ReloadPlugin { slot }));
        r.go(crate::state::Input::PluginLoaded { ticket: surge });
        r.settle();
        assert_eq!(r.undo_count(), steps + 1);
        assert!(level_lane(&r).resting);
        assert!(r.m.view().automation.held.is_empty());
        // With no visit the lane is let go of when its plugin stops.
        r.cmd(Command::Song(SongCommand::Undo));
        r.settle();
        r.said(surge, touch(true));
        assert_eq!(r.m.view().automation.held.len(), 1);
        r.host.dead.insert(surge);
        let effects = r.go(crate::state::Input::PluginStopped { ticket: surge });
        assert_eq!(holds(&effects), [false]);
    }

    #[test]
    fn a_visit_with_no_hand_is_no_step_whatever_the_bytes_say() {
        let mut r = Rig::new();
        let (surge, ..) = surge_with_lane(&mut r);
        let steps = r.undo_count();
        r.said(surge, PluginSaid::WindowEntered);
        r.settle();
        // The lane moved the plugin while the person was in the window.
        let moved = r.host.turn(surge, LEVEL, 0.3);
        r.go(moved);
        r.said(surge, PluginSaid::WindowTouches { touches: 0 });
        r.said(surge, PluginSaid::WindowLeft);
        r.settle();
        assert_eq!(r.undo_count(), steps);
    }

    #[test]
    fn writing_from_the_window_is_its_own_step_at_once() {
        let mut r = Rig::new();
        let (surge, track, _) = surge_with_lane(&mut r);
        let target = AutoTarget::Instrument { param: LEVEL };
        r.cmd(Command::Automation(AutomationCommand::SetLaneWrite {
            home: meloet_protocol::LaneHome::Track { track },
            target,
            on: true,
        }));
        r.m.play_mut().state = TransportState::Playing;
        let steps = r.undo_count();
        r.said(surge, PluginSaid::WindowEntered);
        r.settle();
        let effects = r.said(surge, touch(true));
        assert_eq!(holds(&effects), [true]);
        turn(&mut r, surge, 0.8, heard((2 * Q) as f64));
        turn(&mut r, surge, 0.2, heard((3 * Q) as f64));
        let writing = r.m.view().automation.writing;
        assert_eq!(writing.len(), 1);
        assert_eq!(writing[0].from_tick, 2 * Q);
        let effects = r.said(surge, touch(false));
        assert_eq!(holds(&effects), [false]);
        assert_eq!(r.undo_count(), steps + 1);
        let last = r.m.play().steps().last().copied();
        assert_eq!(
            last,
            Some(StepKind::WriteAutomation {
                home: TrackId(track).into(),
                target: Target::Instrument { param: LEVEL }
            })
        );
        let lane = level_lane(&r);
        assert!(!lane.resting);
        let bytes = r.m.play().lane(lane.lane_id).expect("its points");
        let points = meloet_protocol::LanePoints::decode(&bytes).unwrap().points;
        let points: Vec<(u64, f32)> = points.iter().map(|p| (p.tick, p.value)).collect();
        assert_eq!(
            points,
            [
                (0, 0.3),
                (2 * Q - 1, 0.3),
                (2 * Q, 0.8),
                (3 * Q, 0.2),
                (3 * Q + 1, 0.3)
            ],
            "where they were heard"
        );
        // The touch wrote: leaving the window makes no step of it, though the plugin's
        // state differs from the one it had as the visit started.
        r.said(surge, PluginSaid::WindowTouches { touches: 1 });
        r.said(surge, PluginSaid::WindowLeft);
        r.settle();
        assert_eq!(r.undo_count(), steps + 1);
    }

    fn lane_points(r: &Rig, lane: u32) -> Vec<(u64, f32)> {
        let bytes = r.m.play().lane(lane).expect("its points");
        let points = meloet_protocol::LanePoints::decode(&bytes).unwrap().points;
        points.iter().map(|p| (p.tick, p.value)).collect()
    }

    #[test]
    fn the_points_of_a_plugins_stepped_parameter_are_on_its_steps() {
        let mut r = Rig::new();
        let (surge, track, _) = surge_with_lane(&mut r);
        let target = AutoTarget::Instrument { param: MODE };
        let home = meloet_protocol::LaneHome::Track { track };
        r.cmd(Command::Automation(AutomationCommand::AddLane {
            home,
            target,
        }));
        let mode = |r: &Rig| r.m.view().song.tracks[0].lanes[1].clone();
        assert!(mode(&r).step);
        // The mode has three values: 0, a half and 1.
        for (tick, value) in [(0, 0.1), (Q, 0.4)] {
            let lane = mode(&r).lane_id;
            r.cmd(Command::Automation(AutomationCommand::AddAutoPoint {
                lane,
                tick,
                value: Some(value),
            }));
        }
        assert_eq!(lane_points(&r, mode(&r).lane_id), [(0, 0.0), (Q, 0.5)]);
        let selected = r.m.view().automation.selected.expect("the point added");
        assert_eq!(selected.lane_id, mode(&r).lane_id);
        let steps = r.undo_count();
        let drag = |r: &mut Rig, points: Vec<u32>, d_value: f32| {
            let lane = mode(r).lane_id;
            r.cmd(Command::Automation(AutomationCommand::MoveAutoPoints {
                lane,
                points,
                d_tick: 0,
                d_value,
            }));
        };
        drag(&mut r, vec![1], 0.1);
        assert_eq!(r.undo_count(), steps, "back on the step it was on: no step");
        drag(&mut r, vec![1], 0.3);
        assert_eq!(r.undo_count(), steps + 1);
        assert_eq!(lane_points(&r, mode(&r).lane_id), [(0, 0.0), (Q, 1.0)]);
        let lane = mode(&r).lane_id;
        r.cmd(Command::Automation(AutomationCommand::ScaleAutoPoints {
            lane,
            points: vec![1],
            pivot: 0.0,
            factor: 0.6,
        }));
        assert_eq!(lane_points(&r, mode(&r).lane_id), [(0, 0.0), (Q, 0.5)]);
        // Written from the plugin's own window while the song plays.
        r.cmd(Command::Automation(AutomationCommand::SetLaneWrite {
            home,
            target,
            on: true,
        }));
        r.m.play_mut().state = TransportState::Playing;
        r.said(surge, PluginSaid::WindowEntered);
        r.settle();
        let touch = |on| PluginSaid::ParamTouch {
            param: MODE,
            on,
            t_us: 0,
        };
        r.said(surge, touch(true));
        for (value, tick) in [(0.9, 2 * Q), (0.3, 3 * Q)] {
            let turned = r.host.turn(surge, MODE, value);
            r.go(turned);
            let heard = heard(tick as f64);
            r.said(
                surge,
                PluginSaid::ParamMoved {
                    param: MODE,
                    value,
                    heard,
                },
            );
        }
        r.said(surge, touch(false));
        let got = lane_points(&r, mode(&r).lane_id);
        assert!(
            got.contains(&(2 * Q, 1.0)) && got.contains(&(3 * Q, 0.5)),
            "{got:?}"
        );
        assert!(
            got.iter().all(|p| [0.0, 0.5, 1.0].contains(&p.1)),
            "{got:?}"
        );
    }

    #[test]
    fn the_points_a_rule_writes_or_moves_are_on_the_steps_of_a_shown_plugins_parameter() {
        use meloet_model::automation as model;
        use meloet_model::{AutoPoint, TrackId};

        use crate::ai::{AiRefusal, Rule, refusal};

        let mut r = Rig::new();
        let (_, track, _) = surge_with_lane(&mut r);
        let target = AutoTarget::Instrument { param: MODE };
        let home = meloet_protocol::LaneHome::Track { track };
        r.cmd(Command::Automation(AutomationCommand::AddLane {
            home,
            target,
        }));
        let mode = |r: &Rig| r.m.view().song.tracks[0].lanes[1].clone();
        let of_model = meloet_model::AutoTarget::Instrument { param: MODE };
        let id = TrackId(track);
        let write = |points: Vec<(u64, f32)>| {
            Rule::new("write automation", move |view| {
                let points: Vec<AutoPoint> = (points
                    .iter()
                    .map(|&(tick, value)| AutoPoint::new(tick, value)))
                .collect();
                let put = model::put_points(view.doc, id, of_model, &points);
                Ok(put.map_err(refusal)?.0)
            })
        };
        let run = |r: &mut Rig, rule: &Rule| r.m.play_mut().run_rule(rule, &mut Vec::new());

        // The mode has three values: 0, a half and 1.
        let steps = r.undo_count();
        assert_eq!(run(&mut r, &write(vec![(0, 0.1), (Q, 0.4)])), Ok(()));
        assert_eq!(lane_points(&r, mode(&r).lane_id), [(0, 0.0), (Q, 0.5)]);
        assert_eq!(r.undo_count(), steps + 1);
        // On the steps the points are on already: the song is so.
        let again = run(&mut r, &write(vec![(Q, 0.6)]));
        assert_eq!(again, Err(AiRefusal::Unchanged));
        assert_eq!(r.undo_count(), steps + 1);
        // A point that is moved goes to a step; one that is not stays as it is.
        let moved = Rule::new("move automation points", move |view| {
            let lane = view.doc.track(id).and_then(|t| t.lane(of_model));
            let lane = lane.ok_or(AiRefusal::NoSuchLane)?.id;
            let moved = model::move_points(view.doc, lane, &[1], Q as i64, 0.3);
            Ok(moved.map_err(refusal)?.0)
        });
        assert_eq!(run(&mut r, &moved), Ok(()));
        assert_eq!(lane_points(&r, mode(&r).lane_id), [(0, 0.0), (2 * Q, 1.0)]);

        // With another plugin's panel, or none, core does not know the steps: as written.
        r.cmd(Command::Effects(EffectsCommand::SelectInsert {
            insert: None,
        }));
        r.settle();
        assert!(r.selected_or_none().is_none());
        assert_eq!(run(&mut r, &write(vec![(3 * Q, 0.4)])), Ok(()));
        let got = lane_points(&r, mode(&r).lane_id);
        assert_eq!(got, [(0, 0.0), (2 * Q, 1.0), (3 * Q, 0.4)]);
    }

    #[test]
    fn a_plugins_state_put_back_sends_its_lanes_again() {
        let mut r = Rig::new();
        let (surge, ..) = surge_with_lane(&mut r);
        r.said(surge, PluginSaid::WindowEntered);
        r.settle();
        let turned = r.host.turn(surge, MODE, 1.0);
        r.go(turned);
        r.said(surge, PluginSaid::WindowTouches { touches: 1 });
        r.said(surge, PluginSaid::WindowLeft);
        r.settle();
        for command in [
            Command::Song(SongCommand::Undo),
            Command::Song(SongCommand::Redo),
        ] {
            let effects = r.cmd(command);
            assert!(
                (effects.iter()).any(|e| matches!(e, Effect::SetPluginState { .. })),
                "{effects:?}"
            );
            let sent = automation(&effects);
            assert_eq!(sent.len(), 1, "{effects:?}");
            assert_eq!(sent[0].len(), 1);
            assert_eq!(sent[0][0].target, Target::Instrument { param: LEVEL });
            assert_eq!(sent[0][0].points, [(0, 0.3)]);
        }
        // Loaded again after its process stopped.
        r.host.dead.insert(surge);
        r.go(crate::state::Input::PluginStopped { ticket: surge });
        r.settle();
        let slot = meloet_protocol::PluginSlotRef::Instrument {
            track: r.m.view().song.tracks[0].id,
        };
        r.cmd(Command::Plugins(PluginsCommand::ReloadPlugin { slot }));
        let effects = r.go(crate::state::Input::PluginLoaded { ticket: surge });
        assert_eq!(automation(&effects).len(), 1, "{effects:?}");
    }

    #[test]
    fn a_drag_in_the_panel_rests_the_lane_with_the_plugins_step() {
        let mut r = Rig::new();
        let (_, track, slot) = surge_with_lane(&mut r);
        let place = PluginPlace::Instrument(TrackId(track));
        let table = r.selected().table.expect("its table");
        let steps = r.undo_count();
        for (value, commit) in [(0.6, false), (0.7, false), (0.7, true)] {
            r.cmd(Command::Effects(EffectsCommand::SetPluginParam {
                slot,
                table,
                param: LEVEL,
                value,
                commit,
            }));
        }
        r.settle();
        assert_eq!(r.undo_count(), steps + 1);
        let last = r.m.play().steps().last().copied();
        assert_eq!(
            last,
            Some(StepKind::SetPluginParam {
                place,
                param: LEVEL
            })
        );
        assert!(level_lane(&r).resting);
        r.cmd(Command::Song(SongCommand::Undo));
        r.settle();
        assert!(!level_lane(&r).resting);
    }
}

mod file {
    use meloet_songfile::ReadError;

    fn song(automation: &str) -> Vec<u8> {
        let head = r#"{"format":"meloet-song","version":6,"app":"t","song":{"name":"x",
            "tempo":9600,"meter":[4,4],"nextId":10,"tracks":[{"id":1,"name":"a","color":1,
            "instrument":{"kind":"builtin","name":"sine"},"gainDb":0,"pan":0,
            "inserts":[{"id":5,"effect":"compressor","params":{}},null,null,null],
            "clips":[],"automation":"#;
        let tail = r#"}]},"takes":[],"session":{"playTarget":1,"loopOn":false,
            "foldedLanes":[{"track":1,"target":{"kind":"pan"}},
                           {"track":1,"target":{"kind":"bogus"}}]}}"#;
        format!("{head}{automation}{tail}").into_bytes()
    }

    #[test]
    fn what_is_not_understood_is_skipped_and_what_breaks_a_rule_is_broken() {
        let read = meloet_songfile::decode(&song(
            r#"[{"target":{"kind":"pan"},"step":false,"resting":true,"points":[[0,0.5],[960,1]]},
               {"target":{"kind":"insert","insert":5,"param":"ratio"},"step":true,
                "points":[[0,0.2]]},
               {"target":{"kind":"insert","insert":6,"param":"ratio"},"points":[]},
               {"target":{"kind":"later"},"points":[]},
               {"target":{"kind":"insert","insert":5,"param":"nothing"},"points":[]}]"#,
        ))
        .unwrap();
        let lanes = &read.doc.tracks[0].automation;
        assert_eq!(lanes.len(), 2);
        assert!(lanes[0].resting);
        assert_eq!(lanes[0].points.len(), 2);
        assert!(!lanes[1].step, "the table says the ratio is smooth");
        assert_eq!(read.session.folded_lanes.len(), 1);
        assert!(lanes.iter().all(|l| l.id.0 >= 10));
        read.doc.check_lanes().unwrap();
        for bad in [
            r#"[{"target":{"kind":"pan"},"points":[[960,0.5],[0,1]]}]"#,
            r#"[{"target":{"kind":"pan"},"points":[[0,0.5],[0,1]]}]"#,
            r#"[{"target":{"kind":"pan"},"points":[[0,1.5]]}]"#,
            r#"[{"target":{"kind":"pan"},"points":[]},{"target":{"kind":"pan"},"points":[]}]"#,
        ] {
            assert!(
                matches!(
                    meloet_songfile::decode(&song(bad)),
                    Err(ReadError::Broken(_))
                ),
                "{bad}"
            );
        }
    }
}
