//! Several keys tracks recorded at once (`play/keys_in.rs`).

use meloet_engine::ROUTE_TARGET;
use meloet_model::ControlValue;
use meloet_model::record::HeldControls;
use meloet_model::song::CC_SUSTAIN;
use meloet_protocol::{
    Command, KeysCommand, KeysRecordingView, ShelfCommand, SongCommand, StatusMessage,
    TracksCommand, TransportCommand, TransportState,
};

use super::tests::{cmd, hear, off, on, open_song, ready, report, song_of};
use super::*;
use crate::state::{Effect, Input, Model};

const Q: u64 = meloet_model::TICKS_PER_QUARTER;
const BAR: u64 = 4 * Q;
/// The bit of the first of the other keys tracks, and of the second.
const ALSO_0: u16 = ROUTE_TARGET << 1;
const ALSO_1: u16 = ROUTE_TARGET << 2;

fn ops(effects: &[Effect]) -> Vec<EngineOp> {
    (effects.iter())
        .filter_map(|e| match e {
            Effect::Engine(op) => Some(op.clone()),
            _ => None,
        })
        .collect()
}

fn routes(effects: &[Effect]) -> Vec<EngineOp> {
    let mut ops = ops(effects);
    ops.retain(|op| matches!(op, EngineOp::KeyRoutes { .. }));
    ops
}

/// A song of `tracks` keys tracks (ids from 1, seats from 0), no count-in.
fn model(tracks: usize) -> Model {
    let mut m = ready();
    open_song(&mut m, song_of(tracks));
    cmd(
        &mut m,
        Command::Transport(TransportCommand::SetCountIn { bars: 0 }),
    );
    m
}

fn arm(m: &mut Model, track: u32) -> Vec<Effect> {
    cmd(m, Command::Keys(KeysCommand::ToggleKeysArm { track }))
}

/// (armed, by hand) of every track.
fn arms(m: &Model) -> Vec<(bool, bool)> {
    (m.view().song.tracks.iter())
        .map(|t| {
            let keys = t.keys_in.as_ref().expect("a keys track");
            (keys.armed, keys.by_hand)
        })
        .collect()
}

fn started(m: &mut Model, from: u64) {
    report(
        m,
        RecordReport::Started {
            from,
            held: HeldControls::default(),
            also_held: Default::default(),
        },
    );
}

fn key(m: &mut Model, kind: RecEventKind, tick: f64, lap: u32, routes: u16) {
    let t_us = tick as u64;
    report(
        m,
        RecordReport::Event {
            kind,
            t_us,
            tick,
            lap,
            routes,
        },
    );
}

fn stop(m: &mut Model, tick: f64, lap: u32) {
    let t_us = 100_000_000;
    m.set_now(t_us, None);
    cmd(m, Command::Transport(TransportCommand::PlayStop));
    report(m, RecordReport::Stopped { t_us, tick, lap });
}

/// Every take of the track's clips: its notes as (key, song tick of the start, length).
fn takes(m: &Model, track: u32) -> Vec<Vec<(u8, u64, u64)>> {
    let doc = &m.play().song().doc;
    let t = doc.track(TrackId(track)).expect("the track");
    (t.clips.iter())
        .flat_map(|c| {
            c.keys().iter().map(|ct| {
                (ct.take.notes.iter())
                    .map(|n| {
                        let at = c.start as i64 + ct.offset + n.start as i64;
                        (n.key, at as u64, n.length)
                    })
                    .collect()
            })
        })
        .collect()
}

#[test]
fn until_an_arm_is_set_by_hand_the_arm_is_the_keys_targets_and_no_routes_are_told() {
    let mut m = model(3);
    assert_eq!(arms(&m), [(true, false), (false, false), (false, false)]);
    let effects = cmd(
        &mut m,
        Command::Tracks(TracksCommand::SelectTrack {
            track: 2,
            from_arm: true,
        }),
    );
    assert_eq!(arms(&m), [(false, false), (true, false), (false, false)]);
    assert_eq!(routes(&effects), []);
    let effects = cmd(&mut m, Command::Transport(TransportCommand::Record));
    assert_eq!(routes(&effects), []);
    let t = m.view().transport;
    assert_eq!(t.recording.map(|r| r.track), Some(2));
    assert_eq!(t.recording_keys, []);
}

#[test]
fn the_first_arm_by_hand_keeps_the_targets_and_each_arm_is_a_switch_from_then_on() {
    let mut m = model(3);
    let effects = arm(&mut m, 3);
    assert_eq!(arms(&m), [(true, true), (false, false), (true, true)]);
    assert_eq!(
        routes(&effects),
        [EngineOp::KeyRoutes {
            target_from: None,
            also: vec![(2, None)],
        }]
    );
    // Selecting a track moves no arm now: the selected one sounds and is not recorded.
    let effects = cmd(
        &mut m,
        Command::Tracks(TracksCommand::SelectTrack {
            track: 2,
            from_arm: false,
        }),
    );
    assert_eq!(arms(&m), [(true, true), (false, false), (true, true)]);
    assert_eq!(
        routes(&effects),
        [EngineOp::KeyRoutes {
            target_from: None,
            also: vec![(0, None), (2, None)],
        }]
    );
    arm(&mut m, 1);
    assert_eq!(arms(&m), [(false, false), (false, false), (true, true)]);
    // The last one taken away: the arm is the keys target's again.
    let effects = arm(&mut m, 3);
    assert_eq!(arms(&m), [(false, false), (true, false), (false, false)]);
    assert_eq!(
        routes(&effects),
        [EngineOp::KeyRoutes {
            target_from: None,
            also: vec![],
        }]
    );
    assert_eq!(m.view().song.undo_count, 0, "an arm is no step");
}

#[test]
fn two_keys_tracks_record_their_own_keyboards_in_one_pass_as_one_step() {
    let mut m = model(3);
    arm(&mut m, 3);
    cmd(
        &mut m,
        Command::Keys(KeysCommand::SetKeysFrom {
            track: 1,
            keyboard: Some("kb1".into()),
        }),
    );
    let effects = cmd(
        &mut m,
        Command::Keys(KeysCommand::SetKeysFrom {
            track: 3,
            keyboard: Some("kb2".into()),
        }),
    );
    assert_eq!(
        routes(&effects),
        [EngineOp::KeyRoutes {
            target_from: Some("kb1".into()),
            also: vec![(2, Some("kb2".into()))],
        }]
    );
    let undo = m.view().song.undo_count;

    let effects = cmd(&mut m, Command::Transport(TransportCommand::Record));
    assert!(
        ops(&effects).contains(&EngineOp::Record {
            from: 0,
            count_in_beats: 0,
            muted: [0usize, 2].into_iter().collect(),
        }),
        "{effects:?}"
    );
    let view = m.view();
    assert_eq!(view.transport.recording.as_ref().map(|r| r.track), Some(1));
    assert_eq!(
        view.transport.recording_keys,
        [KeysRecordingView {
            track: 3,
            from: 0,
            take: 1,
            clip: None,
        }]
    );
    assert_eq!(
        view.status.message,
        Some(StatusMessage::RecordingTracks { count: 2 })
    );
    // An arm and a keyboard stay as they are while recording.
    arm(&mut m, 2);
    cmd(
        &mut m,
        Command::Keys(KeysCommand::SetKeysFrom {
            track: 3,
            keyboard: None,
        }),
    );
    assert_eq!(arms(&m), [(true, true), (false, false), (true, true)]);
    assert_eq!(
        m.view().song.tracks[2].keys_in.as_ref().unwrap().from,
        Some("kb2".into())
    );

    // The second keyboard holds its pedal when the recording starts.
    let mut also_held: [HeldControls; meloet_engine::MAX_ALSO_KEYS] = Default::default();
    also_held[0].sustain = 127;
    report(
        &mut m,
        RecordReport::Started {
            from: 0,
            held: HeldControls::default(),
            also_held,
        },
    );
    // Each keyboard on its own track, where it was heard; the same moment on both.
    key(&mut m, on(60), 100.4, 0, ROUTE_TARGET);
    key(&mut m, on(72), 100.4, 0, ALSO_0);
    key(&mut m, off(60), 500.0, 0, ROUTE_TARGET);
    key(&mut m, off(72), 733.6, 0, ALSO_0);
    key(&mut m, on(64), 1000.0, 0, ROUTE_TARGET);
    key(&mut m, off(64), 1200.0, 0, ROUTE_TARGET);
    // A track the engine did not name gets nothing.
    key(&mut m, on(90), 1300.0, 0, ALSO_1);
    key(&mut m, off(90), 1400.0, 0, ALSO_1);
    stop(&mut m, BAR as f64, 0);

    assert_eq!(
        m.view().song.undo_count,
        undo + 1,
        "one step for both tracks"
    );
    assert_eq!(takes(&m, 1), [vec![(60, 100, 400), (64, 1000, 200)]]);
    assert_eq!(takes(&m, 2), Vec::<Vec<_>>::new());
    assert_eq!(takes(&m, 3), [vec![(72, 100, 634)]]);
    let doc = &m.play().song().doc;
    let take = &doc.track(TrackId(3)).unwrap().clips[0].keys()[0].take;
    let pedal = ControlValue::Cc {
        number: CC_SUSTAIN,
        value: 127,
    };
    assert_eq!(
        take.controls
            .iter()
            .map(|c| (c.tick, c.value))
            .collect::<Vec<_>>(),
        [(0, pedal)]
    );
    let first = &doc.track(TrackId(1)).unwrap().clips[0].keys()[0].take;
    assert!(first.controls.is_empty(), "not the other keyboard's pedal");
    // The step is the keys target's: its clip is the one picked.
    let picked = m.view().arrange.selected_clips;
    assert_eq!(picked, [doc.track(TrackId(1)).unwrap().clips[0].id.0]);
    assert_eq!(m.view().transport.recording_keys, []);

    cmd(&mut m, Command::Song(SongCommand::Undo));
    assert_eq!((takes(&m, 1).len(), takes(&m, 3).len()), (0, 0));
    cmd(&mut m, Command::Song(SongCommand::Redo));
    assert_eq!((takes(&m, 1).len(), takes(&m, 3).len()), (1, 1));
}

#[test]
fn a_keys_target_without_an_arm_sounds_and_is_not_recorded() {
    let mut m = model(3);
    arm(&mut m, 3);
    arm(&mut m, 2);
    arm(&mut m, 1);
    assert_eq!(arms(&m), [(false, false), (true, true), (true, true)]);
    assert!(m.view().transport.can_record);

    let effects = cmd(&mut m, Command::Transport(TransportCommand::Record));
    assert!(
        ops(&effects).contains(&EngineOp::Record {
            from: 0,
            count_in_beats: 0,
            muted: [1usize, 2].into_iter().collect(),
        }),
        "what track 1 holds plays on: {effects:?}"
    );
    let view = m.view();
    assert_eq!(view.transport.recording, None);
    let tracks: Vec<u32> = (view.transport.recording_keys.iter())
        .map(|k| k.track)
        .collect();
    assert_eq!(tracks, [2, 3]);
    assert_eq!(
        view.status.message,
        Some(StatusMessage::RecordingTracks { count: 2 })
    );
    started(&mut m, 0);
    key(&mut m, on(60), 100.0, 0, ROUTE_TARGET | ALSO_1);
    key(&mut m, off(60), 300.0, 0, ROUTE_TARGET | ALSO_1);
    stop(&mut m, BAR as f64, 0);
    assert_eq!(m.view().song.undo_count, 1);
    assert_eq!(takes(&m, 1), Vec::<Vec<_>>::new());
    assert_eq!(
        takes(&m, 2),
        Vec::<Vec<_>>::new(),
        "nothing played: no take"
    );
    assert_eq!(takes(&m, 3), [vec![(60, 100, 200)]]);
    let clip = m.play().song().doc.track(TrackId(3)).unwrap().clips[0].id.0;
    assert_eq!(m.view().arrange.selected_clips, [clip]);
}

#[test]
fn one_keys_track_that_is_not_the_target_is_said_as_a_recording_of_that_track() {
    let mut m = model(2);
    arm(&mut m, 2);
    arm(&mut m, 1);
    cmd(&mut m, Command::Transport(TransportCommand::Record));
    started(&mut m, 0);
    assert_eq!(
        m.view().status.message,
        Some(StatusMessage::Recording {
            track: meloet_protocol::TrackRef {
                number: 2,
                name: "トラック 2".into()
            },
            take: 1,
        })
    );
    stop(&mut m, BAR as f64, 0);
    assert_eq!(m.view().song.undo_count, 0, "nothing was played");
    assert!(!m.play().busy());
}

#[test]
fn a_recording_nobody_played_into_leaves_no_step() {
    let mut m = model(2);
    arm(&mut m, 2);
    cmd(&mut m, Command::Transport(TransportCommand::Record));
    started(&mut m, 0);
    stop(&mut m, BAR as f64, 0);
    assert_eq!(m.view().song.undo_count, 0);
    assert_eq!(m.view().transport.state, TransportState::Stopped);
    assert!(!m.play().busy());
}

#[test]
fn every_pass_of_a_loop_is_a_take_on_each_track_and_the_stop_is_one_step() {
    let mut m = model(2);
    arm(&mut m, 2);
    cmd(
        &mut m,
        Command::Transport(TransportCommand::SetLoop {
            from_bar: 1,
            to_bar: 2,
        }),
    );
    let undo = m.view().song.undo_count;
    cmd(&mut m, Command::Transport(TransportCommand::Record));
    started(&mut m, 0);
    key(&mut m, on(60), 100.0, 0, ROUTE_TARGET);
    key(&mut m, off(60), 200.0, 0, ROUTE_TARGET);
    // Held over the end of the pass: cut there, as on the keys target.
    key(&mut m, on(72), 7000.0, 0, ALSO_0);
    report(
        &mut m,
        RecordReport::LapChanged {
            lap: 1,
            frame: 0,
            file_frame: None,
        },
    );
    key(&mut m, off(72), 50.0, 1, ALSO_0);
    key(&mut m, on(74), 300.0, 1, ALSO_0);
    key(&mut m, off(74), 400.0, 1, ALSO_0);
    stop(&mut m, 1000.0, 1);
    assert_eq!(m.view().song.undo_count, undo + 1);
    assert_eq!(takes(&m, 1), [vec![(60, 100, 100)]]);
    assert_eq!(
        takes(&m, 2),
        [vec![(72, 7000, BAR - 7000)], vec![(74, 300, 100)]]
    );
}

#[test]
fn with_overdub_the_other_tracks_notes_go_on_top_of_what_they_hold_when_it_stops() {
    let mut m = model(2);
    arm(&mut m, 2);
    cmd(&mut m, Command::Transport(TransportCommand::Record));
    started(&mut m, 0);
    key(&mut m, on(72), 100.0, 0, ALSO_0);
    key(&mut m, off(72), 200.0, 0, ALSO_0);
    stop(&mut m, BAR as f64, 0);
    assert_eq!(takes(&m, 2), [vec![(72, 100, 100)]]);

    cmd(&mut m, Command::Transport(TransportCommand::GoToStart));
    cmd(
        &mut m,
        Command::Transport(TransportCommand::SetOverdub { on: true }),
    );
    let effects = cmd(&mut m, Command::Transport(TransportCommand::Record));
    let muted = ops(&effects).into_iter().find_map(|op| match op {
        EngineOp::Record { muted, .. } => Some(muted),
        _ => None,
    });
    assert_eq!(muted, Some(TrackSet::default()), "what is there plays on");
    started(&mut m, 0);
    key(&mut m, on(76), 400.0, 0, ALSO_0);
    key(&mut m, off(76), 500.0, 0, ALSO_0);
    stop(&mut m, BAR as f64, 0);
    assert_eq!(takes(&m, 2), [vec![(72, 100, 100), (76, 400, 100)]]);
    assert_eq!(m.view().song.undo_count, 2);
}

#[test]
fn with_punch_only_what_is_played_inside_the_range_is_kept_on_every_track() {
    let mut m = model(2);
    arm(&mut m, 2);
    cmd(
        &mut m,
        Command::Transport(TransportCommand::SetPunchRange {
            start: BAR,
            end: 2 * BAR,
        }),
    );
    cmd(&mut m, Command::Transport(TransportCommand::Record));
    started(&mut m, 0);
    for (routes, key_no) in [(ROUTE_TARGET, 60), (ALSO_0, 72)] {
        key(&mut m, on(key_no), 100.0, 0, routes);
        key(&mut m, off(key_no), 200.0, 0, routes);
        key(&mut m, on(key_no + 1), BAR as f64 + 100.0, 0, routes);
        key(&mut m, off(key_no + 1), BAR as f64 + 300.0, 0, routes);
    }
    stop(&mut m, 3.0 * BAR as f64, 0);
    assert_eq!(m.view().song.undo_count, 1);
    assert_eq!(takes(&m, 1), [vec![(61, BAR + 100, 200)]]);
    assert_eq!(takes(&m, 2), [vec![(73, BAR + 100, 200)]]);
}

#[test]
fn keys_held_when_the_keyboards_are_lost_end_there_on_every_track() {
    let mut m = model(2);
    arm(&mut m, 2);
    cmd(&mut m, Command::Transport(TransportCommand::Record));
    started(&mut m, 0);
    key(&mut m, on(60), 100.0, 0, ROUTE_TARGET);
    key(&mut m, on(72), 200.0, 0, ALSO_0);
    hear(&mut m, 1_000, 900.0, TransportState::Recording, 0);
    m.handle(Input::MidiStopped);
    stop(&mut m, 2.0 * BAR as f64, 0);
    assert_eq!(takes(&m, 1), [vec![(60, 100, 800)]]);
    assert_eq!(takes(&m, 2), [vec![(72, 200, 700)]]);
}

#[test]
fn a_ninth_arm_is_refused_and_a_track_that_is_deleted_loses_its_arm() {
    let mut m = model(10);
    for track in 2..=8 {
        arm(&mut m, track);
    }
    arm(&mut m, 9);
    assert_eq!(
        m.view().status.message,
        Some(StatusMessage::TooManyArmedKeys { max: 8 })
    );
    assert_eq!(arms(&m).iter().filter(|a| a.0).count(), 8);
    // The keys target is one of the eight: seven others take keyboards.
    cmd(
        &mut m,
        Command::Tracks(TracksCommand::DeleteTrack { track: 8 }),
    );
    assert_eq!(arms(&m).iter().filter(|a| a.0).count(), 7);
    arm(&mut m, 9);
    assert_eq!(arms(&m).iter().filter(|a| a.0).count(), 8);
    cmd(&mut m, Command::Song(SongCommand::Undo));
    let back = m.view().song.tracks;
    let eighth = back.iter().find(|t| t.id == 8).expect("back");
    assert!(
        !eighth.keys_in.as_ref().unwrap().armed,
        "an arm is not undone"
    );
}

#[test]
fn the_keyboard_of_a_track_is_shown_by_name_and_as_missing_while_it_is_not_plugged_in() {
    let mut m = model(2);
    let keys = |m: &Model, i: usize| m.view().song.tracks[i].keys_in.clone().unwrap();
    assert_eq!((keys(&m, 0).from, keys(&m, 0).from_ready), (None, true));
    let saved = m.view().song.file;
    cmd(
        &mut m,
        Command::Keys(KeysCommand::SetKeysFrom {
            track: 2,
            keyboard: Some("kb1".into()),
        }),
    );
    let k = keys(&m, 1);
    assert_eq!(
        (k.from.as_deref(), k.from_name.as_deref(), k.from_ready),
        (Some("kb1"), Some("Keystation 49"), true)
    );
    assert_eq!(m.view().song.undo_count, 0, "no step");
    assert_eq!(
        (saved, m.view().song.file),
        (
            meloet_protocol::SongFile::Saved,
            meloet_protocol::SongFile::Changed
        ),
        "saved with the song"
    );
    m.handle(Input::KeyboardRemoved { id: "kb1".into() });
    let k = keys(&m, 1);
    assert_eq!(
        (k.from.as_deref(), k.from_name.as_deref(), k.from_ready),
        (Some("kb1"), Some("kb1"), false)
    );
    // A vocal track has none, and takes none.
    cmd(&mut m, Command::Tracks(TracksCommand::AddVocalTrack));
    let vocal = m.view().song.tracks[2].id;
    assert_eq!(m.view().song.tracks[2].keys_in, None);
    cmd(
        &mut m,
        Command::Keys(KeysCommand::SetKeysFrom {
            track: vocal,
            keyboard: Some("kb1".into()),
        }),
    );
    arm(&mut m, vocal);
    assert_eq!(m.play().song().keys_from(TrackId(vocal)), None);
    assert!(m.play().song().session.keys_in.armed.is_empty());
}

#[test]
fn what_the_shelf_tries_out_is_played_by_every_keyboard() {
    use meloet_protocol::{InstrumentKind, ShelfMode};

    crate::instruments::tests::EVERY_SOUND.set(true);
    let mut m = model(1);
    let chosen = EngineOp::KeyRoutes {
        target_from: Some("kb1".into()),
        also: vec![],
    };
    let effects = cmd(
        &mut m,
        Command::Keys(KeysCommand::SetKeysFrom {
            track: 1,
            keyboard: Some("kb1".into()),
        }),
    );
    assert_eq!(routes(&effects), std::slice::from_ref(&chosen));
    let mode = ShelfMode::NewTrack;
    cmd(&mut m, Command::Shelf(ShelfCommand::OpenShelf { mode }));
    let instrument = Some(InstrumentKind::SynthBass);
    let effects = cmd(
        &mut m,
        Command::Shelf(ShelfCommand::ShelfSelect { instrument }),
    );
    assert!(m.play().auditioning());
    assert_eq!(
        routes(&effects),
        [EngineOp::KeyRoutes {
            target_from: None,
            also: vec![],
        }]
    );
    let effects = cmd(&mut m, Command::Shelf(ShelfCommand::ShelfCancel));
    assert_eq!(routes(&effects), [chosen]);
}
