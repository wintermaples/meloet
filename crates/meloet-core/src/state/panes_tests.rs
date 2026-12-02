//! Borders dragged by the person (user): the sizes are settings, for every song,
//! and the layout takes them as wishes.

use meloet_protocol::BandSize;

use super::*;
use crate::layout::PaneSizes;
use meloet_protocol::SongCommand;
use meloet_protocol::WorkspaceCommand;

fn cmd(m: &mut Model, command: impl Into<Command>) -> Vec<Effect> {
    m.handle(Input::Command(command.into()))
}

fn sizes(sizes: &[(Band, Option<f32>)]) -> Command {
    Command::Workspace(WorkspaceCommand::SetBandSizes {
        sizes: (sizes.iter())
            .map(|&(band, size)| BandSize { band, size })
            .collect(),
    })
}

fn saved(effects: &[Effect]) -> PaneSizes {
    match effects {
        [Effect::SaveSettings(s)] => s.panes,
        _ => panic!("{effects:?}"),
    }
}

#[test]
fn a_dragged_height_is_a_setting_and_no_step() {
    let mut m = Model::new(Settings::default());
    cmd(
        &mut m,
        Command::Workspace(WorkspaceCommand::ToggleBand { band: Band::Mixer }),
    );
    let before = m.view();
    assert_eq!(before.workspace.layout.lower[0].height, 616.0);
    assert_eq!(before.workspace.layout.lower_smallest, [516.0]);

    let effects = cmd(&mut m, sizes(&[(Band::Mixer, Some(560.0))]));
    assert_eq!(saved(&effects).mixer, Some(560.0));
    let l = m.view().workspace.layout;
    assert_eq!(l.lower[0].height, 560.0);
    assert_eq!(l.arrange_height, 800.0 - 144.0 - 560.0);
    assert_eq!(m.view().song.undo_count, before.song.undo_count);
    // The same again: nothing to keep.
    assert_eq!(cmd(&mut m, sizes(&[(Band::Mixer, Some(560.0))])), []);
    // A band that is not open takes no height.
    assert_eq!(cmd(&mut m, sizes(&[(Band::PianoRoll, Some(400.0))])), []);

    // Kept for the next song.
    cmd(&mut m, Command::Song(SongCommand::NewSong));
    assert_eq!(m.view().workspace.layout.lower[0].height, 560.0);

    // The double click: automatic again.
    let effects = cmd(&mut m, sizes(&[(Band::Mixer, None)]));
    assert!(saved(&effects).is_empty());
    assert_eq!(m.view().workspace.layout, before.workspace.layout);
}

#[test]
fn the_sizes_come_back_from_the_settings() {
    let panes = PaneSizes {
        piano_roll: Some(400.0),
        right: Some(500.0),
        ..PaneSizes::default()
    };
    let mut m = Model::new(Settings {
        panes,
        ..Settings::default()
    });
    let l = m.view().workspace.layout;
    assert_eq!((l.right_width, l.right_width_max), (500.0, 576.0));
    cmd(
        &mut m,
        Command::Workspace(WorkspaceCommand::ToggleBand {
            band: Band::PianoRoll,
        }),
    );
    let l = m.view().workspace.layout;
    assert_eq!(l.lower[0].height, 400.0);
    assert_eq!(l.lower_smallest, [292.0]);
    // A width is taken while a right panel is open, for either panel: they share the place.
    assert_eq!(cmd(&mut m, sizes(&[(Band::Shelf, Some(400.0))])), []);
    cmd(
        &mut m,
        Command::Workspace(WorkspaceCommand::ToggleBand { band: Band::Params }),
    );
    let effects = cmd(&mut m, sizes(&[(Band::Params, Some(450.0))]));
    assert_eq!(saved(&effects).right, Some(450.0));
    assert_eq!(m.view().workspace.layout.right_width, 450.0);
    // Two bands at once, as the release of a drag sends them; what fits only.
    cmd(
        &mut m,
        Command::Workspace(WorkspaceCommand::ToggleBand { band: Band::Params }),
    );
    cmd(
        &mut m,
        Command::Workspace(WorkspaceCommand::SetViewport {
            width: 1280.0,
            height: 1080.0,
        }),
    );
    cmd(
        &mut m,
        Command::Workspace(WorkspaceCommand::ToggleBand {
            band: Band::History,
        }),
    );
    let effects = cmd(
        &mut m,
        sizes(&[
            (Band::PianoRoll, Some(300.0)),
            (Band::History, Some(5000.0)),
        ]),
    );
    let kept = saved(&effects);
    assert_eq!(kept.piano_roll, Some(300.0));
    assert_eq!(kept.history, Some(1080.0 - 144.0 - 40.0 - 292.0));
    let l = m.view().workspace.layout;
    assert_eq!(l.lower_smallest, [292.0, 248.0]);
    assert_eq!(l.arrange_height, 40.0);
}
