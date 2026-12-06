use meloet_midi::Button;
use meloet_model::Gain;
use meloet_protocol::{
    Command, MixerCommand, SongCommand, SongDialogKind, StripRef, TracksCommand, TransportCommand,
    TransportState,
};

use super::Heard;
use crate::ai::AiAsk;
use crate::play::mix::tests::three_tracks;
use crate::play::tests::{cmd, ready, through_save_window};
use crate::state::{Effect, Input, Model};

const BAR: u64 = 4 * meloet_model::TICKS_PER_QUARTER;

fn press(m: &mut Model, button: Button) -> Vec<Effect> {
    m.handle(Input::KeyboardButton(button))
}

fn fader(m: &mut Model, t_us: u64, value: u8) {
    m.set_now(t_us, None);
    m.handle(Input::KeyboardFader { value });
}

fn tick(m: &mut Model, t_us: u64) {
    m.set_now(t_us, None);
    m.handle(Input::Tick);
}

fn state(m: &Model) -> TransportState {
    m.view().transport.state
}

fn position(m: &Model) -> u64 {
    m.view().transport.position
}

fn selected(m: &Model) -> Option<u32> {
    m.view().song.play_target
}

fn gain_db(m: &Model, track: usize) -> Option<f32> {
    m.view().song.tracks[track].gain_db
}

fn undo_count(m: &Model) -> u32 {
    m.view().song.undo_count
}

/// A button does what its command does, on a model in the same state.
fn same_as_command(setup: fn(&mut Model), button: Button, command: impl Into<Command>) {
    let (a, b) = (&mut ready(), &mut ready());
    setup(a);
    setup(b);
    press(a, button);
    cmd(b, command);
    assert_eq!(a.view(), b.view(), "{button:?}");
}

#[test]
fn transport_buttons_send_the_commands_of_the_keys() {
    same_as_command(
        |_| {},
        Button::Record,
        Command::Transport(TransportCommand::Record),
    );
    same_as_command(
        |_| {},
        Button::Cycle,
        Command::Transport(TransportCommand::ToggleLoop),
    );
    same_as_command(
        |_| {},
        Button::Middle,
        Command::Transport(TransportCommand::ToggleLoop),
    );
    same_as_command(
        |m| {
            cmd(m, Command::Transport(TransportCommand::ToggleLoop));
        },
        Button::Cycle,
        Command::Transport(TransportCommand::ToggleLoop),
    );
    same_as_command(
        |_| {},
        Button::Play,
        Command::Transport(TransportCommand::PlayStop),
    );
}

#[test]
fn play_only_starts_and_stop_only_stops() {
    let m = &mut ready();
    assert!(press(m, Button::Stop).is_empty(), "stopped already");
    press(m, Button::Play);
    assert_eq!(state(m), TransportState::Playing);
    assert!(press(m, Button::Play).is_empty(), "playing goes on");
    assert_eq!(state(m), TransportState::Playing);
    press(m, Button::Stop);
    assert_eq!(state(m), TransportState::Stopped);

    cmd(
        m,
        Command::Transport(TransportCommand::SetCountIn { bars: 0 }),
    );
    press(m, Button::Record);
    assert_eq!(state(m), TransportState::Recording);
    assert!(press(m, Button::Play).is_empty());
    press(m, Button::Stop);
    assert_eq!(state(m), TransportState::Stopped);
}

#[test]
fn left_and_right_go_a_bar_to_the_heads_of_bars() {
    let m = &mut ready();
    press(m, Button::Right);
    assert_eq!(position(m), BAR);
    press(m, Button::FastForward);
    assert_eq!(position(m), 2 * BAR);
    press(m, Button::Left);
    assert_eq!(position(m), BAR);
    cmd(
        m,
        Command::Transport(TransportCommand::Locate { tick: BAR + 100 }),
    );
    press(m, Button::Rewind);
    assert_eq!(position(m), BAR, "inside a bar: to its head");
    cmd(
        m,
        Command::Transport(TransportCommand::Locate { tick: BAR + 100 }),
    );
    press(m, Button::Right);
    assert_eq!(position(m), 2 * BAR);
    press(m, Button::Left);
    press(m, Button::Left);
    assert_eq!(position(m), 0);
    press(m, Button::Left);
    assert_eq!(position(m), 0, "not before the head of the song");
    assert_eq!(undo_count(m), 0);

    // While playing, from where the listener is.
    press(m, Button::Play);
    m.set_now(
        1_000,
        Some(Heard {
            tick: 3.5 * BAR as f64,
            state: TransportState::Playing,
            lap: 0,
        }),
    );
    press(m, Button::Right);
    assert_eq!(position(m), 4 * BAR);
}

#[test]
fn left_pressed_fast_while_playing_goes_back_a_bar_each_time() {
    let m = &mut ready();
    press(m, Button::Play);
    // The listener is in bar 5 (from 1) and still hears it as the line is sent back.
    let hear = |m: &mut Model, t_us: u64, tick: u64| {
        m.set_now(
            t_us,
            Some(Heard {
                tick: tick as f64,
                state: TransportState::Playing,
                lap: 0,
            }),
        );
    };
    hear(m, 1_000_000, 4 * BAR + 500);
    press(m, Button::Left);
    assert_eq!(position(m), 4 * BAR);
    hear(m, 1_050_000, 4 * BAR + 600);
    press(m, Button::Left);
    assert_eq!(position(m), 3 * BAR);
    hear(m, 1_100_000, 4 * BAR + 700);
    press(m, Button::Left);
    assert_eq!(position(m), 2 * BAR);
    // Once the heard line has caught up, it is read again.
    hear(m, 1_500_000, 2 * BAR + 2000);
    press(m, Button::Left);
    assert_eq!(position(m), 2 * BAR);
}

#[test]
fn up_and_down_select_the_next_track_and_stop_at_the_ends() {
    let m = &mut ready();
    three_tracks(m);
    cmd(
        m,
        Command::Tracks(TracksCommand::SelectTrack {
            track: 1,
            from_arm: false,
        }),
    );
    press(m, Button::Down);
    assert_eq!(selected(m), Some(2));
    press(m, Button::Down);
    press(m, Button::Down);
    assert_eq!(selected(m), Some(3));
    press(m, Button::Up);
    press(m, Button::Up);
    press(m, Button::Up);
    assert_eq!(selected(m), Some(1));
    assert_eq!(undo_count(m), 0);
}

#[test]
fn the_fader_moves_the_selected_track_only_after_it_reached_its_level() {
    let m = &mut ready();
    assert_eq!(gain_db(m, 0), Some(0.0));
    // 0 dB is at 80 % of the fader: between 101 and 102.
    for (t, value) in [(0, 10), (10, 60), (20, 100)] {
        fader(m, t, value);
        assert!(m.play().mix_previews().is_empty(), "{value}: not reached");
    }
    fader(m, 30, 103);
    assert_eq!(m.play().mix_previews().len(), 1, "passed 0 dB: heard");
    fader(m, 40, 90);
    assert_eq!(undo_count(m), 0, "heard only while it moves");
    assert_eq!(gain_db(m, 0), Some(0.0));
    assert_eq!(m.wake_at_us(), Some(40 + 500_000));

    tick(m, 40 + 499_999);
    assert_eq!(undo_count(m), 0);
    tick(m, 40 + 500_000);
    assert_eq!(undo_count(m), 1, "one step when it rests");
    let want = Gain::from_position(90.0 / 127.0).db().map(|db| db as f32);
    assert_eq!(gain_db(m, 0), want);
    assert!(m.play().mix_previews().is_empty());
    assert_eq!(m.wake_at_us(), None);

    // It follows on from there, and another rest is another step.
    fader(m, 1_000_000, 80);
    tick(m, 1_500_000);
    assert_eq!(undo_count(m), 2);
    cmd(m, Command::Song(SongCommand::Undo));
    assert_eq!(gain_db(m, 0), want);
}

#[test]
fn a_page_that_comes_up_ends_what_a_drag_without_its_release_left_heard() {
    use crate::feed::EngineOp;
    let m = &mut ready();
    let strip = StripRef::Track { id: 1 };
    cmd(
        m,
        Command::Mixer(MixerCommand::SetGain {
            strip,
            db: Some(-12.0),
            commit: false,
        }),
    );
    assert_eq!(m.play().mix_previews().len(), 1);
    let effects = m.handle(Input::ScreenUp);
    assert!(m.play().mix_previews().is_empty());
    let strips = |e: &&Effect| matches!(e, Effect::Engine(EngineOp::Strip { .. }));
    assert_eq!(effects.iter().filter(strips).count(), 1, "the song's level");
    assert_eq!(undo_count(m), 0);

    // What a keyboard's fader set is heard as the song's too, and is still its step.
    fader(m, 0, 103);
    fader(m, 10, 90);
    m.handle(Input::ScreenUp);
    assert!(m.play().mix_previews().is_empty());
    tick(m, 10 + 500_000);
    assert_eq!(undo_count(m), 1);
    let want = Gain::from_position(90.0 / 127.0).db().map(|db| db as f32);
    assert_eq!(gain_db(m, 0), want);
}

#[test]
fn another_track_selected_waits_for_the_fader_again() {
    let m = &mut ready();
    three_tracks(m);
    cmd(
        m,
        Command::Tracks(TracksCommand::SelectTrack {
            track: 1,
            from_arm: false,
        }),
    );
    fader(m, 0, 102);
    fader(m, 10, 60);
    press(m, Button::Down);
    fader(m, 20, 50);
    assert_eq!(undo_count(m), 1, "the level of track 1 became a step");
    fader(m, 30, 70);
    assert!(m.play().mix_previews().is_empty(), "track 2 is at 0 dB");
    fader(m, 40, 110);
    assert_eq!(m.play().mix_previews().len(), 1);
    tick(m, 40 + 500_000);
    assert_eq!(undo_count(m), 2);
    assert_ne!(gain_db(m, 1), Some(0.0));
}

#[test]
fn a_level_set_elsewhere_must_be_reached_again() {
    let m = &mut ready();
    fader(m, 0, 102);
    tick(m, 500_000);
    cmd(
        m,
        Command::Mixer(MixerCommand::SetGain {
            strip: meloet_protocol::StripRef::Track { id: 1 },
            db: Some(-24.0),
            commit: true,
        }),
    );
    fader(m, 600_000, 100);
    assert!(m.play().mix_previews().is_empty(), "-24 dB is at 20 %");
    fader(m, 610_000, 20);
    assert_eq!(m.play().mix_previews().len(), 1);
}

/// A step (the pan of track 1), then the fader heard at a level that is not a step yet.
/// Returns the level.
fn a_step_then_the_fader_still_waiting(m: &mut Model) -> Option<f32> {
    cmd(
        m,
        Command::Mixer(MixerCommand::SetPan {
            strip: StripRef::Track { id: 1 },
            pan: 30,
            commit: true,
        }),
    );
    fader(m, 0, 102);
    fader(m, 10, 90);
    assert_eq!(undo_count(m), 1, "the level waits for the fader to rest");
    assert_eq!(m.play().mix_previews().len(), 1);
    m.set_now(20, None);
    Gain::from_position(90.0 / 127.0).db().map(|db| db as f32)
}

#[test]
fn undo_right_after_the_fader_takes_back_the_level_of_the_fader() {
    let m = &mut ready();
    a_step_then_the_fader_still_waiting(m);
    cmd(m, Command::Song(SongCommand::Undo));
    let song = m.view().song;
    assert_eq!(song.tracks[0].gain_db, Some(0.0), "the level is taken back");
    assert_eq!(song.tracks[0].pan, 30, "the step before stays");
    assert_eq!((song.undo_count, song.redo_count), (1, 1));
    assert!(m.play().mix_previews().is_empty());

    // Nothing waits any more: no step comes later, and the level can be redone.
    tick(m, 10 + 500_000);
    let song = m.view().song;
    assert_eq!((song.undo_count, song.redo_count), (1, 1));
    assert_eq!(m.wake_at_us(), None);
}

#[test]
fn a_save_right_after_the_fader_writes_the_level_that_is_heard() {
    let m = &mut ready();
    let want = a_step_then_the_fader_still_waiting(m);
    let songs = std::path::Path::new("/nowhere/songs");
    let effects = through_save_window(m, Command::Song(SongCommand::SaveSong), songs);
    let saved = (effects.iter())
        .find_map(|e| match e {
            Effect::SaveSong { song, .. } => Some(song.doc.clone()),
            _ => None,
        })
        .expect("the song is written");
    assert_eq!(gain_db(m, 0), want);
    assert_eq!(saved, m.play().song().doc, "what is written has the level");
    tick(m, 10 + 500_000);
    assert_eq!(undo_count(m), 2, "and no step comes after the save");
}

#[test]
fn closing_right_after_the_fader_asks_about_the_level_not_saved() {
    let m = &mut ready();
    assert!(!m.play().has_unsaved_changes());
    fader(m, 0, 102);
    fader(m, 10, 90);
    m.set_now(20, None);
    m.handle(Input::CloseRequested);
    assert_eq!(undo_count(m), 1, "the level is a step of the song");
    let dialog = m.view().workspace.song_dialog.map(|d| d.kind);
    assert_eq!(dialog, Some(SongDialogKind::Unsaved));
}

#[test]
fn the_level_of_the_fader_is_a_step_before_a_recording_the_end_of_the_pc_and_an_ask_of_the_ai() {
    let doors: [fn(&mut Model); 3] = [
        |m| {
            cmd(m, Command::Transport(TransportCommand::Record));
        },
        |m| {
            m.handle(Input::PcEnding);
        },
        |m| {
            m.handle(Input::Ai(AiAsk::Begin { batch: 1 }));
        },
    ];
    for (i, door) in doors.into_iter().enumerate() {
        let m = &mut ready();
        let want = a_step_then_the_fader_still_waiting(m);
        door(m);
        assert_eq!(undo_count(m), 2, "door {i}");
        assert_eq!(gain_db(m, 0), want, "door {i}");
        assert!(m.play().mix_previews().is_empty(), "door {i}");
    }
}
