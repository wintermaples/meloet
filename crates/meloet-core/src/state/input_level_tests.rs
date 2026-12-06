//! 「いまの大きさ」 of the sound settings: the chosen input is open while the dialog is, and
//! the telemetry carries its level.

use meloet_devices::{Availability, ClockSettings, LinkKind};
use meloet_protocol::{TracksCommand, WorkspaceCommand};

use super::*;

const OUT: &str = "card:out";
const OUT_NODE: &str = "alsa_output.card";
const MIC: &str = "usb:mic";
const MIC_NODE: &str = "alsa_input.usb";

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
        channels: Some(2),
    }
}

fn devices(inputs: Vec<Endpoint>) -> Input {
    Input::Devices(DevicesPicture {
        outputs: vec![endpoint(OUT, OUT_NODE)],
        inputs,
        clock: ClockSettings::default(),
    })
}

fn mic() -> Endpoint {
    endpoint(MIC, MIC_NODE)
}

fn cmd(m: &mut Model, command: impl Into<Command>) -> Vec<Effect> {
    m.handle(Input::Command(command.into()))
}

fn open_settings(m: &mut Model) -> Vec<Effect> {
    cmd(m, WorkspaceCommand::OpenSettings { advanced: false })
}

/// The output chosen and open at 48 kHz, with these inputs.
fn running(inputs: Vec<Endpoint>) -> Model {
    let mut m = Model::new(Settings {
        output: Some(OUT.into()),
        ..Settings::default()
    });
    m.handle(devices(inputs));
    m.handle(Input::AudioOpened {
        node_name: OUT_NODE.into(),
        sample_rate: 48_000,
    });
    m
}

fn opens(effects: &[Effect]) -> bool {
    effects.contains(&Effect::OpenInput {
        node_name: MIC_NODE.into(),
        sink_monitor: false,
    })
}

fn closes(effects: &[Effect]) -> bool {
    effects.contains(&Effect::CloseInput)
}

fn opened(m: &mut Model) {
    m.handle(Input::InputOpened {
        node_name: MIC_NODE.into(),
        channels: 2,
        sample_rate: 48_000,
    });
}

#[test]
fn the_dialog_opens_the_chosen_input_and_closing_it_any_way_closes_it() {
    let mut m = running(vec![mic()]);
    assert!(!m.view().inputs.open);
    assert!(!m.meters_input_level());

    let effects = open_settings(&mut m);
    assert!(opens(&effects), "{effects:?}");
    assert!(m.meters_input_level());
    assert!(
        !m.view().inputs.open,
        "not before the stream says it opened"
    );
    opened(&mut m);
    assert!(m.view().inputs.open);

    // The advanced page and back: the input stays as it is.
    for _ in 0..2 {
        let effects = cmd(&mut m, WorkspaceCommand::SettingsToggleAdvanced);
        assert!(!opens(&effects) && !closes(&effects), "{effects:?}");
        assert!(m.view().inputs.open);
    }

    let close_with: [fn() -> Command; 3] = [
        || WorkspaceCommand::SettingsCancel.into(),
        || WorkspaceCommand::SettingsApply.into(),
        || WorkspaceCommand::Back.into(),
    ];
    for (i, close) in close_with.into_iter().enumerate() {
        let effects = cmd(&mut m, close());
        assert!(closes(&effects), "{i}: {effects:?}");
        assert!(!opens(&effects), "{i}: {effects:?}");
        assert!(!m.view().inputs.open, "{i}");
        assert!(!m.meters_input_level(), "{i}");
        assert!(m.view().workspace.settings.is_none(), "{i}");
        let effects = open_settings(&mut m);
        assert!(opens(&effects), "{i}: {effects:?}");
        opened(&mut m);
    }
}

#[test]
fn with_使わない_no_input_or_no_output_the_dialog_opens_nothing() {
    // 「使わない」 before the dialog.
    let mut m = running(vec![mic()]);
    cmd(
        &mut m,
        WorkspaceCommand::SettingsSelectInput { input: None },
    );
    let effects = open_settings(&mut m);
    assert!(!opens(&effects), "{effects:?}");
    assert!(!m.view().inputs.open);
    // Chosen in the dialog, then 「使わない」 again.
    let effects = cmd(
        &mut m,
        WorkspaceCommand::SettingsSelectInput {
            input: Some(MIC.into()),
        },
    );
    assert!(opens(&effects), "{effects:?}");
    opened(&mut m);
    assert!(m.view().inputs.open);
    let effects = cmd(
        &mut m,
        WorkspaceCommand::SettingsSelectInput { input: None },
    );
    assert!(closes(&effects), "{effects:?}");
    assert!(!m.view().inputs.open);

    // The PC has no input.
    let mut m = running(vec![]);
    let effects = open_settings(&mut m);
    assert!(
        !effects
            .iter()
            .any(|e| matches!(e, Effect::OpenInput { .. })),
        "{effects:?}"
    );

    // The output is not open (yet): no input either, until it is.
    let mut m = Model::new(Settings {
        output: Some(OUT.into()),
        ..Settings::default()
    });
    m.handle(devices(vec![mic()]));
    let effects = open_settings(&mut m);
    assert!(!opens(&effects), "{effects:?}");
    let effects = m.handle(Input::AudioOpened {
        node_name: OUT_NODE.into(),
        sample_rate: 48_000,
    });
    assert!(opens(&effects), "{effects:?}");
}

#[test]
fn an_input_that_goes_while_the_dialog_is_open_shows_nothing_until_it_comes_back() {
    let mut m = running(vec![mic()]);
    open_settings(&mut m);
    opened(&mut m);

    // Unplugged: its endpoint leaves the list.
    let effects = m.handle(devices(vec![]));
    assert!(closes(&effects), "{effects:?}");
    assert!(!m.view().inputs.open);
    let effects = m.handle(devices(vec![mic()]));
    assert!(opens(&effects), "{effects:?}");
    opened(&mut m);

    // The stream ends by itself: not tried again until the devices change.
    let effects = m.handle(Input::InputLost);
    assert!(!opens(&effects), "{effects:?}");
    assert!(!m.view().inputs.open);
    assert!(m.meters_input_level(), "the dialog is still open");
    let effects = m.handle(devices(vec![mic()]));
    assert!(opens(&effects), "{effects:?}");

    // It cannot be opened: the same.
    let effects = m.handle(Input::InputOpenFailed {
        node_name: MIC_NODE.into(),
    });
    assert!(!opens(&effects), "{effects:?}");
    assert!(!m.view().inputs.open);
}

#[test]
fn a_vocal_track_keeps_the_input_open_after_the_dialog_closes() {
    let mut m = running(vec![mic()]);
    let effects = cmd(&mut m, TracksCommand::AddVocalTrack);
    assert!(opens(&effects), "{effects:?}");
    opened(&mut m);

    let effects = open_settings(&mut m);
    assert!(!opens(&effects) && !closes(&effects), "{effects:?}");
    assert!(m.meters_input_level());
    let effects = cmd(&mut m, WorkspaceCommand::SettingsCancel);
    assert!(!opens(&effects) && !closes(&effects), "{effects:?}");
    assert!(m.view().inputs.open);
    assert!(!m.meters_input_level());
}
