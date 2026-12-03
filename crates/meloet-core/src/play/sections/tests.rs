//! The section lane's commands, the jump, and another order heard in place of
//! the song.

use std::collections::BTreeMap;

use meloet_model::TrackColor;
use meloet_protocol::{
    AiCommand, AutoTarget, AutomationCommand, Command, HeardPieceView, LaneHome, SectionJumpView,
    SongCommand, StatusMessage, StepName, StepWhat, TimelineCommand, TransportCommand,
    TransportState,
};

use crate::feed::EngineOp;
use crate::play::listen::Listening;
use crate::play::tests::{cmd, hear, ready, record_once};
use crate::state::{Effect, Input, Model};

const Q: u64 = meloet_model::TICKS_PER_QUARTER;
const BAR: u64 = 4 * Q;

fn mark(m: &mut Model, tick: u64, name: &str) -> u32 {
    cmd(
        m,
        Command::Timeline(TimelineCommand::AddMarker {
            name: name.into(),
            tick: Some(tick),
        }),
    );
    let id = m.view().timeline.renaming.unwrap();
    cmd(m, Command::Timeline(TimelineCommand::CloseMarkerName));
    id
}

/// A clip over bars 0 to 5 with a note in each bar (key 60 + the bar), a volume lane that
/// falls over the song, the tempo 120 from bar 4 on, and the sections 「イントロ」 (bars 0
/// and 1), 「A メロ」 (bars 2 and 3) and 「サビ」 (bars 4 and 5). The play line at bar 1.
fn song() -> (Model, [u32; 3]) {
    let mut m = ready();
    let notes: Vec<(u8, f64, f64)> = (0..6)
        .map(|i| (60 + i as u8, (i * BAR) as f64, (i * BAR + Q) as f64))
        .collect();
    record_once(&mut m, &notes, (6 * BAR) as f64);
    m.set_now(200, None);
    let ids = [
        mark(&mut m, 0, "イントロ"),
        mark(&mut m, 2 * BAR, "A メロ"),
        mark(&mut m, 4 * BAR, "サビ"),
    ];
    let home = LaneHome::Track { track: 1 };
    let target = AutoTarget::Volume;
    cmd(
        &mut m,
        Command::Automation(AutomationCommand::AddLane { home, target }),
    );
    for (tick, value) in [(0, 0.9), (6 * BAR, 0.3)] {
        let lane = m.view().song.tracks[0].lanes[0].lane_id;
        let value = Some(value);
        cmd(
            &mut m,
            Command::Automation(AutomationCommand::AddAutoPoint { lane, tick, value }),
        );
    }
    cmd(
        &mut m,
        Command::Timeline(TimelineCommand::AddTempoPoint {
            tick: 4 * BAR,
            bpm: 120.0,
        }),
    );
    cmd(
        &mut m,
        Command::Transport(TransportCommand::Locate { tick: BAR }),
    );
    (m, ids)
}

fn steps(m: &Model) -> u32 {
    m.view().song.undo_count
}

fn boxes(m: &Model) -> Vec<(String, u64, u64)> {
    (m.view().timeline.sections.boxes.iter())
        .map(|b| (b.name.clone(), b.from, b.to))
        .collect()
}

/// The keys of the notes of track 1, in the order of the song.
fn keys(m: &Model) -> Vec<(u64, u8)> {
    let doc = &m.play().song().doc;
    (meloet_model::playback::track_events(doc, doc.tracks[0].id).into_iter())
        .filter_map(|e| match e.kind {
            meloet_model::playback::PlayKind::NoteOn { key, .. } => Some((e.tick, key)),
            _ => None,
        })
        .collect()
}

/// What the engine was told last of what a `Doc` gives it.
#[derive(Debug, Default, Clone, PartialEq)]
struct Told {
    notes: BTreeMap<usize, String>,
    lanes: BTreeMap<usize, String>,
    master: String,
    timeline: String,
}

impl Told {
    fn take(&mut self, effects: &[Effect]) {
        for e in effects {
            match e {
                Effect::Engine(EngineOp::Sequence { track, events }) => {
                    self.notes.insert(*track, format!("{events:?}"));
                }
                Effect::Engine(EngineOp::Automation { seat, lanes }) => {
                    self.lanes.insert(*seat, format!("{lanes:?}"));
                }
                Effect::Engine(EngineOp::MasterAutomation { lanes }) => {
                    self.master = format!("{lanes:?}");
                }
                Effect::Engine(EngineOp::Timeline { timeline }) => {
                    self.timeline = format!("{timeline:?}");
                }
                _ => {}
            }
        }
    }

    /// What an engine told everything of the song anew has.
    fn of(m: &mut Model) -> Told {
        let mut effects = Vec::new();
        m.play_mut().stream_opened(&mut effects);
        let mut told = Told::default();
        told.take(&effects);
        told
    }
}

fn engine_ops(effects: &[Effect]) -> Vec<EngineOp> {
    (effects.iter())
        .filter_map(|e| match e {
            Effect::Engine(op) => Some(op.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn the_lane_has_a_box_for_each_section() {
    let (mut m, [a, b, c]) = song();
    let lane = m.view().timeline.sections;
    let got: Vec<_> = (lane.boxes.iter())
        .map(|x| (x.marker, x.name.as_str(), x.color, x.from, x.to, x.bars))
        .collect();
    assert_eq!(
        got,
        [
            (a, "イントロ", None, 0, 2 * BAR, Some(2)),
            (b, "A メロ", None, 2 * BAR, 4 * BAR, Some(2)),
            (c, "サビ", None, 4 * BAR, 6 * BAR, Some(2)),
        ]
    );
    assert_eq!((lane.heard, lane.jump), (None, None));
    // A marker off the bars: the boxes around it can not move.
    let off = mark(&mut m, BAR + Q, "半端");
    let lane = m.view().timeline.sections;
    let bars: Vec<_> = lane.boxes.iter().map(|x| (x.marker, x.bars)).collect();
    assert_eq!(bars, [(a, None), (off, None), (b, Some(2)), (c, Some(2))]);
    let before = steps(&m);
    cmd(
        &mut m,
        Command::Timeline(TimelineCommand::MoveSection {
            marker: a,
            before: None,
            copy: false,
        }),
    );
    assert_eq!(steps(&m), before);
}

#[test]
fn a_box_dragged_moves_all_it_holds_as_one_step() {
    let (mut m, [a, b, c]) = song();
    let before = (m.play().song().doc.clone(), steps(&m));
    let o = cmd(
        &mut m,
        Command::Timeline(TimelineCommand::MoveSection {
            marker: c,
            before: Some(a),
            copy: false,
        }),
    );
    assert_eq!(steps(&m), before.1 + 1);
    assert_eq!(
        boxes(&m),
        [
            ("サビ".to_owned(), 0, 2 * BAR),
            ("イントロ".to_owned(), 2 * BAR, 4 * BAR),
            ("A メロ".to_owned(), 4 * BAR, 6 * BAR),
        ]
    );
    let got: Vec<u8> = keys(&m).iter().map(|k| k.1).collect();
    assert_eq!(got, [64, 65, 60, 61, 62, 63]);
    let view = m.view();
    // The tempo goes with its section; what comes after the last box keeps its own.
    assert_eq!(view.timeline.tempo_bpm, 120.0);
    let tempos: Vec<(u64, f64)> = (view.timeline.tempo_points.iter())
        .map(|p| (p.tick, p.tempo_bpm))
        .collect();
    assert_eq!(tempos, [(2 * BAR, 96.0), (6 * BAR, 120.0)]);
    // The boxes keep their markers.
    let ids: Vec<u32> = (view.timeline.sections.boxes.iter().map(|x| x.marker)).collect();
    assert_eq!(ids, [c, a, b]);
    let row = m.history_rows(1, 100).pop().unwrap();
    assert_eq!(row.name, StepName::MoveSection);
    assert_eq!(
        row.what,
        StepWhat::Section {
            name: "サビ".into(),
            bars: 2
        }
    );
    // The engine hears the notes, the lane and the tempo of the new song.
    let ops = engine_ops(&o);
    assert!(ops.iter().any(|op| matches!(op, EngineOp::Sequence { .. })));
    assert!(ops.iter().any(|op| matches!(op, EngineOp::Timeline { .. })));
    assert!(
        ops.iter()
            .any(|op| matches!(op, EngineOp::Automation { .. }))
    );
    cmd(&mut m, Command::Song(SongCommand::Undo));
    assert_eq!(m.play().song().doc.tracks, before.0.tracks);
    assert_eq!(m.play().song().doc.markers, before.0.markers);
    assert_eq!(m.play().song().doc.timeline, before.0.timeline);

    // With Alt: a copy, after the last box.
    cmd(
        &mut m,
        Command::Timeline(TimelineCommand::MoveSection {
            marker: b,
            before: None,
            copy: true,
        }),
    );
    assert_eq!(steps(&m), before.1 + 1);
    let names: Vec<String> = boxes(&m).into_iter().map(|x| x.0).collect();
    assert_eq!(names, ["イントロ", "A メロ", "サビ", "A メロ"]);
    let row = m.history_rows(1, 100).pop().unwrap();
    assert_eq!(row.name, StepName::CopySection);
    let got: Vec<u8> = keys(&m).iter().map(|k| k.1).collect();
    assert_eq!(got, [60, 61, 62, 63, 64, 65, 62, 63]);
    cmd(&mut m, Command::Song(SongCommand::Undo));

    // Nothing moves: no step.
    for before_box in [Some(c), None] {
        cmd(
            &mut m,
            Command::Timeline(TimelineCommand::MoveSection {
                marker: c,
                before: before_box,
                copy: false,
            }),
        );
        assert_eq!(steps(&m), before.1);
    }
}

#[test]
fn another_order_is_one_step_and_a_box_has_a_color() {
    let (mut m, [a, b, c]) = song();
    let before = steps(&m);
    cmd(
        &mut m,
        Command::Timeline(TimelineCommand::ReorderSections {
            order: vec![b, c, b, c, c],
        }),
    );
    assert_eq!(steps(&m), before + 1);
    let names: Vec<String> = boxes(&m).into_iter().map(|x| x.0).collect();
    assert_eq!(names, ["A メロ", "サビ", "A メロ", "サビ", "サビ"]);
    let got: Vec<u8> = keys(&m).iter().map(|k| k.1).collect();
    assert_eq!(got, [62, 63, 64, 65, 62, 63, 64, 65, 64, 65]);
    let row = m.history_rows(1, 100).pop().unwrap();
    assert_eq!(
        (row.name, row.what),
        (StepName::ReorderSections, StepWhat::None)
    );
    cmd(&mut m, Command::Song(SongCommand::Undo));
    assert_eq!(boxes(&m).len(), 3);
    // The order the song has, and none: no step.
    for order in [vec![a, b, c], vec![], vec![a, 9_999]] {
        cmd(
            &mut m,
            Command::Timeline(TimelineCommand::ReorderSections { order }),
        );
        assert_eq!(steps(&m), before);
    }

    cmd(
        &mut m,
        Command::Timeline(TimelineCommand::SetSectionColor {
            marker: c,
            color: Some(3),
        }),
    );
    assert_eq!(steps(&m), before + 1);
    assert_eq!(m.view().timeline.sections.boxes[2].color, Some(3));
    let row = m.history_rows(1, 100).pop().unwrap();
    assert_eq!(row.name, StepName::SetSectionColor);
    assert_eq!(
        row.what,
        StepWhat::Name {
            name: "サビ".into()
        }
    );
    for color in [Some(3), Some(0), Some(6)] {
        cmd(
            &mut m,
            Command::Timeline(TimelineCommand::SetSectionColor { marker: c, color }),
        );
        assert_eq!(steps(&m), before + 1);
    }
    // The color is in the song's file, and left out where there is none.
    let bytes = meloet_songfile::encode(m.play().song());
    let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    let markers = json["song"]["markers"].as_array().unwrap();
    assert_eq!(markers[2]["color"], 3);
    assert!(markers[0].get("color").is_none());
    let read = meloet_songfile::decode(&bytes).unwrap();
    assert_eq!(read.doc.markers[2].color, TrackColor::new(3));
    assert_eq!(read.doc.markers[0].color, None);
    // A color this meloet does not have is no color.
    let mut json = json;
    json["song"]["markers"][2]["color"] = 9.into();
    let read = meloet_songfile::decode(&serde_json::to_vec(&json).unwrap()).unwrap();
    assert_eq!(read.doc.markers[2].color, None);
    cmd(
        &mut m,
        Command::Timeline(TimelineCommand::SetSectionColor {
            marker: c,
            color: None,
        }),
    );
    assert_eq!(m.view().timeline.sections.boxes[2].color, None);
}

#[test]
fn another_order_is_heard_and_the_song_stays_as_it_is() {
    let (mut m, [a, _, c]) = song();
    let song = m.play().song().doc.clone();
    let before = (steps(&m), m.view().song.serial);
    let home = Told::of(&mut m);
    let mut told = home.clone();

    let order = vec![c, a, c];
    let o = cmd(
        &mut m,
        Command::Timeline(TimelineCommand::HearSections {
            order: order.clone(),
            from: 1,
        }),
    );
    told.take(&o);
    // Nothing of the song changed, and nothing is a step.
    assert_eq!(m.play().song().doc, song);
    assert_eq!((steps(&m), m.view().song.serial), before);
    let view = m.view();
    assert_eq!(view.transport.state, TransportState::Playing);
    assert_eq!(boxes(&m).len(), 3);
    let heard = view.timeline.sections.heard.expect("heard");
    assert_eq!(heard.order, order);
    let piece = |at, from, to: u64, entry| HeardPieceView {
        at,
        from,
        to: Some(to),
        entry: Some(entry),
    };
    assert_eq!(
        heard.pieces,
        [
            piece(0, 4 * BAR, 6 * BAR, 0),
            piece(2 * BAR, 0, 2 * BAR, 1),
            piece(4 * BAR, 4 * BAR, 6 * BAR, 2),
            HeardPieceView {
                at: 6 * BAR,
                from: 6 * BAR,
                to: None,
                entry: None
            },
        ]
    );
    // It plays from the head of the entry asked for, with no loop.
    let ops = engine_ops(&o);
    assert_eq!(ops.last(), Some(&EngineOp::Play { from: 2 * BAR }));
    assert!(ops.contains(&EngineOp::Loop {
        start: 0,
        end: 0,
        on: false
    }));
    assert!(matches!(m.play().listening(), Some(Listening::Sections(_))));

    // The stop ends it: the engine has the song again, where it was.
    hear(&mut m, 300, (3 * BAR) as f64, TransportState::Playing, 0);
    let o = cmd(&mut m, Command::Transport(TransportCommand::PlayStop));
    let mut back = told.clone();
    back.take(&o);
    assert_eq!(back, home);
    let ops = engine_ops(&o);
    assert!(ops.contains(&EngineOp::Locate { tick: BAR }));
    let view = m.view();
    assert_eq!(view.transport.state, TransportState::Stopped);
    assert_eq!(view.transport.position, BAR);
    assert_eq!(view.timeline.sections.heard, None);
    assert!(m.play().listening().is_none());
    assert_eq!(m.play().song().doc, song);
    assert_eq!((steps(&m), m.view().song.serial), before);

    // What was heard is what 「この順にする」 makes.
    cmd(
        &mut m,
        Command::Timeline(TimelineCommand::ReorderSections { order }),
    );
    let made = Told::of(&mut m);
    assert_eq!(told, made);
    assert_ne!(told, home);
}

#[test]
fn a_step_and_undo_end_what_is_heard_and_the_engine_has_the_song() {
    for change in [
        Command::Timeline(TimelineCommand::SetTempo { bpm: 90.0 }),
        Command::Song(SongCommand::Undo),
        Command::Timeline(TimelineCommand::ReorderSections { order: vec![2, 1] }),
        Command::Timeline(TimelineCommand::EndHearSections),
    ] {
        let (mut m, [a, b, c]) = song();
        let mut told = Told::of(&mut m);
        let change = match change {
            Command::Timeline(TimelineCommand::ReorderSections { .. }) => {
                Command::Timeline(TimelineCommand::ReorderSections { order: vec![b, a] })
            }
            other => other,
        };
        let what = format!("{change:?}");
        let o = cmd(
            &mut m,
            Command::Timeline(TimelineCommand::HearSections {
                order: vec![c, b, a],
                from: 0,
            }),
        );
        told.take(&o);
        hear(&mut m, 300, BAR as f64, TransportState::Playing, 0);
        let o = cmd(&mut m, change);
        told.take(&o);
        let view = m.view();
        assert_eq!(view.timeline.sections.heard, None, "{what}");
        assert_eq!(view.transport.state, TransportState::Stopped, "{what}");
        assert_eq!(view.transport.position, BAR, "{what}");
        assert!(m.play().listening().is_none(), "{what}");
        assert!(
            engine_ops(&o)
                .iter()
                .any(|op| matches!(op, EngineOp::Stop { .. }))
        );
        assert_eq!(told, Told::of(&mut m), "{what}");
    }
}

#[test]
fn another_order_heard_again_takes_the_place_of_the_first() {
    let (mut m, [a, b, c]) = song();
    let home = Told::of(&mut m);
    let mut told = home.clone();
    for order in [vec![c, b, a], vec![b, b], vec![a, b, c]] {
        let o = cmd(
            &mut m,
            Command::Timeline(TimelineCommand::HearSections { order, from: 0 }),
        );
        told.take(&o);
        assert_eq!(m.view().transport.state, TransportState::Playing);
        hear(&mut m, 300, Q as f64, TransportState::Playing, 0);
    }
    // The order the song has is the song.
    assert_eq!(told, home);
    assert!(m.view().timeline.sections.heard.is_some());
    // Where the song was before the first one.
    let o = cmd(&mut m, Command::Timeline(TimelineCommand::EndHearSections));
    assert!(engine_ops(&o).contains(&EngineOp::Locate { tick: BAR }));
    // Not while recording, and not an order that is none.
    for order in [vec![], vec![9_999]] {
        cmd(
            &mut m,
            Command::Timeline(TimelineCommand::HearSections { order, from: 0 }),
        );
        assert_eq!(m.view().timeline.sections.heard, None);
        assert_eq!(m.view().transport.state, TransportState::Stopped);
    }
}

#[test]
fn another_listen_only_state_ends_it_at_the_next_input() {
    let (mut m, [a, _, c]) = song();
    let home = Told::of(&mut m);
    let mut told = home.clone();
    let o = cmd(
        &mut m,
        Command::Timeline(TimelineCommand::HearSections {
            order: vec![c, a],
            from: 0,
        }),
    );
    told.take(&o);
    m.play_mut().end_listening();
    let o = m.handle(Input::Tick);
    told.take(&o);
    assert_eq!(told, home);
    assert_eq!(m.view().transport.state, TransportState::Stopped);
    assert_eq!(m.view().timeline.sections.heard, None);
}

#[test]
fn a_box_pressed_while_playing_is_a_jump_at_the_end_of_the_bar() {
    let (mut m, [a, b, c]) = song();
    // Stopped: the position goes there at once.
    let o = cmd(
        &mut m,
        Command::Timeline(TimelineCommand::JumpToSection { marker: c }),
    );
    assert_eq!(engine_ops(&o), [EngineOp::Locate { tick: 4 * BAR }]);
    assert_eq!(m.view().transport.position, 4 * BAR);
    assert_eq!(m.view().timeline.sections.jump, None);

    cmd(
        &mut m,
        Command::Transport(TransportCommand::Locate { tick: 0 }),
    );
    cmd(&mut m, Command::Transport(TransportCommand::PlayStop));
    hear(&mut m, 1_000, (BAR + Q) as f64, TransportState::Playing, 0);
    let o = cmd(
        &mut m,
        Command::Timeline(TimelineCommand::JumpToSection { marker: c }),
    );
    assert_eq!(
        engine_ops(&o),
        [EngineOp::JumpAt {
            at: 2 * BAR,
            to: 4 * BAR
        }]
    );
    let jump = Some(SectionJumpView {
        marker: c,
        at: 2 * BAR,
    });
    assert_eq!(m.view().timeline.sections.jump, jump);
    assert_eq!(steps(&m), m.view().song.undo_count);
    // Another box takes its place.
    let o = cmd(
        &mut m,
        Command::Timeline(TimelineCommand::JumpToSection { marker: a }),
    );
    assert_eq!(engine_ops(&o), [EngineOp::JumpAt { at: 2 * BAR, to: 0 }]);
    hear(
        &mut m,
        2_000,
        (2 * BAR - 10) as f64,
        TransportState::Playing,
        0,
    );
    assert!(m.view().timeline.sections.jump.is_some());
    // The song went on from the box: nothing waits.
    hear(&mut m, 3_000, 5.0, TransportState::Playing, 0);
    assert_eq!(m.view().timeline.sections.jump, None);

    // Too close to the bar line for the engine to make it: a bar on. The tempo is 96, so
    // 200 ms are 614.4 ticks.
    hear(
        &mut m,
        4_000,
        (BAR - 600) as f64,
        TransportState::Playing,
        0,
    );
    let o = cmd(
        &mut m,
        Command::Timeline(TimelineCommand::JumpToSection { marker: b }),
    );
    assert_eq!(
        engine_ops(&o),
        [EngineOp::JumpAt {
            at: 2 * BAR,
            to: 2 * BAR
        }]
    );
    hear(
        &mut m,
        5_000,
        (2 * BAR + 1) as f64,
        TransportState::Playing,
        0,
    );
    assert_eq!(m.view().timeline.sections.jump, None);

    // The loop's end comes before the bar's: there.
    cmd(
        &mut m,
        Command::Transport(TransportCommand::SetLoop {
            from_bar: 1,
            to_bar: 2,
        }),
    );
    hear(&mut m, 6_000, Q as f64, TransportState::Playing, 0);
    let o = cmd(
        &mut m,
        Command::Timeline(TimelineCommand::JumpToSection { marker: c }),
    );
    assert_eq!(
        engine_ops(&o),
        [EngineOp::JumpAt {
            at: BAR,
            to: 4 * BAR
        }]
    );
    // A move of the position forgets it, and so does a stop.
    cmd(
        &mut m,
        Command::Transport(TransportCommand::Locate { tick: 2 * Q }),
    );
    assert_eq!(m.view().timeline.sections.jump, None);
    hear(&mut m, 7_000, (2 * Q) as f64, TransportState::Playing, 0);
    cmd(
        &mut m,
        Command::Timeline(TimelineCommand::JumpToSection { marker: c }),
    );
    assert!(m.view().timeline.sections.jump.is_some());
    cmd(&mut m, Command::Transport(TransportCommand::PlayStop));
    assert_eq!(m.view().timeline.sections.jump, None);
    // While another order is heard a box does nothing.
    cmd(
        &mut m,
        Command::Timeline(TimelineCommand::HearSections {
            order: vec![c, a],
            from: 0,
        }),
    );
    let o = cmd(
        &mut m,
        Command::Timeline(TimelineCommand::JumpToSection { marker: a }),
    );
    assert!(engine_ops(&o).is_empty());
    assert_eq!(status_of(&m), None);
}

#[test]
fn the_position_moved_and_a_recording_asked_for_end_what_is_heard_first() {
    for (change, position) in [
        (
            Command::Transport(TransportCommand::Locate { tick: 3 * BAR }),
            3 * BAR,
        ),
        (Command::Transport(TransportCommand::GoToStart), 0),
        (Command::Transport(TransportCommand::Record), BAR),
        (Command::Transport(TransportCommand::ToggleLoop), BAR),
    ] {
        let what = format!("{change:?}");
        let (mut m, [a, _, c]) = song();
        let home = Told::of(&mut m);
        let mut told = home.clone();
        let order = vec![c, a];
        let o = cmd(
            &mut m,
            Command::Timeline(TimelineCommand::HearSections { order, from: 0 }),
        );
        told.take(&o);
        hear(&mut m, 300, (BAR + Q) as f64, TransportState::Playing, 0);
        let o = cmd(&mut m, change);
        told.take(&o);
        let view = m.view();
        assert_eq!(told, home, "{what}");
        assert_eq!(view.timeline.sections.heard, None, "{what}");
        assert_eq!(view.transport.state, TransportState::Stopped, "{what}");
        assert_eq!(view.transport.position, position, "{what}");
        assert_eq!(view.transport.recording, None, "{what}");
        // The loop as the song has it is the last the engine hears of it.
        let loops: Vec<EngineOp> = (engine_ops(&o).into_iter())
            .filter(|op| matches!(op, EngineOp::Loop { .. }))
            .collect();
        let on = view.song.loop_on;
        assert!(
            matches!(loops.last(), Some(EngineOp::Loop { on: told_on, .. }) if *told_on == on),
            "{what}: {loops:?}"
        );
    }
}

#[test]
fn another_order_heard_while_a_proposal_is_heard_ends_the_proposal_and_is_heard_whole() {
    let hear_order = |m: &mut Model, [a, _, c]: [u32; 3]| {
        let order = vec![c, a, c];
        cmd(
            m,
            Command::Timeline(TimelineCommand::HearSections { order, from: 0 }),
        )
    };
    // What the engine has of the other order when it is heard from the song.
    let want = {
        let (mut twin, ids) = song();
        let mut told = Told::of(&mut twin);
        told.take(&hear_order(&mut twin, ids));
        told
    };

    let (mut m, ids) = song();
    let home = Told::of(&mut m);
    let mut told = home.clone();
    // A proposal with one more note on the track, heard.
    let song = m.play().song().doc.clone();
    let note = meloet_model::Note {
        start: Q,
        length: Q,
        key: 100,
        velocity: 100,
        from: None,
        made: meloet_model::Made::Person,
    };
    let at = meloet_model::notes::WriteAt::Track(song.tracks[0].id);
    let to = meloet_model::notes::write_notes(&song, at, &[note]).unwrap();
    let proposal = m.play_mut().propose(to.edit.doc).expect("a proposal");
    let parts = m.view().workspace.proposals.unwrap().list[0].parts.len() as u32;
    let parts = (0..parts).collect();
    let o = cmd(
        &mut m,
        Command::Ai(AiCommand::HearProposal { proposal, parts }),
    );
    told.take(&o);
    assert_ne!(told, home, "the proposal is heard");
    assert!(m.view().workspace.proposals.unwrap().heard.is_some());

    told.take(&hear_order(&mut m, ids));
    assert_eq!(told, want, "every track plays the other order of the song");
    assert_eq!(m.view().workspace.proposals.unwrap().heard, None);
    assert!(matches!(m.play().listening(), Some(Listening::Sections(_))));
    assert_eq!(m.view().transport.state, TransportState::Playing);

    hear(&mut m, 300, BAR as f64, TransportState::Playing, 0);
    told.take(&cmd(&mut m, Command::Transport(TransportCommand::PlayStop)));
    assert_eq!(told, home, "the engine has the song again");
    assert!(m.play().listening().is_none());
    assert_eq!(m.play().song().doc, song);
}

fn status_of(m: &Model) -> Option<StatusMessage> {
    m.view().status.message
}
