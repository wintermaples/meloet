use std::path::PathBuf;
use std::sync::Arc;

use meloet_model::folders::MAX_FOLDERS;
use meloet_model::{InstrumentRef, Song, StripId, Track, TrackColor, TrackId};
use meloet_protocol::{
    Command, EffectKind, EffectsCommand, InsertRef, MixerCommand, ShelfCommand, SongCommand,
    StepName, StripRef, TracksCommand, TransportCommand,
};

use crate::export::told::Told;
use crate::feed::{EngineOp, StripSeat};
use crate::play::tests::{cmd, ready, started};
use crate::state::{Effect, Input, Model};

/// Tracks 1 to `n` (seats 0 to n − 1), opened as if read from a file.
fn tracks_song(m: &mut Model, n: u32) {
    let mut song = Song::new_default();
    song.doc.tracks.clear();
    for id in 1..=n {
        song.doc.tracks.push(Arc::new(Track {
            output: None,
            sends_pre: Default::default(),
            kind: meloet_model::TrackKind::Keys,
            id: TrackId(id),
            name: format!("トラック {id}"),
            color: TrackColor::for_index(id as usize - 1),
            instrument: InstrumentRef::SINE,
            channel: meloet_model::Channel::default(),
            sends: meloet_model::NO_SENDS,
            muted: false,
            clips: Vec::new(),
            automation: Vec::new(),
            arp: Default::default(),
            knobs: Default::default(),
            voice: None,
        }));
    }
    cmd(m, Command::Song(SongCommand::OpenSong));
    let path = PathBuf::from("/nowhere/曲/曲.meloet");
    m.handle(Input::SongFilePicked(Some(path.clone())));
    m.handle(Input::SongRead {
        path,
        song: Box::new(song),
        from_previous: false,
    });
}

fn ops(effects: &[Effect]) -> Vec<EngineOp> {
    (effects.iter())
        .filter_map(|e| match e {
            Effect::Engine(op) => Some(op.clone()),
            _ => None,
        })
        .collect()
}

fn routes(effects: &[Effect]) -> Vec<(usize, Option<usize>)> {
    (ops(effects).into_iter())
        .filter_map(|op| match op {
            EngineOp::TrackFolder { seat, folder } => Some((seat, folder)),
            _ => None,
        })
        .collect()
}

fn order(m: &Model) -> Vec<u32> {
    m.view().song.tracks.iter().map(|t| t.id).collect()
}

fn folders(m: &Model) -> Vec<(String, Vec<u32>)> {
    (m.view().song.folders.into_iter())
        .map(|f| (f.name, f.tracks))
        .collect()
}

fn folder_id(m: &Model) -> u32 {
    m.view().song.folders[0].id
}

fn last_step(m: &Model) -> Option<StepName> {
    let n = m.view().song.undo_count;
    let rows = m.play().history_rows(n, n);
    rows.last().map(|r| r.name.clone())
}

#[test]
fn grouping_is_one_step_and_the_tracks_go_through_a_bus() {
    let m = &mut ready();
    tracks_song(m, 4);
    let before = m.view().song.undo_count;
    let effects = cmd(
        m,
        Command::Tracks(TracksCommand::GroupTracks { tracks: vec![4, 2] }),
    );
    assert_eq!(m.view().song.undo_count, before + 1);
    assert_eq!(last_step(m), Some(StepName::GroupTracks));
    assert_eq!(order(m), [1, 2, 4, 3]);
    assert_eq!(folders(m), [("フォルダ".to_owned(), vec![2, 4])]);
    let mut told = routes(&effects);
    told.sort();
    assert_eq!(told, [(1, Some(0)), (3, Some(0))]);

    let effects = cmd(m, Command::Song(SongCommand::Undo));
    assert!(m.view().song.folders.is_empty());
    assert_eq!(order(m), [1, 2, 3, 4]);
    let mut told = routes(&effects);
    told.sort();
    assert_eq!(told, [(1, None), (3, None)]);
    assert!(ops(&effects).contains(&EngineOp::ClearFolder { folder: 0 }));
    cmd(m, Command::Song(SongCommand::Redo));
    assert_eq!(folders(m), [("フォルダ".to_owned(), vec![2, 4])]);
}

#[test]
fn placing_renaming_and_ungrouping_are_steps() {
    let m = &mut ready();
    tracks_song(m, 4);
    cmd(
        m,
        Command::Tracks(TracksCommand::GroupTracks { tracks: vec![2, 3] }),
    );
    let f = folder_id(m);
    cmd(
        m,
        Command::Tracks(TracksCommand::PlaceTrack {
            track: 4,
            to: 3,
            folder: Some(f),
        }),
    );
    assert_eq!(last_step(m), Some(StepName::IntoFolder));
    assert_eq!(folders(m)[0].1, [2, 3, 4]);
    cmd(
        m,
        Command::Tracks(TracksCommand::PlaceTrack {
            track: 2,
            to: 0,
            folder: None,
        }),
    );
    assert_eq!(last_step(m), Some(StepName::OutOfFolder));
    assert_eq!(order(m), [2, 1, 3, 4]);
    assert_eq!(folders(m)[0].1, [3, 4]);
    // Not between two tracks of the folder unless into it.
    let before = m.view().song.undo_count;
    cmd(
        m,
        Command::Tracks(TracksCommand::PlaceTrack {
            track: 1,
            to: 2,
            folder: None,
        }),
    );
    assert_eq!(m.view().song.undo_count, before);
    cmd(
        m,
        Command::Tracks(TracksCommand::RenameFolder {
            folder: f,
            name: "ドラム".into(),
        }),
    );
    assert_eq!(last_step(m), Some(StepName::RenameFolder));
    assert_eq!(folders(m)[0].0, "ドラム");
    cmd(
        m,
        Command::Tracks(TracksCommand::UngroupFolder { folder: f }),
    );
    assert_eq!(last_step(m), Some(StepName::UngroupFolder));
    assert!(m.view().song.folders.is_empty());
    assert_eq!(order(m), [2, 1, 3, 4]);
    for _ in 0..4 {
        cmd(m, Command::Song(SongCommand::Undo));
    }
    assert_eq!(order(m), [1, 2, 3, 4]);
    assert_eq!(folders(m)[0].1, [2, 3]);
}

#[test]
fn folding_is_no_step_and_is_kept_in_the_session() {
    let m = &mut ready();
    tracks_song(m, 2);
    cmd(
        m,
        Command::Tracks(TracksCommand::GroupTracks { tracks: vec![1] }),
    );
    let f = folder_id(m);
    let before = m.view().song.undo_count;
    cmd(
        m,
        Command::Tracks(TracksCommand::FoldFolder {
            folder: f,
            folded: true,
        }),
    );
    assert!(m.view().song.folders[0].folded);
    assert_eq!(m.view().song.undo_count, before);
    cmd(
        m,
        Command::Tracks(TracksCommand::FoldFolder {
            folder: f,
            folded: false,
        }),
    );
    assert!(!m.view().song.folders[0].folded);
}

#[test]
fn the_mute_of_a_folder_silences_its_tracks_and_its_bus() {
    let m = &mut ready();
    tracks_song(m, 3);
    cmd(
        m,
        Command::Tracks(TracksCommand::GroupTracks { tracks: vec![1, 2] }),
    );
    let f = folder_id(m);
    let effects = cmd(
        m,
        Command::Tracks(TracksCommand::ToggleFolderMute { folder: f }),
    );
    assert_eq!(last_step(m), Some(StepName::Mute));
    assert!(m.view().song.folders[0].muted);
    let silent = ops(&effects).into_iter().rev().find_map(|op| match op {
        EngineOp::SilentTracks { tracks } => Some(tracks),
        _ => None,
    });
    assert_eq!(silent, Some(vec![0, 1]));
    let silenced = ops(&effects).into_iter().any(|op| {
        matches!(op, EngineOp::Strip { strip: StripSeat::Folder(0), gain, .. } if gain == meloet_model::Gain::SILENT)
    });
    assert!(silenced);
    // The tracks' own M stays as it was.
    assert!(m.view().song.tracks.iter().all(|t| !t.muted));
    // Also while recording.
    cmd(
        m,
        Command::Transport(TransportCommand::SetCountIn { bars: 0 }),
    );
    cmd(m, Command::Transport(TransportCommand::Record));
    started(m);
    cmd(
        m,
        Command::Tracks(TracksCommand::ToggleFolderMute { folder: f }),
    );
    assert!(!m.view().song.folders[0].muted);
}

#[test]
fn the_solo_of_a_folder_is_the_solo_of_its_tracks() {
    let m = &mut ready();
    tracks_song(m, 3);
    cmd(
        m,
        Command::Tracks(TracksCommand::GroupTracks { tracks: vec![1, 2] }),
    );
    let f = folder_id(m);
    let before = m.view().song.undo_count;
    let effects = cmd(
        m,
        Command::Tracks(TracksCommand::ToggleFolderSolo { folder: f }),
    );
    assert_eq!(m.view().song.undo_count, before, "no step");
    assert!(m.view().song.folders[0].soloed);
    let soloed: Vec<bool> = m.view().song.tracks.iter().map(|t| t.soloed).collect();
    assert_eq!(soloed, [true, true, false]);
    let silent = ops(&effects).into_iter().rev().find_map(|op| match op {
        EngineOp::SilentTracks { tracks } => Some(tracks),
        _ => None,
    });
    assert_eq!(silent, Some(vec![2]));
    // One of them off: the folder's S is off, and pressing it solos both again.
    cmd(m, Command::Mixer(MixerCommand::ToggleSolo { track: 2 }));
    assert!(!m.view().song.folders[0].soloed);
    cmd(
        m,
        Command::Tracks(TracksCommand::ToggleFolderSolo { folder: f }),
    );
    assert!(m.view().song.folders[0].soloed);
    cmd(
        m,
        Command::Tracks(TracksCommand::ToggleFolderSolo { folder: f }),
    );
    assert!(m.view().song.tracks.iter().all(|t| !t.soloed));
}

#[test]
fn the_bus_has_a_strip_of_its_own() {
    let m = &mut ready();
    tracks_song(m, 2);
    cmd(
        m,
        Command::Tracks(TracksCommand::GroupTracks { tracks: vec![1, 2] }),
    );
    let f = folder_id(m);
    let strip = StripRef::Folder { id: f };
    cmd(
        m,
        Command::Mixer(MixerCommand::SetGain {
            strip,
            db: Some(-6.0),
            commit: true,
        }),
    );
    assert_eq!(last_step(m), Some(StepName::SetGain));
    assert_eq!(m.view().song.folders[0].gain_db, Some(-6.0));
    // An effect from the shelf into its first slot.
    cmd(
        m,
        Command::Shelf(ShelfCommand::OpenShelf {
            mode: meloet_protocol::ShelfMode::InsertEffect { strip, slot: 0 },
        }),
    );
    cmd(
        m,
        Command::Shelf(ShelfCommand::ShelfSelectEffect {
            effect: Some(EffectKind::Compressor),
        }),
    );
    let effects = cmd(m, Command::Shelf(ShelfCommand::ShelfConfirm));
    assert!(
        m.view().song.folders[0].slots[0].is_some(),
        "{:?}",
        m.view().shelf.mode
    );
    assert!(ops(&effects).into_iter().any(|op| matches!(
        op,
        EngineOp::Insert {
            strip: StripSeat::Folder(0),
            slot: 0,
            insert: Some(_)
        }
    )));
    let effects = cmd(
        m,
        Command::Effects(EffectsCommand::ToggleBypass {
            insert: InsertRef { strip, slot: 0 },
        }),
    );
    assert!(ops(&effects).into_iter().any(|op| matches!(
        op,
        EngineOp::Bypass {
            strip: StripSeat::Folder(0),
            slot: 0,
            bypassed: true
        }
    )));
    cmd(m, Command::Song(SongCommand::Undo));
    cmd(m, Command::Song(SongCommand::Undo));
    assert!(m.view().song.folders[0].slots[0].is_none());
    // The folder's strip names no key: no folder is ever heard by a compressor.
    let _ = StripId::Master;
}

#[test]
fn deleting_tracks_of_a_folder() {
    let m = &mut ready();
    tracks_song(m, 3);
    cmd(
        m,
        Command::Tracks(TracksCommand::GroupTracks { tracks: vec![2, 3] }),
    );
    cmd(m, Command::Tracks(TracksCommand::DeleteTrack { track: 2 }));
    assert_eq!(folders(m)[0].1, [3]);
    // The last one takes the folder with it, in the same step.
    let effects = cmd(m, Command::Tracks(TracksCommand::DeleteTrack { track: 3 }));
    assert!(m.view().song.folders.is_empty());
    assert!(ops(&effects).contains(&EngineOp::ClearFolder { folder: 0 }));
    cmd(m, Command::Song(SongCommand::Undo));
    assert_eq!(folders(m)[0].1, [3]);
    cmd(m, Command::Song(SongCommand::Undo));
    assert_eq!(folders(m)[0].1, [2, 3]);
}

#[test]
fn there_are_at_most_sixteen_folders_and_none_while_recording() {
    let m = &mut ready();
    tracks_song(m, 18);
    for track in 1..=16 {
        cmd(
            m,
            Command::Tracks(TracksCommand::GroupTracks {
                tracks: vec![track],
            }),
        );
    }
    assert_eq!(m.view().song.folders.len(), MAX_FOLDERS);
    assert!(m.play().folders_full());
    let before = m.view().song.undo_count;
    cmd(
        m,
        Command::Tracks(TracksCommand::GroupTracks { tracks: vec![17] }),
    );
    assert_eq!(m.view().song.undo_count, before);
    // Each folder has its own bus, and the meters come in the order of the folders.
    let seats = m.play().folder_seats();
    let mut sorted: Vec<usize> = seats.iter().map(|s| s.unwrap()).collect();
    sorted.sort();
    assert_eq!(sorted, (0..16).collect::<Vec<_>>());
    cmd(
        m,
        Command::Tracks(TracksCommand::UngroupFolder {
            folder: folder_id(m),
        }),
    );
    cmd(
        m,
        Command::Transport(TransportCommand::SetCountIn { bars: 0 }),
    );
    cmd(m, Command::Transport(TransportCommand::Record));
    started(m);
    let before = m.view().song.undo_count;
    cmd(
        m,
        Command::Tracks(TracksCommand::GroupTracks { tracks: vec![17] }),
    );
    cmd(
        m,
        Command::Tracks(TracksCommand::UngroupFolder {
            folder: folder_id(m),
        }),
    );
    assert_eq!(m.view().song.undo_count, before);
}

#[test]
fn the_export_and_each_track_of_it_go_through_the_folder() {
    let m = &mut ready();
    tracks_song(m, 3);
    cmd(
        m,
        Command::Tracks(TracksCommand::GroupTracks { tracks: vec![2, 3] }),
    );
    let doc = m.play().song().doc.clone();
    for solo in [None, Some(TrackId(2))] {
        let told = Told::of(&doc, solo, &Vec::new(), &[]);
        let mut routed: Vec<(usize, Option<usize>)> = (told.ops.iter())
            .filter_map(|op| match op {
                EngineOp::TrackFolder { seat, folder } => Some((*seat, *folder)),
                _ => None,
            })
            .collect();
        routed.sort();
        assert_eq!(routed, [(1, Some(0)), (2, Some(0))], "{solo:?}");
    }
    let _ = StripId::Master;
}
