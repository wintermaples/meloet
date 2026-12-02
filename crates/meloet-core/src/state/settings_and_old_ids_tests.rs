//! Intents of sections, bounce, comps and the tune that name nothing there, and the language
//! set to what it is, are taken and change nothing, as an intent with an old id; the spectrum
//! and the language are settings.

use meloet_protocol::{Arp, CompPiece, Language, StretchChange, TickSpan};

use super::*;
use meloet_protocol::AudioCommand;
use meloet_protocol::TimelineCommand;
use meloet_protocol::WorkspaceCommand;

fn fresh() -> Model {
    Model::new(Settings::default())
}

fn cmd(model: &mut Model, command: impl Into<Command>) -> Vec<Effect> {
    model.handle(Input::Command(command.into()))
}

#[test]
fn intents_with_old_ids_are_taken_and_change_nothing() {
    let mut m = fresh();
    let before = m.view();
    let track = before.song.tracks[0].id;
    assert_eq!(before.song.tracks[0].arp, Arp::default());
    assert!(before.song.master.lanes.is_empty());
    assert!(before.workspace.spectrum);
    assert!(!before.workspace.mono_listen);
    assert_eq!(before.workspace.language, Language::Ja);
    assert_eq!(before.audio_work.bounce, None);
    let commands = [
        Command::Timeline(TimelineCommand::DuplicateSection { marker: 99 }),
        Command::Timeline(TimelineCommand::DeleteSection { marker: 99 }),
        Command::Timeline(TimelineCommand::InsertSpace {
            marker: 99,
            bars: 4,
        }),
        Command::Audio(AudioCommand::BounceToAudio { clips: vec![99] }),
        Command::Audio(AudioCommand::BounceTrack { track }),
        Command::Audio(AudioCommand::CancelBounce),
        Command::Audio(AudioCommand::SetComp {
            clip: 99,
            span: TickSpan {
                start: 0,
                end: 1920,
            },
            pieces: vec![CompPiece { from: 0, take: 98 }],
        }),
        Command::Audio(AudioCommand::ClearComp { clip: 99 }),
        Command::Audio(AudioCommand::SetClipStretch {
            clip: 99,
            change: StretchChange::TuneStrength { percent: 50.0 },
        }),
        Command::Audio(AudioCommand::SetClipStretch {
            clip: 99,
            change: StretchChange::TuneScale,
        }),
        Command::Audio(AudioCommand::SetClipsStretch {
            clips: vec![99],
            change: StretchChange::TuneStrength { percent: 50.0 },
        }),
        Command::Workspace(WorkspaceCommand::SetLanguage {
            language: Language::Ja,
        }),
    ];
    for command in commands {
        assert_eq!(cmd(&mut m, command.clone()), [], "{command:?}");
    }
    assert_eq!(AppState::changes_from(&before, &m.view()), []);
    assert_eq!(m.play().undo_count(), 0);
}

/// 「音の動きを見せる」: a setting, not a step; the same value again saves nothing.
#[test]
fn the_spectrum_switch_is_kept_in_the_settings() {
    let mut m = fresh();
    let before = m.view();
    let effects = cmd(
        &mut m,
        Command::Workspace(WorkspaceCommand::SetSpectrum { on: false }),
    );
    let [Effect::SaveSettings(saved)] = &effects[..] else {
        panic!("{effects:?}");
    };
    assert!(!saved.spectrum);
    assert!(!m.view().workspace.spectrum);
    assert_eq!(m.play().undo_count(), 0);
    assert_eq!(
        cmd(
            &mut m,
            Command::Workspace(WorkspaceCommand::SetSpectrum { on: false })
        ),
        []
    );
    assert!(matches!(
        &cmd(&mut m, Command::Workspace(WorkspaceCommand::SetSpectrum { on: true }))[..],
        [Effect::SaveSettings(s)] if s.spectrum
    ));
    assert_eq!(AppState::changes_from(&before, &m.view()), []);
}

/// The settings 「音の動きを見せる」 and 「ことば / Language」 are read and written back as
/// they are; the chosen language is the screen's.
#[test]
fn the_spectrum_and_the_language_are_settings() {
    let settings = Settings {
        spectrum: false,
        language: Some(Language::En),
        ..Settings::default()
    };
    let m = Model::new(settings.clone());
    let ws = m.view().workspace;
    assert!(!ws.spectrum);
    assert_eq!(ws.language, Language::En);
    assert_eq!(*m.settings(), settings);
}
