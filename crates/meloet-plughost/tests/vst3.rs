//! A VST3 plugin on Windows: the test plugin of `tests/vst3_plugin`, read by the scan process
//! as a bundle folder, loaded from a single file in a long path and run through the shared
//! memory, and its view in a window. The test with a window puts it on the desktop and is
//! ignored by default.
#![cfg(windows)]

mod common;

use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;

use common::{FAKE, GEOMETRY, Host, Killed, block, exe};
use meloet_plugin::launch::{self, Channel};
use meloet_plugin::wire::{EditorOpen, Notice, Reply, Request, ScanOutput, read_frame};
use meloet_plugin::{EditorKind, PluginFormat, PluginInfo, PluginKey, PluginKind};
use meloet_testkit::{temp_dir, wait_until};
use windows_sys::Win32::Foundation::{HWND, LPARAM, RECT};
use windows_sys::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForWindow, SetProcessDpiAwarenessContext,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClientRect, GetWindowRect, GetWindowTextW, GetWindowThreadProcessId, IsWindow,
    IsWindowVisible, PostMessageW, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOZORDER, SetWindowPos,
    WM_CLOSE,
};

/// The test plugin's class id ("meloet-test-vst3") and what it says of itself.
const ID: &str = "6D656C6F65742D746573742D76737433";
const NAME: &str = "Täst ウィンドウ";
const LOG: &str = "MELOET_TEST_VST3_LOG";
const GROW: &str = "MELOET_TEST_VST3_GROW";
const WAIT: Duration = Duration::from_secs(10);

fn key() -> PluginKey {
    PluginKey::vst3(ID).unwrap()
}

/// The test plugin's library, built here into the target folder of these tests.
fn library() -> &'static Path {
    static BUILT: OnceLock<PathBuf> = OnceLock::new();
    BUILT.get_or_init(|| {
        let profile = Path::new(exe()).parent().expect("the profile folder");
        let target = profile.parent().expect("the target folder");
        let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
        let mut build = std::process::Command::new(cargo);
        build.args(["build", "--quiet", "-p", "meloet-plughost"]);
        build
            .args(["--example", "test_vst3", "--target-dir"])
            .arg(target);
        if profile.ends_with("release") {
            build.arg("--release");
        }
        assert!(build.status().expect("cargo runs").success());
        profile.join("examples").join("test_vst3.dll")
    })
}

/// A bundle folder `<name>.vst3` in `dir`, as a plugin's installer makes one.
fn bundle_folder(dir: &Path, name: &str) -> PathBuf {
    let bundle = dir.join(format!("{name}.vst3"));
    let inside = bundle.join("Contents").join("x86_64-win");
    std::fs::create_dir_all(&inside).unwrap();
    std::fs::copy(library(), inside.join(format!("{name}.vst3"))).unwrap();
    bundle
}

/// The plugin's text of the log, once it has written `line`.
fn logged(log: &Path, line: &str) -> String {
    let mut text = String::new();
    wait_until(line, WAIT, || {
        text = std::fs::read_to_string(log).unwrap_or_default();
        text.lines().any(|l| l == line)
    });
    text
}

#[test]
fn the_scan_process_reads_a_bundle_folder_and_what_the_plugin_prints_stays_out() {
    let dir = temp_dir("vst3-scan");
    let bundle = bundle_folder(&dir, "Täst プラグイン");
    let log = dir.join("plugin.log");
    let (mut ours, theirs) = Channel::pair().unwrap();
    let mut command = launch::scan_command(
        Path::new(exe()),
        PluginFormat::Vst3,
        &bundle,
        &[],
        &theirs,
        None,
    )
    .unwrap();
    command.env_remove(FAKE).env(LOG, &log);
    let mut child = Killed(command.spawn().unwrap());
    drop((command, theirs));
    ours.set_read_timeout(Some(WAIT)).unwrap();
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
        key: key(),
        name: NAME.into(),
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
                id: ID.into(),
                name: Some(NAME.into())
            },
            ScanOutput::Found { plugin: found },
            ScanOutput::Done
        ]
    );
    let ended = child.wait_for_exit(WAIT).expect("the scan ends");
    assert_eq!(ended.code(), Some(0));
    // The plugin did print (on every runtime's standard output) while it was read.
    assert!(logged(&log, "InitDll").contains("createInstance"));
}

#[test]
fn a_single_file_in_a_long_path_is_loaded_and_halves_its_input() {
    let dir = temp_dir("vst3-load");
    let deep = dir.join("ü".repeat(120)).join("長い".repeat(60));
    std::fs::create_dir_all(&deep).unwrap();
    let file = deep.join("Single.vst3");
    std::fs::copy(library(), &file).unwrap();
    assert!(file.as_os_str().encode_wide().count() > 300);

    let mut host = Host::start_with(GEOMETRY, &[]);
    let (mut engine, loaded) = host.load_plugin(0, &key(), file.to_str().unwrap()).unwrap();
    assert_eq!(
        (loaded.audio_inputs, loaded.audio_outputs, loaded.editor),
        (2, 2, EditorKind::X11)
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
    // The host still answers: nothing the plugin printed reached the channel.
    assert_eq!(host.ask(Request::Unload { slot: 0 }), Reply::Ok);
}

/// The visible top-level window of the process `pid` with the title `title`.
fn find(pid: u32, title: &str) -> Option<HWND> {
    struct Looked<'a> {
        pid: u32,
        title: &'a str,
        found: Option<HWND>,
    }
    unsafe extern "system" fn each(window: HWND, looked: LPARAM) -> i32 {
        // SAFETY: `looked` is the `Looked` below, for the length of `EnumWindows`.
        let looked = unsafe { &mut *(looked as *mut Looked) };
        let mut pid = 0;
        let mut text = [0u16; 256];
        // SAFETY: a window Windows hands in, and room for its title.
        let length = unsafe {
            GetWindowThreadProcessId(window, &mut pid);
            GetWindowTextW(window, text.as_mut_ptr(), text.len() as i32)
        };
        let title = String::from_utf16_lossy(&text[..length.max(0) as usize]);
        // SAFETY: as above.
        if pid == looked.pid && title == looked.title && unsafe { IsWindowVisible(window) } != 0 {
            looked.found = Some(window);
            return 0;
        }
        1
    }
    let mut looked = Looked {
        pid,
        title,
        found: None,
    };
    // SAFETY: `each` reads `looked` only while this call runs.
    unsafe { EnumWindows(Some(each), &mut looked as *mut Looked as LPARAM) };
    looked.found
}

fn client_size(window: HWND) -> (u32, u32) {
    let mut rect = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    // SAFETY: a window handle and a rectangle to fill.
    unsafe { GetClientRect(window, &mut rect) };
    (
        (rect.right - rect.left) as u32,
        (rect.bottom - rect.top) as u32,
    )
}

fn exists(window: HWND) -> bool {
    // SAFETY: any handle may be asked about.
    unsafe { IsWindow(window) != 0 }
}

/// Opens the window of `slot`: its size, and the window.
fn open(host: &mut Host, slot: u32, title: &str) -> ((u32, u32), HWND) {
    host.notices.clear();
    let open = host.ask(Request::OpenEditor {
        slot,
        title: title.into(),
    });
    assert_eq!(
        open,
        Reply::Editor {
            open: EditorOpen::Opening
        }
    );
    let opened = host.wait_for(WAIT, |notice| {
        matches!(notice, Notice::EditorOpened { slot: of, .. } | Notice::EditorFailed { slot: of, .. } if *of == slot)
    });
    let Some(Notice::EditorOpened { width, height, .. }) = opened else {
        panic!("{opened:?}");
    };
    let pid = host.child.0.id();
    let mut found = None;
    wait_until("the window", WAIT, || {
        found = find(pid, title);
        found.is_some()
    });
    ((width, height), found.unwrap())
}

#[test]
#[ignore = "puts a window on the desktop"]
fn the_view_goes_into_a_window_at_its_scale_and_the_window_follows_it() {
    // Sizes in this test are the screen's own dots, as the host's are.
    // SAFETY: a setting of this test process, before it has any window.
    unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    let dir = temp_dir("vst3-window");
    let bundle = bundle_folder(&dir, "Window");
    let log = dir.join("plugin.log");
    let mut host = Host::start_with(GEOMETRY, &[(LOG, log.to_str().unwrap()), (GROW, "1")]);
    host.load_plugin(1, &key(), bundle.to_str().unwrap())
        .unwrap();
    let title = "Täst ウィンドウ 1";
    let ((width, height), top) = open(&mut host, 1, title);

    // SAFETY: a window of the host.
    let scale = unsafe { GetDpiForWindow(top) } as f32 / 96.0;
    let scaled = |(w, h): (u32, u32)| {
        let by = |length: u32| (length as f32 * scale).round() as u32;
        (by(w), by(h))
    };
    assert_eq!((width, height), scaled((300, 200)));
    // The view was told its scale before it went into the window.
    let text = logged(&log, &format!("attached at {scale:.2}"));
    let told = text
        .find(&format!("scale {scale:.2}"))
        .expect("the scale was told");
    assert!(told < text.find("attached").unwrap(), "{text}");

    // The view asks to grow, and the window follows.
    let grown = scaled((400, 260));
    wait_until("the window to grow", WAIT, || client_size(top) == grown);

    // The person makes it larger; the view is told.
    let mut outer = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    // SAFETY: a window of the host, and a rectangle to fill.
    unsafe {
        GetWindowRect(top, &mut outer);
        let flags = SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE;
        let (w, h) = (outer.right - outer.left, outer.bottom - outer.top);
        SetWindowPos(top, std::ptr::null_mut(), 0, 0, w + 40, h + 30, flags);
    }
    let larger = (grown.0 + 40, grown.1 + 30);
    assert_eq!(client_size(top), larger);
    logged(&log, &format!("size {}x{}", larger.0, larger.1));

    // The person closes it.
    // SAFETY: a window of the host.
    unsafe { PostMessageW(top, WM_CLOSE, 0, 0) };
    let closed = host.wait_for(WAIT, |n| *n == Notice::EditorClosed { slot: 1 });
    assert!(closed.is_some(), "{:?}", host.notices);
    wait_until("the window to go", WAIT, || !exists(top));
    logged(&log, "removed");

    // Opened again, it goes with the process.
    let (_, top) = open(&mut host, 1, title);
    drop(host);
    wait_until("the window to go with the process", WAIT, || !exists(top));
}
