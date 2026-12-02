//! 「チューナー」: a meloet setting, not a step, which has the analysis thread
//! listen to the vocal track the input meter shows.

use meloet_devices::{Availability, ClockSettings, LinkKind};
use meloet_model::{TrackId, VocalInput};

use super::*;
use meloet_protocol::TracksCommand;
use meloet_protocol::TransportCommand;
use meloet_protocol::WorkspaceCommand;

const OUT: &str = "card:out";
const OUT_NODE: &str = "alsa_output.card";
const MIC: &str = "usb:mic";
const MIC_NODE: &str = "alsa_input.usb";

fn endpoint(id: &str, node: &str, channels: u8) -> Endpoint {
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
        channels: Some(channels),
    }
}

fn cmd(m: &mut Model, command: impl Into<Command>) -> Vec<Effect> {
    m.handle(Input::Command(command.into()))
}

/// The output open, a stereo microphone, and a vocal track (selected, ●) with its input open.
fn with_vocal(settings: Settings) -> (Model, u32) {
    let mut m = Model::new(Settings {
        output: Some(OUT.into()),
        count_in_bars: 0,
        ..settings
    });
    m.handle(Input::Devices(DevicesPicture {
        outputs: vec![endpoint(OUT, OUT_NODE, 2)],
        inputs: vec![endpoint(MIC, MIC_NODE, 2)],
        clock: ClockSettings::default(),
    }));
    m.handle(Input::AudioOpened {
        node_name: OUT_NODE.into(),
        sample_rate: 48_000,
    });
    cmd(&mut m, Command::Tracks(TracksCommand::AddVocalTrack));
    m.handle(Input::InputOpened {
        node_name: MIC_NODE.into(),
        channels: 2,
        sample_rate: 48_000,
    });
    let id = m.view().song.tracks[1].id;
    (m, id)
}

#[test]
fn the_tuner_is_a_setting_off_at_first_and_not_a_step() {
    let (mut m, id) = with_vocal(Settings::default());
    assert!(!m.view().workspace.tuner);
    assert_eq!(m.analysis_wants().tuner, None);
    let undo = m.view().song.undo_count;

    let effects = cmd(
        &mut m,
        Command::Workspace(WorkspaceCommand::SetTuner { on: true }),
    );
    assert!(
        matches!(&effects[..], [Effect::SaveSettings(s)] if s.tuner),
        "{effects:?}"
    );
    assert!(m.view().workspace.tuner);
    assert_eq!(m.view().song.undo_count, undo);
    assert_eq!(
        m.analysis_wants().tuner,
        Some((TrackId(id), VocalInput::Mono1))
    );
    assert_eq!(
        cmd(
            &mut m,
            Command::Workspace(WorkspaceCommand::SetTuner { on: true })
        ),
        []
    );

    let effects = cmd(
        &mut m,
        Command::Workspace(WorkspaceCommand::SetTuner { on: false }),
    );
    assert!(matches!(&effects[..], [Effect::SaveSettings(s)] if !s.tuner));
    assert_eq!(m.analysis_wants().tuner, None);

    // As the settings have it at the start.
    let (m, _) = with_vocal(Settings {
        tuner: true,
        ..Settings::default()
    });
    assert!(m.view().workspace.tuner);
    assert!(m.analysis_wants().tuner.is_some());
}

#[test]
fn it_listens_to_the_vocal_track_the_input_meter_shows() {
    let (mut m, sung) = with_vocal(Settings {
        tuner: true,
        ..Settings::default()
    });
    let shown = |m: &Model| m.analysis_wants().tuner;
    cmd(
        &mut m,
        Command::Tracks(TracksCommand::SetVocalInput {
            track: sung,
            input: meloet_protocol::VocalInput::Mono2,
        }),
    );
    assert_eq!(shown(&m), Some((TrackId(sung), VocalInput::Mono2)));

    // A second vocal track, selected and armed: it is the one shown.
    cmd(&mut m, Command::Tracks(TracksCommand::AddVocalTrack));
    let second = m.view().song.tracks[2].id;
    assert_eq!(shown(&m), Some((TrackId(second), VocalInput::Mono1)));
    // The keys track selected: the first vocal track with its ● on.
    let keys = m.view().song.tracks[0].id;
    cmd(
        &mut m,
        Command::Tracks(TracksCommand::SelectTrack {
            track: keys,
            from_arm: false,
        }),
    );
    let armed = |m: &Model, id: u32| {
        (m.view().song.tracks.iter())
            .any(|t| t.id == id && matches!(t.kind, TrackKindView::Vocal { armed: true, .. }))
    };
    let first = [sung, second].into_iter().find(|&id| armed(&m, id));
    assert_eq!(shown(&m).map(|(t, _)| t.0), first);
    for id in [sung, second] {
        if armed(&m, id) {
            cmd(
                &mut m,
                Command::Tracks(TracksCommand::ToggleVocalArm { track: id }),
            );
        }
    }
    assert_eq!(shown(&m), None, "no vocal track is shown");
    cmd(
        &mut m,
        Command::Tracks(TracksCommand::SelectTrack {
            track: sung,
            from_arm: false,
        }),
    );
    assert_eq!(shown(&m), Some((TrackId(sung), VocalInput::Mono2)));
}

#[test]
fn it_is_switched_while_recording_too() {
    let (mut m, id) = with_vocal(Settings::default());
    let effects = cmd(&mut m, Command::Transport(TransportCommand::Record));
    let names = (effects.iter())
        .find_map(|e| match e {
            Effect::StartVocalRecording { files, .. } => {
                Some(files.iter().map(|f| f.name.clone()).collect())
            }
            _ => None,
        })
        .expect("the voice is recorded");
    m.handle(Input::Record(RecordReport::Started {
        from: 0,
        held: meloet_model::record::HeldControls::default(),
        also_held: Default::default(),
    }));
    m.handle(Input::VocalsStarted { names });
    assert!(m.play.busy());

    let effects = cmd(
        &mut m,
        Command::Workspace(WorkspaceCommand::SetTuner { on: true }),
    );
    assert!(matches!(&effects[..], [Effect::SaveSettings(s)] if s.tuner));
    assert!(m.view().workspace.tuner);
    assert_eq!(m.analysis_wants().tuner.map(|(t, _)| t.0), Some(id));
}

#[test]
fn the_setting_is_kept_and_left_out_while_off() {
    let dir = crate::settings::temp_dir("tuner");
    let file = dir.join("settings.json");
    crate::settings::save(&dir, &Settings::default()).unwrap();
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(!text.contains("tuner"), "{text}");
    assert!(!crate::settings::load(&dir).tuner);

    let on = Settings {
        tuner: true,
        ..Settings::default()
    };
    crate::settings::save(&dir, &on).unwrap();
    assert!(
        std::fs::read_to_string(&file)
            .unwrap()
            .contains("\"tuner\": true")
    );
    assert_eq!(crate::settings::load(&dir), on);
    let _ = std::fs::remove_dir_all(&dir);
}
