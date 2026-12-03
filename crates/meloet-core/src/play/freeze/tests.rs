//! What a frozen track refuses leaves everything else as it was: a recording keeps the takes
//! of the other tracks, and a plugin of the track has the song's state again.

use meloet_devices::{Availability, ClockSettings, DevicesPicture, Endpoint, LinkKind};
use meloet_engine::ROUTE_TARGET;
use meloet_model::record::{HeldControls, RecEventKind};
use meloet_protocol::{
    ArrangeCommand, Command, EffectsCommand, KeysCommand, KnobTarget, PluginSlotRef,
    PluginsCommand, SongCommand, TracksCommand, TransportCommand, TransportState,
};

use super::super::RecordReport;
use super::*;
use crate::play::tests::{cmd, open_song, ready, song_of, status};
use crate::play::windows::tests::{FRESH, LEVEL, Rig};
use crate::settings::Settings;
use crate::state::{Effect, Input, Model, PluginAsk, PluginSaid};
use crate::vocalrec::Written;

const OUT: &str = "card:out";
const OUT_NODE: &str = "alsa_output.card";
const MIC_NODE: &str = "alsa_input.usb";
const Q: u64 = meloet_model::TICKS_PER_QUARTER;
const BAR: u64 = 4 * Q;
/// The bit of the first of the other keys tracks.
const ALSO_0: u16 = ROUTE_TARGET << 1;

fn endpoint(id: &str, node: &str) -> Endpoint {
    Endpoint {
        id: id.into(),
        name: id.into(),
        friendly: None,
        availability: Availability::Yes,
        link: LinkKind::Plug,
        active: true,
        node_name: Some(node.into()),
        device_name: None,
        device_description: None,
        channels: Some(1),
    }
}

/// Three keys tracks (ids 1 to 3, the keys go to 1, which has a clip in bar 9) and a vocal
/// track with its ● on and the input open; no count-in. Returns the vocal track's id.
fn with_voice() -> (Model, u32) {
    let mut m = Model::new(Settings {
        output: Some(OUT.into()),
        count_in_bars: 0,
        ..Settings::default()
    });
    m.handle(Input::Devices(DevicesPicture {
        outputs: vec![endpoint(OUT, OUT_NODE)],
        inputs: vec![endpoint("usb:mic", MIC_NODE)],
        clock: ClockSettings::default(),
    }));
    m.handle(Input::AudioOpened {
        node_name: OUT_NODE.into(),
        sample_rate: 48_000,
    });
    open_song(&mut m, song_of(3));
    let clip = ArrangeCommand::CreateClip {
        track: 1,
        tick: 8 * BAR,
    };
    cmd(&mut m, Command::Arrange(clip));
    cmd(&mut m, Command::Tracks(TracksCommand::AddVocalTrack));
    m.handle(Input::InputOpened {
        node_name: MIC_NODE.into(),
        channels: 1,
        sample_rate: 48_000,
    });
    let view = m.view();
    assert_eq!(view.song.keys_target, Some(1));
    (m, view.song.tracks[3].id)
}

fn freeze(m: &mut Model, track: u32) {
    cmd(
        m,
        Command::Tracks(TracksCommand::SetFrozen { track, on: true }),
    );
    assert!(m.play().song().doc.is_frozen(TrackId(track)));
}

/// R, the files there and the song rolling.
fn record(m: &mut Model) {
    let effects = cmd(m, Command::Transport(TransportCommand::Record));
    let names = (effects.iter())
        .find_map(|e| match e {
            Effect::StartVocalRecording { files, .. } => {
                Some(files.iter().map(|f| f.name.clone()).collect())
            }
            _ => None,
        })
        .expect("the voice records");
    m.handle(Input::Record(RecordReport::Started {
        from: 0,
        held: HeldControls::default(),
        also_held: Default::default(),
    }));
    m.handle(Input::VocalsStarted { names });
    m.handle(Input::Record(RecordReport::Rolling {
        frame: 13_000,
        tick: 0.0,
        file_frame: Some(11_999.75),
    }));
}

/// A key on the keys target and another on the second keys track.
fn keys(m: &mut Model) {
    for (key, routes) in [(60, ROUTE_TARGET), (64, ALSO_0)] {
        let on = RecEventKind::NoteOn { key, velocity: 90 };
        for (kind, tick) in [(on, 100.0), (RecEventKind::NoteOff { key }, 500.0)] {
            m.handle(Input::Record(RecordReport::Event {
                kind,
                t_us: tick as u64,
                tick,
                lap: 0,
                routes,
            }));
        }
    }
}

/// Stop a bar in; the files are written. Returns what the last input asked for.
fn stop(m: &mut Model) -> Vec<Effect> {
    cmd(m, Command::Transport(TransportCommand::PlayStop));
    m.handle(Input::Record(RecordReport::Stopped {
        t_us: 1_000,
        tick: BAR as f64,
        lap: 0,
    }));
    m.handle(Input::VocalsWritten(Box::new(Written {
        frames: 140_000,
        sample_rate: 48_000,
        ..Written::default()
    })))
}

/// The keys of every take of the track's clips.
fn recorded(m: &Model, track: u32) -> Vec<Vec<u8>> {
    let doc = &m.play().song().doc;
    let t = doc.track(TrackId(track)).expect("the track");
    (t.clips.iter())
        .flat_map(|c| {
            c.keys()
                .iter()
                .map(|t| t.take.notes.iter().map(|n| n.key).collect())
        })
        .collect()
}

fn clips(m: &Model, track: u32) -> usize {
    m.play()
        .song()
        .doc
        .track(TrackId(track))
        .unwrap()
        .clips
        .len()
}

fn steps(m: &Model) -> u32 {
    m.view().song.undo_count
}

fn is_frozen_notice(m: &Model) -> bool {
    matches!(status(m), Some(StatusMessage::FrozenTrack { .. }))
}

/// The recording kept all but the frozen track's part, as one step that undo takes back.
fn kept_but_the_frozen_part(m: &mut Model, voice: u32, before: u32, effects: &[Effect]) {
    assert!(!m.play().busy());
    assert!(effects.contains(&Effect::RemoveRecNote));
    let dropped = |e: &Effect| matches!(e, Effect::DropVocalFiles(_));
    assert!(!effects.iter().any(dropped), "{effects:?}");
    assert_eq!(steps(m), before + 1, "one step");
    assert_eq!(clips(m, voice), 1, "the voice");
    assert_eq!(recorded(m, 2), [[64]], "the other keys track");
    assert_eq!(
        recorded(m, 1),
        [[0u8; 0]],
        "the frozen track has what it had"
    );
    cmd(m, Command::Song(SongCommand::Undo));
    assert_eq!(steps(m), before);
    assert_eq!((clips(m, voice), clips(m, 2), clips(m, 1)), (0, 0, 1));
}

#[test]
fn a_recording_leaves_a_frozen_keys_track_out_and_keeps_the_rest_as_one_step() {
    let (mut m, voice) = with_voice();
    freeze(&mut m, 1);
    cmd(
        &mut m,
        Command::Keys(KeysCommand::ToggleKeysArm { track: 2 }),
    );
    let before = steps(&m);
    record(&mut m);
    let transport = m.view().transport;
    assert_eq!(transport.state, TransportState::Recording);
    assert_eq!(transport.recording.map(|r| r.track), None);
    let also: Vec<u32> = transport.recording_keys.iter().map(|k| k.track).collect();
    assert_eq!(also, [2]);
    assert_eq!(transport.recording_vocals.len(), 1);
    keys(&mut m);
    let effects = stop(&mut m);
    kept_but_the_frozen_part(&mut m, voice, before, &effects);
}

#[test]
fn a_track_frozen_while_it_records_is_left_out_and_the_rest_is_kept_as_one_step() {
    let (mut m, voice) = with_voice();
    cmd(
        &mut m,
        Command::Keys(KeysCommand::ToggleKeysArm { track: 2 }),
    );
    record(&mut m);
    assert_eq!(m.view().transport.recording.map(|r| r.track), Some(1));
    keys(&mut m);
    // No intent freezes a track while a recording goes on: the step is made by hand.
    let play = m.play_mut();
    let edit = freeze_track(play.doc(), TrackId(1)).expect("it has a clip");
    assert!(play.apply(edit, &mut Vec::new()));
    let before = steps(&m);
    let effects = stop(&mut m);
    assert!(is_frozen_notice(&m), "{:?}", status(&m));
    kept_but_the_frozen_part(&mut m, voice, before, &effects);
}

#[test]
fn recording_to_a_frozen_track_alone_says_so_and_records_nothing() {
    let mut m = ready();
    cmd(
        &mut m,
        Command::Arrange(ArrangeCommand::CreateClip { track: 1, tick: 0 }),
    );
    freeze(&mut m, 1);
    let effects = cmd(&mut m, Command::Transport(TransportCommand::Record));
    assert!(!effects.iter().any(|e| matches!(e, Effect::Engine(_))));
    assert!(is_frozen_notice(&m), "{:?}", status(&m));
    let transport = m.view().transport;
    assert_eq!(transport.state, TransportState::Stopped);
    assert!(!m.play().busy());
}

/// The first track sounds with Surge XT, has a clip and is frozen; its plugin is loaded.
/// `before`: what is done before the freeze.
fn frozen_surge(before: impl FnOnce(&mut Rig, u64, u32)) -> (Rig, u64, u32, PluginSlotRef) {
    let mut r = Rig::new();
    let (surge, track, slot) = r.surge();
    r.settle();
    r.cmd(Command::Arrange(ArrangeCommand::CreateClip {
        track,
        tick: 0,
    }));
    before(&mut r, surge, track);
    r.settle();
    r.cmd(Command::Tracks(TracksCommand::SetFrozen {
        track,
        on: true,
    }));
    r.settle();
    assert!(r.m.play().song().doc.is_frozen(TrackId(track)));
    (r, surge, track, slot)
}

fn asked(effects: &[Effect]) -> Vec<PluginAsk> {
    (effects.iter())
        .filter_map(|e| match e {
            Effect::AskPlugin { ask, .. } => Some(ask.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn what_is_changed_in_the_window_of_a_frozen_tracks_plugin_is_put_back() {
    let (mut r, surge, track, slot) = frozen_surge(|r, surge, track| {
        let slot = Some(PluginSlotRef::Instrument { track });
        r.cmd(Command::Plugins(PluginsCommand::OpenPluginWindow { slot }));
        let opened = PluginSaid::WindowOpened {
            width: 912,
            height: 569,
            larger_than_screen: false,
        };
        r.said(surge, opened);
    });
    let place = Play::slot_place(slot);
    let steps = r.undo_count();
    r.said(surge, PluginSaid::WindowEntered);
    r.settle();
    let turned = r.host.turn(surge, LEVEL, 0.9);
    r.go(turned);
    assert_eq!(r.host.plugins[&surge], [0.9, 0.0, 0.0]);
    r.said(surge, PluginSaid::WindowLeft);
    r.settle();
    assert_eq!(r.undo_count(), steps, "refused");
    assert!(is_frozen_notice(&r.m), "{:?}", status(&r.m));
    assert_eq!(
        r.host.plugins[&surge], FRESH,
        "the plugin has the song's state"
    );
    assert_eq!(r.host.states_put, 1);
    assert!(
        r.m.play()
            .song()
            .doc
            .plugin(place)
            .unwrap()
            .state
            .is_empty()
    );
    // Thawed, nothing more is put into it: the book never took the change for the song's.
    r.cmd(Command::Tracks(TracksCommand::SetFrozen {
        track,
        on: false,
    }));
    r.settle();
    assert_eq!((r.host.plugins[&surge], r.host.states_put), (FRESH, 1));
    assert_eq!(r.undo_count(), steps + 1);
}

#[test]
fn the_panel_a_knob_and_the_window_do_not_reach_a_frozen_tracks_plugin() {
    let knob = |track| KnobTarget::Instrument {
        track,
        param: LEVEL,
    };
    let (mut r, surge, _, slot) = frozen_surge(|r, _, track| {
        r.cmd(Command::Effects(EffectsCommand::SelectInstrument { track }));
        r.settle();
        r.cmd(Command::Keys(KeysCommand::LearnKnob {
            target: knob(track),
        }));
        r.go(Input::KnobLearned { channel: 0, cc: 21 });
        assert_eq!(r.m.view().song.knob_ties.len(), 1);
    });
    let steps = r.undo_count();
    let table = r.selected().table.expect("a table");
    let no_ask = |r: &mut Rig, input: Input, what: &str| {
        let effects = r.go(input);
        assert_eq!(asked(&effects), [], "{what}");
        assert!(is_frozen_notice(&r.m), "{what}: {:?}", status(&r.m));
        r.go(Input::Tick);
    };
    for commit in [false, true] {
        let set = EffectsCommand::SetPluginParam {
            slot,
            table,
            param: LEVEL,
            value: 0.8,
            commit,
        };
        no_ask(&mut r, Input::Command(Command::Effects(set)), "the panel");
    }
    let typed = EffectsCommand::TypeParam {
        param: meloet_protocol::ParamRef::Plugin {
            slot,
            table,
            param: LEVEL,
        },
        text: "80".into(),
    };
    no_ask(&mut r, Input::Command(Command::Effects(typed)), "typed");
    let turned = Input::KeyboardKnob {
        channel: 0,
        cc: 21,
        value: 100,
    };
    no_ask(&mut r, turned, "the knob");
    let open = PluginsCommand::OpenPluginWindow { slot: Some(slot) };
    no_ask(&mut r, Input::Command(Command::Plugins(open)), "the window");
    r.pass(1_000_000);
    r.settle();
    assert_eq!(r.host.plugins[&surge], FRESH);
    assert_eq!((r.undo_count(), r.host.states_put), (steps, 0));
    assert!(r.windows().is_empty());
}
