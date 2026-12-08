//! A VST3 plugin on Windows: the test plugin of `tests/vst3_plugin`, read by the scan process
//! as a bundle folder, loaded from a single file in a long path and run through the shared
//! memory, and its view in a window, which comes to the front when meloet lets its process.
//! The tests with a window put it on the desktop and are ignored by default.
#![cfg(windows)]

mod common;

use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::ptr::null_mut;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use common::{FAKE, GEOMETRY, Host, Killed, block, exe};
use meloet_plugin::launch::{self, Channel};
use meloet_plugin::wire::{EditorOpen, Notice, Reply, Request, ScanOutput, WireError, read_frame};
use meloet_plugin::{EditorKind, PluginFormat, PluginInfo, PluginKey, PluginKind};
use meloet_testkit::{temp_dir, wait_until};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForWindow, SetProcessDpiAwarenessContext,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput, SetFocus, VK_F24,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, EnumWindows, GW_CHILD,
    GW_HWNDNEXT, GetClientRect, GetForegroundWindow, GetTopWindow, GetWindow, GetWindowRect,
    GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindow, IsWindowVisible, MSG, PM_REMOVE,
    PeekMessageW, PostMessageW, RegisterClassExW, SW_MINIMIZE, SWP_NOACTIVATE, SWP_NOMOVE,
    SWP_NOZORDER, SetForegroundWindow, SetWindowPos, ShowWindowAsync, TranslateMessage, WM_CLOSE,
    WM_KEYDOWN, WNDCLASSEXW, WNDPROC, WS_CHILD, WS_OVERLAPPEDWINDOW, WS_VISIBLE,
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

/// A scan process over a bundle, as core's scanner runs one, after its hello.
struct Scanning {
    ours: Channel,
    child: Killed,
}

impl Scanning {
    fn start(bundle: &Path, env: &[(&str, &str)]) -> Scanning {
        let (mut ours, theirs) = Channel::pair().unwrap();
        let mut command = launch::scan_command(
            Path::new(exe()),
            PluginFormat::Vst3,
            bundle,
            &[],
            &theirs,
            None,
        )
        .unwrap();
        command.env_remove(FAKE);
        for (name, value) in env {
            command.env(name, value);
        }
        let child = Killed(launch::spawn(&mut command).unwrap());
        drop((command, theirs));
        ours.set_read_timeout(Some(WAIT)).unwrap();
        common::hello(&mut ours);
        Scanning { ours, child }
    }

    /// The frames until the scan ends or `within` passes, and what ended the reading.
    fn read(&mut self, within: Duration) -> (Vec<ScanOutput>, Option<WireError>) {
        self.ours.set_read_timeout(Some(within)).unwrap();
        let mut frames = Vec::new();
        loop {
            match read_frame::<ScanOutput>(&mut self.ours) {
                Ok((frame, _)) => {
                    let last = matches!(frame, ScanOutput::Done | ScanOutput::Broken { .. });
                    frames.push(frame);
                    if last {
                        return (frames, None);
                    }
                }
                Err(e) => return (frames, Some(e)),
            }
        }
    }

    /// The scan said which plugin it reads, then nothing more for 2 s.
    fn stuck(&mut self) {
        let (said, end) = self.read_one(WAIT);
        assert_eq!(said, Some(probing()), "{end:?}");
        let (frames, end) = self.read(Duration::from_secs(2));
        assert_eq!(frames, []);
        assert!(timed_out(&end), "{end:?}");
    }

    fn read_one(&mut self, within: Duration) -> (Option<ScanOutput>, Option<WireError>) {
        self.ours.set_read_timeout(Some(within)).unwrap();
        match read_frame::<ScanOutput>(&mut self.ours) {
            Ok((frame, _)) => (Some(frame), None),
            Err(e) => (None, Some(e)),
        }
    }

    fn running(&mut self) -> bool {
        self.child.0.try_wait().unwrap().is_none()
    }
}

fn probing() -> ScanOutput {
    ScanOutput::Probing {
        id: ID.into(),
        name: Some(NAME.into()),
    }
}

fn timed_out(end: &Option<WireError>) -> bool {
    matches!(end, Some(WireError::Io(e)) if e.kind() == std::io::ErrorKind::TimedOut)
}

/// A plugin that crashes while it is read takes the scan process down at once, before or
/// after the scan said which plugin it reads: no box of Windows, and nothing holds the process
/// while a report of the crash is made (`SetErrorMode` of `meloet_os::process::begin`).
#[test]
fn a_plugin_that_crashes_while_it_is_read_ends_the_scan_process_at_once() {
    let dir = temp_dir("vst3-crash");
    let bundle = bundle_folder(&dir, "Crash");
    let faults = [
        ("crash", "create", 0xC000_0005u32),
        ("abort", "create", 0xC000_0409),
        ("crash", "init", 0xC000_0005),
    ];
    for (fault, at, code) in faults {
        let began = std::time::Instant::now();
        let env = [
            ("MELOET_TEST_VST3_FAULT", fault),
            ("MELOET_TEST_VST3_FAULT_AT", at),
        ];
        let mut scan = Scanning::start(&bundle, &env);
        let (frames, end) = scan.read(WAIT);
        let seen = began.elapsed();
        // Read in `InitDll`, the plugin is not yet one the scan names.
        let said = if at == "init" {
            vec![]
        } else {
            vec![probing()]
        };
        assert_eq!(frames, said, "{fault} at {at}");
        assert!(matches!(end, Some(WireError::Closed)), "{fault}: {end:?}");
        let ended = scan.child.wait_for_exit(WAIT).expect("the process ends");
        eprintln!("{fault} at {at}: the channel closed after {seen:?}, {ended:?}");
        assert_eq!(ended.code().map(|c| c as u32), Some(code), "{fault}");
        assert!(seen < Duration::from_secs(3), "{fault}: {seen:?}");
    }
}

/// A plugin that hangs while it is read leaves the scan process waiting after it said which
/// plugin it reads, until it is ended from outside (core's scanner does when its time is up).
#[test]
fn a_plugin_that_hangs_while_it_is_read_waits_until_the_scan_process_is_ended() {
    let dir = temp_dir("vst3-hang");
    let bundle = bundle_folder(&dir, "Hang");
    let mut scan = Scanning::start(&bundle, &[("MELOET_TEST_VST3_FAULT", "hang")]);
    scan.stuck();
    assert!(scan.running());
    scan.child.0.kill().unwrap();
    assert!(scan.child.wait_for_exit(WAIT).is_some());
}

/// A plugin that shows a box while it is read: the box is on the desktop until a person
/// answers it, and the scan goes on then; ended from outside, the process takes the box
/// with it.
#[test]
#[ignore = "puts a box on the desktop"]
fn a_box_a_plugin_shows_while_it_is_read_waits_for_a_person_or_goes_with_the_process() {
    let dir = temp_dir("vst3-box");
    let bundle = bundle_folder(&dir, "Box");
    let env = [("MELOET_TEST_VST3_FAULT", "box")];
    let shown = |scan: &mut Scanning| {
        scan.stuck();
        let pid = scan.child.0.id();
        let mut found = None;
        wait_until("the box", WAIT, || {
            found = find(pid, NAME);
            found.is_some()
        });
        found.unwrap()
    };

    let mut scan = Scanning::start(&bundle, &env);
    let shown_box = shown(&mut scan);
    scan.child.0.kill().unwrap();
    assert!(scan.child.wait_for_exit(WAIT).is_some());
    wait_until("the box to go with the process", WAIT, || {
        !exists(shown_box)
    });

    let mut scan = Scanning::start(&bundle, &env);
    let shown_box = shown(&mut scan);
    // The person closes it.
    // SAFETY: a window of the scan process.
    unsafe { PostMessageW(shown_box, WM_CLOSE, 0, 0) };
    let (frames, end) = scan.read(WAIT);
    assert!(end.is_none(), "{end:?}");
    assert!(
        matches!(&frames[..], [ScanOutput::Found { plugin }, ScanOutput::Done] if plugin.key == key()),
        "{frames:?}"
    );
}

/// With a `moduleinfo.json` that tells all of it, the plugin is found as reading its library
/// finds it, but for its window and its channels, and the library is not read (here, reading
/// it would crash the scan). A plugin the file names that the library does not have (a file
/// left from another version) is found too; loading that one fails, and the others load.
#[test]
fn moduleinfo_spares_reading_the_library_and_a_stale_one_does_not_hold_loading_back() {
    let dir = temp_dir("vst3-moduleinfo");
    let bundle = bundle_folder(&dir, "Described");
    let gone = PluginKey::vst3("00000000000000000000000000000001").unwrap();
    let class = |key: &PluginKey, name: &str| {
        format!(
            r#"{{ "CID": "{}", "Category": "Audio Module Class", "Name": "{name}",
            "Vendor": "meloet tests", "Version": "1.2.3", "Sub Categories": [ "Fx", ], }},"#,
            key.id()
        )
    };
    let text = format!(
        r#"{{ "Classes": [ {} {} ], }}"#,
        class(&key(), NAME),
        class(&gone, "Gone")
    );
    let resources = bundle.join("Contents").join("Resources");
    std::fs::create_dir_all(&resources).unwrap();
    std::fs::write(resources.join("moduleinfo.json"), text).unwrap();
    let log = dir.join("plugin.log");
    let env = [
        ("MELOET_TEST_VST3_FAULT", "crash"),
        ("MELOET_TEST_VST3_FAULT_AT", "init"),
        (LOG, log.to_str().unwrap()),
    ];
    let mut scan = Scanning::start(&bundle, &env);
    let (frames, end) = scan.read(WAIT);
    assert!(end.is_none(), "{end:?} after {frames:?}");
    let described = |key: &PluginKey, name: &str| ScanOutput::Found {
        plugin: PluginInfo {
            key: key.clone(),
            name: name.into(),
            vendor: "meloet tests".into(),
            version: "1.2.3".into(),
            kind: PluginKind::from_vst3(&["Fx"]),
            editor: EditorKind::Unknown,
            audio_inputs: 0,
            audio_outputs: 0,
        },
    };
    let probing_gone = ScanOutput::Probing {
        id: gone.id().into(),
        name: Some("Gone".into()),
    };
    assert_eq!(
        frames,
        [
            probing(),
            described(&key(), NAME),
            probing_gone,
            described(&gone, "Gone"),
            ScanOutput::Done
        ]
    );
    assert!(!log.exists(), "the library was read");

    let mut host = Host::start_with(GEOMETRY, &[]);
    let missing = host.load_plugin(0, &gone, bundle.to_str().unwrap()).err();
    assert!(missing.is_some_and(|why| why.contains("no class")));
    let (_, loaded) = host
        .load_plugin(1, &key(), bundle.to_str().unwrap())
        .unwrap();
    assert_eq!(loaded.editor, EditorKind::Unknown);
}

#[test]
fn a_single_file_in_a_long_path_is_loaded_and_halves_its_input() {
    let dir = temp_dir("vst3-load");
    let deep = dir.join("ü".repeat(120)).join("長い".repeat(60));
    std::fs::create_dir_all(&deep).unwrap();
    let file = deep.join("Single.vst3");
    std::fs::copy(library(), &file).unwrap();
    assert!(file.as_os_str().encode_wide().count() > 300);

    let log = dir.join("plugin.log");
    let mut host = Host::start_with(GEOMETRY, &[(LOG, log.to_str().unwrap())]);
    let (mut engine, loaded) = host.load_plugin(0, &key(), file.to_str().unwrap()).unwrap();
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
    // The host still answers: nothing the plugin printed reached the channel.
    assert_eq!(host.ask(Request::Unload { slot: 0 }), Reply::Ok);
    // Its view is made only for its window.
    let text = logged(&log, "createInstance");
    assert!(!text.lines().any(|l| l == "createView"), "{text}");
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

/// The window of another process the test below puts its own inside.
const PARENT: &str = "MELOET_TEST_FRONT_PARENT";
/// F24 keys that reached a window of this process.
static KEYS: AtomicU32 = AtomicU32::new(0);

unsafe extern "system" fn counting(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if message == WM_KEYDOWN && wparam == usize::from(VK_F24) {
        KEYS.fetch_add(1, Ordering::Relaxed);
    }
    // SAFETY: the message as Windows handed it in.
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}

/// A plain visible window of this thread that counts its keys: a top-level one, or one
/// inside `parent`.
fn counting_window(parent: HWND) -> HWND {
    let class: Vec<u16> = "meloet-test-front\0".encode_utf16().collect();
    let procedure: WNDPROC = Some(counting);
    let (style, size) = match parent.is_null() {
        true => (WS_OVERLAPPEDWINDOW, (900, 700)),
        false => (WS_CHILD, (400, 300)),
    };
    // SAFETY: the class's name is copied by Windows and its procedure is static; registering
    // it twice in a process only fails the second time.
    let window = unsafe {
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            style: 0,
            lpfnWndProc: procedure,
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: GetModuleHandleW(null_mut()),
            hIcon: null_mut(),
            hCursor: null_mut(),
            hbrBackground: null_mut(),
            lpszMenuName: std::ptr::null(),
            lpszClassName: class.as_ptr(),
            hIconSm: null_mut(),
        };
        RegisterClassExW(&class);
        CreateWindowExW(
            0,
            class.lpszClassName,
            class.lpszClassName,
            style | WS_VISIBLE,
            100,
            100,
            size.0,
            size.1,
            parent,
            null_mut(),
            GetModuleHandleW(null_mut()),
            std::ptr::null(),
        )
    };
    assert!(!window.is_null(), "{}", std::io::Error::last_os_error());
    window
}

/// Hands on the messages of this thread's windows, for `ms` (at least once).
fn settle(ms: u64) {
    let until = Instant::now() + Duration::from_millis(ms);
    loop {
        // SAFETY: plain calls on this thread's queue; `message` is filled before it is read.
        unsafe {
            let mut message: MSG = std::mem::zeroed();
            while PeekMessageW(&mut message, null_mut(), 0, 0, PM_REMOVE) != 0 {
                TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
        if Instant::now() >= until {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn front() -> HWND {
    // SAFETY: a plain question.
    unsafe { GetForegroundWindow() }
}

/// Whether the top-level window `a` is above `b`.
fn above(a: HWND, b: HWND) -> bool {
    // SAFETY: plain questions about the windows of the desktop.
    let mut window = unsafe { GetTopWindow(null_mut()) };
    while !window.is_null() && window != b {
        if window == a {
            return true;
        }
        // SAFETY: as above.
        window = unsafe { GetWindow(window, GW_HWNDNEXT) };
    }
    false
}

/// What a person's key press is to Windows: F24 (no keyboard has it) into the window in
/// front, which must be `ours`.
fn press_in(ours: HWND) {
    assert_eq!(
        front(),
        ours,
        "the test's window is not in front: nothing is sent"
    );
    let key = |flags| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VK_F24,
                wScan: 0,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    let keys = [key(0), key(KEYEVENTF_KEYUP)];
    // SAFETY: two inputs of the size said.
    let sent = unsafe { SendInput(2, keys.as_ptr(), size_of::<INPUT>() as i32) };
    assert_eq!(sent, 2, "{}", std::io::Error::last_os_error());
    settle(50);
}

/// Asks for the window of `slot` (opened, or raised when it is open) while this thread
/// hands on its messages: the top-level window of the plugin.
fn ask_for_window(host: &mut Host, slot: u32, title: &str) -> HWND {
    let open = match host.ask(Request::OpenEditor {
        slot,
        title: title.into(),
    }) {
        Reply::Editor { open } => open,
        other => panic!("{other:?}"),
    };
    if open == EditorOpen::Opening {
        let until = Instant::now() + WAIT;
        let opened = |n: &Notice| matches!(n, Notice::EditorOpened { slot: of, .. } if *of == slot);
        while (host.wait_for(Duration::from_millis(10), opened)).is_none() {
            assert!(Instant::now() < until, "{:?}", host.notices);
            settle(0);
        }
        host.notices.clear();
    }
    let pid = host.child.0.id();
    let mut found = None;
    wait_until("the window", WAIT, || {
        settle(0);
        found = find(pid, title);
        found.is_some()
    });
    settle(300);
    found.unwrap()
}

/// meloet, in front, lets the plugin's process take the front just before it asks for the
/// window (`meloet_os::process::let_to_front`, docs/architecture.md 20-14). Without that,
/// Windows keeps the window of a process in the background behind meloet's once the person
/// has pressed a key or clicked since that process started. A window of this test stands
/// for meloet's and takes the person's keys (F24, sent while it is in front). Someone else
/// using the desktop meanwhile moves the front: run it while nobody does.
#[test]
#[ignore = "puts windows on the desktop and sends a key to its own window"]
fn a_window_comes_to_the_front_when_meloet_lets_its_process() {
    // Before our window: a window whose messages wait for seconds is put behind a copy that
    // says it does not answer.
    let dir = temp_dir("vst3-front");
    let bundle = bundle_folder(&dir, "Front");
    let mut host = Host::start_with(GEOMETRY, &[]);
    host.load_plugin(1, &key(), bundle.to_str().unwrap())
        .unwrap();
    let pid = host.child.0.id();
    let let_in = || meloet_os::process::let_to_front(pid).expect("the window in front may let");
    let title = "Täst ウィンドウ front";

    let ours = counting_window(null_mut());
    settle(200);
    // SAFETY: a window of this thread.
    unsafe { SetForegroundWindow(ours) };
    settle(200);
    assert_eq!(front(), ours, "the test's window could not take the front");
    let take_back = || {
        // SAFETY: as above; this process had the last key.
        unsafe { SetForegroundWindow(ours) };
        settle(200);
        assert_eq!(
            front(),
            ours,
            "the test's window did not come back to the front"
        );
    };

    // The person pressed after the process started: on its own it stays behind.
    let keys = KEYS.load(Ordering::Relaxed);
    press_in(ours);
    assert_eq!(
        KEYS.load(Ordering::Relaxed),
        keys + 1,
        "the key reached our window"
    );
    let top = ask_for_window(&mut host, 1, title);
    assert!(front() != top && !above(top, ours), "opened without leave");
    ask_for_window(&mut host, 1, title);
    assert!(front() != top && !above(top, ours), "raised without leave");
    if front() != ours {
        take_back();
    }

    // Let in: raised, made anew, restored from the taskbar.
    let_in();
    ask_for_window(&mut host, 1, title);
    assert_eq!(front(), top, "raised");
    take_back();
    assert_eq!(host.ask(Request::CloseEditor { slot: 1 }), Reply::Ok);
    settle(200);
    if front() != ours {
        take_back();
    }
    press_in(ours);
    let_in();
    let top = ask_for_window(&mut host, 1, title);
    assert_eq!(front(), top, "made anew");
    take_back();
    // SAFETY: a window of another process, asked to go to the taskbar.
    unsafe { ShowWindowAsync(top, SW_MINIMIZE) };
    wait_until("the window to go down", WAIT, || {
        settle(0);
        // SAFETY: a plain question.
        unsafe { IsIconic(top) != 0 }
    });
    if front() != ours {
        take_back();
    }
    press_in(ours);
    let_in();
    ask_for_window(&mut host, 1, title);
    // SAFETY: a plain question.
    let down = unsafe { IsIconic(top) } != 0;
    assert_eq!((front(), down), (top, false), "restored");
    take_back();

    // The key goes into a window of another process inside ours, as a click in meloet's page
    // goes into a window of WebView2's process: the process of the window in front still
    // lets.
    let mut inside = std::process::Command::new(std::env::current_exe().unwrap());
    inside
        .args(["--ignored", "--exact", "a_window_of_another_process_inside"])
        .env(PARENT, (ours as isize).to_string())
        .stdout(std::process::Stdio::null());
    let inside = Killed(inside.spawn().unwrap());
    wait_until("the other process's window", WAIT, || {
        settle(0);
        // SAFETY: a plain question.
        !unsafe { GetWindow(ours, GW_CHILD) }.is_null()
    });
    settle(300);
    let keys = KEYS.load(Ordering::Relaxed);
    press_in(ours);
    assert_eq!(
        KEYS.load(Ordering::Relaxed),
        keys,
        "the key went to the other process"
    );
    let_in();
    ask_for_window(&mut host, 1, title);
    assert_eq!(
        front(),
        top,
        "raised after a key in another process's window"
    );

    drop((host, inside));
    // SAFETY: a window of this thread.
    unsafe { DestroyWindow(ours) };
}

/// 「ぜんぶ前に出す」 over the windows of two plugin hosts. The person's click goes into a window
/// of WebView2's process inside meloet's, so once the first host's window has come to the
/// front, meloet's process is neither in front nor the one that had the last input, and
/// Windows refuses its leave for the second host; the first host, in front, lets it
/// (`LetToFront`), and both windows come in front of meloet's, the second on top
/// (docs/architecture.md 20-14). As above, a window of this test stands for meloet's, and
/// one of another process inside it for WebView2's. Run it while nobody uses the desktop.
#[test]
#[ignore = "puts windows on the desktop and sends a key to its own window"]
fn the_windows_of_two_processes_come_to_the_front_one_after_the_other() {
    let dir = temp_dir("vst3-front-two");
    let bundle = bundle_folder(&dir, "Front");
    let mut first = Host::start_with(GEOMETRY, &[]);
    let mut second = Host::start_with(GEOMETRY, &[]);
    for host in [&mut first, &mut second] {
        host.load_plugin(1, &key(), bundle.to_str().unwrap())
            .unwrap();
    }
    let (one, two) = (first.child.0.id(), second.child.0.id());
    let let_in = |pid| meloet_os::process::let_to_front(pid).expect("the window in front may let");
    let titles = ("Täst ウィンドウ one", "Täst ウィンドウ two");

    let ours = counting_window(null_mut());
    settle(200);
    // SAFETY: a window of this thread.
    unsafe { SetForegroundWindow(ours) };
    settle(200);
    assert_eq!(front(), ours, "the test's window could not take the front");
    let take_back = || {
        // SAFETY: as above; this process had the last key.
        unsafe { SetForegroundWindow(ours) };
        settle(200);
        assert_eq!(
            front(),
            ours,
            "the test's window did not come back to the front"
        );
    };

    // Both windows open, and go behind ours.
    press_in(ours);
    let_in(one);
    let top_one = ask_for_window(&mut first, 1, titles.0);
    assert_eq!(front(), top_one, "the first opened");
    take_back();
    let_in(two);
    let top_two = ask_for_window(&mut second, 1, titles.1);
    assert_eq!(front(), top_two, "the second opened");
    take_back();
    assert!(above(ours, top_one) && above(ours, top_two));

    // The key goes into a window of another process inside ours, as a click in meloet's page.
    let mut inside = std::process::Command::new(std::env::current_exe().unwrap());
    inside
        .args(["--ignored", "--exact", "a_window_of_another_process_inside"])
        .env(PARENT, (ours as isize).to_string())
        .stdout(std::process::Stdio::null());
    let inside = Killed(inside.spawn().unwrap());
    wait_until("the other process's window", WAIT, || {
        settle(0);
        // SAFETY: a plain question.
        !unsafe { GetWindow(ours, GW_CHILD) }.is_null()
    });
    settle(300);
    let keys = KEYS.load(Ordering::Relaxed);
    press_in(ours);
    assert_eq!(
        KEYS.load(Ordering::Relaxed),
        keys,
        "the key went to the other process"
    );

    // As meloet does it: the first is let and raised; then this process may let no more,
    // and the first host, in front, lets the second. meloet's own leave, refused and naming
    // the same process, still comes before the second window is asked for: it takes nothing
    // away.
    let_in(one);
    ask_for_window(&mut first, 1, titles.0);
    assert_eq!(front(), top_one, "the first raised");
    let refused = "this process may still let: it is in front, it had the last input, or a \
                   debugger is attached";
    assert!(meloet_os::process::let_to_front(two).is_err(), "{refused}");
    assert_eq!(first.ask(Request::LetToFront { pid: two }), Reply::Ok);
    assert!(meloet_os::process::let_to_front(two).is_err(), "{refused}");
    ask_for_window(&mut second, 1, titles.1);
    assert_eq!(front(), top_two, "the second raised");
    assert!(
        above(top_two, top_one) && above(top_one, ours),
        "both in front of ours, the second on top"
    );

    drop((first, second, inside));
    // SAFETY: a window of this thread.
    unsafe { DestroyWindow(ours) };
}

/// The other process of the two tests above: a window inside the one [`PARENT`] names, with
/// the keyboard, until that one goes. Nothing without it.
#[test]
#[ignore = "a part of the tests above of windows coming to the front"]
fn a_window_of_another_process_inside() {
    let Some(parent) = std::env::var(PARENT).ok() else {
        return;
    };
    let parent = parent.parse::<isize>().unwrap() as HWND;
    let window = counting_window(parent);
    // SAFETY: a window of this thread, whose input is the parent's thread's since it went in.
    unsafe { SetFocus(window) };
    let until = Instant::now() + Duration::from_secs(30);
    // SAFETY: a plain question.
    while Instant::now() < until && unsafe { IsWindow(parent) } != 0 {
        settle(10);
    }
}
