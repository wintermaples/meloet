//! The rules of 「参考曲」.

use std::path::PathBuf;

use meloet_analysis::live::Wants;
use meloet_model::Song;
use meloet_protocol::{Command, MixerCommand, WorkspaceCommand};

use super::super::tests::{HP_NODE, playing};
use super::super::{Effect, Input, Model};
use super::*;

fn cmd(m: &mut Model, command: impl Into<Command>) -> Vec<Effect> {
    m.handle(Input::Command(command.into()))
}

fn place() -> PathBuf {
    PathBuf::from("/home/someone/音楽/好きな曲.flac")
}

fn prepared(rate: u32) -> Prepared {
    Prepared {
        uid: [7; 16],
        pcm: PathBuf::from("/cache/reference/0707-48000.wav"),
        rate,
        frames: 480_000,
        lufs: Some(-9.0),
        true_peak: Some(-0.5),
    }
}

fn asked(effects: &[Effect]) -> Option<(u64, PathBuf, u32)> {
    effects.iter().find_map(|e| match e {
        Effect::PrepareReference { ticket, path, rate } => Some((*ticket, path.clone(), *rate)),
        _ => None,
    })
}

fn heard(effects: &[Effect]) -> Option<(bool, f32)> {
    effects.iter().find_map(|e| match e {
        Effect::ReferenceHeard { on, gain } => Some((*on, *gain)),
        _ => None,
    })
}

/// A song with the reference chosen and made ready at 48 kHz.
fn ready() -> Model {
    let mut m = playing();
    cmd(&mut m, Command::Mixer(MixerCommand::ChooseReference));
    let effects = m.handle(Input::ReferencePicked(Some(place())));
    let (ticket, _, _) = asked(&effects).unwrap();
    m.handle(Input::Reference(ReferenceNews::Ready {
        ticket,
        prepared: prepared(48_000),
    }));
    m
}

#[test]
fn a_file_chosen_is_kept_as_its_place_and_made_ready_with_no_step() {
    let mut m = playing();
    let view = m.view().transport.reference;
    assert_eq!(view.state, ReferenceState::None);
    assert_eq!(
        cmd(&mut m, Command::Mixer(MixerCommand::ChooseReference)),
        [Effect::PickReference]
    );
    // The window is open already.
    assert_eq!(
        cmd(&mut m, Command::Mixer(MixerCommand::ChooseReference)),
        []
    );
    let effects = m.handle(Input::ReferencePicked(Some(place())));
    assert_eq!(asked(&effects), Some((1, place(), 48_000)));
    let view = m.view().transport.reference;
    assert_eq!(view.file.as_deref(), Some("好きな曲.flac"));
    assert_eq!(view.state, ReferenceState::Loading);
    assert_eq!(m.play().song().session.reference, Some(place()));
    assert_eq!(m.play().undo_count(), 0);
    assert!(m.play().has_unsaved_changes());
    // Not before it is ready.
    cmd(
        &mut m,
        Command::Mixer(MixerCommand::SetReference { on: true }),
    );
    assert!(!m.view().transport.reference.on);

    let effects = m.handle(Input::Reference(ReferenceNews::Ready {
        ticket: 1,
        prepared: prepared(48_000),
    }));
    assert!(effects.contains(&Effect::ReferenceAudio(Some(prepared(48_000)))));
    // The song is not measured yet: −14 LUFS for now, and the toggle is off.
    let (on, gain) = heard(&effects).unwrap();
    assert!(!on);
    assert!((gain - factor(-5.0)).abs() < 1e-6, "{gain}");
    let view = m.view().transport.reference;
    assert_eq!(
        (view.state, view.on, view.gain_db),
        (ReferenceState::Ready, false, None)
    );
    assert_eq!(
        cmd(&mut m, Command::Mixer(MixerCommand::ChooseReference)),
        [Effect::PickReference]
    );
    m.handle(Input::ReferencePicked(None));
    assert_eq!(m.play().song().session.reference, Some(place()));
}

#[test]
fn the_toggle_is_heard_as_loud_as_the_song_and_said_in_the_status_line() {
    let mut m = ready();
    let effects = cmd(
        &mut m,
        Command::Mixer(MixerCommand::SetReference { on: true }),
    );
    assert_eq!(heard(&effects).map(|h| h.0), Some(true));
    assert!(m.view().transport.reference.on);
    assert_eq!(
        m.view().status.message,
        Some(StatusMessage::ReferenceMatched { gain_db: None })
    );
    let effects = m.handle(Input::SongLoudness(-16.04));
    let (on, gain) = heard(&effects).unwrap();
    assert!(on);
    assert!((gain - factor(-7.0)).abs() < 1e-6, "{gain}");
    assert_eq!(m.view().transport.reference.gain_db, Some(-7.0));
    assert_eq!(
        m.view().status.message,
        Some(StatusMessage::ReferenceMatched {
            gain_db: Some(-7.0)
        })
    );
    // The same gain again tells the engine nothing.
    assert_eq!(heard(&m.handle(Input::SongLoudness(-16.01))), None);
    let effects = cmd(
        &mut m,
        Command::Mixer(MixerCommand::SetReference { on: false }),
    );
    assert_eq!(heard(&effects).map(|h| h.0), Some(false));
    assert_ne!(
        m.view().status.message,
        Some(StatusMessage::ReferenceMatched {
            gain_db: Some(-7.0)
        })
    );
    assert_eq!(m.play().undo_count(), 0);
}

#[test]
fn a_file_not_there_says_so_and_cannot_be_heard() {
    let mut m = playing();
    let effects = m.handle(Input::ReferencePicked(Some(place())));
    let (ticket, _, _) = asked(&effects).unwrap();
    // An answer for a file asked for before is not this one's.
    m.handle(Input::Reference(ReferenceNews::Ready {
        ticket: ticket + 5,
        prepared: prepared(48_000),
    }));
    assert_eq!(m.view().transport.reference.state, ReferenceState::Loading);
    m.handle(Input::Reference(ReferenceNews::Missing { ticket }));
    assert_eq!(
        m.view().status.message,
        Some(StatusMessage::ReferenceMissing {
            file: "好きな曲.flac".into()
        })
    );
    assert_eq!(m.view().transport.reference.state, ReferenceState::Missing);
    cmd(
        &mut m,
        Command::Mixer(MixerCommand::SetReference { on: true }),
    );
    assert!(!m.view().transport.reference.on);
    // Chosen again, it is looked for again.
    let other = PathBuf::from("/home/someone/音楽/別の曲.mp3");
    let effects = m.handle(Input::ReferencePicked(Some(other.clone())));
    assert_eq!(asked(&effects), Some((ticket + 1, other, 48_000)));
    m.handle(Input::Reference(ReferenceNews::Unreadable {
        ticket: ticket + 1,
    }));
    assert_eq!(
        m.view().transport.reference.state,
        ReferenceState::Unreadable
    );
    assert_eq!(
        m.view().status.message,
        Some(StatusMessage::ReferenceUnreadable {
            file: "別の曲.mp3".into()
        })
    );
}

#[test]
fn taken_away_it_goes_from_the_engine_and_the_song() {
    let mut m = ready();
    cmd(
        &mut m,
        Command::Mixer(MixerCommand::SetReference { on: true }),
    );
    let effects = cmd(&mut m, Command::Mixer(MixerCommand::RemoveReference));
    assert!(effects.contains(&Effect::ReferenceAudio(None)));
    assert_eq!(heard(&effects).map(|h| h.0), Some(false));
    assert_eq!(m.view().transport.reference, ReferenceView::default());
    assert_eq!(m.play().song().session.reference, None);
    assert_eq!(m.play().undo_count(), 0);
}

#[test]
fn a_stream_that_opens_is_told_again_and_another_rate_makes_it_again() {
    let mut m = ready();
    cmd(
        &mut m,
        Command::Mixer(MixerCommand::SetReference { on: true }),
    );
    let effects = m.handle(Input::AudioOpened {
        node_name: HP_NODE.into(),
        sample_rate: 48_000,
    });
    assert!(effects.contains(&Effect::ReferenceAudio(Some(prepared(48_000)))));
    assert_eq!(heard(&effects).map(|h| h.0), Some(true));
    let effects = m.handle(Input::AudioOpened {
        node_name: HP_NODE.into(),
        sample_rate: 44_100,
    });
    assert_eq!(asked(&effects), Some((2, place(), 44_100)));
    assert!(!m.view().transport.reference.on);
    assert_eq!(m.view().transport.reference.state, ReferenceState::Loading);
}

#[test]
fn another_song_has_its_own_reference_and_the_toggle_is_off() {
    let mut m = ready();
    cmd(
        &mut m,
        Command::Mixer(MixerCommand::SetReference { on: true }),
    );
    m.handle(Input::SongLoudness(-12.0));
    let mut effects = Vec::new();
    m.play_mut()
        .replace_song(Song::new_default(), false, &mut effects);
    let effects = m.handle(Input::Tick);
    assert!(
        effects.contains(&Effect::ReferenceAudio(None)),
        "{effects:?}"
    );
    assert_eq!(m.view().transport.reference, ReferenceView::default());
    // A song that names one: made ready, off, and not measured yet.
    let mut song = Song::new_default();
    song.session.reference = Some(place());
    m.play_mut().replace_song(song, false, &mut Vec::new());
    let effects = m.handle(Input::Tick);
    let (ticket, path, _) = asked(&effects).unwrap();
    assert_eq!(path, place());
    m.handle(Input::Reference(ReferenceNews::Ready {
        ticket,
        prepared: prepared(48_000),
    }));
    let view = m.view().transport.reference;
    assert_eq!(
        (view.state, view.on, view.gain_db),
        (ReferenceState::Ready, false, None)
    );
}

#[test]
fn a_loudness_measured_before_the_song_took_the_place_of_another_is_not_its_own() {
    use meloet_protocol::TransportCommand;
    let mut m = playing();
    let play_stop = Command::Transport(TransportCommand::PlayStop);
    cmd(&mut m, play_stop.clone());
    m.handle(Input::SongLoudness(-12.0));
    assert_eq!(m.song_lufs(), Some(-12.0));

    // Another song while that one plays: what the telemetry thread sent meanwhile is of the
    // song before.
    (m.play_mut()).replace_song(Song::new_default(), false, &mut Vec::new());
    m.handle(Input::Tick);
    m.handle(Input::SongLoudness(-12.5));
    assert_eq!(m.song_lufs(), None);

    // Once it has played, what is measured is its own, also after the play stopped.
    cmd(&mut m, play_stop.clone());
    m.handle(Input::SongLoudness(-9.0));
    assert_eq!(m.song_lufs(), Some(-9.0));
    cmd(&mut m, play_stop);
    m.handle(Input::SongLoudness(-9.5));
    assert_eq!(m.song_lufs(), Some(-9.5));
}

#[test]
fn the_analysis_measures_the_song_while_a_reference_is_ready() {
    let mut m = playing();
    cmd(
        &mut m,
        Command::Workspace(WorkspaceCommand::SetViewport {
            width: 1920.0,
            height: 1080.0,
        }),
    );
    let wants = |loudness, reference| Wants {
        spectrum: true,
        loudness,
        tuner: None,
        reference,
        ..Wants::default()
    };
    assert_eq!(m.analysis_wants(), wants(false, false));
    let effects = m.handle(Input::ReferencePicked(Some(place())));
    let (ticket, _, _) = asked(&effects).unwrap();
    m.handle(Input::Reference(ReferenceNews::Ready {
        ticket,
        prepared: prepared(48_000),
    }));
    assert_eq!(m.analysis_wants(), wants(true, false));
    cmd(
        &mut m,
        Command::Mixer(MixerCommand::SetReference { on: true }),
    );
    assert_eq!(m.analysis_wants(), wants(true, true));
    // Without the bars in the top band, its bars are not worked.
    cmd(
        &mut m,
        Command::Workspace(WorkspaceCommand::SetSpectrum { on: false }),
    );
    assert_eq!(
        m.analysis_wants(),
        Wants {
            spectrum: false,
            loudness: true,
            tuner: None,
            reference: false,
            ..Wants::default()
        }
    );
}
