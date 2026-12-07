//! Plugins through the whole core, with the real `meloet-plughost` and its fake plugins: on
//! a track, in an insert slot, saved with the song and back when it is opened, stopped,
//! loaded again and taken out.

#[path = "../../tests/plughost/mod.rs"]
pub(super) mod plughost;

use crate::seen::*;
use std::path::{Path, PathBuf};
use std::time::Duration;

use meloet_protocol::{
    AppState, EffectRef, InsertEffectView, InsertRef, InstrumentKind, PluginSlotRef, PluginState,
    ShelfMode, SongFile, SoundRef, SoundView, StatusMessage, StripRef,
};

use super::*;
use crate::plugins::hosts::{ProcessInfo, wait};
use meloet_protocol::EffectsCommand;
use meloet_protocol::PluginsCommand;
use meloet_protocol::ShelfCommand;
use meloet_protocol::SongCommand;
use meloet_protocol::TracksCommand;
use plughost::wait_for;

pub(super) const PATIENCE: Duration = Duration::from_secs(60);
const SINE: &str = "lv2:urn:meloet:fake:sine";
const PASS: &str = "lv2:urn:meloet:fake:pass";
/// The fake sine's one parameter.
const LEVEL: u32 = 0;

pub(super) fn options(root: &Path) -> CoreOptions {
    let bundle = root.join("lv2/found.lv2");
    std::fs::create_dir_all(&bundle).unwrap();
    std::fs::write(bundle.join("plugin.so"), [0u8; 16]).unwrap();
    CoreOptions {
        config_dir: Some(root.join("config")),
        songs_dir: Some(root.join("songs")),
        plugins: Some(PluginOptions {
            host_exe: plughost::exe(),
            cache_dir: Some(root.join("cache")),
            usual_places: vec![root.join("lv2")],
            scan_timeout: Duration::from_secs(20),
            child_env: plughost::fake_env(),
            wait_for_screen: false,
            wine: None,
        }),
        ..CoreOptions::offline()
    }
}

pub(super) fn state_when(core: &Core, what: &str, done: impl Fn(&AppState) -> bool) -> AppState {
    wait_for(PATIENCE, || Some(core.snapshot().state).filter(|s| done(s)))
        .unwrap_or_else(|| panic!("{what}: {:#?}", core.snapshot().state.shelf))
}

pub(super) fn plugin_of(state: &AppState, track: usize) -> Option<PluginState> {
    match &state.song.tracks.get(track)?.sound {
        SoundView::Plugin(p) => Some(p.state),
        _ => None,
    }
}

fn master_plugin(state: &AppState) -> Option<PluginState> {
    match &state.song.master.slots[3].as_ref()?.effect {
        InsertEffectView::Plugin(p) => Some(p.state),
        InsertEffectView::Builtin { .. } => None,
    }
}

impl Core {
    pub(super) fn processes(&self) -> Vec<ProcessInfo> {
        self.peek(|w| w.plugins.as_ref().unwrap().hosts.processes())
    }

    /// The slot of the plugin that is the instrument of the song's track at `index`.
    pub(super) fn track_plugin(&self, index: usize) -> SlotId {
        self.peek(move |w| {
            let track = w.model.view().song.tracks[index].id;
            let place = PluginPlace::Instrument(meloet_model::TrackId(track));
            let tickets = w.model.plugin_tickets();
            let (_, ticket) = tickets.iter().find(|(p, _)| *p == place).expect("loaded");
            w.plugins.as_ref().unwrap().ids[ticket].0
        })
    }

    fn level(&self, id: SlotId) -> f64 {
        self.peek(move |w| {
            let hosts = &w.plugins.as_ref().unwrap().hosts;
            wait(|done| hosts.param(id, LEVEL, done)).unwrap().0
        })
    }
}

pub(super) fn kill(pid: u32) {
    let killed = std::process::Command::new("kill")
        .args(["-9", &pid.to_string()])
        .status();
    assert!(killed.is_ok_and(|s| s.success()), "kill {pid}");
}

#[test]
fn plugins_on_a_track_and_in_a_slot_are_saved_come_back_stop_and_are_loaded_again() {
    let root = meloet_testkit::temp_dir("plug-song");
    let core = Core::start(options(&root));
    let pick: Arc<Mutex<Option<PathBuf>>> = Arc::default();
    let (shell_core, shell_pick) = (core.tx.clone(), pick.clone());
    core.set_shell(Box::new(move |request| {
        let input = match request {
            ShellRequest::PickSongFile { .. } => Input::SongFilePicked(lock(&shell_pick).clone()),
            // Save pressed with what the window filled in.
            ShellRequest::PickSaveAs { folder, name } => {
                Input::SaveAsPicked(folder.map(|folder| folder.join(name)))
            }
            _ => return,
        };
        let _ = shell_core.send(Msg::Input(input, None));
    }));
    let state = state_when(&core, "the scan", |s| s.library.plugins.len() == 2);
    let names: Vec<&str> = (state.library.plugins.iter())
        .map(|row| row.name.as_str())
        .collect();
    assert_eq!(names, ["Fake Pass", "Fake Sine"]);

    // A new track with the fake sine: read first, then tried, then the track's own.
    let sine = SoundRef::Plugin { key: SINE.into() };
    core.send(Command::Shelf(ShelfCommand::OpenShelf {
        mode: ShelfMode::NewTrack,
    }));
    core.send(Command::Shelf(ShelfCommand::ShelfSelectSound {
        sound: Some(sine.clone()),
    }));
    state_when(&core, "the sine is read", |s| {
        s.shelf.selected_sound == Some(sine.clone()) && s.shelf.loading_sound.is_none()
    });
    core.send(Command::Shelf(ShelfCommand::ShelfConfirm));
    let state = core.snapshot().state;
    assert_eq!(state.song.tracks[1].name, "Fake Sine");
    assert_eq!(plugin_of(&state, 1), Some(PluginState::Ready));

    // The effect on the master.
    let strip = StripRef::Master;
    core.send(Command::Shelf(ShelfCommand::OpenShelf {
        mode: ShelfMode::InsertEffect { strip, slot: 3 },
    }));
    core.send(Command::Shelf(ShelfCommand::ShelfChooseEffect {
        effect: Some(EffectRef::Plugin { key: PASS.into() }),
    }));
    core.send(Command::Shelf(ShelfCommand::ShelfConfirm));
    state_when(&core, "the effect is read", |s| {
        master_plugin(s) == Some(PluginState::Ready)
    });
    let processes = core.processes();
    assert_eq!(
        processes.len(),
        2,
        "one process for each plugin: {processes:?}"
    );

    // The person turns the sine down (here: over the socket, as the plugin's window would).
    let id = core.track_plugin(1);
    assert_eq!(core.level(id), 0.5);
    core.peek(move |w| {
        let hosts = &w.plugins.as_ref().unwrap().hosts;
        wait(|done| hosts.set_param(id, LEVEL, 0.25, done)).unwrap();
    });

    // Saved: the states the plugins have now are in the file, and the core did not wait.
    core.send(Command::Song(SongCommand::SaveSong));
    let state = state_when(&core, "saved", |s| s.song.file == SongFile::Saved);
    let path = root.join("songs").join(&state.song.name);
    let path = path.join(format!(
        "{}.{}",
        state.song.name,
        meloet_songfile::EXTENSION
    ));
    let saved = meloet_songfile::read(&path).expect("the song reads");
    let level = |song: &Song| match &song.doc.tracks[1].instrument {
        InstrumentRef::Plugin(p) => p.state.to_vec(),
        other => panic!("{other:?}"),
    };
    assert_eq!(
        level(&saved),
        0.25f64.to_le_bytes(),
        "the state at the save"
    );
    assert!(
        saved.doc.master.inserts[3]
            .as_ref()
            .unwrap()
            .plugin_ref()
            .is_some()
    );

    // A new song: the engine hands the plugins back and their processes end.
    core.send(Command::Song(SongCommand::NewSong));
    wait_for(PATIENCE, || core.processes().is_empty().then_some(()))
        .unwrap_or_else(|| panic!("the processes stay: {:?}", core.processes()));
    for process in &processes {
        wait_for(PATIENCE, || (!plughost::alive(process.pid)).then_some(()))
            .unwrap_or_else(|| panic!("{} is still there", process.pid));
    }

    // Opened: both are loaded again, the sine with the level it was saved with.
    *lock(&pick) = Some(path);
    core.send(Command::Song(SongCommand::OpenSong));
    let state = state_when(&core, "opened", |s| {
        plugin_of(s, 1) == Some(PluginState::Ready) && master_plugin(s) == Some(PluginState::Ready)
    });
    assert_eq!(state.song.tracks[1].stand_in, None);
    assert!(state.shelf.missing.is_empty());
    let id = core.track_plugin(1);
    assert_eq!(core.level(id), 0.25);

    // The sine's process is killed: said, and the track's plugin is stopped.
    let track = state.song.tracks[1].id;
    let slot = PluginSlotRef::Instrument { track };
    let pid_of = |core: &Core| {
        let processes = core.processes();
        processes
            .iter()
            .find(|p| p.key.to_string() == SINE)
            .unwrap()
            .pid
    };
    kill(pid_of(&core));
    let state = state_when(&core, "stopped", |s| {
        plugin_of(s, 1) == Some(PluginState::Stopped)
    });
    let stopped = StatusMessage::PluginStopped {
        name: "Fake Sine".into(),
        slot,
    };
    assert_eq!(state.status.message, Some(stopped));
    assert_eq!(
        master_plugin(&state),
        Some(PluginState::Ready),
        "another process"
    );

    // "もう一度読みこむ": a new process, with what was remembered of it.
    core.send(Command::Plugins(PluginsCommand::ReloadPlugin { slot }));
    state_when(&core, "loaded again", |s| {
        plugin_of(s, 1) == Some(PluginState::Ready)
    });
    assert_eq!(core.level(core.track_plugin(1)), 0.25);
    assert!(!matches!(
        core.snapshot().state.status.message,
        Some(StatusMessage::PluginStopped { .. })
    ));

    // Stopped again and "外す": the track sounds as the sine wave, as one step; undo loads
    // the plugin again as the song has it.
    kill(pid_of(&core));
    state_when(&core, "stopped again", |s| {
        plugin_of(s, 1) == Some(PluginState::Stopped)
    });
    core.send(Command::Plugins(PluginsCommand::RemovePlugin { slot }));
    let state = core.snapshot().state;
    assert_eq!(state.song.tracks[1].instrument(), InstrumentKind::Sine);
    assert_eq!(state.song.tracks[1].name, "Fake Sine", "the name stays");
    core.send(Command::Song(SongCommand::Undo));
    state_when(&core, "back", |s| {
        plugin_of(s, 1) == Some(PluginState::Ready)
    });
    assert_eq!(core.level(core.track_plugin(1)), 0.25);

    // The effect is taken out: its process ends, the sine's stays.
    let insert = InsertRef { strip, slot: 3 };
    core.send(Command::Effects(EffectsCommand::RemoveEffect { insert }));
    wait_for(PATIENCE, || (core.processes().len() == 1).then_some(()))
        .unwrap_or_else(|| panic!("{:?}", core.processes()));
    let left: Vec<u32> = core.processes().iter().map(|p| p.pid).collect();
    drop(core);
    assert!(
        left.iter().all(|pid| !plughost::alive(*pid)),
        "none is left"
    );
    let _ = std::fs::remove_dir_all(root);
}

pub(super) const SURGE_BUNDLE: &str = "/usr/lib/vst3/Surge XT.vst3";

/// What a rendered note is told by: how loud it is and how often it crosses zero upwards.
#[derive(Debug, Clone, Copy)]
struct Heard {
    rms: f32,
    hz: f32,
}

impl Core {
    /// Plays middle C on the song's track at `index` through the engine (no stream runs: the
    /// blocks are run here, each within its real time) and tells what came out.
    fn hear(&self, index: usize) -> Heard {
        self.peek(move |w| {
            let seat = w.model.track_seats()[index].expect("a seat");
            let on = EngineCommand::Audition {
                track: seat,
                keys: Chord::new(&[60]),
                velocity: 100,
            };
            assert!(w.audio.handle.send(on).is_ok());
            let rate = w.audio.handle.meters().sample_rate() as f32;
            let mut out = [0.0f32; 512];
            let mut left = Vec::new();
            let mut block = |w: &mut Worker, keep: bool| {
                let now = monotonic_us();
                let timing = meloet_engine::BlockTiming {
                    callback_us: now,
                    playback_us: now + 10_000,
                };
                let engine = w.audio.engine.as_mut().expect("no stream has it");
                engine.process(&mut out, timing);
                if keep {
                    left.extend(out.iter().step_by(2).copied());
                }
                std::thread::sleep(Duration::from_micros(5_333));
            };
            // The attack is left out; then about half a second.
            for n in 0..120 {
                block(w, n >= 30);
            }
            assert!(w.audio.handle.send(EngineCommand::AuditionOff).is_ok());
            for _ in 0..200 {
                block(w, false);
            }
            let rms = (left.iter().map(|v| v * v).sum::<f32>() / left.len() as f32).sqrt();
            let ups = (left.windows(2))
                .filter(|pair| pair[0] < 0.0 && pair[1] >= 0.0)
                .count();
            Heard {
                rms,
                hz: ups as f32 * rate / left.len() as f32,
            }
        })
    }
}

/// The real Surge XT (VST3) on a track: what the person changed in it is in the saved song,
/// and the song opened again sounds the same.
#[test]
#[ignore = "needs Surge XT (VST3)"]
fn surge_xt_sounds_the_same_after_the_song_is_saved_and_opened() {
    assert!(Path::new(SURGE_BUNDLE).is_dir(), "no {SURGE_BUNDLE}");
    let root = meloet_testkit::temp_dir("plug-surge");
    // A place with nothing but Surge XT: the scan of every plugin of this PC takes a minute.
    std::fs::create_dir_all(root.join("vst3")).unwrap();
    std::os::unix::fs::symlink(SURGE_BUNDLE, root.join("vst3/Surge XT.vst3")).unwrap();
    let core = Core::start(CoreOptions {
        config_dir: Some(root.join("config")),
        songs_dir: Some(root.join("songs")),
        plugins: Some(PluginOptions {
            host_exe: plughost::exe(),
            cache_dir: Some(root.join("cache")),
            usual_places: vec![root.join("vst3")],
            scan_timeout: Duration::from_secs(30),
            child_env: Vec::new(),
            wait_for_screen: false,
            wine: None,
        }),
        ..CoreOptions::offline()
    });
    let pick: Arc<Mutex<Option<PathBuf>>> = Arc::default();
    let (shell_core, shell_pick) = (core.tx.clone(), pick.clone());
    core.set_shell(Box::new(move |request| {
        let input = match request {
            ShellRequest::PickSongFile { .. } => Input::SongFilePicked(lock(&shell_pick).clone()),
            // Save pressed with what the window filled in.
            ShellRequest::PickSaveAs { folder, name } => {
                Input::SaveAsPicked(folder.map(|folder| folder.join(name)))
            }
            _ => return,
        };
        let _ = shell_core.send(Msg::Input(input, None));
    }));
    let state = state_when(&core, "the scan", |s| {
        s.library.plugins.iter().any(|row| row.name == "Surge XT")
    });
    let row = (state.library.plugins.iter())
        .find(|row| row.name == "Surge XT")
        .unwrap();
    assert!(row.key.starts_with("vst3:"), "{row:?}");
    let surge = SoundRef::Plugin {
        key: row.key.clone(),
    };

    core.send(Command::Shelf(ShelfCommand::OpenShelf {
        mode: ShelfMode::NewTrack,
    }));
    core.send(Command::Shelf(ShelfCommand::ShelfSelectSound {
        sound: Some(surge.clone()),
    }));
    state_when(&core, "Surge XT is read", |s| {
        s.shelf.selected_sound == Some(surge.clone()) && s.shelf.loading_sound.is_none()
    });
    core.send(Command::Shelf(ShelfCommand::ShelfConfirm));
    let state = core.snapshot().state;
    assert_eq!(state.song.tracks[1].name, "Surge XT");
    assert_eq!(plugin_of(&state, 1), Some(PluginState::Ready));
    let first = core.hear(1);
    eprintln!("as it starts: {first:?}");
    assert!(first.rms > 0.01, "Surge XT sounds: {first:?}");

    // The person makes another sound of it: an octave up and quieter.
    let id = core.track_plugin(1);
    let count = core.peek(move |w| {
        let hosts = &w.plugins.as_ref().unwrap().hosts;
        let params = wait(|done| hosts.params(id, done)).unwrap();
        let find = |name: &str| {
            let found = params.iter().find(|p| p.name == name);
            found.map(|p| p.id).unwrap_or_else(|| {
                let names: Vec<&str> = params.iter().map(|p| p.name.as_str()).take(80).collect();
                panic!("no parameter {name} in {names:?}")
            })
        };
        let (octave, volume) = (find("A Octave"), find("Global Volume"));
        wait(|done| hosts.set_param(id, octave, 1.0, done)).unwrap();
        wait(|done| hosts.set_param(id, volume, 0.5, done)).unwrap();
        params.len()
    });
    eprintln!("{count} parameters");
    let changed = core.hear(1);
    eprintln!("changed: {changed:?}");
    assert!(changed.hz > first.hz * 1.5, "higher: {first:?} {changed:?}");
    assert!(
        changed.rms < first.rms * 0.8,
        "quieter: {first:?} {changed:?}"
    );

    core.send(Command::Song(SongCommand::SaveSong));
    let state = state_when(&core, "saved", |s| s.song.file == SongFile::Saved);
    let path = root.join("songs").join(&state.song.name);
    let path = path.join(format!(
        "{}.{}",
        state.song.name,
        meloet_songfile::EXTENSION
    ));
    let saved = meloet_songfile::read(&path).expect("the song reads");
    let InstrumentRef::Plugin(in_file) = &saved.doc.tracks[1].instrument else {
        panic!("no plugin in the file");
    };
    eprintln!("the state in the file: {} bytes", in_file.state.len());
    assert!(in_file.state.len() > 1000);

    core.send(Command::Song(SongCommand::NewSong));
    wait_for(PATIENCE, || core.processes().is_empty().then_some(()))
        .unwrap_or_else(|| panic!("the process stays: {:?}", core.processes()));
    *lock(&pick) = Some(path);
    core.send(Command::Song(SongCommand::OpenSong));
    state_when(&core, "opened", |s| {
        plugin_of(s, 1) == Some(PluginState::Ready)
    });
    let again = core.hear(1);
    eprintln!("opened again: {again:?}");
    let near = |a: f32, b: f32, part: f32| (a - b).abs() <= part * b;
    assert!(near(again.hz, changed.hz, 0.05), "{changed:?} {again:?}");
    assert!(near(again.rms, changed.rms, 0.15), "{changed:?} {again:?}");
    drop(core);
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn the_scan_waits_for_the_screen() {
    let root = meloet_testkit::temp_dir("plug-screen");
    let mut waiting = options(&root);
    if let Some(plugins) = waiting.plugins.as_mut() {
        plugins.wait_for_screen = true;
    }
    let core = Core::start(waiting);
    std::thread::sleep(Duration::from_millis(500));
    let held = core.peek(|w| w.plugins.as_ref().unwrap().held.as_ref().map(Vec::len));
    assert_eq!(held, Some(1), "the first scan is held");
    assert!(core.snapshot().state.library.plugins.is_empty());
    core.subscribe(Box::new(|_| true), Box::new(|_| true));
    state_when(&core, "the scan after the screen", |s| {
        s.library.plugins.len() == 2
    });
    let held = core.peek(|w| w.plugins.as_ref().unwrap().held.is_none());
    assert!(held, "nothing is held any more");
    drop(core);
    let _ = std::fs::remove_dir_all(root);
}

/// 「トラックを複製」 with the fake plugins: the copy's instrument and effect
/// start from what the track's have now, which the song does not have yet; undo lets go of
/// them in their processes.
#[test]
fn a_duplicated_track_starts_its_plugins_from_the_ones_that_sound() {
    let root = meloet_testkit::temp_dir("plug-duplicate");
    let core = Core::start(options(&root));
    state_when(&core, "the scan", |s| s.library.plugins.len() == 2);
    let sine = SoundRef::Plugin { key: SINE.into() };
    core.send(Command::Shelf(ShelfCommand::OpenShelf {
        mode: ShelfMode::NewTrack,
    }));
    core.send(Command::Shelf(ShelfCommand::ShelfSelectSound {
        sound: Some(sine.clone()),
    }));
    state_when(&core, "the sine is read", |s| {
        s.shelf.selected_sound == Some(sine.clone()) && s.shelf.loading_sound.is_none()
    });
    core.send(Command::Shelf(ShelfCommand::ShelfConfirm));
    let track = core.snapshot().state.song.tracks[1].id;
    let strip = StripRef::Track { id: track };
    core.send(Command::Shelf(ShelfCommand::OpenShelf {
        mode: ShelfMode::InsertEffect { strip, slot: 0 },
    }));
    core.send(Command::Shelf(ShelfCommand::ShelfChooseEffect {
        effect: Some(EffectRef::Plugin { key: PASS.into() }),
    }));
    core.send(Command::Shelf(ShelfCommand::ShelfConfirm));
    let slot_state = |s: &AppState, track: usize| match &s.song.tracks.get(track)?.slots[0] {
        Some(insert) => match &insert.effect {
            InsertEffectView::Plugin(p) => Some(p.state),
            InsertEffectView::Builtin { .. } => None,
        },
        None => None,
    };
    state_when(&core, "the effect is read", |s| {
        slot_state(s, 1) == Some(PluginState::Ready)
    });
    // Turned down over the socket, as the plugin's window would: the song does not know.
    let id = core.track_plugin(1);
    core.peek(move |w| {
        let hosts = &w.plugins.as_ref().unwrap().hosts;
        wait(|done| hosts.set_param(id, LEVEL, 0.25, done)).unwrap();
    });
    let steps = core.snapshot().state.song.undo_count;

    core.send(Command::Tracks(TracksCommand::DuplicateTrack { track }));
    let state = state_when(&core, "the copy is read", |s| {
        plugin_of(s, 2) == Some(PluginState::Ready) && slot_state(s, 2) == Some(PluginState::Ready)
    });
    assert_eq!(state.song.tracks[2].name, "Fake Sine 2");
    assert_eq!(state.song.undo_count, steps + 1);
    assert_eq!(
        core.level(core.track_plugin(2)),
        0.25,
        "as the track sounds now"
    );
    let slots = |core: &Core| {
        let mut n: Vec<usize> = core.processes().iter().map(|p| p.slots.len()).collect();
        n.sort_unstable();
        n
    };
    assert_eq!(
        slots(&core),
        [2, 2],
        "each copy in the process of its plugin"
    );

    core.send(Command::Song(SongCommand::Undo));
    wait_for(PATIENCE, || (slots(&core) == [1, 1]).then_some(()))
        .unwrap_or_else(|| panic!("{:?}", core.processes()));
    assert_eq!(core.level(core.track_plugin(1)), 0.25);
    core.send(Command::Song(SongCommand::Redo));
    state_when(&core, "the copy is back", |s| {
        plugin_of(s, 2) == Some(PluginState::Ready) && slot_state(s, 2) == Some(PluginState::Ready)
    });
    assert_eq!(core.level(core.track_plugin(2)), 0.25, "as the song has it");
    drop(core);
    let _ = std::fs::remove_dir_all(root);
}

/// The real Surge XT (VST3): the copy of a track sounds as the track does, with what was
/// changed in it that the song does not have yet.
#[test]
#[ignore = "needs Surge XT (VST3)"]
fn surge_xt_a_duplicated_track_sounds_the_same() {
    assert!(Path::new(SURGE_BUNDLE).is_dir(), "no {SURGE_BUNDLE}");
    let root = meloet_testkit::temp_dir("plug-surge-duplicate");
    std::fs::create_dir_all(root.join("vst3")).unwrap();
    std::os::unix::fs::symlink(SURGE_BUNDLE, root.join("vst3/Surge XT.vst3")).unwrap();
    let core = Core::start(CoreOptions {
        config_dir: Some(root.join("config")),
        songs_dir: Some(root.join("songs")),
        plugins: Some(PluginOptions {
            host_exe: plughost::exe(),
            cache_dir: Some(root.join("cache")),
            usual_places: vec![root.join("vst3")],
            scan_timeout: Duration::from_secs(30),
            child_env: Vec::new(),
            wait_for_screen: false,
            wine: None,
        }),
        ..CoreOptions::offline()
    });
    let state = state_when(&core, "the scan", |s| {
        s.library.plugins.iter().any(|row| row.name == "Surge XT")
    });
    let row = (state.library.plugins.iter())
        .find(|row| row.name == "Surge XT")
        .unwrap();
    let surge = SoundRef::Plugin {
        key: row.key.clone(),
    };
    core.send(Command::Shelf(ShelfCommand::OpenShelf {
        mode: ShelfMode::NewTrack,
    }));
    core.send(Command::Shelf(ShelfCommand::ShelfSelectSound {
        sound: Some(surge.clone()),
    }));
    state_when(&core, "Surge XT is read", |s| {
        s.shelf.selected_sound == Some(surge.clone()) && s.shelf.loading_sound.is_none()
    });
    core.send(Command::Shelf(ShelfCommand::ShelfConfirm));
    let track = core.snapshot().state.song.tracks[1].id;
    let first = core.hear(1);
    eprintln!("as it starts: {first:?}");
    assert!(first.rms > 0.01, "Surge XT sounds: {first:?}");

    // Another sound of it, an octave up and quieter, which the song does not have.
    let id = core.track_plugin(1);
    core.peek(move |w| {
        let hosts = &w.plugins.as_ref().unwrap().hosts;
        let params = wait(|done| hosts.params(id, done)).unwrap();
        let find = |name: &str| params.iter().find(|p| p.name == name).unwrap().id;
        let (octave, volume) = (find("A Octave"), find("Global Volume"));
        wait(|done| hosts.set_param(id, octave, 1.0, done)).unwrap();
        wait(|done| hosts.set_param(id, volume, 0.5, done)).unwrap();
    });
    let changed = core.hear(1);
    eprintln!("changed: {changed:?}");
    assert!(changed.hz > first.hz * 1.5, "{first:?} {changed:?}");

    core.send(Command::Tracks(TracksCommand::DuplicateTrack { track }));
    state_when(&core, "the copy is read", |s| {
        plugin_of(s, 2) == Some(PluginState::Ready)
    });
    let copy = core.hear(2);
    eprintln!("the copy: {copy:?}");
    let near = |a: f32, b: f32, part: f32| (a - b).abs() <= part * b;
    assert!(near(copy.hz, changed.hz, 0.05), "{changed:?} {copy:?}");
    assert!(near(copy.rms, changed.rms, 0.15), "{changed:?} {copy:?}");

    // Taken back and done again: the song has the state the copy started from.
    core.send(Command::Song(SongCommand::Undo));
    wait_for(PATIENCE, || {
        let slots: usize = core.processes().iter().map(|p| p.slots.len()).sum();
        (slots == 1).then_some(())
    })
    .unwrap_or_else(|| panic!("{:?}", core.processes()));
    core.send(Command::Song(SongCommand::Redo));
    state_when(&core, "the copy is back", |s| {
        plugin_of(s, 2) == Some(PluginState::Ready)
    });
    let again = core.hear(2);
    eprintln!("done again: {again:?}");
    assert!(near(again.hz, changed.hz, 0.05), "{changed:?} {again:?}");
    assert!(near(again.rms, changed.rms, 0.15), "{changed:?} {again:?}");
    drop(core);
    let _ = std::fs::remove_dir_all(root);
}

/// An ask of the AI link that comes while a copy waits for the states of its plugins is
/// served after the copy, and answered then.
#[test]
fn an_ask_of_the_ai_link_while_a_copy_waits_for_its_plugin_is_answered_after_the_copy() {
    use crate::ai::{AiAnswer, AiAsk};
    use meloet_protocol::{MixerCommand, StepName};
    let root = meloet_testkit::temp_dir("plug-duplicate-ai");
    let core = Core::start(options(&root));
    state_when(&core, "the scan", |s| s.library.plugins.len() == 2);
    let sine = SoundRef::Plugin { key: SINE.into() };
    core.send(Command::Shelf(ShelfCommand::OpenShelf {
        mode: ShelfMode::NewTrack,
    }));
    core.send(Command::Shelf(ShelfCommand::ShelfSelectSound {
        sound: Some(sine.clone()),
    }));
    state_when(&core, "the sine is read", |s| {
        s.shelf.selected_sound == Some(sine.clone()) && s.shelf.loading_sound.is_none()
    });
    core.send(Command::Shelf(ShelfCommand::ShelfConfirm));
    let track = core.snapshot().state.song.tracks[1].id;
    let steps = core.snapshot().state.song.undo_count;

    // Both are with the core thread before the plugin can have answered.
    core.send(Command::Tracks(TracksCommand::DuplicateTrack { track }));
    let mute = Command::Mixer(MixerCommand::ToggleMute { track });
    let AiAnswer::Done(done) = core.ai(AiAsk::Screen(mute)) else {
        panic!("the mute was not done")
    };
    assert_eq!(done.step.map(|row| row.name), Some(StepName::Mute));
    assert_eq!(done.undo_count, steps + 2);
    let rows = core.history_rows(steps + 1, steps + 2);
    let names: Vec<StepName> = rows.into_iter().map(|row| row.name).collect();
    assert_eq!(names, [StepName::DuplicateTrack, StepName::Mute]);
    let state = core.snapshot().state;
    assert_eq!(state.song.tracks.len(), 3);
    assert!(state.song.tracks[1].muted);
    assert!(!state.song.tracks[2].muted, "copied before it was muted");
    drop(core);
    let _ = std::fs::remove_dir_all(root);
}
