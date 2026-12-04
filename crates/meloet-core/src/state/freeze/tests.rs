use std::path::PathBuf;

use meloet_model::NewAudio;
use meloet_protocol::{
    ArrangeCommand, AudioCommand, Command, ExportFailure, FreezeBlocked, FreezeState, MixerCommand,
    PluginState, PluginsCommand, RecordFormat, ShelfCommand, ShelfMode, SongCommand, StandInWhy,
    StatusMessage, StepName, StripRef, TimelineCommand, TrackRef, TrackView, TracksCommand,
    TransportCommand,
};

use super::*;
use crate::audiofiles::keeper::{AudioNews, SourceState};
use crate::catalog::tests::SURGE_VST3;
use crate::exporting::{ExportAsk, ExportNews};
use crate::feed::EngineOp;
use crate::play::freeze::UNLOAD_AFTER_US;
use crate::play::tests::ready;
use crate::state::added_tests::{loads, plugin, rigged};
use crate::state::{BounceAsk, Input, is_bake_job};

const BAR: u64 = 7_680;
const SECOND: u64 = 1_000_000;

fn cmd(m: &mut Model, command: impl Into<Command>) -> Vec<Effect> {
    m.handle(Input::Command(command.into()))
}

/// A model with a stream open at 48 kHz and a clip on track 1 「ピアノ」, bars 1 to 4.
fn model() -> Model {
    let mut m = ready();
    cmd(
        &mut m,
        Command::Transport(TransportCommand::SetCountIn { bars: 0 }),
    );
    cmd(
        &mut m,
        Command::Timeline(TimelineCommand::SetTempo { bpm: 120.0 }),
    );
    cmd(
        &mut m,
        Command::Arrange(ArrangeCommand::CreateClip { track: 1, tick: 0 }),
    );
    m
}

fn tracks(m: &Model) -> Vec<TrackView> {
    m.view().song.tracks
}

fn state_of(m: &Model, at: usize) -> FreezeState {
    tracks(m)[at].freeze.expect("a keys track").state
}

fn steps(m: &Model) -> u32 {
    m.view().history.current
}

fn newest(m: &Model) -> StepName {
    m.history_rows(steps(m), steps(m))[0].name.clone()
}

fn status(m: &Model) -> Option<StatusMessage> {
    m.view().status.message
}

fn asked(effects: &[Effect]) -> Option<&BounceAsk> {
    effects.iter().find_map(|e| match e {
        Effect::Bounce(ask) => Some(ask),
        _ => None,
    })
}

fn ops(effects: &[Effect]) -> Vec<EngineOp> {
    (effects.iter())
        .filter_map(|e| match e {
            Effect::Engine(op) => Some(op.clone()),
            _ => None,
        })
        .collect()
}

/// The ops about baked sounds, as (what, seat).
fn told(effects: &[Effect]) -> Vec<(&'static str, usize)> {
    (ops(effects).iter())
        .filter_map(|op| match op {
            EngineOp::Frozen { seat, on: true } => Some(("on", *seat)),
            EngineOp::Frozen { seat, on: false } => Some(("off", *seat)),
            EngineOp::Clips { seat, clips } if clips.is_empty() => Some(("no clips", *seat)),
            EngineOp::Clips { seat, .. } => Some(("clips", *seat)),
            EngineOp::AudioSources { .. } => Some(("sources", 0)),
            _ => None,
        })
        .collect()
}

fn temp(job: u64) -> PathBuf {
    PathBuf::from(format!("/state/work/音/.bounce-1-{job}.wav"))
}

fn audio(file: &str, uid: u8) -> NewAudio {
    NewAudio {
        uid: [uid; 16],
        file: file.to_owned(),
        frames: 10 * 48_000,
        sample_rate: 48_000,
        channels: 2,
        bits: Some(32),
    }
}

/// The job writes its file, and the file is taken in as `audio`.
fn made(m: &mut Model, job: u64, audio: NewAudio) -> Vec<Effect> {
    let effects = m.handle(Input::Export(ExportNews::Finished {
        job,
        files: vec![temp(job)],
        wave: Vec::new(),
    }));
    let taking = effects.iter().any(|e| match e {
        Effect::TakeBounced {
            ticket, temp: t, ..
        } => (*ticket, t) == (job, &temp(job)),
        _ => false,
    });
    assert!(taking, "the file is to be taken in: {effects:?}");
    m.handle(Input::Audio(AudioNews::Adopted {
        ticket: job,
        audio: Some(audio),
    }))
}

/// 「フリーズ」 of track 1, with its baked sound made.
fn frozen() -> (Model, Vec<Effect>) {
    let mut m = model();
    let effects = cmd(
        &mut m,
        Command::Tracks(TracksCommand::SetFrozen { track: 1, on: true }),
    );
    let job = asked(&effects).expect("a baked sound is asked for").job.id;
    let effects = made(&mut m, job, audio("ピアノ（フリーズ） 4.wav", 9));
    (m, effects)
}

fn tick(m: &mut Model, t_us: u64) -> Vec<Effect> {
    m.set_now(t_us, None);
    m.handle(Input::Tick)
}

#[test]
fn freezing_is_one_step_and_the_baked_sound_takes_over_when_it_is_made() {
    let mut m = model();
    let before = steps(&m);
    let effects = cmd(
        &mut m,
        Command::Tracks(TracksCommand::SetFrozen { track: 1, on: true }),
    );
    assert_eq!(steps(&m), before + 1);
    assert_eq!(newest(&m), StepName::Freeze);
    // Until its baked sound is there, the track sounds as it did.
    assert_eq!(state_of(&m, 0), FreezeState::Preparing);
    assert_eq!(told(&effects), []);

    let ask = asked(&effects).expect("a baked sound is asked for");
    assert!(is_bake_job(ask.job.id));
    assert_eq!(ask.bits, RecordFormat::Bits32);
    assert_eq!((ask.job.span.start(), ask.job.span.end()), (0, 4 * BAR));
    // The track alone, at the song's tempo, with nothing of the strip.
    let song = m.play().song().doc.clone();
    assert_eq!(*ask.job.doc, sound_doc(&song, TrackId(1)).unwrap());
    assert_eq!(ask.job.doc.timeline, song.timeline);
    let job = ask.job.id;

    m.handle(Input::Export(ExportNews::Counted {
        job,
        percent: 40,
        peak_db: None,
        over: 0,
        length_s: 8,
        remaining_s: None,
        lufs: None,
        true_peak_db: None,
        done: false,
    }));
    assert_eq!(tracks(&m)[0].freeze.unwrap().percent, Some(40));
    // No 「音にしています…」: that is the bounce's.
    assert_eq!(m.view().audio_work.bounce, None);

    let effects = made(&mut m, job, audio("ピアノ（フリーズ） 4.wav", 9));
    assert_eq!(
        told(&effects),
        [("sources", 0), ("off", 0), ("clips", 0), ("on", 0)]
    );
    assert_eq!(state_of(&m, 0), FreezeState::Frozen);
    assert_eq!(tracks(&m)[0].freeze.unwrap().percent, None);
    // Not a step of its own, and the song's audio table is as it was.
    assert_eq!(steps(&m), before + 1);
    assert!(m.play().song().doc.audio.is_empty());
    let baked = m.play().baked(TrackId(1)).unwrap();
    assert_eq!((baked.start, baked.source.frames), (0, 480_000));
}

#[test]
fn undo_thaws_and_redo_freezes_again_with_the_baked_sound_it_has() {
    let (mut m, _) = frozen();
    let effects = cmd(&mut m, Command::Song(SongCommand::Undo));
    assert_eq!(told(&effects), [("no clips", 0), ("off", 0)]);
    assert_eq!(state_of(&m, 0), FreezeState::Off);
    assert!(asked(&effects).is_none());

    let effects = cmd(&mut m, Command::Song(SongCommand::Redo));
    assert_eq!(told(&effects), [("clips", 0), ("on", 0)]);
    assert_eq!(state_of(&m, 0), FreezeState::Frozen);
    assert!(asked(&effects).is_none(), "the baked sound is still fresh");

    let before = steps(&m);
    let effects = cmd(
        &mut m,
        Command::Tracks(TracksCommand::SetFrozen {
            track: 1,
            on: false,
        }),
    );
    assert_eq!((steps(&m), newest(&m)), (before + 1, StepName::Unfreeze));
    assert_eq!(told(&effects), [("no clips", 0), ("off", 0)]);
}

#[test]
fn what_would_change_the_sound_of_a_frozen_track_is_refused_and_the_strip_stays_live() {
    let (mut m, _) = frozen();
    let before = steps(&m);
    let track = TrackRef {
        number: 1,
        name: "ピアノ".to_owned(),
    };
    cmd(
        &mut m,
        Command::Arrange(ArrangeCommand::CreateClip {
            track: 1,
            tick: 8 * BAR,
        }),
    );
    assert_eq!(steps(&m), before, "nothing changed");
    assert_eq!(status(&m), Some(StatusMessage::FrozenTrack { track }));
    assert_eq!(tracks(&m)[0].clips.len(), 1);

    // The fader, the name and the mute are not in the baked sound.
    let strip = StripRef::Track { id: 1 };
    cmd(
        &mut m,
        Command::Mixer(MixerCommand::SetGain {
            strip,
            db: Some(-6.0),
            commit: true,
        }),
    );
    cmd(
        &mut m,
        Command::Tracks(TracksCommand::RenameTrack {
            track: 1,
            name: "ベース".to_owned(),
        }),
    );
    assert_eq!(steps(&m), before + 2);
    assert_eq!(state_of(&m, 0), FreezeState::Frozen);
    assert_eq!(status(&m), None);
}

#[test]
fn another_tempo_makes_the_baked_sound_stale_and_a_new_one_is_made_by_itself() {
    let (mut m, _) = frozen();
    let effects = cmd(
        &mut m,
        Command::Timeline(TimelineCommand::SetTempo { bpm: 90.0 }),
    );
    // The track is heard through its instrument until the new one is there.
    assert_eq!(told(&effects), [("no clips", 0), ("off", 0)]);
    assert_eq!(state_of(&m, 0), FreezeState::Preparing);
    let job = asked(&effects).expect("a new baked sound").job.id;
    let effects = made(&mut m, job, audio("ピアノ（フリーズ） 5.wav", 10));
    assert_eq!(told(&effects), [("sources", 0), ("clips", 0), ("on", 0)]);
    assert_eq!(state_of(&m, 0), FreezeState::Frozen);
    // The file of the one before is taken out of the work place.
    let gone: Vec<String> = (effects.iter())
        .flat_map(|e| match e {
            Effect::DropVocalFiles(names) => names.clone(),
            _ => Vec::new(),
        })
        .collect();
    assert_eq!(gone, ["ピアノ（フリーズ） 4.wav"]);

    // Back at the old tempo the old sound would be right, but it is gone: made again.
    let effects = cmd(&mut m, Command::Song(SongCommand::Undo));
    assert_eq!(state_of(&m, 0), FreezeState::Preparing);
    assert!(asked(&effects).is_some());
}

#[test]
fn a_track_that_cannot_be_frozen_says_why() {
    let mut m = ready();
    assert_eq!(
        tracks(&m)[0].freeze.unwrap().blocked,
        Some(FreezeBlocked::Nothing)
    );
    let before = steps(&m);
    let effects = cmd(
        &mut m,
        Command::Tracks(TracksCommand::SetFrozen { track: 1, on: true }),
    );
    assert!(asked(&effects).is_none());
    assert_eq!(steps(&m), before);
    assert_eq!(
        status(&m),
        Some(StatusMessage::FreezeBlocked {
            why: FreezeBlocked::Nothing
        })
    );
    cmd(&mut m, Command::Tracks(TracksCommand::AddVocalTrack));
    let vocal = tracks(&m)[1].id;
    assert_eq!(tracks(&m)[1].freeze, None);
    cmd(
        &mut m,
        Command::Tracks(TracksCommand::SetFrozen {
            track: vocal,
            on: true,
        }),
    );
    assert_eq!(steps(&m), before + 1, "only the new track");
}

#[test]
fn a_baked_sound_that_cannot_be_made_is_said_once_and_the_track_stays_live() {
    let mut m = model();
    let effects = cmd(
        &mut m,
        Command::Tracks(TracksCommand::SetFrozen { track: 1, on: true }),
    );
    let job = asked(&effects).unwrap().job.id;
    let effects = m.handle(Input::Export(ExportNews::Failed {
        job,
        reason: ExportFailure::CannotWrite,
    }));
    let track = TrackRef {
        number: 1,
        name: "ピアノ".to_owned(),
    };
    assert_eq!(status(&m), Some(StatusMessage::FreezeFailed { track }));
    assert_eq!(state_of(&m, 0), FreezeState::Preparing);
    assert!(asked(&effects).is_none());
    assert!(asked(&tick(&mut m, 60 * SECOND)).is_none(), "not again");
    // Thawed and frozen again it is the same track: still not tried. Another tempo is
    // another sound to make.
    let effects = cmd(
        &mut m,
        Command::Timeline(TimelineCommand::SetTempo { bpm: 100.0 }),
    );
    assert!(asked(&effects).is_some());
}

#[test]
fn what_a_person_asks_of_the_second_engine_comes_before_a_baked_sound() {
    let mut m = model();
    let effects = cmd(
        &mut m,
        Command::Tracks(TracksCommand::SetFrozen { track: 1, on: true }),
    );
    let bake = asked(&effects).unwrap().job.id;
    let effects = cmd(
        &mut m,
        Command::Audio(AudioCommand::BounceTrack { track: 1 }),
    );
    let dropped = effects
        .iter()
        .any(|e| matches!(e, Effect::Export(ExportAsk::Drop { job }) if *job == bake));
    assert!(dropped, "{effects:?}");
    let bounce = asked(&effects).expect("the bounce starts").job.id;
    assert!(!is_bake_job(bounce));
    assert_eq!(status(&m), None);
    // What the job that was let go of still wrote is not used.
    let effects = m.handle(Input::Export(ExportNews::Finished {
        job: bake,
        files: vec![temp(bake)],
        wave: Vec::new(),
    }));
    assert!(m.play().baked(TrackId(1)).is_none());
    assert!(asked(&effects).is_none(), "the bounce still runs");
    // Once the bounce is over, the baked sound is asked for again.
    let effects = cmd(&mut m, Command::Audio(AudioCommand::CancelBounce));
    assert!(asked(&effects).is_some_and(|ask| is_bake_job(ask.job.id)));
}

#[test]
fn a_frozen_track_whose_baked_file_is_not_found_is_thawed_and_that_is_said() {
    let (mut m, _) = frozen();
    let before = steps(&m);
    let serial = m.view().song.serial;
    let effects = m.handle(Input::Audio(AudioNews::States {
        serial,
        states: vec![([9; 16], SourceState::Missing)],
    }));
    assert_eq!(status(&m), Some(StatusMessage::FrozenLost { count: 1 }));
    assert_eq!(state_of(&m, 0), FreezeState::Off);
    assert_eq!((steps(&m), newest(&m)), (before + 1, StepName::Unfreeze));
    assert!(m.play().baked(TrackId(1)).is_none());
    assert_eq!(
        told(&effects),
        [("sources", 0), ("no clips", 0), ("off", 0)]
    );
}

/// The id of the second track: the one with the plugin.
fn second(m: &Model) -> u32 {
    tracks(m)[1].id
}

/// A model with the plugin 「Surge XT」 as track 2, loaded, with a clip in bars 1 to 4.
/// Returns the ticket of the plugin.
fn with_plugin() -> (Model, u64) {
    let mut m = rigged();
    cmd(
        &mut m,
        Command::Transport(TransportCommand::SetCountIn { bars: 0 }),
    );
    cmd(
        &mut m,
        Command::Shelf(ShelfCommand::OpenShelf {
            mode: ShelfMode::NewTrack,
        }),
    );
    let select = Command::Shelf(ShelfCommand::ShelfSelectSound {
        sound: Some(plugin(SURGE_VST3)),
    });
    let ticket = loads(&cmd(&mut m, select))[0].0;
    m.handle(Input::PluginLoaded { ticket });
    cmd(&mut m, Command::Shelf(ShelfCommand::ShelfConfirm));
    let track = tracks(&m)[1].id;
    cmd(
        &mut m,
        Command::Arrange(ArrangeCommand::CreateClip { track, tick: 0 }),
    );
    assert_eq!(tracks(&m)[1].stand_in, None);
    (m, ticket)
}

fn plugin_state(m: &Model, at: usize) -> Option<PluginState> {
    match &tracks(m)[at].sound {
        meloet_protocol::SoundView::Plugin(p) => Some(p.state),
        _ => None,
    }
}

#[test]
fn a_track_with_plugins_left_alone_is_baked_while_the_song_stands_still() {
    let (mut m, _) = with_plugin();
    cmd(
        &mut m,
        Command::Tracks(TracksCommand::SelectTrack {
            track: 1,
            from_arm: false,
        }),
    );
    // Changed now: left alone from here on.
    let start = 100 * SECOND;
    m.set_now(start, None);
    let track = second(&m);
    cmd(
        &mut m,
        Command::Arrange(ArrangeCommand::CreateClip {
            track,
            tick: 16 * BAR,
        }),
    );
    assert!(asked(&tick(&mut m, start + SECOND)).is_none());
    assert!(asked(&tick(&mut m, start + IDLE_US - 1)).is_none());
    let effects = tick(&mut m, start + IDLE_US);
    let ask = asked(&effects).expect("baked by itself");
    assert!(is_bake_job(ask.job.id));
    assert_eq!(ask.job.doc.tracks[0].id.0, second(&m));
    // Nothing is shown of it, and the song is not another one.
    assert_eq!(state_of(&m, 1), FreezeState::Off);
    assert_eq!(tracks(&m)[1].freeze.unwrap().percent, None);
    let changes = steps(&m);
    let effects = made(&mut m, ask.job.id, audio("Surge XT（フリーズ） 9.wav", 5));
    // Kept for when it is needed: the engine is told of no baked sound yet.
    assert_eq!(told(&effects), [("sources", 0)]);
    assert_eq!(steps(&m), changes);
    assert!(asked(&tick(&mut m, start + 3 * IDLE_US)).is_none(), "fresh");

    // Touched: it waits again until the track is left alone.
    let track = second(&m);
    cmd(
        &mut m,
        Command::Arrange(ArrangeCommand::CreateClip {
            track,
            tick: 8 * BAR,
        }),
    );
    let touched = start + 3 * IDLE_US;
    assert!(asked(&tick(&mut m, touched + IDLE_US - 1)).is_none());
    assert!(asked(&tick(&mut m, touched + IDLE_US)).is_some());
}

/// [`with_plugin`], with the baked sound of track 2 made and track 1 selected.
fn with_baked_plugin() -> (Model, u64) {
    let (mut m, ticket) = with_plugin();
    cmd(
        &mut m,
        Command::Tracks(TracksCommand::SelectTrack {
            track: 1,
            from_arm: false,
        }),
    );
    let effects = tick(&mut m, 100 * SECOND);
    let job = asked(&effects).expect("baked by itself").job.id;
    made(&mut m, job, audio("Surge XT（フリーズ） 9.wav", 5));
    (m, ticket)
}

#[test]
fn the_baked_sound_stands_in_while_the_plugin_is_stopped_and_until_it_is_loaded_again() {
    let (mut m, ticket) = with_baked_plugin();
    let before = (steps(&m), m.play().song().doc.clone());
    let effects = m.handle(Input::PluginStopped { ticket });
    assert_eq!(told(&effects), [("off", 1), ("clips", 1), ("on", 1)]);
    assert_eq!(state_of(&m, 1), FreezeState::StandIn);
    assert_eq!(
        tracks(&m)[1].freeze.unwrap().stand_in,
        Some(StandInWhy::PluginDown)
    );
    // Listening only: no step, and the song is the same.
    assert_eq!((steps(&m), m.play().song().doc.clone()), before);
    assert!(!m.play().song().doc.is_frozen(TrackId(second(&m))));
    // Its plugin is not let go of, however long it stands in.
    tick(&mut m, 500 * SECOND);
    assert_eq!(plugin_state(&m, 1), Some(PluginState::Stopped));

    // 「もう一度読みこむ」: loading, the baked sound still stands in; loaded, the plugin sounds.
    let slot = meloet_protocol::PluginSlotRef::Instrument { track: second(&m) };
    let effects = cmd(
        &mut m,
        Command::Plugins(PluginsCommand::ReloadPlugin { slot }),
    );
    assert_eq!(told(&effects), []);
    let again = match effects.iter().find_map(|e| match e {
        Effect::ReloadPlugin { ticket, .. } | Effect::LoadPlugin { ticket, .. } => Some(*ticket),
        _ => None,
    }) {
        Some(ticket) => ticket,
        None => panic!("the plugin is loaded again: {effects:?}"),
    };
    assert_eq!(state_of(&m, 1), FreezeState::StandIn);
    let effects = m.handle(Input::PluginLoaded { ticket: again });
    assert_eq!(told(&effects), [("no clips", 1), ("off", 1)]);
    assert_eq!(state_of(&m, 1), FreezeState::Off);
}

#[test]
fn when_the_sound_breaks_up_the_baked_sounds_stand_in_until_their_tracks_are_touched() {
    let (mut m, _) = with_baked_plugin();
    let before = (steps(&m), m.play().song().doc.clone());
    // Xruns while the song stands still are not the song's.
    let now = 200 * SECOND;
    m.set_now(now, None);
    let effects = m.handle(Input::AudioXruns { count: 5 });
    assert_eq!(told(&effects), []);

    cmd(&mut m, Command::Transport(TransportCommand::PlayStop));
    // Two in ten seconds are not enough; a third one long after is not either.
    m.set_now(now + SECOND, None);
    m.handle(Input::AudioXruns { count: 7 });
    m.set_now(now + 20 * SECOND, None);
    let effects = m.handle(Input::AudioXruns { count: 8 });
    assert_eq!(told(&effects), []);
    assert_eq!(state_of(&m, 1), FreezeState::Off);

    m.set_now(now + 21 * SECOND, None);
    m.handle(Input::AudioXruns { count: 9 });
    m.set_now(now + 22 * SECOND, None);
    let effects = m.handle(Input::AudioXruns { count: 10 });
    assert_eq!(told(&effects), [("off", 1), ("clips", 1), ("on", 1)]);
    assert_eq!(state_of(&m, 1), FreezeState::StandIn);
    assert_eq!(
        tracks(&m)[1].freeze.unwrap().stand_in,
        Some(StandInWhy::Overload)
    );
    assert_eq!(
        status(&m),
        Some(StatusMessage::StoodIn {
            count: 1,
            why: StandInWhy::Overload
        })
    );
    // The song did not change, and the plugin stays loaded.
    assert_eq!((steps(&m), m.play().song().doc.clone()), before);
    tick(&mut m, now + 100 * SECOND);
    assert_eq!(plugin_state(&m, 1), Some(PluginState::Ready));

    // Touched (the keys go to it): its plugin sounds again, also when another track is
    // selected afterwards.
    let track = second(&m);
    let effects = cmd(
        &mut m,
        Command::Tracks(TracksCommand::SelectTrack {
            track,
            from_arm: false,
        }),
    );
    assert_eq!(told(&effects), [("no clips", 1), ("off", 1)]);
    assert_eq!(state_of(&m, 1), FreezeState::Off);
    let effects = cmd(
        &mut m,
        Command::Tracks(TracksCommand::SelectTrack {
            track: 1,
            from_arm: false,
        }),
    );
    assert_eq!(told(&effects), []);
}

#[test]
fn the_snowflake_of_a_track_that_stands_in_brings_its_plugins_back_for_good() {
    let (mut m, _) = with_baked_plugin();
    cmd(&mut m, Command::Transport(TransportCommand::PlayStop));
    for n in 0..3 {
        m.set_now(300 * SECOND + n, None);
        m.handle(Input::AudioXruns { count: n + 1 });
    }
    assert_eq!(state_of(&m, 1), FreezeState::StandIn);
    let track = second(&m);
    let effects = cmd(&mut m, Command::Tracks(TracksCommand::EndStandIn { track }));
    assert_eq!(told(&effects), [("no clips", 1), ("off", 1)]);
    for n in 0..3 {
        m.set_now(400 * SECOND + n, None);
        m.handle(Input::AudioXruns { count: n + 10 });
    }
    assert_eq!(state_of(&m, 1), FreezeState::Off, "kept live");
}

#[test]
fn the_plugins_of_a_frozen_track_are_let_go_of_once_it_sounds_baked_and_come_back_as_they_were() {
    use crate::state::{PluginAsk, PluginSaid, StateAsk};
    let (mut m, ticket) = with_plugin();
    let now = 50 * SECOND;
    m.set_now(now, None);
    let track = second(&m);
    // A person is in the plugin's window, which started from another state.
    let slot = Some(meloet_protocol::PluginSlotRef::Instrument { track });
    let open = meloet_protocol::PluginsCommand::OpenPluginWindow { slot };
    cmd(&mut m, Command::Plugins(open));
    let opened = PluginSaid::WindowOpened {
        width: 912,
        height: 569,
        larger_than_screen: false,
    };
    m.handle(Input::PluginSaid {
        ticket,
        said: opened,
    });
    let said = PluginSaid::WindowEntered;
    let effects = m.handle(Input::PluginSaid { ticket, said });
    let entered = effects.iter().find_map(|e| match e {
        Effect::AskPlugin {
            ask: PluginAsk::State(ask @ StateAsk::Entered(_)),
            ..
        } => Some(*ask),
        _ => None,
    });
    let said = PluginSaid::State {
        ask: entered.expect("the visit asks for the state it starts from"),
        state: Some(std::sync::Arc::from(&b"as it started"[..])),
    };
    m.handle(Input::PluginSaid { ticket, said });
    let before = steps(&m);
    let effects = cmd(
        &mut m,
        Command::Tracks(TracksCommand::SetFrozen { track, on: true }),
    );
    // The plugin is asked what it is set to: the step waits for the answer.
    let asked_state = effects.iter().any(|e| {
        matches!(e, Effect::AskPlugin { ticket: t, ask: crate::state::PluginAsk::State(_) } if *t == ticket)
    });
    assert!(asked_state, "{effects:?}");
    assert!(!m.play().song().doc.is_frozen(TrackId(second(&m))));
    let state: std::sync::Arc<[u8]> = std::sync::Arc::from(&b"as it sounds now"[..]);
    let ask = effects.iter().find_map(|e| match e {
        Effect::AskPlugin {
            ask: PluginAsk::State(ask @ StateAsk::Copy(_)),
            ..
        } => Some(*ask),
        _ => None,
    });
    let effects = m.handle(Input::PluginSaid {
        ticket,
        said: crate::state::PluginSaid::State {
            ask: ask.unwrap(),
            state: Some(state.clone()),
        },
    });
    // What the visit changed is a step of its own before the freeze, as at the end of the
    // visit; nothing is put back into the plugin.
    assert_eq!(newest(&m), StepName::Freeze);
    assert_eq!(steps(&m), before + 2);
    let doc = m.play().song().doc.clone();
    let place = meloet_model::PluginPlace::Instrument(TrackId(track));
    assert_eq!(doc.plugin(place).unwrap().state, state);
    assert!(
        !effects
            .iter()
            .any(|e| matches!(e, Effect::SetPluginState { .. } | Effect::LoadPlugin { .. }))
    );
    let job = asked(&effects).expect("a baked sound").job.id;
    // Rendered with the states of the song: the job's song has the state.
    let alone = &asked(&effects).unwrap().job.doc;
    assert_eq!(alone.plugin(place).unwrap().state, state);

    let effects = made(&mut m, job, audio("Surge XT（フリーズ） 9.wav", 5));
    assert_eq!(
        told(&effects),
        [("sources", 0), ("off", 1), ("clips", 1), ("on", 1)]
    );
    assert_eq!(plugin_state(&m, 1), Some(PluginState::Ready), "not yet");
    assert_eq!(m.plugin_tickets().len(), 1);
    // A second later the engine has gone over: the plugin is let go of.
    let effects = tick(&mut m, now + UNLOAD_AFTER_US);
    let silent = ops(&effects).iter().any(|op| {
        matches!(op, EngineOp::Instrument { seat: 1, instrument } if matches!(instrument, meloet_model::InstrumentRef::Plugin(_)))
    });
    assert!(silent, "{effects:?}");
    assert!(m.plugin_tickets().is_empty());
    assert_eq!(state_of(&m, 1), FreezeState::Frozen);
    // The AI link is told why the plugin is not there, and that nothing of it is set.
    {
        use crate::ai::{AiAnswer, AiAsk, AiFrozen, AiRefusal};
        let frozen = AiFrozen {
            track: 2,
            name: tracks(&m)[1].name.clone(),
        };
        let mut ask = |ask: AiAsk| {
            let effects = m.handle(Input::Ai(ask));
            assert!(
                effects
                    .iter()
                    .all(|e| !matches!(e, Effect::AskPlugin { .. }))
            );
            m.take_ai_answer()
        };
        let not_loaded = Some(AiAnswer::Refused(AiRefusal::PluginFrozen(frozen.clone())));
        assert_eq!(ask(AiAsk::PluginParams { place }), not_loaded);
        assert_eq!(ask(AiAsk::PluginState { place }), not_loaded);
        let refused = Some(AiAnswer::Refused(AiRefusal::Frozen(frozen)));
        let values = vec![(0, 0.9)];
        assert_eq!(ask(AiAsk::SetPluginParams { place, values }), refused);
        let state = std::sync::Arc::from(&b"another"[..]);
        assert_eq!(ask(AiAsk::SetPluginState { place, state }), refused);
    }
    assert!(
        loads(&tick(&mut m, now + 10 * SECOND)).is_empty(),
        "stays so"
    );

    // Thawed: loaded with the state it had; the baked sound is heard until it is there.
    let effects = cmd(&mut m, Command::Song(SongCommand::Undo));
    let loading = loads(&effects);
    assert_eq!(loading.len(), 1, "{effects:?}");
    assert_eq!(loading[0].2, crate::play::PlugState::Bytes(state));
    assert_eq!(told(&effects), []);
    assert_eq!(state_of(&m, 1), FreezeState::StandIn);
    let effects = m.handle(Input::PluginLoaded {
        ticket: loading[0].0,
    });
    assert_eq!(told(&effects), [("no clips", 1), ("off", 1)]);
    assert_eq!(state_of(&m, 1), FreezeState::Off);
}

#[test]
fn a_song_opened_with_a_frozen_track_does_not_load_its_plugins() {
    let (mut m, _) = with_plugin();
    let track = second(&m);
    let effects = cmd(
        &mut m,
        Command::Tracks(TracksCommand::SetFrozen { track, on: true }),
    );
    let ask = effects.iter().find_map(|e| match e {
        Effect::AskPlugin {
            ticket,
            ask: crate::state::PluginAsk::State(ask),
        } => Some((*ticket, *ask)),
        _ => None,
    });
    let (ticket, ask) = ask.unwrap();
    let effects = m.handle(Input::PluginSaid {
        ticket,
        said: crate::state::PluginSaid::State { ask, state: None },
    });
    let job = asked(&effects).unwrap().job.id;
    made(&mut m, job, audio("Surge XT（フリーズ） 9.wav", 5));
    let song = m.play().song().clone();

    let mut other = rigged();
    let effects = crate::play::tests::open_song(&mut other, song);
    assert!(loads(&effects).is_empty(), "{effects:?}");
    assert!(told(&effects).ends_with(&[("off", 1), ("clips", 1), ("on", 1)]));
    assert_eq!(state_of(&other, 1), FreezeState::Frozen);
    assert!(loads(&tick(&mut other, 900 * SECOND)).is_empty());
}

/// What the AI link is told when track 1 「ピアノ」 refuses a step.
fn piano_frozen() -> Option<crate::ai::AiAnswer> {
    use crate::ai::{AiAnswer, AiFrozen, AiRefusal};
    Some(AiAnswer::Refused(AiRefusal::Frozen(AiFrozen {
        track: 1,
        name: "ピアノ".to_owned(),
    })))
}

#[test]
fn a_rule_that_would_change_the_sound_of_a_frozen_track_makes_no_step_and_says_so() {
    use crate::ai::{AiAsk, AiInstrument};

    let (mut m, _) = frozen();
    let before = steps(&m);
    let note = meloet_model::Note {
        start: 0,
        length: 480,
        key: 60,
        velocity: 90,
        from: None,
        made: meloet_model::Made::New,
    };
    m.handle(Input::Ai(crate::ai::rule::testing::write_track(
        1,
        vec![note],
    )));
    assert_eq!(m.take_ai_answer(), piano_frozen());
    m.handle(Input::Ai(AiAsk::SetInstrument {
        track: 1,
        instrument: AiInstrument::Builtin(meloet_model::BuiltinInstrument::SynthBass),
    }));
    assert_eq!(m.take_ai_answer(), piano_frozen());
    assert_eq!(steps(&m), before);
    let track = TrackRef {
        number: 1,
        name: "ピアノ".to_owned(),
    };
    assert_eq!(status(&m), Some(StatusMessage::FrozenTrack { track }));
}

#[test]
fn a_screen_intent_of_the_ai_link_that_a_frozen_track_refuses_says_the_track_is_frozen() {
    use crate::ai::AiAsk;
    use meloet_protocol::{ChordName, ChordQuality, NoteAt, NotesCommand};

    let mut m = model();
    let take = m.view().piano_roll.take;
    let notes = [60u8, 64, 67]
        .into_iter()
        .flat_map(|key| {
            [0, BAR].map(|start| NoteAt {
                start,
                length: BAR,
                key,
                velocity: 100,
            })
        })
        .collect();
    cmd(
        &mut m,
        Command::Notes(NotesCommand::AddNotesAt { take, notes }),
    );
    let chord = ChordName {
        root: 0,
        quality: ChordQuality::Major,
    };
    for tick in [0, BAR] {
        cmd(
            &mut m,
            Command::Timeline(TimelineCommand::AddChord { tick, chord }),
        );
    }
    cmd(
        &mut m,
        Command::Timeline(TimelineCommand::SetFollowChords { track: 1, on: true }),
    );
    let effects = cmd(
        &mut m,
        Command::Tracks(TracksCommand::SetFrozen { track: 1, on: true }),
    );
    let job = asked(&effects).expect("a baked sound is asked for").job.id;
    made(&mut m, job, audio("ピアノ（フリーズ） 4.wav", 9));
    let before = (steps(&m), m.play().song().doc.clone());

    let chords = m.view().timeline.chords.chords;
    let second = chords.iter().find(|c| c.tick == BAR).unwrap().id;
    let chord = ChordName {
        root: 5,
        quality: ChordQuality::Major,
    };
    m.handle(Input::Ai(AiAsk::Screen(Command::Timeline(
        TimelineCommand::SetChord { id: second, chord },
    ))));
    assert_eq!(m.take_ai_answer(), piano_frozen());
    let clip = tracks(&m)[0].clips[0].id;
    m.handle(Input::Ai(AiAsk::Screen(Command::Arrange(
        ArrangeCommand::SplitClipAt { clip, tick: BAR },
    ))));
    assert_eq!(m.take_ai_answer(), piano_frozen());
    assert_eq!((steps(&m), m.play().song().doc.clone()), before);
    assert!(matches!(
        status(&m),
        Some(StatusMessage::FrozenTrack { .. })
    ));
}

#[test]
fn the_parameters_of_a_frozen_track_s_effect_are_not_set_for_the_ai_link() {
    use crate::ai::{AiAnswer, AiAsk, AiEffect};
    use meloet_model::effects::EffectKind;
    use meloet_model::{StripId, TrackId};

    let mut m = model();
    let strip = StripId::Track(TrackId(1));
    m.handle(Input::Ai(AiAsk::PutEffect {
        strip,
        slot: 0,
        effect: AiEffect::Builtin(EffectKind::Compressor),
        replace: false,
    }));
    assert!(matches!(m.take_ai_answer(), Some(AiAnswer::Done(_))));
    let effects = cmd(
        &mut m,
        Command::Tracks(TracksCommand::SetFrozen { track: 1, on: true }),
    );
    let job = asked(&effects).expect("a baked sound is asked for").job.id;
    made(&mut m, job, audio("ピアノ（フリーズ） 4.wav", 9));
    let before = (steps(&m), m.play().song().doc.clone());

    let spec = EffectKind::Compressor.params()[0];
    let other = if spec.default == spec.min {
        spec.max
    } else {
        spec.min
    };
    m.handle(Input::Ai(AiAsk::SetEffectParams {
        strip,
        slot: 0,
        values: vec![(0, other)],
    }));
    assert_eq!(m.take_ai_answer(), piano_frozen());
    assert_eq!((steps(&m), m.play().song().doc.clone()), before);
}

#[test]
fn a_chord_moved_under_a_frozen_follower_is_a_step_only_when_none_of_its_notes_would_move() {
    use meloet_protocol::{ChordName, ChordQuality, NoteAt, NotesCommand};

    let mut m = model();
    let take = m.view().piano_roll.take;
    let notes = [60u8, 64, 67]
        .into_iter()
        .flat_map(|key| {
            [0, BAR].map(|start| NoteAt {
                start,
                length: BAR,
                key,
                velocity: 100,
            })
        })
        .collect();
    cmd(
        &mut m,
        Command::Notes(NotesCommand::AddNotesAt { take, notes }),
    );
    for (tick, root) in [(0, 0), (BAR, 5)] {
        let chord = ChordName {
            root,
            quality: ChordQuality::Major,
        };
        cmd(
            &mut m,
            Command::Timeline(TimelineCommand::AddChord { tick, chord }),
        );
    }
    cmd(
        &mut m,
        Command::Timeline(TimelineCommand::SetFollowChords { track: 1, on: true }),
    );
    let effects = cmd(
        &mut m,
        Command::Tracks(TracksCommand::SetFrozen { track: 1, on: true }),
    );
    let job = asked(&effects).expect("a baked sound is asked for").job.id;
    made(&mut m, job, audio("ピアノ（フリーズ） 4.wav", 9));
    let before = steps(&m);
    let track = m.play().song().doc.tracks[0].clone();
    let chords = m.view().timeline.chords.chords;
    let second = chords.iter().find(|c| c.tick == BAR).unwrap().id;
    let beat = BAR / 4;

    // A beat later: the notes of bar 2 would be under the first chord, and move.
    let later = TimelineCommand::MoveChord {
        id: second,
        tick: BAR + beat,
    };
    cmd(&mut m, Command::Timeline(later));
    assert_eq!(steps(&m), before, "refused");
    assert!(matches!(
        status(&m),
        Some(StatusMessage::FrozenTrack { .. })
    ));
    // A beat earlier: no note starts in that beat, so the track is as it was baked.
    let earlier = TimelineCommand::MoveChord {
        id: second,
        tick: BAR - beat,
    };
    cmd(&mut m, Command::Timeline(earlier));
    assert_eq!(steps(&m), before + 1);
    assert_eq!(newest(&m), StepName::MoveChord);
    let now = &m.play().song().doc.tracks[0];
    assert!(meloet_model::freeze::same_sound_track(&track, now));
    assert_eq!(track.clips, now.clips);
}
