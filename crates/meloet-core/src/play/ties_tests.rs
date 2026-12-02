//! In the model: tying a knob, moving what it is tied to, and the steps.

use meloet_model::Gain;
use meloet_model::effects::EffectKind as ModelEffect;
use meloet_protocol::{
    AutoTarget, AutomationCommand, Command, KeysCommand, KnobTarget, LaneHome, LaneName, SendBus,
    SongCommand, StatusMessage, StepName, StepWhat, StripName, StripRef, TracksCommand,
    TransportCommand, TransportState,
};

use crate::play::Preview;
use crate::play::mix::tests::three_tracks;
use crate::play::tests::{cmd, ready};
use crate::state::{Input, Model};

const REST_US: u64 = meloet_protocol::KNOB_REST_MS as u64 * 1000;

const TRACK_2: KnobTarget = KnobTarget::Gain {
    strip: StripRef::Track { id: 2 },
};

fn at(m: &mut Model, t_us: u64) {
    m.set_now(t_us, None);
}

fn turn(m: &mut Model, t_us: u64, channel: u8, cc: u8, value: u8) {
    at(m, t_us);
    m.handle(Input::KeyboardKnob { channel, cc, value });
}

fn tick(m: &mut Model, t_us: u64) {
    at(m, t_us);
    m.handle(Input::Tick);
}

fn learned(m: &mut Model, channel: u8, cc: u8) {
    m.handle(Input::KnobLearned { channel, cc });
}

fn tie(m: &mut Model, target: KnobTarget, channel: u8, cc: u8) {
    cmd(m, Command::Keys(KeysCommand::LearnKnob { target }));
    learned(m, channel, cc);
}

fn undo_count(m: &Model) -> u32 {
    m.view().song.undo_count
}

fn ties(m: &Model) -> Vec<(u8, u8, KnobTarget)> {
    (m.view().song.knob_ties.iter())
        .map(|t| (t.name.channel, t.name.cc, t.target))
        .collect()
}

fn gain_db(m: &Model, track: usize) -> Option<f32> {
    m.view().song.tracks[track].gain_db
}

fn knob_db(value: u8) -> Option<f32> {
    Gain::from_position(f32::from(value) / 127.0)
        .db()
        .map(|db| db as f32)
}

#[test]
fn the_first_knob_turned_is_tied_as_one_step() {
    let m = &mut ready();
    three_tracks(m);
    let steps = undo_count(m);
    cmd(m, Command::Keys(KeysCommand::LearnKnob { target: TRACK_2 }));
    assert_eq!(m.view().keyboards.knob_learning, Some(TRACK_2));
    assert_eq!(m.view().status.message, Some(StatusMessage::KnobLearning));
    assert!(m.knob_watch().0, "the MIDI thread keeps the next knob");
    learned(m, 0, 21);
    assert_eq!(undo_count(m), steps + 1);
    assert_eq!(ties(m), [(0, 21, TRACK_2)]);
    assert_eq!(m.view().keyboards.knob_learning, None);
    let (learning, tied) = m.knob_watch();
    assert!(!learning);
    assert_eq!(tied.collect::<Vec<_>>(), [(0, 21)]);
    let Some(StatusMessage::KnobTied { tie }) = m.view().status.message else {
        panic!("the status line says the tie");
    };
    assert_eq!((tie.channel, tie.cc, tie.what), (0, 21, LaneName::Volume));
    assert!(matches!(tie.strip, StripName::Track { track } if track.number == 2));

    let row = m.history_rows(steps + 1, steps + 1).remove(0);
    assert_eq!(row.name, StepName::AssignKnob);
    assert!(matches!(row.what, StepWhat::Knob { tie } if tie.cc == 21));

    cmd(
        m,
        Command::Keys(KeysCommand::RemoveKnobTie { channel: 0, cc: 21 }),
    );
    assert!(ties(m).is_empty());
    let row = m.history_rows(steps + 2, steps + 2).remove(0);
    assert_eq!(row.name, StepName::RemoveKnob);
    assert!(matches!(row.what, StepWhat::Knob { tie } if tie.cc == 21));
    cmd(m, Command::Song(SongCommand::Undo));
    assert_eq!(ties(m), [(0, 21, TRACK_2)]);
}

#[test]
fn esc_ties_nothing_and_another_learn_takes_its_place() {
    let m = &mut ready();
    three_tracks(m);
    let steps = undo_count(m);
    cmd(m, Command::Keys(KeysCommand::LearnKnob { target: TRACK_2 }));
    cmd(m, Command::Keys(KeysCommand::CancelKnobLearn));
    assert_eq!(m.view().keyboards.knob_learning, None);
    assert_ne!(m.view().status.message, Some(StatusMessage::KnobLearning));
    learned(m, 0, 21);
    assert_eq!(undo_count(m), steps);

    let pan = KnobTarget::Pan {
        strip: StripRef::Master,
    };
    cmd(m, Command::Keys(KeysCommand::LearnKnob { target: TRACK_2 }));
    cmd(m, Command::Keys(KeysCommand::LearnKnob { target: pan }));
    learned(m, 0, 21);
    assert_eq!(ties(m), [(0, 21, pan)]);
}

#[test]
fn tying_a_knob_again_moves_it_to_the_new_thing() {
    let m = &mut ready();
    three_tracks(m);
    let master = KnobTarget::Gain {
        strip: StripRef::Master,
    };
    tie(m, TRACK_2, 0, 21);
    tie(m, master, 0, 21);
    assert_eq!(ties(m), [(0, 21, master)]);
    tie(m, master, 4, 30);
    assert_eq!(ties(m), [(4, 30, master)], "the thing keeps one knob");
}

#[test]
fn a_target_that_is_gone_or_a_recording_ties_nothing() {
    let m = &mut ready();
    three_tracks(m);
    let gone = KnobTarget::Send {
        track: 99,
        bus: SendBus::A,
    };
    cmd(m, Command::Keys(KeysCommand::LearnKnob { target: gone }));
    assert_eq!(m.view().keyboards.knob_learning, None);

    cmd(m, Command::Keys(KeysCommand::LearnKnob { target: TRACK_2 }));
    cmd(m, Command::Tracks(TracksCommand::DeleteTrack { track: 2 }));
    let steps = undo_count(m);
    learned(m, 0, 21);
    assert_eq!(undo_count(m), steps);
    assert!(ties(m).is_empty());

    cmd(
        m,
        Command::Transport(TransportCommand::SetCountIn { bars: 0 }),
    );
    cmd(m, Command::Transport(TransportCommand::Record));
    assert_eq!(m.view().transport.state, TransportState::Recording);
    let master = KnobTarget::Gain {
        strip: StripRef::Master,
    };
    cmd(m, Command::Keys(KeysCommand::LearnKnob { target: master }));
    assert_eq!(m.view().keyboards.knob_learning, None);
    assert!(!m.knob_watch().0);
}

#[test]
fn a_knob_is_heard_at_once_and_is_one_step_when_it_rests() {
    let m = &mut ready();
    three_tracks(m);
    tie(m, TRACK_2, 0, 21);
    let steps = undo_count(m);
    turn(m, 1_000, 0, 21, 10);
    turn(m, 2_000, 0, 21, 0);
    turn(m, 3_000, 0, 21, 64);
    assert_eq!(undo_count(m), steps, "heard only while it moves");
    assert_eq!(gain_db(m, 1), Some(0.0));
    let heard = Gain::from_position(64.0 / 127.0);
    assert_eq!(
        m.play().mix_previews(),
        [Preview::Gain(
            meloet_model::StripId::Track(meloet_model::TrackId(2)),
            heard
        )]
    );
    assert_eq!(m.wake_at_us(), Some(3_000 + REST_US));
    tick(m, 3_000 + REST_US - 1);
    assert_eq!(undo_count(m), steps);
    tick(m, 3_000 + REST_US);
    assert_eq!(undo_count(m), steps + 1, "one step 「音量を変える」");
    assert_eq!(gain_db(m, 1), knob_db(64));
    assert!(m.play().mix_previews().is_empty());
    let row = m.history_rows(steps + 1, steps + 1).remove(0);
    assert_eq!(row.name, StepName::SetGain);
    assert_eq!(m.wake_at_us(), None);

    turn(m, 1_000_000, 0, 22, 10);
    assert!(
        m.play().mix_previews().is_empty(),
        "a knob that is not tied"
    );
}

#[test]
fn two_knobs_are_two_steps_after_both_rest() {
    let m = &mut ready();
    three_tracks(m);
    let pan = KnobTarget::Pan {
        strip: StripRef::Track { id: 3 },
    };
    tie(m, TRACK_2, 0, 21);
    tie(m, pan, 0, 22);
    let steps = undo_count(m);
    turn(m, 1_000, 0, 21, 100);
    turn(m, 2_000, 0, 22, 0);
    turn(m, 200_000, 0, 22, 127);
    tick(m, 1_000 + REST_US);
    assert_eq!(undo_count(m), steps, "the other still moves");
    assert_eq!(m.play().mix_previews().len(), 2);
    tick(m, 200_000 + REST_US);
    assert_eq!(undo_count(m), steps + 2);
    assert_eq!(gain_db(m, 1), knob_db(100));
    assert_eq!(m.view().song.tracks[2].pan, 100);
}

#[test]
fn undo_right_after_a_knob_takes_back_what_the_knob_did() {
    let m = &mut ready();
    three_tracks(m);
    tie(m, TRACK_2, 0, 21);
    turn(m, 1_000, 0, 21, 30);
    cmd(m, Command::Song(SongCommand::Undo));
    assert_eq!(gain_db(m, 1), Some(0.0));
    assert_eq!(m.view().song.redo_count, 1);
    tick(m, 1_000 + REST_US);
    assert_eq!(m.view().song.redo_count, 1, "no step after the undo");
    assert_eq!(ties(m), [(0, 21, TRACK_2)]);
}

#[test]
fn the_pan_a_send_a_parameter_and_a_sound_knob_follow_the_knob() {
    let m = &mut ready();
    three_tracks(m);
    let pan = KnobTarget::Pan {
        strip: StripRef::Track { id: 2 },
    };
    let send = KnobTarget::Send {
        track: 2,
        bus: SendBus::B,
    };
    let ceiling = KnobTarget::Insert {
        strip: StripRef::Master,
        insert: 3,
        param: 0,
    };
    let brightness = KnobTarget::Instrument { track: 1, param: 0 };
    tie(m, pan, 0, 1);
    tie(m, send, 0, 2);
    tie(m, ceiling, 0, 3);
    tie(m, brightness, 0, 4);
    for (t, value) in [(0, 0), (1, 64), (2, 127)] {
        turn(m, 1_000 + t, 0, 1, value);
    }
    turn(m, 2_000, 0, 2, 127);
    turn(m, 3_000, 0, 3, 0);
    turn(m, 4_000, 0, 4, 127);
    tick(m, 4_000 + REST_US);
    let piano = &m.play().song().doc.tracks[0];
    assert_eq!(piano.knobs.get(meloet_model::SoundKnob::Brightness), 100.0);
    let song = m.view().song;
    assert_eq!(song.tracks[1].pan, 100);
    assert_eq!(song.tracks[1].sends[1], Some(6.0));
    let spec = ModelEffect::Limiter.param(0).unwrap();
    let ceiling_now = m.play().song().doc.master.inserts[0]
        .as_ref()
        .unwrap()
        .value(0);
    assert_eq!(ceiling_now, Some(spec.value_at(0.0)));
    for (value, pan) in [(0, -100), (64, 0), (127, 100), (32, -50)] {
        turn(m, 10_000_000, 0, 1, value);
        tick(m, 10_000_000 + REST_US);
        assert_eq!(m.view().song.tracks[1].pan, pan, "{value}");
    }
}

#[test]
fn a_tie_goes_with_its_track_in_the_same_step() {
    let m = &mut ready();
    three_tracks(m);
    let master = KnobTarget::Gain {
        strip: StripRef::Master,
    };
    tie(m, TRACK_2, 0, 21);
    tie(m, master, 0, 22);
    let steps = undo_count(m);
    cmd(m, Command::Tracks(TracksCommand::DeleteTrack { track: 2 }));
    assert_eq!(undo_count(m), steps + 1);
    assert_eq!(ties(m), [(0, 22, master)]);
    cmd(m, Command::Song(SongCommand::Undo));
    assert_eq!(ties(m), [(0, 21, TRACK_2), (0, 22, master)]);
}

#[test]
fn a_knob_on_a_lane_rests_it_as_the_drag_does() {
    let m = &mut ready();
    three_tracks(m);
    let home = LaneHome::Track { track: 2 };
    cmd(
        m,
        Command::Automation(AutomationCommand::AddLane {
            home,
            target: AutoTarget::Volume,
        }),
    );
    let lane = m.view().song.tracks[1].lanes[0].lane_id;
    cmd(
        m,
        Command::Automation(AutomationCommand::AddAutoPoint {
            lane,
            tick: 0,
            value: Some(0.2),
        }),
    );
    tie(m, TRACK_2, 0, 21);
    let steps = undo_count(m);
    turn(m, 1_000, 0, 21, 90);
    tick(m, 1_000 + REST_US);
    assert_eq!(
        undo_count(m),
        steps + 1,
        "the value and the rest are one step"
    );
    assert!(m.view().song.tracks[1].lanes[0].resting);
    assert_eq!(gain_db(m, 1), knob_db(90));
}
