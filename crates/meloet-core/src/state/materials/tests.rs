//! The rules of the shelf's materials.

use meloet_model::{ImportedAudio, NewAudio};
use meloet_protocol::{Command, ShelfCommand, ShelfMode, TransportCommand, WorkspaceCommand};

use super::*;
use crate::audiofiles::keeper::{AudioNews, Brought};
use crate::state::Input;

const Q: u64 = meloet_model::TICKS_PER_QUARTER;

fn cmd(m: &mut Model, command: impl Into<Command>) -> Vec<Effect> {
    m.handle(Input::Command(command.into()))
}

/// An absolute path on every OS.
const FOLDER: &str = if cfg!(windows) {
    "C:/home/someone/音の素材/ドラム"
} else {
    "/home/someone/音の素材/ドラム"
};

fn folder() -> PathBuf {
    PathBuf::from(FOLDER)
}

fn found(rel: &str, seconds: f64) -> Found {
    Found {
        path: folder().join(rel),
        rel: rel.to_owned(),
        frames: Some((seconds * 48_000.0) as u64),
        rate: 48_000,
        online_only: false,
    }
}

/// A file whose bytes are not on this PC: listed without being read.
fn in_the_cloud(rel: &str) -> Found {
    Found {
        frames: None,
        rate: 0,
        online_only: true,
        ..found(rel, 0.0)
    }
}

/// A stream open at 48 kHz, the shelf open, and one folder looked through.
fn model() -> Model {
    let mut m = crate::play::tests::ready().with_cache_dir(Some("/cache/meloet".into()));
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
    assert_eq!(
        cmd(&mut m, Command::Shelf(ShelfCommand::AddMaterialFolder)),
        [Effect::PickMaterialFolder]
    );
    let effects = m.handle(Input::MaterialFolderPicked(Some(folder())));
    let saved = effects.iter().find_map(|e| match e {
        Effect::SaveSettings(s) => Some(s.materials.clone()),
        _ => None,
    });
    assert_eq!(saved.unwrap().folders, [folder()]);
    let ticket = effects
        .iter()
        .find_map(|e| match e {
            Effect::ScanMaterials {
                ticket,
                folders,
                room,
            } => {
                assert_eq!((folders.as_slice(), *room), ([folder()].as_slice(), 5_000));
                Some(*ticket)
            }
            _ => None,
        })
        .expect("the folder is looked through");
    assert!(m.view().materials.scanning);
    m.handle(Input::MaterialsScan(ScanNews::Found {
        ticket,
        folder: folder(),
        files: vec![
            found("ループ/kickloop_120bpm.wav", 4.0),
            found("kick_tight_01.wav", 0.4),
            found("groove.wav", 8.0),
        ],
        done: false,
        missing: false,
    }));
    m.handle(Input::MaterialsScan(ScanNews::Over { ticket, cut: false }));
    m
}

fn id_of(m: &Model, rel: &str) -> u32 {
    (m.view().materials.items.iter())
        .find(|i| i.path == rel)
        .expect("listed")
        .id
}

fn asked(effects: &[Effect]) -> Option<(u64, TrialAsk)> {
    effects.iter().find_map(|e| match e {
        Effect::PrepareMaterial { ticket, ask } => Some((*ticket, ask.clone())),
        _ => None,
    })
}

fn played(effects: &[Effect]) -> Option<Arc<MaterialSound>> {
    effects.iter().find_map(|e| match e {
        Effect::PlayMaterial(sound) => Some(sound.clone()),
        _ => None,
    })
}

fn sound(frames: usize) -> Arc<MaterialSound> {
    Arc::new(MaterialSound::new(vec![0.1; frames], vec![0.1; frames]))
}

fn state(m: &Model) -> Option<MaterialTrial> {
    m.view().shelf.material.map(|p| p.state)
}

#[test]
fn the_list_is_in_the_order_of_places_with_what_the_names_say() {
    let m = model();
    let view = m.view().materials;
    assert!(!view.scanning && !view.cut);
    assert_eq!(view.folders.len(), 1);
    assert_eq!(view.folders[0].shown_path, FOLDER);
    let rels: Vec<&str> = view.items.iter().map(|i| i.path.as_str()).collect();
    assert_eq!(
        rels,
        [
            "groove.wav",
            "kick_tight_01.wav",
            "ループ/kickloop_120bpm.wav"
        ]
    );
    let looped = &view.items[2];
    assert_eq!(
        (looped.tempo_centi, looped.tempo_guessed),
        (Some(12_000), false)
    );
    assert_eq!(looped.length_ms, Some(4_000));
    assert_eq!(view.items[1].tempo_centi, None);
    assert!(
        view.items
            .iter()
            .all(|i| i.folder == view.folders[0].id && !i.star)
    );
    // Nothing of it is the song's.
    assert_eq!(m.play().undo_count(), 0);
}

#[test]
fn a_row_chosen_sounds_at_the_song_s_tempo_and_again_at_once() {
    let mut m = model();
    let id = id_of(&m, "ループ/kickloop_120bpm.wav");
    let effects = cmd(
        &mut m,
        Command::Shelf(ShelfCommand::SelectMaterial { material: Some(id) }),
    );
    let (ticket, ask) = asked(&effects).expect("a trial is made ready");
    assert_eq!(ask.path, folder().join("ループ/kickloop_120bpm.wav"));
    assert_eq!(ask.rate, 48_000);
    assert_eq!(ask.song_bpm, m.view().timeline.tempo_bpm);
    assert_eq!((ask.tempo, ask.guess, ask.play), (Some(120.0), false, true));
    assert_eq!(state(&m), Some(MaterialTrial::Loading));
    let made = sound(48_000);
    let effects = m.handle(Input::MaterialTrial(MaterialTrialNews {
        ticket,
        result: Ok(Trial {
            sound: Some(made.clone()),
            frames: Some(192_000),
            file_rate: 48_000,
            guessed: None,
        }),
    }));
    assert!(Arc::ptr_eq(&played(&effects).unwrap(), &made));
    assert_eq!(state(&m), Some(MaterialTrial::Playing));
    // ■: it stops, the row stays chosen.
    let effects = cmd(&mut m, Command::Shelf(ShelfCommand::StopMaterial));
    assert!(effects.contains(&Effect::Engine(crate::feed::EngineOp::StopSample)));
    assert_eq!(state(&m), Some(MaterialTrial::Stopped));
    // Chosen again: what was made sounds at once.
    let effects = cmd(
        &mut m,
        Command::Shelf(ShelfCommand::SelectMaterial { material: Some(id) }),
    );
    assert!(asked(&effects).is_none());
    assert!(Arc::ptr_eq(&played(&effects).unwrap(), &made));
    assert_eq!(m.play().undo_count(), 0);
}

#[test]
fn a_trial_is_over_after_its_length_and_ends_when_the_shelf_closes() {
    let mut m = model();
    let id = id_of(&m, "kick_tight_01.wav");
    let effects = cmd(
        &mut m,
        Command::Shelf(ShelfCommand::SelectMaterial { material: Some(id) }),
    );
    let (ticket, ask) = asked(&effects).unwrap();
    assert!(ask.guess, "a name without a tempo: the onsets are asked");
    m.handle(Input::MaterialTrial(MaterialTrialNews {
        ticket,
        result: Ok(Trial {
            sound: Some(sound(19_200)),
            frames: Some(19_200),
            file_rate: 48_000,
            guessed: Some(None),
        }),
    }));
    assert_eq!(state(&m), Some(MaterialTrial::Playing));
    let until = m.material_wake_us().expect("woken when it is over");
    assert!(m.wake_at_us().is_some_and(|w| w <= until));
    m.set_now(until, None);
    m.handle(Input::Tick);
    assert_eq!(state(&m), Some(MaterialTrial::Stopped));
    // The onsets kept no beat: it stays a one-shot, and is not asked again.
    let effects = cmd(
        &mut m,
        Command::Shelf(ShelfCommand::SelectMaterial { material: Some(id) }),
    );
    assert!(asked(&effects).is_none_or(|(_, ask)| !ask.guess));

    cmd(
        &mut m,
        Command::Workspace(WorkspaceCommand::ToggleBand {
            band: meloet_protocol::Band::Shelf,
        }),
    );
    assert_eq!(m.view().shelf.material, None);
}

#[test]
fn a_file_that_does_not_read_says_so() {
    let mut m = model();
    let id = id_of(&m, "groove.wav");
    let effects = cmd(
        &mut m,
        Command::Shelf(ShelfCommand::SelectMaterial { material: Some(id) }),
    );
    let (ticket, _) = asked(&effects).unwrap();
    m.handle(Input::MaterialTrial(MaterialTrialNews {
        ticket,
        result: Err(Problem::Unreadable),
    }));
    assert_eq!(state(&m), Some(MaterialTrial::Unreadable));
    assert_eq!(
        m.view().status.message,
        Some(StatusMessage::MaterialUnreadable {
            file: "groove.wav".into()
        })
    );
}

#[test]
fn a_star_is_a_setting_of_the_pc() {
    let mut m = model();
    let id = id_of(&m, "groove.wav");
    let effects = cmd(
        &mut m,
        Command::Shelf(ShelfCommand::ToggleMaterialStar { material: id }),
    );
    let saved = effects.iter().find_map(|e| match e {
        Effect::SaveSettings(s) => Some(s.materials.stars.clone()),
        _ => None,
    });
    assert_eq!(saved.unwrap(), [folder().join("groove.wav")]);
    assert!(
        m.view()
            .materials
            .items
            .iter()
            .any(|i| i.id == id && i.star)
    );
    cmd(
        &mut m,
        Command::Shelf(ShelfCommand::ToggleMaterialStar { material: id }),
    );
    assert!(m.view().materials.items.iter().all(|i| !i.star));
    assert_eq!(m.play().undo_count(), 0);
}

#[cfg(target_os = "linux")]
#[test]
fn a_file_or_folder_whose_name_json_cannot_hold_takes_no_star_and_is_not_added() {
    use std::os::unix::ffi::OsStringExt;
    let bytes = |b: &[u8]| PathBuf::from(std::ffi::OsString::from_vec(b.to_vec()));
    let mut m = model();
    let mut effects = Vec::new();
    m.rescan_materials(&mut effects);
    let ticket = (effects.iter())
        .find_map(|e| match e {
            Effect::ScanMaterials { ticket, .. } => Some(*ticket),
            _ => None,
        })
        .expect("a look is asked for");
    let mut name = folder().into_os_string().into_vec();
    name.extend(b"/\x83T\x83E.wav");
    m.handle(Input::MaterialsScan(ScanNews::Found {
        ticket,
        folder: folder(),
        files: vec![Found {
            path: bytes(&name),
            rel: "\u{FFFD}T\u{FFFD}E.wav".to_owned(),
            frames: Some(48_000),
            rate: 48_000,
            online_only: false,
        }],
        done: true,
        missing: false,
    }));
    m.handle(Input::MaterialsScan(ScanNews::Over { ticket, cut: false }));
    let id = id_of(&m, "\u{FFFD}T\u{FFFD}E.wav");
    let effects = cmd(
        &mut m,
        Command::Shelf(ShelfCommand::ToggleMaterialStar { material: id }),
    );
    assert!(effects.is_empty());
    assert!(m.view().materials.items.iter().all(|i| !i.star));
    assert!(m.material_settings().stars.is_empty());

    cmd(&mut m, Command::Shelf(ShelfCommand::AddMaterialFolder));
    let effects = m.handle(Input::MaterialFolderPicked(Some(bytes(b"/home/\xff"))));
    assert!(effects.is_empty());
    assert_eq!(m.material_settings().folders, [folder()]);
}

fn brought(name: &str, seconds: u64) -> Brought {
    Brought::In(ImportedAudio {
        audio: NewAudio {
            uid: [9; 16],
            file: name.to_owned(),
            frames: seconds * 48_000,
            sample_rate: 48_000,
            channels: 2,
            bits: None,
        },
        sha256: [9; 32],
        name: name.trim_end_matches(".wav").to_owned(),
    })
}

fn bring_asked(effects: &[Effect]) -> Option<(u64, Vec<PathBuf>)> {
    effects.iter().find_map(|e| match e {
        Effect::BringAudio { ticket, paths, .. } => Some((*ticket, paths.clone())),
        _ => None,
    })
}

#[test]
fn a_loop_placed_follows_the_song_s_tempo_as_one_step() {
    let mut m = model();
    let id = id_of(&m, "ループ/kickloop_120bpm.wav");
    let at = MaterialPlace {
        track: None,
        tick: 4 * Q,
    };
    let effects = cmd(
        &mut m,
        Command::Shelf(ShelfCommand::PlaceMaterial {
            material: id,
            at: Some(at),
        }),
    );
    let (ticket, paths) = bring_asked(&effects).expect("the file is copied in");
    assert_eq!(paths, [folder().join("ループ/kickloop_120bpm.wav")]);
    m.handle(Input::Audio(AudioNews::Brought {
        ticket,
        files: vec![brought("kickloop_120bpm.wav", 4)],
    }));
    assert_eq!(m.play().undo_count(), 1);
    let doc = &m.play().song().doc;
    let track = doc.tracks.last().unwrap();
    assert!(track.kind.is_vocal());
    let clip = &track.clips[0];
    assert!(clip.takes.shape().unwrap().follow);
    let take = &clip.active_audio().unwrap().take;
    let bpm = m.view().timeline.tempo_bpm;
    let want = fold_tempo(120.0, bpm);
    assert_eq!(take.sync.as_ref().map(|s| s.tempo.bpm()), Some(want));
    // Four seconds at its tempo are that many quarter notes, whatever the song's tempo.
    let quarters = 4.0 * want / 60.0;
    assert_eq!(clip.start, 4 * Q);
    assert_eq!(clip.end - clip.start, (quarters * Q as f64).ceil() as u64);
}

#[test]
fn a_loop_without_a_tempo_waits_for_its_onsets_before_it_is_placed() {
    let mut m = model();
    let id = id_of(&m, "groove.wav");
    let effects = cmd(
        &mut m,
        Command::Shelf(ShelfCommand::PlaceMaterial {
            material: id,
            at: None,
        }),
    );
    assert!(bring_asked(&effects).is_none());
    let (ticket, ask) = asked(&effects).expect("the onsets are looked for");
    assert_eq!((ask.guess, ask.play), (true, false));
    let effects = m.handle(Input::MaterialTrial(MaterialTrialNews {
        ticket,
        result: Ok(Trial {
            sound: None,
            frames: Some(384_000),
            file_rate: 48_000,
            guessed: Some(Tempo::from_centi(9_000)),
        }),
    }));
    assert!(bring_asked(&effects).is_some());
    let item = m
        .view()
        .materials
        .items
        .into_iter()
        .find(|i| i.id == id)
        .unwrap();
    assert_eq!((item.tempo_centi, item.tempo_guessed), (Some(9_000), true));
}

fn guess(ticket: u64, sound: Option<Arc<MaterialSound>>, centi: Option<u32>) -> Input {
    Input::MaterialTrial(MaterialTrialNews {
        ticket,
        result: Ok(Trial {
            sound,
            frames: Some(384_000),
            file_rate: 48_000,
            guessed: centi.map(Tempo::from_centi),
        }),
    })
}

fn place_at_the_line(m: &mut Model, material: u32) -> Vec<Effect> {
    let at = None;
    cmd(
        m,
        Command::Shelf(ShelfCommand::PlaceMaterial { material, at }),
    )
}

/// Where the clip of the file brought in under `ticket` starts.
fn placed_at(m: &mut Model, ticket: u64) -> u64 {
    m.handle(Input::Audio(AudioNews::Brought {
        ticket,
        files: vec![brought("groove.wav", 8)],
    }));
    let doc = &m.play().song().doc;
    doc.tracks.last().unwrap().clips[0].start
}

#[test]
fn a_material_that_waits_for_its_tempo_goes_where_the_play_line_was_at_enter() {
    use crate::play::tests::hear;
    use meloet_protocol::TransportState::Playing;
    let mut m = model();
    let id = id_of(&m, "groove.wav");
    cmd(&mut m, Command::Transport(TransportCommand::PlayStop));
    hear(&mut m, 1_000_000, 2.0 * Q as f64, Playing, 0);
    let pressed = m.play().play_line_tick();
    assert_eq!(pressed, 2 * Q);
    let (ticket, _) = asked(&place_at_the_line(&mut m, id)).expect("the onsets are looked for");
    hear(&mut m, 1_400_000, 3.5 * Q as f64, Playing, 0);
    assert_ne!(m.play().play_line_tick(), pressed);
    let effects = m.handle(guess(ticket, None, Some(9_000)));
    let (bring, _) = bring_asked(&effects).expect("placed once the tempo is known");
    assert_eq!(placed_at(&mut m, bring), pressed);
}

#[test]
fn a_material_whose_tempo_comes_during_a_recording_is_placed_when_the_recording_ends() {
    use crate::play::tests::{report, started};
    use crate::play::{Heard, RecordReport};
    use meloet_protocol::TransportState::Recording;
    let mut m = model();
    let id = id_of(&m, "groove.wav");
    cmd(
        &mut m,
        Command::Transport(TransportCommand::Locate { tick: 8 * Q }),
    );
    let (ticket, _) = asked(&place_at_the_line(&mut m, id)).expect("the onsets are looked for");
    cmd(&mut m, Command::Transport(TransportCommand::Record));
    started(&mut m);
    let effects = m.handle(guess(ticket, None, Some(9_000)));
    assert!(bring_asked(&effects).is_none(), "not while recording");
    let (t_us, tick, lap) = (2_000_000, 13.0 * Q as f64, 0);
    let state = Recording;
    m.set_now(t_us, Some(Heard { tick, state, lap }));
    let mut effects = cmd(&mut m, Command::Transport(TransportCommand::Record));
    effects.extend(report(&mut m, RecordReport::Stopped { t_us, tick, lap }));
    let (bring, _) = bring_asked(&effects).expect("placed when the recording is over");
    assert!(bring_asked(&m.handle(Input::Tick)).is_none(), "once");
    assert_eq!(placed_at(&mut m, bring), 8 * Q);
}

#[test]
fn a_material_that_waits_for_its_tempo_is_not_placed_in_another_song() {
    let mut m = model();
    let id = id_of(&m, "groove.wav");
    let (ticket, _) = asked(&place_at_the_line(&mut m, id)).expect("the onsets are looked for");
    let other = crate::play::tests::song_of(1);
    crate::play::tests::open_song(&mut m, other);
    let effects = m.handle(guess(ticket, None, Some(9_000)));
    assert!(bring_asked(&effects).is_none());
    assert!(bring_asked(&m.handle(Input::Tick)).is_none());
}

#[test]
fn a_new_look_keeps_what_was_learned_of_a_file_that_is_still_there() {
    let mut m = model();
    let id = id_of(&m, "groove.wav");
    let effects = cmd(
        &mut m,
        Command::Shelf(ShelfCommand::SelectMaterial { material: Some(id) }),
    );
    let (ticket, _) = asked(&effects).unwrap();
    m.handle(guess(ticket, Some(sound(48_000 * 8)), Some(9_000)));
    let tempo = |m: &Model| {
        let items = m.view().materials.items;
        let item = items.iter().find(|i| i.id == id).unwrap();
        (item.tempo_centi, item.tempo_guessed, item.length_ms)
    };
    assert_eq!(tempo(&m), (Some(9_000), true, Some(8_000)));

    let effects = cmd(&mut m, Command::Shelf(ShelfCommand::RescanMaterials));
    let ticket = effects
        .iter()
        .find_map(|e| match e {
            Effect::ScanMaterials { ticket, .. } => Some(*ticket),
            _ => None,
        })
        .unwrap();
    // In two parts, and this time the look does not know the length.
    let unread = Found {
        frames: None,
        ..found("groove.wav", 8.0)
    };
    for (files, done) in [
        (vec![found("kick_tight_01.wav", 0.4)], false),
        (vec![unread], true),
    ] {
        m.handle(Input::MaterialsScan(ScanNews::Found {
            ticket,
            folder: folder(),
            files,
            done,
            missing: false,
        }));
    }
    m.handle(Input::MaterialsScan(ScanNews::Over { ticket, cut: false }));
    assert_eq!(tempo(&m), (Some(9_000), true, Some(8_000)));
    // Enter places it at once: nothing is looked for again.
    let effects = place_at_the_line(&mut m, id);
    assert!(asked(&effects).is_none() && bring_asked(&effects).is_some());
}

#[test]
fn enter_on_a_row_that_sounds_and_has_no_tempo_yet_ends_the_sound() {
    use crate::feed::EngineOp;
    let mut m = model();
    let id = id_of(&m, "groove.wav");
    let effects = cmd(
        &mut m,
        Command::Shelf(ShelfCommand::SelectMaterial { material: Some(id) }),
    );
    let (ticket, _) = asked(&effects).unwrap();
    // It sounds, and its onsets were not said.
    m.handle(guess(ticket, Some(sound(48_000 * 8)), None));
    assert_eq!(state(&m), Some(MaterialTrial::Playing));
    let effects = place_at_the_line(&mut m, id);
    assert!(asked(&effects).is_some_and(|(_, ask)| ask.guess && !ask.play));
    assert!(effects.contains(&Effect::Engine(EngineOp::StopSample)));
    assert_eq!(state(&m), Some(MaterialTrial::Stopped));
}

#[test]
fn nothing_while_recording() {
    let mut m = model();
    let id = id_of(&m, "groove.wav");
    cmd(&mut m, Command::Transport(TransportCommand::Record));
    assert!(m.play().busy());
    assert!(
        asked(&cmd(
            &mut m,
            Command::Shelf(ShelfCommand::SelectMaterial { material: Some(id) })
        ))
        .is_none()
    );
    let effects = cmd(
        &mut m,
        Command::Shelf(ShelfCommand::PlaceMaterial {
            material: id,
            at: None,
        }),
    );
    assert!(bring_asked(&effects).is_none() && asked(&effects).is_none());
}

#[test]
fn a_folder_taken_off_takes_its_materials_and_a_new_look_replaces_what_was_found() {
    let mut m = model();
    let effects = cmd(&mut m, Command::Shelf(ShelfCommand::RescanMaterials));
    let ticket = effects
        .iter()
        .find_map(|e| match e {
            Effect::ScanMaterials { ticket, .. } => Some(*ticket),
            _ => None,
        })
        .unwrap();
    // Until the folder is told of again, what was found stays.
    assert_eq!(m.view().materials.items.len(), 3);
    m.handle(Input::MaterialsScan(ScanNews::Found {
        ticket,
        folder: folder(),
        files: vec![found("kick_tight_01.wav", 0.4)],
        done: true,
        missing: false,
    }));
    m.handle(Input::MaterialsScan(ScanNews::Over { ticket, cut: true }));
    let view = m.view().materials;
    assert_eq!(view.items.len(), 1);
    assert!(view.cut);
    let folder_id = view.folders[0].id;
    let effects = cmd(
        &mut m,
        Command::Shelf(ShelfCommand::RemoveMaterialFolder { folder: folder_id }),
    );
    assert!(
        effects
            .iter()
            .any(|e| matches!(e, Effect::SaveSettings(s) if s.materials.folders.is_empty()))
    );
    let view = m.view().materials;
    assert!(view.folders.is_empty() && view.items.is_empty());
}

#[test]
fn the_folders_and_stars_are_kept_and_looked_through_after_the_greeting() {
    let settings = crate::settings::Settings {
        materials: MaterialSettings {
            folders: vec![folder()],
            stars: vec![folder().join("groove.wav")],
        },
        ..crate::settings::Settings::default()
    };
    let mut m = Model::new(settings);
    let effects = m.handle(Input::ScreenUp);
    assert!(
        effects
            .iter()
            .any(|e| matches!(e, Effect::ScanMaterials { folders, .. } if *folders == [folder()]))
    );
    assert_eq!(m.material_settings().stars, [folder().join("groove.wav")]);
    // Only once.
    let again = m.handle(Input::ScreenUp);
    assert!(
        !again
            .iter()
            .any(|e| matches!(e, Effect::ScanMaterials { .. }))
    );
}

#[test]
fn a_plain_number_is_read_as_a_tempo_once_the_length_is_known() {
    let mut m = model();
    let effects = cmd(&mut m, Command::Shelf(ShelfCommand::RescanMaterials));
    let ticket = effects
        .iter()
        .find_map(|e| match e {
            Effect::ScanMaterials { ticket, .. } => Some(*ticket),
            _ => None,
        })
        .unwrap();
    let mp3 = Found {
        path: folder().join("bass_96.mp3"),
        rel: "bass_96.mp3".into(),
        frames: None,
        rate: 44_100,
        online_only: false,
    };
    m.handle(Input::MaterialsScan(ScanNews::Found {
        ticket,
        folder: folder(),
        files: vec![mp3],
        done: true,
        missing: false,
    }));
    let id = id_of(&m, "bass_96.mp3");
    let item = |m: &Model| {
        (m.view().materials.items.into_iter())
            .find(|i| i.id == id)
            .unwrap()
    };
    assert_eq!((item(&m).tempo_centi, item(&m).length_ms), (None, None));
    let effects = cmd(
        &mut m,
        Command::Shelf(ShelfCommand::SelectMaterial { material: Some(id) }),
    );
    let (ticket, ask) = asked(&effects).unwrap();
    assert!(ask.guess);
    m.handle(Input::MaterialTrial(MaterialTrialNews {
        ticket,
        result: Ok(Trial {
            sound: Some(sound(480)),
            frames: Some(441_000),
            file_rate: 44_100,
            guessed: Some(None),
        }),
    }));
    // Ten seconds are 16 beats at 96.
    let read = item(&m);
    assert_eq!((read.tempo_centi, read.tempo_guessed), (Some(9_600), false));
    assert_eq!(read.length_ms, Some(10_000));
}

/// A new look finds `files` in the folder.
fn looked(m: &mut Model, files: Vec<Found>) {
    let effects = cmd(m, Command::Shelf(ShelfCommand::RescanMaterials));
    let ticket = (effects.iter())
        .find_map(|e| match e {
            Effect::ScanMaterials { ticket, .. } => Some(*ticket),
            _ => None,
        })
        .expect("a look is asked for");
    m.handle(Input::MaterialsScan(ScanNews::Found {
        ticket,
        folder: folder(),
        files,
        done: true,
        missing: false,
    }));
    m.handle(Input::MaterialsScan(ScanNews::Over { ticket, cut: false }));
}

fn row(m: &Model, rel: &str) -> MaterialView {
    (m.view().materials.items.into_iter())
        .find(|i| i.path == rel)
        .expect("listed")
}

#[test]
fn a_file_only_in_the_cloud_is_marked_and_trying_it_says_windows_fetches_it() {
    let mut m = model();
    looked(
        &mut m,
        vec![
            found("kick_tight_01.wav", 0.4),
            in_the_cloud("pad_Am_90bpm.wav"),
        ],
    );
    let pad = row(&m, "pad_Am_90bpm.wav");
    assert!(pad.online_only);
    assert!(!row(&m, "kick_tight_01.wav").online_only);
    // What its name says, and no length: nothing was read.
    assert_eq!(pad.length_ms, None);
    assert_eq!((pad.tempo_centi, pad.tempo_guessed), (Some(9_000), false));
    let a_minor = MaterialKey {
        root: 9,
        minor: true,
    };
    assert_eq!(pad.key, Some(a_minor));
    let fetched = Some(StatusMessage::MaterialOnlineOnly);
    assert_ne!(m.view().status.message, fetched, "listing it says nothing");

    // Chosen, it is read as any file is, and the status line says Windows fetches it.
    let material = Some(pad.id);
    let effects = cmd(
        &mut m,
        Command::Shelf(ShelfCommand::SelectMaterial { material }),
    );
    let (ticket, ask) = asked(&effects).expect("a trial is made ready");
    assert_eq!(ask.path, folder().join("pad_Am_90bpm.wav"));
    assert_eq!(state(&m), Some(MaterialTrial::Loading));
    assert_eq!(m.view().status.message, fetched);
    // Read, it is on this PC: no mark, and its length.
    m.handle(Input::MaterialTrial(MaterialTrialNews {
        ticket,
        result: Ok(Trial {
            sound: Some(sound(48_000)),
            frames: Some(4 * 48_000),
            file_rate: 48_000,
            guessed: None,
        }),
    }));
    let pad = row(&m, "pad_Am_90bpm.wav");
    assert!(!pad.online_only);
    assert_eq!(pad.length_ms, Some(4_000));

    // A row on this PC says nothing of the cloud.
    let material = Some(row(&m, "kick_tight_01.wav").id);
    let effects = cmd(
        &mut m,
        Command::Shelf(ShelfCommand::SelectMaterial { material }),
    );
    assert!(asked(&effects).is_some());
    assert_ne!(m.view().status.message, fetched);
}

#[test]
fn a_file_only_in_the_cloud_placed_says_so_and_is_on_this_pc_once_it_is_in() {
    let mut m = model();
    looked(
        &mut m,
        vec![
            in_the_cloud("pad_Am_90bpm.wav"),
            in_the_cloud("ride_Am_90bpm.wav"),
        ],
    );
    let place = |m: &mut Model, rel: &str| {
        let material = row(m, rel).id;
        let at = Some(MaterialPlace {
            track: None,
            tick: 4 * Q,
        });
        let effects = cmd(
            m,
            Command::Shelf(ShelfCommand::PlaceMaterial { material, at }),
        );
        bring_asked(&effects).expect("copied in as any file is")
    };
    let (ticket, paths) = place(&mut m, "pad_Am_90bpm.wav");
    assert_eq!(paths, [folder().join("pad_Am_90bpm.wav")]);
    assert_eq!(
        m.view().status.message,
        Some(StatusMessage::MaterialOnlineOnly)
    );
    assert!(row(&m, "pad_Am_90bpm.wav").online_only, "until it is in");
    m.handle(Input::Audio(AudioNews::Brought {
        ticket,
        files: vec![brought("pad_Am_90bpm.wav", 4)],
    }));
    assert!(!row(&m, "pad_Am_90bpm.wav").online_only);
    assert_eq!(m.play().undo_count(), 1);

    // One that could not be brought in (no network) stays marked.
    let (ticket, _) = place(&mut m, "ride_Am_90bpm.wav");
    m.handle(Input::Audio(AudioNews::Brought {
        ticket,
        files: vec![Brought::Unreadable(
            "ride_Am_90bpm.wav".into(),
            crate::audiofiles::decode::Unread::NotCopied,
        )],
    }));
    assert!(row(&m, "ride_Am_90bpm.wav").online_only);
}
