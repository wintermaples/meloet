//! 「効果 ▾」 of a vocal track: kept in the song with no step, heard while it is
//! dragged, only while 「モニター」 is on, and taken while recording.

use meloet_model::MonitorFx;
use meloet_protocol::{MonitorEffects, SongFile};

use super::*;
use meloet_protocol::MixerCommand;
use meloet_protocol::SongCommand;
use meloet_protocol::TracksCommand;
use meloet_protocol::TransportCommand;

fn set(m: &mut Model, id: u32, reverb: u8, brightness_db: f32, commit: bool) -> Vec<Effect> {
    let effects = MonitorEffects {
        reverb,
        brightness_db,
    };
    cmd(
        m,
        Command::Tracks(TracksCommand::SetMonitorEffects {
            track: id,
            effects,
            commit,
        }),
    )
}

fn kept(m: &Model, id: u32) -> Option<MonitorEffects> {
    let view = m.view();
    let track = view.song.tracks.iter().find(|t| t.id == id).unwrap();
    track.monitor_effects
}

/// The effects the voices are told to go through.
fn heard(effects: &[Effect]) -> Vec<MonitorFx> {
    (voices(effects).into_iter())
        .filter_map(|(_, v)| v.map(|v| v.fx))
        .collect()
}

fn monitored() -> (Model, u32) {
    let (mut m, id) = with_vocal(1);
    cmd(
        &mut m,
        Command::Tracks(TracksCommand::ToggleMonitor { track: id }),
    );
    assert!(matches!(
        vocal(&m, id),
        TrackKindView::Vocal { monitor: true, .. }
    ));
    (m, id)
}

#[test]
fn a_drag_is_only_heard_and_the_release_is_kept_in_the_song_with_no_step() {
    let (mut m, id) = monitored();
    let zero = MonitorEffects::default();
    assert_eq!(kept(&m, id), Some(zero));
    assert_eq!(
        m.view().song.tracks[0].monitor_effects,
        None,
        "a keys track"
    );
    let (undo, file) = (m.view().song.undo_count, m.view().song.file);

    // While dragged: heard, not in the song.
    let effects = set(&mut m, id, 40, 2.04, false);
    assert_eq!(heard(&effects), [MonitorFx::new(40.0, 2.0)]);
    assert_eq!(kept(&m, id), Some(zero));
    assert_eq!(m.view().song.file, file);

    // Released: in the song, rounded, and the song has changes to save; no step.
    let effects = set(&mut m, id, 35, 1.46, true);
    assert_eq!(heard(&effects), [MonitorFx::new(35.0, 1.5)]);
    let want = MonitorEffects {
        reverb: 35,
        brightness_db: 1.5,
    };
    assert_eq!(kept(&m, id), Some(want));
    assert_eq!(m.view().song.undo_count, undo);
    assert_eq!(m.view().song.file, SongFile::Changed);

    // Esc: the value from before is sent with commit, and what is heard goes back to it.
    assert_eq!(heard(&set(&mut m, id, 90, -6.0, false)).len(), 1);
    let effects = set(&mut m, id, 35, 1.5, true);
    assert_eq!(heard(&effects), [MonitorFx::new(35.0, 1.5)]);
    assert_eq!(kept(&m, id), Some(want));

    // A step and its undo leave it alone, as they do 「モニター」.
    cmd(
        &mut m,
        Command::Mixer(MixerCommand::ToggleMute { track: id }),
    );
    assert_eq!(m.view().song.undo_count, undo + 1);
    cmd(&mut m, Command::Song(SongCommand::Undo));
    assert_eq!(kept(&m, id), Some(want));

    // Back to nothing: the voice goes through nothing.
    let effects = set(&mut m, id, 0, 0.0, true);
    assert_eq!(heard(&effects), [MonitorFx::default()]);
    assert_eq!(kept(&m, id), Some(zero));
}

#[test]
fn nothing_while_the_monitor_is_off_nor_for_a_keys_track() {
    let (mut m, id) = with_vocal(1);
    assert!(voices(&set(&mut m, id, 50, 3.0, false)).is_empty());
    assert!(voices(&set(&mut m, id, 50, 3.0, true)).is_empty());
    assert_eq!(kept(&m, id), Some(MonitorEffects::default()));

    let keys = m.view().song.tracks[0].id;
    cmd(
        &mut m,
        Command::Tracks(TracksCommand::ToggleMonitor { track: id }),
    );
    assert!(voices(&set(&mut m, keys, 50, 3.0, true)).is_empty());
    assert_eq!(m.view().song.tracks[0].monitor_effects, None);
}

#[test]
fn it_is_taken_while_recording_and_the_monitor_going_off_keeps_it() {
    let (mut m, id) = monitored();
    cmd(&mut m, Command::Transport(TransportCommand::Record));
    assert!(m.view().transport.recording.is_some());
    let effects = set(&mut m, id, 20, -2.0, true);
    assert_eq!(heard(&effects), [MonitorFx::new(20.0, -2.0)]);
    let want = Some(MonitorEffects {
        reverb: 20,
        brightness_db: -2.0,
    });
    assert_eq!(kept(&m, id), want);
    cmd(
        &mut m,
        Command::Tracks(TracksCommand::ToggleMonitor { track: id }),
    );
    assert_eq!(kept(&m, id), want);
}
