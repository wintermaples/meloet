//! The real `meloet-plughost.exe` with VST3 plugins installed on this Windows PC: Surge XT and
//! Surge XT Effects (Surge Synth Team), Virtual Pianist (UJAM). Each is read by the scan
//! process, then loaded, run through the shared memory (no output: nothing is heard), asked for
//! its parameters and its state, and given that state back. Ignored by default; a plugin that
//! is not installed is said and passed over. The tests that end in `_window` put the plugin's
//! window on the desktop for about a second. A plugin's first run makes its folders for the
//! person (Surge XT: `Surge XT` in the documents folder; Virtual Pianist: `UJAM` in roaming app
//! data).
#![cfg(windows)]

mod common;

use std::path::{Path, PathBuf};
use std::time::Duration;

use common::{FAKE, GEOMETRY, Host, Killed, block, exe, note_off, note_on, peak};
use meloet_plugin::ipc::{EngineEnd, ToPlugin};
use meloet_plugin::launch::{self, Channel};
use meloet_plugin::wire::{EditorOpen, Notice, Reply, Request, ScanOutput, read_frame};
use meloet_plugin::{PluginFormat, PluginKey, PluginKind};

const WAIT: Duration = Duration::from_secs(30);

#[derive(Clone, Copy)]
struct Plugin {
    id: &'static str,
    name: &'static str,
    vendor: &'static str,
    /// Under `VST3` of the common program files.
    bundle: &'static str,
    instrument: bool,
    audio_inputs: u32,
    least_params: usize,
}

const SURGE_XT: Plugin = Plugin {
    id: "ABCDEF019182FAEB566D624153675854",
    name: "Surge XT",
    vendor: "Surge Synth Team",
    bundle: r"Surge Synth Team\Surge XT.vst3",
    instrument: true,
    audio_inputs: 2,
    least_params: 700,
};
const SURGE_XT_EFFECTS: Plugin = Plugin {
    id: "ABCDEF019182FAEB566D624153465854",
    name: "Surge XT Effects",
    vendor: "Surge Synth Team",
    bundle: r"Surge Synth Team\Surge XT Effects.vst3",
    instrument: false,
    audio_inputs: 2,
    least_params: 10,
};
const VIRTUAL_PIANIST: Plugin = Plugin {
    id: "ABCDEF019182FAEB554A414D56495049",
    name: "Virtual Pianist",
    vendor: "UJAM",
    bundle: "Virtual Pianist.vst3",
    instrument: true,
    audio_inputs: 0,
    least_params: 100,
};

fn bundle(plugin: Plugin) -> PathBuf {
    let common = std::env::var_os("CommonProgramFiles").expect("%CommonProgramFiles%");
    Path::new(&common).join("VST3").join(plugin.bundle)
}

fn installed(plugin: Plugin) -> bool {
    let bundle = bundle(plugin);
    let there = bundle.exists();
    if !there {
        eprintln!("{} is not installed; nothing tested", bundle.display());
    }
    there
}

fn key(plugin: Plugin) -> PluginKey {
    PluginKey::vst3(plugin.id).unwrap()
}

/// The scan process finds the one plugin of the bundle, as it says of itself, and ends well.
fn scanned(plugin: Plugin) {
    if !installed(plugin) {
        return;
    }
    let (mut ours, theirs) = Channel::pair().unwrap();
    let mut command = launch::scan_command(
        Path::new(exe()),
        PluginFormat::Vst3,
        &bundle(plugin),
        &[],
        &theirs,
        None,
    )
    .unwrap();
    command.env_remove(FAKE);
    let mut child = Killed(launch::spawn(&mut command).unwrap());
    drop((command, theirs));
    ours.set_read_timeout(Some(WAIT)).unwrap();
    common::hello(&mut ours);
    let mut frames = Vec::new();
    while !matches!(
        frames.last(),
        Some(ScanOutput::Done | ScanOutput::Broken { .. })
    ) {
        match read_frame::<ScanOutput>(&mut ours) {
            Ok((frame, _)) => frames.push(frame),
            Err(e) => panic!("{e} after {frames:?}"),
        }
    }
    let [
        probing,
        ScanOutput::Found { plugin: found },
        ScanOutput::Done,
    ] = &frames[..]
    else {
        panic!("{frames:?}");
    };
    assert_eq!(
        *probing,
        ScanOutput::Probing {
            id: plugin.id.into(),
            name: Some(plugin.name.into())
        }
    );
    eprintln!("{found:?}");
    assert_eq!(found.key, key(plugin));
    assert_eq!((&*found.name, &*found.vendor), (plugin.name, plugin.vendor));
    let instrument = matches!(found.kind, PluginKind::Instrument(_));
    assert_eq!(instrument, plugin.instrument, "{:?}", found.kind);
    assert_eq!(
        (found.audio_inputs, found.audio_outputs),
        (plugin.audio_inputs, 2)
    );
    let ended = child.wait_for_exit(WAIT).expect("the scan ends");
    assert_eq!(ended.code(), Some(0));
}

fn load(host: &mut Host, slot: u32, plugin: Plugin) -> EngineEnd {
    let bundle = bundle(plugin);
    let (engine, loaded) = host
        .load_plugin(slot, &key(plugin), bundle.to_str().unwrap())
        .unwrap();
    assert_eq!(
        (loaded.audio_inputs, loaded.audio_outputs),
        (plugin.audio_inputs, 2),
        "{loaded:?}"
    );
    engine
}

/// `blocks` blocks of `input` (by frame), with `first` in the first one; the largest sample
/// out.
fn run(engine: &mut EngineEnd, blocks: usize, input: fn(usize) -> f32, first: &[ToPlugin]) -> f32 {
    let mut most: f32 = 0.0;
    for n in 0..blocks {
        let events = if n == 0 { first } else { &[] };
        let samples: Vec<f32> = (0..256).map(|i| input(n * 256 + i)).collect();
        let (left, right) = block(engine, &samples, events);
        assert!(left.iter().chain(&right).all(|x| x.is_finite()));
        most = most.max(peak(&left)).max(peak(&right));
    }
    most
}

fn silence(_: usize) -> f32 {
    0.0
}

fn sine(frame: usize) -> f32 {
    0.3 * (frame as f32 / 48_000.0 * 220.0 * std::f32::consts::TAU).sin()
}

/// Sound from a key (an instrument) or from a sine through it (an effect), parameters, and a
/// state that goes back into it and into another one just made.
fn hosted(plugin: Plugin) {
    if !installed(plugin) {
        return;
    }
    let mut host = Host::start_with(GEOMETRY, &[]);
    let mut first = load(&mut host, 0, plugin);
    run(&mut first, 10, silence, &[]);
    let sound = match plugin.instrument {
        true => {
            let sound = run(&mut first, 60, silence, &[note_on(60)]);
            run(&mut first, 20, silence, &[note_off(60)]);
            sound
        }
        false => run(&mut first, 60, sine, &[]),
    };
    eprintln!("{}: the peak is {sound}", plugin.name);
    assert!(sound > 0.01, "{sound}");

    let params = match host.ask(Request::Params { slot: 0 }) {
        Reply::Params { params } => params,
        other => panic!("{other:?}"),
    };
    eprintln!("{}: {} parameters", plugin.name, params.len());
    assert!(params.len() >= plugin.least_params, "{}", params.len());

    let state = host.state(0);
    eprintln!("{}: a state of {} bytes", plugin.name, state.len());
    assert!(state.len() > 100, "{}", state.len());
    assert_eq!(
        host.ask_with(Request::SetState { slot: 0 }, &state).0,
        Reply::Ok
    );
    let mut second = load(&mut host, 1, plugin);
    assert_eq!(
        host.ask_with(Request::SetState { slot: 1 }, &state).0,
        Reply::Ok
    );
    run(&mut first, 10, silence, &[]);
    run(&mut second, 10, silence, &[]);
    for slot in 0..2 {
        assert_eq!(host.ask(Request::Unload { slot }), Reply::Ok);
    }
    assert_eq!(host.ask(Request::Quit), Reply::Ok);
    let status = host.child.wait_for_exit(Duration::from_secs(10));
    assert_eq!(status.and_then(|s| s.code()), Some(0));
}

/// The plugin's window opens while its sound runs, and closes when asked.
fn window(plugin: Plugin) {
    if !installed(plugin) {
        return;
    }
    let mut host = Host::start_with(GEOMETRY, &[]);
    let mut engine = load(&mut host, 0, plugin);
    let open = host.ask(Request::OpenEditor {
        slot: 0,
        title: format!("{} (meloet tests)", plugin.name),
    });
    assert_eq!(
        open,
        Reply::Editor {
            open: EditorOpen::Opening
        }
    );
    let opened = host.wait_for(WAIT, |n| {
        matches!(n, Notice::EditorOpened { .. } | Notice::EditorFailed { .. })
    });
    let Some(Notice::EditorOpened { width, height, .. }) = opened else {
        panic!("{opened:?}");
    };
    eprintln!("{}: a window of {width}x{height}", plugin.name);
    assert!(width > 0 && height > 0);
    for _ in 0..100 {
        run(&mut engine, 1, silence, &[]);
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(host.ask(Request::CloseEditor { slot: 0 }), Reply::Ok);
    // Some plugins touch parameters as their window opens, without a person.
    let touched = (host.notices.iter())
        .filter(|n| matches!(n, Notice::ParamBegin { .. }))
        .count();
    eprintln!("{}: {touched} parameters touched", plugin.name);
    assert_eq!(host.ask(Request::Unload { slot: 0 }), Reply::Ok);
    assert_eq!(host.ask(Request::Quit), Reply::Ok);
    let status = host.child.wait_for_exit(Duration::from_secs(10));
    assert_eq!(status.and_then(|s| s.code()), Some(0));
}

#[test]
#[ignore = "needs Surge XT (VST3)"]
fn surge_xt_is_found_by_the_scan() {
    scanned(SURGE_XT);
}

#[test]
#[ignore = "needs Surge XT (VST3)"]
fn surge_xt_sounds_and_keeps_its_state() {
    hosted(SURGE_XT);
}

#[test]
#[ignore = "needs Surge XT (VST3); puts a window on the desktop"]
fn surge_xt_window() {
    window(SURGE_XT);
}

#[test]
#[ignore = "needs Surge XT Effects (VST3)"]
fn surge_xt_effects_is_found_by_the_scan() {
    scanned(SURGE_XT_EFFECTS);
}

#[test]
#[ignore = "needs Surge XT Effects (VST3)"]
fn surge_xt_effects_runs_and_keeps_its_state() {
    hosted(SURGE_XT_EFFECTS);
}

#[test]
#[ignore = "needs Surge XT Effects (VST3); puts a window on the desktop"]
fn surge_xt_effects_window() {
    window(SURGE_XT_EFFECTS);
}

#[test]
#[ignore = "needs Virtual Pianist (VST3)"]
fn virtual_pianist_is_found_by_the_scan() {
    scanned(VIRTUAL_PIANIST);
}

#[test]
#[ignore = "needs Virtual Pianist (VST3)"]
fn virtual_pianist_sounds_and_keeps_its_state() {
    hosted(VIRTUAL_PIANIST);
}

/// Virtual Pianist takes a state in a while after it was given it and says the one it had
/// until then, whether its blocks run or not. Prints how long that takes, and whether the
/// state taken right after the put was still the old one; it must be well inside the time
/// meloet's rules go on asking a plugin that answers a put with the state the song has
/// (`LATE_US` of `meloet-core`'s `play/plugs/stateput.rs`, 2 s).
#[test]
#[ignore = "needs Virtual Pianist (VST3)"]
fn virtual_pianist_has_a_state_put_into_it_before_meloet_stops_asking() {
    let plugin = VIRTUAL_PIANIST;
    if !installed(plugin) {
        return;
    }
    for running in [true, false] {
        let mut host = Host::start_with(GEOMETRY, &[]);
        let mut engine = load(&mut host, 0, plugin);
        run(&mut engine, 20, silence, &[]);
        let params = match host.ask(Request::Params { slot: 0 }) {
            Reply::Params { params } => params,
            other => panic!("{other:?}"),
        };
        let swing = (params.iter().find(|p| p.name == "Swing")).expect("Swing");
        let value = if swing.value.unwrap_or(0.0) > 0.25 {
            0.0
        } else {
            0.5
        };
        // Blocks every 5 ms, as meloet's engine runs them, while time passes.
        let pass = |engine: &mut EngineEnd, ms: u64| {
            for _ in 0..ms / 5 {
                if running {
                    run(engine, 1, silence, &[]);
                }
                std::thread::sleep(Duration::from_millis(5));
            }
        };
        pass(&mut engine, 300);
        let before = host.state(0);
        host.ask(Request::SetParam {
            slot: 0,
            id: swing.id,
            value,
        });
        pass(&mut engine, 300);
        let set = host.state(0);
        assert_ne!(set, before, "Swing is in the state");

        let put = host.ask_with(Request::SetState { slot: 0 }, &before).0;
        assert_eq!(put, Reply::Ok);
        let asked = std::time::Instant::now();
        let at_once = host.state(0) == set;
        while host.state(0) == set {
            assert!(
                asked.elapsed() < Duration::from_millis(500),
                "the state is not in after {:?}",
                asked.elapsed()
            );
            pass(&mut engine, 5);
        }
        eprintln!(
            "{} (blocks run: {running}): right after the put it said the old state: {at_once}; \
             the new one after {:?}",
            plugin.name,
            asked.elapsed()
        );
        assert_eq!(host.value(0, swing.id), swing.value);
        assert_eq!(host.ask(Request::Unload { slot: 0 }), Reply::Ok);
        assert_eq!(host.ask(Request::Quit), Reply::Ok);
        let status = host.child.wait_for_exit(Duration::from_secs(10));
        assert_eq!(status.and_then(|s| s.code()), Some(0));
    }
}

#[test]
#[ignore = "needs Virtual Pianist (VST3); puts a window on the desktop"]
fn virtual_pianist_window() {
    window(VIRTUAL_PIANIST);
}
