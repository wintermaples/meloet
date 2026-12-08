//! The Windows build of `meloet-plughost` run under Wine as meloet on Linux runs it
//! (`meloet_plugin::wine`): the hello and the end, the control channel, the shared memory and
//! the wakes, the audio threads' priority given from here, the end of a host whose meloet is
//! gone, and the test VST3 of `tests/vst3_plugin` scanned, loaded and given a window.
//!
//! Every test is ignored by default, and passes doing nothing unless `MELOET_WINE` (the `wine`
//! program) and `MELOET_WINE_PLUGHOST_EXE` (the `.exe` of `scripts/build-wine-plughost.sh`,
//! with `--features dev-hooks` for the fake plugins) are set. The test VST3 is the
//! `examples/test_vst3.dll` next to that `.exe`. The prefix is `MELOET_WINE_TEST_PREFIX`, else
//! one of these tests' own in the temporary folder, made once with `wineboot -u` and used again
//! by later runs with the same `wine`. `MELOET_WINE_MEASURE=1` prints the round trips of the
//! ten thousand blocks.
//!
//! The tests that begin with `real_` load a real plugin: `MELOET_WINE_REAL_PLUGIN`, the Linux
//! path of a VST3 bundle (a folder or a single `.vst3` file), in the prefix
//! `MELOET_WINE_REAL_PREFIX` (one the person keeps, with the plugin installed and licensed in
//! it), else in the tests' own prefix. A prefix of the person's is used as it is: nothing here
//! runs `wineboot` in it or puts anything into it. Without `MELOET_WINE_REAL_PLUGIN` they pass
//! doing nothing.
//!
//! ```text
//! scripts/build-wine-plughost.sh --features dev-hooks
//! MELOET_WINE=/usr/bin/wine MELOET_WINE_PLUGHOST_EXE=$PWD/target/x86_64-pc-windows-gnu/debug/meloet-plughost.exe \
//!   cargo test -p meloet-plughost --test wine -- --ignored --test-threads 1
//! ```
#![cfg(target_os = "linux")]

mod common;

use std::collections::BTreeSet;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use common::{FAKE, GEOMETRY, Killed, PATIENT_NS, block, peak};
use meloet_os::clock::monotonic_ns;
use meloet_plugin::ipc::{EngineEnd, Mapping, ToPlugin};
use meloet_plugin::launch::{self, Channel, PidFd, WineLaunch};
use meloet_plugin::wire::{
    EditorOpen, FromHost, LoadedPlugin, Notice, OutputSettings, Reply, Request, ScanOutput, ToHost,
    WIRE_VERSION, read_frame, write_frame,
};
use meloet_plugin::{EditorKind, PluginInfo, PluginKey, PluginKind, wine, winpath};
use meloet_testkit::{temp_dir, wait_until};

/// A hello may wait for wineserver to start.
const HELLO_WAIT: Duration = Duration::from_secs(30);
const WAIT: Duration = Duration::from_secs(10);
/// One block at 48 kHz, and how much of it the engine would wait.
const BLOCK: Duration = Duration::from_micros(5333);
const BUDGET_NS: u64 = 4_000_000;
/// The test VST3's class id ("meloet-test-vst3") and its name.
const TEST_VST3_ID: &str = "6D656C6F65742D746573742D76737433";
const TEST_VST3_NAME: &str = "Täst ウィンドウ";
/// Names the file the test VST3 writes a line to for each call of the host it notes.
const TEST_VST3_LOG: &str = "MELOET_TEST_VST3_LOG";
/// Set in the test process that plays meloet for
/// `wine_host_ends_when_its_parent_dies_without_closing`: the file it writes its host's pid to.
const PARENT_OUT: &str = "MELOET_WINE_TEST_PARENT_OUT";

/// What these tests run with: `None` (and said so) when Wine is not set up for them.
struct Setup {
    launch: WineLaunch,
}

impl Setup {
    fn drive_c(&self) -> PathBuf {
        self.launch.prefix.join("drive_c")
    }

    /// `path` as the host under Wine names it.
    fn windows(&self, path: &Path) -> String {
        winpath::to_windows(path, Some(&self.drive_c())).unwrap()
    }

    /// The test VST3, built next to the `.exe`.
    fn test_vst3(&self) -> Option<PathBuf> {
        let dll = self
            .launch
            .exe
            .parent()?
            .join("examples")
            .join("test_vst3.dll");
        if !dll.is_file() {
            eprintln!(
                "{} is missing (scripts/build-wine-plughost.sh builds it); nothing tested",
                dll.display()
            );
            return None;
        }
        Some(dll)
    }
}

/// `MELOET_WINE` and `MELOET_WINE_PLUGHOST_EXE` with the prefix `prefix` gives for that `wine`.
fn wine_launch(prefix: impl FnOnce(&std::ffi::OsStr) -> PathBuf) -> Option<WineLaunch> {
    let wine = std::env::var_os("MELOET_WINE")?;
    let exe = std::env::var_os("MELOET_WINE_PLUGHOST_EXE")?;
    Some(WineLaunch {
        prefix: prefix(&wine),
        wine: PathBuf::from(wine),
        exe: PathBuf::from(exe),
        env: Vec::new(),
    })
}

fn setup() -> Option<&'static Setup> {
    static SETUP: OnceLock<Option<Setup>> = OnceLock::new();
    let setup = SETUP.get_or_init(|| {
        let launch = wine_launch(|wine| match std::env::var_os("MELOET_WINE_TEST_PREFIX") {
            Some(prefix) => PathBuf::from(prefix),
            None => {
                let name: String = (wine.to_string_lossy().chars())
                    .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
                    .collect();
                std::env::temp_dir().join(format!("meloet-wine-test-prefix{name}"))
            }
        })?;
        make_prefix(&launch);
        Some(Setup { launch })
    });
    if setup.is_none() {
        eprintln!("MELOET_WINE or MELOET_WINE_PLUGHOST_EXE is not set; nothing tested");
    }
    setup.as_ref()
}

/// Makes the prefix, or brings it up to the version of `wine`, with what meloet sets.
fn make_prefix(launch: &WineLaunch) {
    std::fs::create_dir_all(&launch.prefix).unwrap();
    let began = Instant::now();
    let status = Command::new(&launch.wine)
        .args(["wineboot", "-u"])
        .env("WINEPREFIX", &launch.prefix)
        .env("WINEDEBUG", "-all")
        .env("WINEDLLOVERRIDES", "mscoree,mshtml=;winemenubuilder.exe=d")
        .status()
        .expect("wine runs");
    assert!(status.success(), "wineboot -u: {status}");
    eprintln!(
        "the prefix {} is ready after {:?}",
        launch.prefix.display(),
        began.elapsed()
    );
}

/// A host process under Wine, as core's `Hosts` runs one.
struct WineHost {
    child: Killed,
    control: Channel,
    map: Arc<Mapping>,
    notices: Vec<Notice>,
    next_id: u64,
    /// The wakes' folder, as it was before the hello.
    wakes: PathBuf,
    log: PathBuf,
}

impl WineHost {
    /// With the fake plugins; the wakes' folder removed after the hello, as meloet does.
    fn start(setup: &Setup) -> WineHost {
        let host = WineHost::start_with(setup, &[(FAKE, "1")]);
        host.map.forget_wine_dir();
        host
    }

    /// `env` is added to the test's own environment. The wakes' folder is left.
    fn start_with(setup: &Setup, env: &[(&str, &str)]) -> WineHost {
        let map = Arc::new(Mapping::create_for_wine(GEOMETRY).unwrap());
        let wakes = map
            .wine_paths()
            .expect("the paths of a mapping for Wine")
            .wakes;
        let log = temp_dir("wine-host").join("host.log");
        let log_file = File::create(&log).unwrap();
        let (ours, theirs) = Channel::pair().unwrap();
        let mut command =
            launch::wine_host_command(&setup.launch, &theirs, &map, Some(&log_file), false)
                .unwrap();
        command.env_remove(FAKE);
        for (name, value) in env {
            command.env(name, value);
        }
        let child = launch::spawn(&mut command).unwrap();
        drop((command, theirs, log_file));
        ours.set_read_timeout(Some(HELLO_WAIT)).unwrap();
        let mut host = WineHost {
            child: Killed(child),
            control: ours,
            map,
            notices: Vec::new(),
            next_id: 1,
            wakes,
            log,
        };
        let began = Instant::now();
        let hello = host.ask(Request::Hello {
            version: WIRE_VERSION,
        });
        assert_eq!(
            hello,
            Reply::Hello {
                version: WIRE_VERSION,
                offline: false,
            }
        );
        eprintln!("hello after {:?}", began.elapsed());
        host.control.set_read_timeout(Some(WAIT)).unwrap();
        host
    }

    fn pid(&self) -> u32 {
        self.child.0.id()
    }

    fn ask_with(&mut self, request: Request, blob: &[u8]) -> (Reply, Vec<u8>) {
        let id = self.next_id;
        self.next_id += 1;
        write_frame(&mut self.control, &ToHost { id, request }, blob).unwrap();
        self.reply(id)
    }

    fn reply(&mut self, id: u64) -> (Reply, Vec<u8>) {
        loop {
            match read_frame::<FromHost>(&mut self.control).unwrap() {
                (FromHost::Reply { id: got, reply }, blob) => {
                    assert_eq!(got, id);
                    return (reply, blob);
                }
                (FromHost::Notice { notice }, _) => self.notices.push(notice),
            }
        }
    }

    fn ask(&mut self, request: Request) -> Reply {
        self.ask_with(request, &[]).0
    }

    /// Makes the engine's end of the slot, then loads the plugin into it; `bundle` is a
    /// Windows path.
    fn load_plugin(
        &mut self,
        slot: u32,
        key: &PluginKey,
        bundle: &str,
        instrument: bool,
    ) -> Result<(EngineEnd, LoadedPlugin), String> {
        let geometry = self.map.geometry();
        let engine = EngineEnd::new(self.map.clone(), slot).unwrap();
        let role = match instrument {
            true => meloet_plugin::PluginRole::Instrument,
            false => meloet_plugin::PluginRole::Effect,
        };
        let reply = self.ask(Request::Load {
            slot,
            key: key.clone(),
            bundle: bundle.into(),
            sample_rate: 48_000,
            max_frames: geometry.max_frames,
            outputs: OutputSettings::default(),
            role,
        });
        match reply {
            Reply::Loaded { plugin } => Ok((engine, plugin)),
            Reply::Error { message } => Err(message),
            other => panic!("{other:?}"),
        }
    }

    /// Loads a fake plugin (the `.exe` needs the feature `dev-hooks`).
    fn load(&mut self, slot: u32, fake: &str) -> EngineEnd {
        let key = PluginKey::lv2(&format!("urn:meloet:fake:{fake}")).unwrap();
        let instrument = fake == "sine";
        match self.load_plugin(slot, &key, r"Z:\nowhere\fake.lv2", instrument) {
            Ok((engine, _)) => engine,
            Err(e) => panic!("{fake}: {e} (was the .exe built with --features dev-hooks?)"),
        }
    }

    /// Reads what the host says by itself until `wanted` is among it, for `within` at most.
    fn wait_for(
        &mut self,
        within: Duration,
        mut wanted: impl FnMut(&Notice) -> bool,
    ) -> Option<Notice> {
        let until = Instant::now() + within;
        let mut seen = 0;
        loop {
            if let Some(found) = self.notices[seen..].iter().find(|n| wanted(n)) {
                return Some(found.clone());
            }
            seen = self.notices.len();
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() || !launch::wait_readable(&self.control, left) {
                return None;
            }
            match read_frame::<FromHost>(&mut self.control).unwrap() {
                (FromHost::Notice { notice }, _) => self.notices.push(notice),
                (FromHost::Reply { .. }, _) => panic!("an answer nobody asked for"),
            }
        }
    }
}

impl Drop for WineHost {
    fn drop(&mut self) {
        if std::thread::panicking() {
            let text = std::fs::read_to_string(&self.log).unwrap_or_default();
            eprintln!("the host's log:\n{text}");
        }
    }
}

/// The threads of `pid` named as a host's audio threads.
fn audio_threads(pid: u32) -> Vec<i32> {
    let Ok(tasks) = std::fs::read_dir(format!("/proc/{pid}/task")) else {
        return Vec::new();
    };
    let mut found: Vec<i32> = tasks
        .flatten()
        .filter(|task| {
            std::fs::read(task.path().join("comm"))
                .is_ok_and(|name| name.starts_with(b"plughost-audio"))
        })
        .filter_map(|task| task.file_name().to_str()?.parse().ok())
        .collect();
    found.sort_unstable();
    found
}

/// The scheduling policy and priority of a thread.
fn policy(tid: i32) -> (i32, i32) {
    let mut param = libc::sched_param { sched_priority: 0 };
    // SAFETY: plain calls; `param` is written by the second.
    unsafe {
        let policy = libc::sched_getscheduler(tid);
        libc::sched_getparam(tid, &mut param);
        (policy & !libc::SCHED_RESET_ON_FORK, param.sched_priority)
    }
}

/// A bundle folder `<name>.vst3` in `dir` with the test VST3 in it, as an installer makes one.
fn bundle_folder(dll: &Path, dir: &Path, name: &str) -> PathBuf {
    let bundle = dir.join(format!("{name}.vst3"));
    let inside = bundle.join("Contents").join("x86_64-win");
    std::fs::create_dir_all(&inside).unwrap();
    std::fs::copy(dll, inside.join(format!("{name}.vst3"))).unwrap();
    bundle
}

#[test]
#[ignore = "needs Wine and the Windows build of meloet-plughost"]
fn wine_host_greets_and_ends_when_the_channel_closes() {
    let Some(setup) = setup() else { return };
    let mut host = WineHost::start(setup);
    let pid = host.pid();
    drop(std::mem::replace(
        &mut host.control,
        Channel::pair().unwrap().0,
    ));
    let began = Instant::now();
    let ended = host.child.wait_for_exit(Duration::from_secs(2));
    assert!(ended.is_some(), "the host {pid} is still there");
    eprintln!("ended {:?} after the channel closed", began.elapsed());
}

#[test]
#[ignore = "needs Wine and the Windows build of meloet-plughost"]
fn wine_channel_carries_a_large_state_both_ways() {
    let Some(setup) = setup() else { return };
    let mut host = WineHost::start(setup);
    host.load(0, "sine");

    // 5 MB to the host: not a state the fake takes, so it says no, after it has read all of it.
    let large: Vec<u8> = (0..5 << 20).map(|i: u32| (i * 7 % 251) as u8).collect();
    let began = Instant::now();
    let (reply, _) = host.ask_with(Request::SetState { slot: 0 }, &large);
    assert!(matches!(reply, Reply::Error { .. }), "{reply:?}");
    eprintln!("5 MB to the host and its answer in {:?}", began.elapsed());

    // A state out and back in.
    let (reply, state) = host.ask_with(Request::GetState { slot: 0 }, &[]);
    assert_eq!((reply, state.len()), (Reply::State, 8));
    assert_eq!(
        host.ask_with(Request::SetState { slot: 0 }, &state).0,
        Reply::Ok
    );

    // Many answers from the host at once: asked for all before any is read, they come in order.
    const ASKED: u64 = 500;
    let first = host.next_id;
    for n in 0..ASKED {
        let request = ToHost {
            id: first + n,
            request: Request::GetParam { slot: 0, id: 0 },
        };
        write_frame(&mut host.control, &request, &[]).unwrap();
    }
    host.next_id += ASKED;
    for n in 0..ASKED {
        let (reply, _) = host.reply(first + n);
        assert!(matches!(reply, Reply::Param { .. }), "{reply:?}");
    }
}

#[test]
#[ignore = "needs Wine and the Windows build of meloet-plughost"]
fn wine_memory_is_the_same_both_ways() {
    let Some(setup) = setup() else { return };
    let mut host = WineHost::start(setup);
    let mut pass = host.load(0, "pass");
    let mut gain = host.load(1, "gain");
    // What meloet writes, the host reads, and what the host writes, meloet reads.
    for n in 0..64u32 {
        let input: Vec<f32> = (0..256).map(|i| (n * 256 + i) as f32 * 1e-5).collect();
        let (left, right) = block(&mut pass, &input, &[]);
        assert_eq!(left, input, "block {n}");
        assert_eq!(right, input, "block {n}");
    }
    // The events' ring, towards the host.
    let half = ToPlugin::Param {
        frame: 0,
        id: 0,
        value: 0.5,
    };
    let (left, _) = block(&mut gain, &[0.5; 128], &[half]);
    assert!((peak(&left) - 0.25).abs() < 0.01, "{}", peak(&left));
}

#[test]
#[ignore = "needs Wine and the Windows build of meloet-plughost"]
fn wine_fake_plugin_runs_ten_thousand_blocks() {
    let Some(setup) = setup() else { return };
    let mut host = WineHost::start(setup);
    let mut engine = host.load(0, "pass");
    let mut done = BTreeSet::new();
    let promoted = wine::promote_audio_threads(host.pid(), &mut done);
    let realtime = !promoted.raised.is_empty() && promoted.failed.is_empty();
    if !realtime {
        eprintln!("no real-time priority: {:?}", promoted.failed);
    }

    const BLOCKS: usize = 10_000;
    const FRAMES: usize = 256;
    let mut trips: Vec<u64> = Vec::with_capacity(BLOCKS);
    let mut input = [0.0f32; FRAMES];
    let mut out = [0.0f32; FRAMES];
    let mut late = 0;
    for n in 0..BLOCKS {
        for (i, sample) in input.iter_mut().enumerate() {
            *sample = ((n * FRAMES + i) % 1000) as f32 * 1e-3;
        }
        assert!(engine.begin(FRAMES));
        engine.write_input(0, &input);
        engine.write_input(1, &input);
        let began = monotonic_ns();
        engine.submit();
        assert!(engine.wait(began + PATIENT_NS), "block {n} timed out");
        let trip = monotonic_ns() - began;
        trips.push(trip);
        if trip > BUDGET_NS {
            late += 1;
        }
        engine.read_output(1, &mut out);
        assert_eq!(out, input, "block {n}");
    }
    assert!(!engine.stopped());
    trips.sort_unstable();
    let at = |q: f64| trips[((trips.len() - 1) as f64 * q) as usize] as f64 / 1000.0;
    if std::env::var_os("MELOET_WINE_MEASURE").is_some_and(|v| v == "1") {
        println!(
            "round trips of {BLOCKS} blocks (real-time: {realtime}): p50 {:.1} µs, p99 {:.1} µs, max {:.1} µs, past {} ms: {late}",
            at(0.5),
            at(0.99),
            at(1.0),
            BUDGET_NS / 1_000_000
        );
    }
    if realtime {
        assert_eq!(late, 0, "blocks past {BUDGET_NS} ns");
    }
}

#[test]
#[ignore = "needs Wine and the Windows build of meloet-plughost"]
fn wine_four_audio_threads_share_the_bell() {
    let Some(setup) = setup() else { return };
    let mut host = WineHost::start(setup);
    let mut engines: Vec<EngineEnd> = (0..4).map(|slot| host.load(slot, "pass")).collect();
    for round in 0..1000u32 {
        for (slot, engine) in engines.iter_mut().enumerate() {
            let value = (round * 4 + slot as u32) as f32 * 1e-4;
            assert!(engine.begin(64));
            engine.write_input(0, &[value; 64]);
            engine.write_input(1, &[value; 64]);
            engine.submit();
        }
        for (slot, engine) in engines.iter_mut().enumerate() {
            assert!(
                engine.wait(monotonic_ns() + PATIENT_NS),
                "slot {slot}, round {round}"
            );
            let mut out = [9.0f32; 64];
            engine.read_output(0, &mut out);
            let value = (round * 4 + slot as u32) as f32 * 1e-4;
            assert_eq!(out, [value; 64], "slot {slot}, round {round}");
        }
    }
    let threads = audio_threads(host.pid());
    let cpus = std::thread::available_parallelism().map_or(1, |n| n.get());
    eprintln!("{} audio threads on {cpus} CPUs", threads.len());
    assert!(!threads.is_empty());
    if cpus >= 8 {
        assert_eq!(threads.len(), 4, "{threads:?}");
    }
}

#[test]
#[ignore = "needs Wine and the Windows build of meloet-plughost"]
fn wine_killed_host_is_stopped_in_two_blocks() {
    let Some(setup) = setup() else { return };
    let mut host = WineHost::start(setup);
    let mut engine = host.load(1, "pass");
    let pidfd = PidFd::open(host.pid()).unwrap();
    for _ in 0..50 {
        assert_eq!(block(&mut engine, &[0.5; 256], &[]).0, [0.5; 256]);
    }
    pidfd.kill().unwrap();
    // The first block after: no answer, and meloet's watch learns that the process is gone.
    if engine.begin(256) {
        engine.submit();
        assert!(
            !engine.wait(monotonic_ns() + BUDGET_NS),
            "a killed host answered"
        );
    }
    assert!(
        pidfd.exited(BLOCK),
        "the pidfd does not say the host is gone"
    );
    host.map.mark_stopped();
    // The second: stopped, without a wait.
    assert!(!engine.begin(256));
    assert!(engine.stopped() && !engine.overdue());
    assert!(matches!(
        read_frame::<FromHost>(&mut host.control),
        Err(meloet_plugin::wire::WireError::Closed)
    ));
}

#[test]
#[ignore = "needs Wine and the Windows build of meloet-plughost"]
fn wine_wake_dir_is_gone_after_hello() {
    let Some(setup) = setup() else { return };
    let mut host = WineHost::start_with(setup, &[(FAKE, "1")]);
    assert!(host.wakes.is_dir(), "{}", host.wakes.display());
    host.map.forget_wine_dir();
    assert!(!host.wakes.exists(), "{}", host.wakes.display());
    // What the host opened from it still wakes both ways.
    let mut engine = host.load(0, "pass");
    for _ in 0..100 {
        assert_eq!(block(&mut engine, &[0.25; 64], &[]).0, [0.25; 64]);
    }
}

#[test]
#[ignore = "needs Wine and the Windows build of meloet-plughost"]
fn wine_audio_threads_get_sched_fifo_from_meloet() {
    let Some(setup) = setup() else { return };
    let mut host = WineHost::start(setup);
    let mut engine = host.load(0, "pass");
    let pid = host.pid();
    wait_until("an audio thread", WAIT, || !audio_threads(pid).is_empty());
    let mut done = BTreeSet::new();
    let promoted = wine::promote_audio_threads(pid, &mut done);
    if promoted.raised.is_empty() {
        eprintln!(
            "this PC gives no real-time priority (limits, rtkit): {:?}",
            promoted.failed
        );
        return;
    }
    assert!(promoted.failed.is_empty(), "{:?}", promoted.failed);
    assert_eq!(done.iter().copied().collect::<Vec<_>>(), audio_threads(pid));
    let raised = promoted.raised.clone();
    for &(tid, priority) in &raised {
        assert!((1..=20).contains(&priority), "{priority}");
        assert_eq!(policy(tid), (libc::SCHED_FIFO, priority as i32), "{tid}");
    }
    // Wine keeps it while the threads work and sleep.
    for _ in 0..200 {
        block(&mut engine, &[0.5; 256], &[]);
    }
    std::thread::sleep(Duration::from_secs(1));
    for &(tid, priority) in &raised {
        assert_eq!(policy(tid), (libc::SCHED_FIFO, priority as i32), "{tid}");
    }
    let again = wine::promote_audio_threads(pid, &mut done);
    assert!(
        again.raised.is_empty() && again.lost.is_empty(),
        "{again:?}"
    );
}

/// Plays meloet for `wine_host_ends_when_its_parent_dies_without_closing`: starts a host,
/// writes its pid, and waits to be killed. Does nothing in a run of its own.
#[test]
#[ignore = "run by wine_host_ends_when_its_parent_dies_without_closing"]
fn wine_parent_role() {
    let Some(out) = std::env::var_os(PARENT_OUT) else {
        return;
    };
    let Some(setup) = setup() else { return };
    let host = WineHost::start(setup);
    std::fs::write(&out, host.pid().to_string()).unwrap();
    std::thread::sleep(Duration::from_secs(60));
    drop(host);
}

#[test]
#[ignore = "needs Wine and the Windows build of meloet-plughost"]
fn wine_host_ends_when_its_parent_dies_without_closing() {
    let Some(_) = setup() else { return };
    let out = temp_dir("wine-parent").join("pid");
    let mut parent = Command::new(std::env::current_exe().unwrap());
    parent
        .args(["--ignored", "--exact", "wine_parent_role", "--nocapture"])
        .env(PARENT_OUT, &out)
        .stdout(std::process::Stdio::null());
    let mut parent = Killed(parent.spawn().unwrap());
    let mut pid = 0u32;
    wait_until("the parent's host", HELLO_WAIT + WAIT, || {
        pid = std::fs::read_to_string(&out)
            .ok()
            .and_then(|text| text.parse().ok())
            .unwrap_or(0);
        pid != 0
    });
    let pidfd = PidFd::open(pid).unwrap();
    // SIGKILL: nothing of the parent closes the channel by itself; the kernel does.
    parent.0.kill().unwrap();
    parent.0.wait().unwrap();
    let ended = pidfd.exited(Duration::from_secs(2));
    if !ended {
        let _ = pidfd.kill();
    }
    assert!(ended, "the host {pid} outlived its parent");
}

#[test]
#[ignore = "needs Wine and the Windows build of meloet-plughost"]
fn wine_pid_is_the_exe() {
    let Some(setup) = setup() else { return };
    let host = WineHost::start(setup);
    let pid = host.pid();
    // The process `wine` was started as is the one the audio threads are in.
    wait_until("an audio thread in the process wine became", WAIT, || {
        !audio_threads(pid).is_empty()
    });
    let exe = std::fs::read_link(format!("/proc/{pid}/exe")).unwrap_or_default();
    eprintln!("/proc/{pid}/exe is {}", exe.display());
}

#[test]
#[ignore = "needs Wine and the Windows build of meloet-plughost"]
fn wine_scans_the_test_vst3() {
    let Some(setup) = setup() else { return };
    let Some(dll) = setup.test_vst3() else { return };
    let dir = temp_dir("wine-scan");
    let bundle = bundle_folder(&dll, &dir, "Täst プラグイン");
    let (mut ours, theirs) = Channel::pair().unwrap();
    let mut command =
        launch::wine_scan_command(&setup.launch, &bundle, &[], &theirs, None).unwrap();
    command.env_remove(FAKE);
    let mut child = Killed(launch::spawn(&mut command).unwrap());
    drop((command, theirs));
    ours.set_read_timeout(Some(HELLO_WAIT)).unwrap();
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
    let found = PluginInfo {
        key: PluginKey::vst3(TEST_VST3_ID).unwrap(),
        name: TEST_VST3_NAME.into(),
        vendor: "meloet tests".into(),
        version: "1.2.3".into(),
        kind: PluginKind::from_vst3(&["Fx"]),
        editor: EditorKind::X11,
        audio_inputs: 2,
        audio_outputs: 2,
    };
    assert_eq!(
        frames,
        [
            ScanOutput::Probing {
                id: TEST_VST3_ID.into(),
                name: Some(TEST_VST3_NAME.into())
            },
            ScanOutput::Found { plugin: found },
            ScanOutput::Done
        ]
    );
    let ended = child.wait_for_exit(WAIT).expect("the scan ends");
    assert_eq!(ended.code(), Some(0));
}

/// The test VST3 in a bundle inside the prefix's `C:`, loaded: the host and the key.
fn load_test_vst3(setup: &Setup, host: &mut WineHost, slot: u32) -> (EngineEnd, LoadedPlugin) {
    let dll = setup.test_vst3().expect("the test VST3");
    let dir = setup.drive_c().join("meloet-tests");
    std::fs::create_dir_all(&dir).unwrap();
    let bundle = bundle_folder(&dll, &dir, &format!("Täst {}", std::process::id()));
    let windows = setup.windows(&bundle);
    assert!(windows.starts_with(r"C:\"), "{windows}");
    let key = PluginKey::vst3(TEST_VST3_ID).unwrap();
    let loaded = host.load_plugin(slot, &key, &windows, false);
    let _ = std::fs::remove_dir_all(&bundle);
    loaded.unwrap()
}

#[test]
#[ignore = "needs Wine and the Windows build of meloet-plughost"]
fn wine_loads_the_test_vst3_and_sounds() {
    let Some(setup) = setup() else { return };
    if setup.test_vst3().is_none() {
        return;
    }
    let log = temp_dir("wine-load").join("plugin.log");
    let mut host = WineHost::start_with(setup, &[(TEST_VST3_LOG, &setup.windows(&log))]);
    host.map.forget_wine_dir();
    let (mut engine, loaded) = load_test_vst3(setup, &mut host, 0);
    assert_eq!(
        (loaded.audio_inputs, loaded.audio_outputs, loaded.editor),
        (2, 2, EditorKind::Unknown)
    );
    let mut out = (Vec::new(), Vec::new());
    for _ in 0..4 {
        out = block(&mut engine, &[0.5; 64], &[]);
    }
    let (left, right) = out;
    assert!(
        left.iter().chain(&right).all(|&s| s == 0.25),
        "{left:?} {right:?}"
    );
    // Its state out and back, and its parameters (it has none).
    let (reply, state) = host.ask_with(Request::GetState { slot: 0 }, &[]);
    assert_eq!(reply, Reply::State);
    assert_eq!(
        host.ask_with(Request::SetState { slot: 0 }, &state).0,
        Reply::Ok
    );
    match host.ask(Request::Params { slot: 0 }) {
        Reply::Params { params } => assert!(params.is_empty(), "{params:?}"),
        other => panic!("{other:?}"),
    }
    assert_eq!(host.ask(Request::Unload { slot: 0 }), Reply::Ok);
    // Its view is made only for its window.
    let text = std::fs::read_to_string(&log).unwrap_or_default();
    assert!(text.lines().any(|l| l == "createInstance"), "{text}");
    assert!(!text.lines().any(|l| l == "createView"), "{text}");
}

#[test]
#[ignore = "needs Wine, the Windows build of meloet-plughost and a display"]
fn wine_opens_and_closes_a_window() {
    let Some(setup) = setup() else { return };
    if std::env::var_os("DISPLAY").is_none() {
        eprintln!("no DISPLAY; nothing tested");
        return;
    }
    if setup.test_vst3().is_none() {
        return;
    }
    let mut host = WineHost::start_with(setup, &[]);
    host.map.forget_wine_dir();
    load_test_vst3(setup, &mut host, 1);
    let open = host.ask(Request::OpenEditor {
        slot: 1,
        title: "Täst ウィンドウ 1".into(),
    });
    assert_eq!(
        open,
        Reply::Editor {
            open: EditorOpen::Opening
        }
    );
    let opened = host.wait_for(WAIT, |notice| {
        matches!(
            notice,
            Notice::EditorOpened { slot: 1, .. } | Notice::EditorFailed { slot: 1, .. }
        )
    });
    assert!(
        matches!(opened, Some(Notice::EditorOpened { width, height, .. }) if width > 0 && height > 0),
        "{opened:?}"
    );
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(host.ask(Request::CloseEditor { slot: 1 }), Reply::Ok);
    assert_eq!(host.ask(Request::Unload { slot: 1 }), Reply::Ok);
}

/// A real plugin under Wine may take long to load (a sample library) or to be scanned.
const REAL_LOAD_WAIT: Duration = Duration::from_secs(120);
const REAL_WAIT: Duration = Duration::from_secs(30);
/// How long a real instrument is given to sound after its key: one that loads its samples
/// after it was loaded may be silent at first.
const REAL_SOUND_WAIT: Duration = Duration::from_secs(3);

/// The real plugin of `MELOET_WINE_REAL_PLUGIN` and the prefix it is used in.
struct Real {
    setup: &'static Setup,
    bundle: PathBuf,
}

impl Real {
    fn windows_bundle(&self) -> String {
        self.setup.windows(&self.bundle)
    }
}

fn real() -> Option<Real> {
    let Some(bundle) = std::env::var_os("MELOET_WINE_REAL_PLUGIN") else {
        eprintln!("MELOET_WINE_REAL_PLUGIN is not set; nothing tested");
        return None;
    };
    let setup = match std::env::var_os("MELOET_WINE_REAL_PREFIX") {
        Some(_) => real_prefix()?,
        None => setup()?,
    };
    let bundle = PathBuf::from(bundle);
    assert!(bundle.exists(), "{} is not there", bundle.display());
    Some(Real { setup, bundle })
}

/// The person's own prefix of `MELOET_WINE_REAL_PREFIX`, as it is.
fn real_prefix() -> Option<&'static Setup> {
    static REAL: OnceLock<Option<Setup>> = OnceLock::new();
    let setup = REAL.get_or_init(|| {
        let prefix = PathBuf::from(std::env::var_os("MELOET_WINE_REAL_PREFIX")?);
        let launch = wine_launch(|_| prefix)?;
        assert!(
            launch.prefix.join("drive_c").is_dir(),
            "{} is not a Wine prefix",
            launch.prefix.display()
        );
        Some(Setup { launch })
    });
    if setup.is_none() {
        eprintln!("MELOET_WINE or MELOET_WINE_PLUGHOST_EXE is not set; nothing tested");
    }
    setup.as_ref()
}

/// Every plugin the scan process finds in the real plugin's bundle, each printed.
fn real_scan(real: &Real) -> Vec<PluginInfo> {
    let (mut ours, theirs) = Channel::pair().unwrap();
    let mut command =
        launch::wine_scan_command(&real.setup.launch, &real.bundle, &[], &theirs, None).unwrap();
    command.env_remove(FAKE);
    let mut child = Killed(launch::spawn(&mut command).unwrap());
    drop((command, theirs));
    ours.set_read_timeout(Some(REAL_LOAD_WAIT)).unwrap();
    let began = Instant::now();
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
    eprintln!(
        "the scan of {} said {} frames in {:?}",
        real.windows_bundle(),
        frames.len(),
        began.elapsed()
    );
    let mut found = Vec::new();
    for frame in frames {
        match frame {
            ScanOutput::Found { plugin } => {
                eprintln!(
                    "found {} {:?} by {:?} (version {:?}): {:?}, editor {:?}, {} in, {} out",
                    plugin.key,
                    plugin.name,
                    plugin.vendor,
                    plugin.version,
                    plugin.kind,
                    plugin.editor,
                    plugin.audio_inputs,
                    plugin.audio_outputs
                );
                found.push(plugin);
            }
            other => eprintln!("{other:?}"),
        }
    }
    let ended = child.wait_for_exit(REAL_WAIT);
    eprintln!("the scan ended: {ended:?}");
    found
}

fn is_instrument(plugin: &PluginInfo) -> bool {
    matches!(
        plugin.kind,
        PluginKind::Instrument(_) | PluginKind::Both { .. }
    )
}

/// A host under the real plugin's prefix with the first instrument of its bundle loaded in
/// slot 0 (else its first plugin, as an effect).
fn real_loaded(real: &Real) -> (WineHost, EngineEnd, PluginInfo) {
    let found = real_scan(real);
    let plugin = (found.iter().find(|p| is_instrument(p)))
        .or(found.first())
        .expect("the scan found no plugin")
        .clone();
    let instrument = is_instrument(&plugin);
    let mut host = WineHost::start_with(real.setup, &[]);
    host.map.forget_wine_dir();
    host.control.set_read_timeout(Some(REAL_LOAD_WAIT)).unwrap();
    let began = Instant::now();
    let loaded = host.load_plugin(0, &plugin.key, &real.windows_bundle(), instrument);
    let (engine, loaded) = loaded.unwrap_or_else(|e| panic!("{}: {e}", plugin.name));
    eprintln!(
        "{} loaded as {} in {:?}: {loaded:?}",
        plugin.name,
        if instrument {
            "an instrument"
        } else {
            "an effect"
        },
        began.elapsed()
    );
    host.control.set_read_timeout(Some(REAL_WAIT)).unwrap();
    (host, engine, plugin)
}

#[test]
#[ignore = "needs Wine, the Windows build of meloet-plughost and a real VST3"]
fn real_wine_plugin_is_scanned() {
    let Some(real) = real() else { return };
    let found = real_scan(&real);
    assert!(!found.is_empty(), "the scan found no plugin");
}

#[test]
#[ignore = "needs Wine, the Windows build of meloet-plughost and a real VST3"]
fn real_wine_plugin_sounds() {
    let Some(real) = real() else { return };
    let (mut host, mut engine, plugin) = real_loaded(&real);
    let instrument = is_instrument(&plugin);
    let silence = [0.0f32; 256];
    for _ in 0..10 {
        block(&mut engine, &silence, &[]);
    }
    // An instrument gets its key; an effect a sine.
    let sine: Vec<f32> = (0..256)
        .map(|i| 0.3 * (i as f32 / 48_000.0 * 375.0 * std::f32::consts::TAU).sin())
        .collect();
    let input: &[f32] = if instrument { &silence } else { &sine };
    let key = [ToPlugin::Midi {
        frame: 0,
        data: [0x90, 60, 100],
    }];
    let began = Instant::now();
    let mut blocks = 0usize;
    let mut first_sound = None;
    let mut most: f32 = 0.0;
    // At the pace the engine runs them, so a plugin that loads its samples meanwhile has the
    // time it would have in meloet.
    while began.elapsed() < REAL_SOUND_WAIT {
        let events: &[ToPlugin] = if blocks == 0 && instrument { &key } else { &[] };
        let (left, right) = block(&mut engine, input, events);
        assert!(left.iter().chain(&right).all(|x| x.is_finite()));
        let loudest = peak(&left).max(peak(&right));
        most = most.max(loudest);
        blocks += 1;
        if loudest > 1e-4 && first_sound.is_none() {
            first_sound = Some(blocks);
        }
        if first_sound.is_some_and(|at| blocks >= at + 100) {
            break;
        }
        let next = began + BLOCK * blocks as u32;
        std::thread::sleep(next.saturating_duration_since(Instant::now()));
    }
    eprintln!(
        "{}: the peak is {most} ({:.1} dBFS) after {blocks} blocks; the first sound in block {first_sound:?}",
        plugin.name,
        20.0 * most.max(1e-12).log10()
    );
    if instrument {
        let off = [ToPlugin::Midi {
            frame: 0,
            data: [0x80, 60, 0],
        }];
        block(&mut engine, &silence, &off);
        for _ in 0..20 {
            block(&mut engine, &silence, &[]);
        }
    }
    assert!(most > 1e-4, "no sound: the peak is {most}");

    let params = match host.ask(Request::Params { slot: 0 }) {
        Reply::Params { params } => params,
        other => panic!("{other:?}"),
    };
    eprintln!("{}: {} parameters", plugin.name, params.len());
    let (reply, state) = host.ask_with(Request::GetState { slot: 0 }, &[]);
    assert_eq!(reply, Reply::State);
    eprintln!("{}: a state of {} bytes", plugin.name, state.len());
    assert_eq!(
        host.ask_with(Request::SetState { slot: 0 }, &state).0,
        Reply::Ok
    );
    for _ in 0..10 {
        block(&mut engine, &silence, &[]);
    }
    assert_eq!(host.ask(Request::Unload { slot: 0 }), Reply::Ok);
}

#[test]
#[ignore = "needs Wine, the Windows build of meloet-plughost, a real VST3 and a display"]
fn real_wine_plugin_opens_its_window() {
    let Some(real) = real() else { return };
    if std::env::var_os("DISPLAY").is_none() {
        eprintln!("no DISPLAY; nothing tested");
        return;
    }
    let (mut host, mut engine, plugin) = real_loaded(&real);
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
    let opened = host.wait_for(REAL_WAIT, |notice| {
        matches!(
            notice,
            Notice::EditorOpened { slot: 0, .. } | Notice::EditorFailed { slot: 0, .. }
        )
    });
    let Some(Notice::EditorOpened { width, height, .. }) = opened else {
        panic!("{opened:?}");
    };
    eprintln!("{}: a window of {width}x{height}", plugin.name);
    assert!(width > 0 && height > 0);
    let began = Instant::now();
    while began.elapsed() < Duration::from_secs(2) {
        block(&mut engine, &[0.0; 256], &[]);
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(host.ask(Request::CloseEditor { slot: 0 }), Reply::Ok);
    assert_eq!(host.ask(Request::Unload { slot: 0 }), Reply::Ok);
}
