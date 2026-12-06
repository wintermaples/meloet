//! The Tauri shell: hands commands and Channels across, and owns no state.

// A program of the desktop on Windows, which opens no console beside the window; what it writes to
// stderr reaches a caller that hands it a pipe or a file. The tests stay console programs.
#![cfg_attr(all(windows, not(test)), windows_subsystem = "windows")]

mod answers;
mod core_handle;
mod crashes;
#[cfg(feature = "dev-hooks")]
mod devhooks;
mod frame;
mod pcwindow;
mod single;
mod takes;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
use linux as os;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows as os;

use std::sync::atomic::{AtomicBool, AtomicU16, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::Duration;

use meloet_core::ShellRequest;
use meloet_protocol::{
    Change, Command, HelloReply, Language, PROTOCOL_VERSION, SendReply, ServerMessage, Snapshot,
};
use tauri::ipc::{Channel, InvokeResponseBody};
use tauri::webview::PageLoadEvent;
use tauri::{
    AppHandle, DragDropEvent, LogicalSize, Manager, RunEvent, State, WebviewWindow, WindowEvent,
};

use crate::core_handle::CoreHandle;

type Core = Arc<dyn CoreHandle>;

/// How long the PC's ending waits for the recovery file. The session ends the programs 5 s
/// after SIGTERM (systemd's `TimeoutStopSec` for app scopes); this leaves time to end. Windows
/// waits as long for each window's answer before it asks the person.
const ENDING_WAIT: Duration = Duration::from_secs(3);

/// Ends meloet without asking about unsaved changes, as when the PC ends: the recovery file
/// is written (waiting for it no longer than `ENDING_WAIT`, off the calling thread), then
/// meloet ends the usual way. A second call meanwhile changes nothing. From the first call on,
/// a later meloet gets no answer (`single::First::end`).
pub(crate) fn end_without_asking(app: &AppHandle, core: Arc<dyn CoreHandle>) {
    static ENDING: AtomicBool = AtomicBool::new(false);
    if ENDING.swap(true, Relaxed) {
        return;
    }
    if let Some(first) = app.try_state::<Arc<single::First>>() {
        first.end();
    }
    let waiting = app.clone();
    let waited = std::thread::Builder::new()
        .name("meloet-ending".into())
        .spawn(move || {
            if !core.pc_ending(ENDING_WAIT) {
                eprintln!("meloet: the recovery file was not written in time");
            }
            waiting.exit(0);
        });
    if waited.is_err() {
        app.exit(0);
    }
}

/// Takes the mp3 encoder's tuning knobs out of the environment, so that an exported mp3 is
/// the same whatever the person's environment holds.
fn clear_mp3_tuning() {
    for name in meloet_export::sink::MP3_ENCODER_ENV {
        // SAFETY: called first in main, before any thread exists.
        unsafe { std::env::remove_var(name) };
    }
}

#[tauri::command]
fn hello(protocol_version: u32, core: State<'_, Core>) -> HelloReply {
    let language = core.snapshot().state.workspace.language;
    ENGLISH.store(language == Language::En, Relaxed);
    HelloReply {
        protocol_version: PROTOCOL_VERSION,
        ok: protocol_version == PROTOCOL_VERSION,
        mono_us: meloet_os::clock::monotonic_us(),
        language,
    }
}

/// The language of the page, as its greeting took it: the page loads itself again whenever
/// the language changes, so the PC's windows the shell shows follow it.
static ENGLISH: AtomicBool = AtomicBool::new(false);

fn page_language() -> Language {
    if ENGLISH.load(Relaxed) {
        Language::En
    } else {
        Language::Ja
    }
}

/// Counts the pages the WebView started to load. The Channels of an earlier page still "send"
/// without an error, into a page that is gone, so they are dropped by this number.
static PAGE: AtomicU64 = AtomicU64::new(0);

#[tauri::command]
fn subscribe(
    messages: Channel<ServerMessage>,
    telemetry: Channel<InvokeResponseBody>,
    core: State<'_, Core>,
) {
    let page = PAGE.load(Relaxed);
    core.subscribe(
        Box::new(move |message| PAGE.load(Relaxed) == page && messages.send(message).is_ok()),
        Box::new(move |bytes| {
            PAGE.load(Relaxed) == page
                && telemetry
                    .send(InvokeResponseBody::Raw(bytes.to_vec()))
                    .is_ok()
        }),
    );
}

#[tauri::command]
fn snapshot(core: State<'_, Core>) -> Snapshot {
    core.snapshot()
}

#[tauri::command]
fn send(command: Command, core: State<'_, Core>) -> SendReply {
    SendReply {
        rev: core.send(command),
    }
}

/// `send` without the reply: the screen does not wait for the core (the keys of the PC
/// keyboard).
#[tauri::command]
fn post(command: Command, core: State<'_, Core>) {
    core.post(command);
}

#[tauri::command]
fn clock() -> u64 {
    meloet_os::clock::monotonic_us()
}

/// Development only: whether `MELOET_MEASURE_DIR` is set.
#[cfg(feature = "dev-hooks")]
#[tauri::command]
fn measure_enabled() -> bool {
    meloet_core::measure::dir_from_env().is_some()
}

/// Development only: writes `json` to `<MELOET_MEASURE_DIR>/<name>`.
#[cfg(feature = "dev-hooks")]
#[tauri::command]
fn measure_report(name: String, json: String) -> Result<(), String> {
    let dir = meloet_core::measure::dir_from_env().ok_or("MELOET_MEASURE_DIR is not set")?;
    meloet_core::measure::write_report(&dir, &name, &json)
}

/// Development only: the screen's input script (`MELOET_UI_SCRIPT`), only while measuring.
#[cfg(feature = "dev-hooks")]
#[tauri::command]
fn ui_script() -> Option<String> {
    devhooks::ui_script()
}

/// Where a drag over the window is, in px of the page from the top left corner of the
/// window's inside. `units`: how many of the position's units make a px of the page
/// ([`drag_units`]).
///
/// tauri-runtime-wry 2.12.3 (`src/lib.rs`, `with_drag_drop_handler`) wraps the numbers wry
/// 0.57.2 gives in a `PhysicalPosition` without scaling them, whatever they are.
///
/// On Linux they are the `x` and `y` of GTK's `drag-motion` and `drag-drop` signals on the
/// WebView (wry `src/webkitgtk/drag_drop.rs`): the widget's own coordinates, which GTK counts
/// in logical px whatever the screen's scale factor, so they are not physical px here. The
/// place `Enter` gives is the last motion before the files were known, (0, 0) when there was
/// none; the next motion comes as an `Over`.
///
/// On Windows they are the place OLE gives the drop target (`DragEnter`, `DragOver`, `Drop`),
/// in px of the screen, turned by `ScreenToClient` into the client area of the WebView2 window
/// wry registered the target on (wry `src/webview2/drag_drop.rs`): physical px from the top
/// left corner of the page, as the WebView fills the window's inside (no decorations) and
/// meloet is aware of each monitor's DPI (its manifest). `Enter` has the place of its own.
/// `units` is what WebView2 makes of a px of the page there: its rasterization scale, which
/// Microsoft's docs call the monitor's scale combined with the text size the person set, times
/// its zoom.
///
/// meloet zooms with CSS variables and never the WebView's own zoom, so on Linux a logical px
/// of the widget is a px of the page, and on Windows the zoom is 1.
fn page_px(position: &tauri::PhysicalPosition<f64>, units: f64) -> (i32, i32) {
    (
        (position.x / units).round() as i32,
        (position.y / units).round() as i32,
    )
}

/// The `units` of [`page_px`] for drags over `window`: 1 on Linux; on Windows the page's scale,
/// else the window's scale factor. Only on the main thread.
fn drag_units(window: &WebviewWindow) -> f64 {
    #[cfg(windows)]
    let units = (os::pcwindow::page_scale(window))
        .or_else(|| window.scale_factor().ok())
        .filter(|units| units.is_finite() && *units > 0.0);
    #[cfg(not(windows))]
    let units = {
        let _ = window;
        None
    };
    units.unwrap_or(1.0)
}

/// The inside of the window in logical px. Only on the main thread: a getter waits for it.
fn content_size(window: &WebviewWindow) -> Option<LogicalSize<f64>> {
    let factor = window.scale_factor().ok()?;
    // With decorations drawn by GTK itself (Wayland) the window's own "inner size" counts the
    // title bar and the shadows; the webview's size does not.
    let webview: &tauri::Webview = window.as_ref();
    let size = webview.size().ok()?.to_logical::<f64>(factor);
    (size.width > 1.0 && size.height > 1.0).then_some(size)
}

/// Keeps the inside of the window from getting smaller than the smallest window at the zoom.
#[derive(Default)]
struct SmallestSize {
    scale: AtomicU16,
    /// The zoom and the decorations the size limit was last set for.
    applied: Mutex<Option<(u16, (f64, f64))>>,
}

impl SmallestSize {
    /// Sets the limit again when the zoom or the decorations changed, and grows a window that
    /// is below it. Only on the main thread.
    fn apply(&self, window: &WebviewWindow) {
        let scale = self.scale.load(Relaxed);
        // Not known yet: start without, and come back when the window is on the screen.
        let around = os::window::decorations(window).unwrap_or((0.0, 0.0));
        let mut applied = self.applied.lock().unwrap_or_else(|e| e.into_inner());
        if *applied == Some((scale, around)) {
            return;
        }
        *applied = Some((scale, around));
        let min = meloet_core::layout::min_window(scale);
        // The limit is on the window's own size, which counts the decorations.
        let limit = LogicalSize::new(min.width + around.0, min.height + around.1);
        if let Err(e) = window.set_min_size(Some(limit)) {
            eprintln!("meloet: cannot set the smallest window size: {e}");
        }
        if let Some(now) = content_size(window)
            && (now.width < min.width || now.height < min.height)
        {
            // This size is the inside.
            let size = LogicalSize::new(now.width.max(min.width), now.height.max(min.height));
            if let Err(e) = window.set_size(size) {
                eprintln!("meloet: cannot grow the window: {e}");
            }
        }
    }
}

/// The shell learns the zoom the way the screen does: it listens to the patches first, then
/// reads the snapshot. The core stays the only owner of the zoom.
fn follow_scale(core: &Core, window: WebviewWindow) {
    let smallest = Arc::new(SmallestSize::default());
    let (listener, on_patch) = (window.clone(), smallest.clone());
    core.listen(Box::new(move |message| {
        if let ServerMessage::Patch(patch) = message {
            for change in &patch.changes {
                // The workspace section also changes at every resize; only a new zoom is
                // passed on.
                if let Change::Workspace(workspace) = change
                    && on_patch.scale.swap(workspace.scale, Relaxed) != workspace.scale
                {
                    // This is the core thread, and the main thread may be waiting for it.
                    let (window, smallest) = (listener.clone(), on_patch.clone());
                    let _ = listener.run_on_main_thread(move || smallest.apply(&window));
                }
            }
        }
        true
    }));
    let scale = core.snapshot().state.workspace.scale;
    smallest.scale.store(scale, Relaxed);
    smallest.apply(&window);
    // The decorations are known only once the window is on the screen, and can change.
    let resized = window.clone();
    window.on_window_event(move |event| {
        if let WindowEvent::Resized(_) = event {
            smallest.apply(&resized);
        }
    });
}

/// What the screen the window is on can give to the inside of the window, in logical px: its
/// work area minus what the window takes around its inside.
fn screen_space(window: &WebviewWindow) -> Option<(f32, f32)> {
    let monitor = window.current_monitor().ok()??;
    let area = monitor
        .work_area()
        .size
        .to_logical::<f64>(monitor.scale_factor());
    let factor = window.scale_factor().ok()?;
    let outer = window.outer_size().ok()?.to_logical::<f64>(factor);
    let inside = content_size(window);
    #[cfg(feature = "dev-hooks")]
    if std::env::var_os("MELOET_DEBUG_SCREEN").is_some() {
        eprintln!("meloet: work area {area:?}, window {outer:?}, inside {inside:?}");
    }
    // Neither size is known before the window is on the screen.
    let around = |outer: f64, inside: Option<f64>| inside.map_or(0.0, |i| (outer - i).max(0.0));
    let width = area.width - around(outer.width, inside.map(|s| s.width));
    let height = area.height - around(outer.height, inside.map(|s| s.height));
    (width > 0.0 && height > 0.0).then_some((width as f32, height as f32))
}

/// Tells the core the screen space now and whenever it may have changed. The core is told only
/// when the numbers differ, and never waits here: this runs on the main thread.
fn follow_screen(core: &Core, window: &WebviewWindow) {
    let tell = {
        let (core, window) = (core.clone(), window.clone());
        let last = Mutex::new(None);
        move || {
            let space = screen_space(&window);
            let mut last = last.lock().unwrap_or_else(|e| e.into_inner());
            if let Some((width, height)) = space
                && *last != space
            {
                *last = space;
                core.set_screen_space(width, height);
            }
        }
    };
    tell();
    window.on_window_event(move |event| {
        if matches!(
            event,
            WindowEvent::Moved(_)
                | WindowEvent::Resized(_)
                | WindowEvent::ScaleFactorChanged { .. }
        ) {
            tell();
        }
    });
}

/// What the core asks of the shell. On the core thread: nothing here waits for the main thread.
fn shell_request(
    app: &AppHandle,
    window: &WebviewWindow,
    core: &Weak<dyn CoreHandle>,
    first: Option<&single::First>,
    request: ShellRequest,
) {
    let (pick, folder) = match request {
        ShellRequest::Exit => {
            if let Some(first) = first {
                first.end();
            }
            app.exit(0);
            return;
        }
        ShellRequest::ShowFile { path } => {
            pcwindow::show_file(path);
            return;
        }
        ShellRequest::OpenUrl { url } => {
            pcwindow::open_url(url);
            return;
        }
        ShellRequest::OpenFile { path } => {
            pcwindow::open_file(path);
            return;
        }
        ShellRequest::PickSongFile { folder } => {
            #[cfg(feature = "dev-hooks")]
            if let Some(path) = devhooks::take_open_song() {
                if let Some(core) = core.upgrade() {
                    core.song_file_picked(Some(path));
                }
                return;
            }
            (pcwindow::Pick::SongFile, folder)
        }
        ShellRequest::PickFolder { folder } => (pcwindow::Pick::Folder, folder),
        ShellRequest::PickPluginPlace { folder } => (pcwindow::Pick::PluginPlace, folder),
        ShellRequest::PickSaveAs { folder, name } => (pcwindow::Pick::SaveAs { name }, folder),
        ShellRequest::PickSf2 { folder } => (pcwindow::Pick::Sf2, folder),
        ShellRequest::PickAudio { folder, many } => (pcwindow::Pick::Audio { many }, folder),
        ShellRequest::PickExportPlace {
            folder,
            folder_only: true,
            ..
        } => (pcwindow::Pick::ExportFolder, folder),
        ShellRequest::PickExportPlace { folder, name, .. } => {
            (pcwindow::Pick::ExportFile { name }, folder)
        }
        ShellRequest::PickExportPicture { folder } => (pcwindow::Pick::Picture, folder),
        ShellRequest::PickReference { folder } => (pcwindow::Pick::Reference, folder),
        ShellRequest::PickSettingsExport { folder, name } => {
            (pcwindow::Pick::SettingsExport { name }, folder)
        }
        ShellRequest::PickSettingsImport { folder } => (pcwindow::Pick::SettingsImport, folder),
        ShellRequest::PickMidi { folder } => (pcwindow::Pick::Midi, folder),
        ShellRequest::PickMaterialFolder { folder } => (pcwindow::Pick::MaterialFolder, folder),
        ShellRequest::PickSfz { folder } => (pcwindow::Pick::Sfz, folder),
    };
    let answer = {
        let (core, pick) = (core.clone(), pick.clone());
        move |paths: Vec<std::path::PathBuf>| {
            if let Some(core) = core.upgrade() {
                if let pcwindow::Pick::Audio { .. } = pick {
                    core.audio_picked(paths);
                    return;
                }
                let path = paths.into_iter().next();
                match pick {
                    pcwindow::Pick::SongFile => core.song_file_picked(path),
                    pcwindow::Pick::Folder => core.folder_picked(path),
                    pcwindow::Pick::PluginPlace => core.plugin_place_picked(path),
                    pcwindow::Pick::SaveAs { .. } => core.save_as_picked(path),
                    pcwindow::Pick::Sf2 => core.sf2_picked(path),
                    pcwindow::Pick::ExportFile { .. } | pcwindow::Pick::ExportFolder => {
                        core.export_place_picked(path);
                    }
                    pcwindow::Pick::Picture => core.export_picture_picked(path),
                    pcwindow::Pick::Reference => core.reference_picked(path),
                    pcwindow::Pick::SettingsExport { .. } => core.settings_export_picked(path),
                    pcwindow::Pick::SettingsImport => core.settings_import_picked(path),
                    pcwindow::Pick::Midi => core.midi_picked(path),
                    pcwindow::Pick::MaterialFolder => core.material_folder_picked(path),
                    pcwindow::Pick::Sfz => core.sfz_picked(path),
                    pcwindow::Pick::Audio { .. } => {}
                }
            }
        }
    };
    let on_main = window.clone();
    let shared = Arc::new(Mutex::new(Some(answer)));
    let fallback = shared.clone();
    let asked = window.run_on_main_thread(move || {
        if let Some(answer) = shared.lock().unwrap_or_else(|e| e.into_inner()).take() {
            pcwindow::pick(&on_main, pick, page_language(), folder, answer);
        }
    });
    if let Err(e) = asked {
        eprintln!("meloet: cannot show the PC's window: {e}");
        if let Some(answer) = fallback.lock().unwrap_or_else(|e| e.into_inner()).take() {
            answer(Vec::new());
        }
    }
}

/// The socket of 「AI とつなぐ」 follows the switch; the core holds the link, and ends it when
/// the core ends.
fn start_ai_link(core: &Arc<meloet_core::Core>) {
    let meloet = Arc::new(meloet_ai::CoreLink(Arc::downgrade(core)));
    match meloet_ai::AiLink::start(meloet, meloet_ai::Options::from_env()) {
        Ok(link) => core.set_ai_switch(Box::new(move |on| link.switch(on))),
        Err(e) => eprintln!("meloet: no thread for the AI link: {e}"),
    }
}

/// What `first_or_hand_over` keeps for as long as meloet runs.
enum Only {
    First(Arc<single::First>),
    /// Running without the check; the lock, when one was taken, keeps a later meloet out.
    Alone {
        _lock: Option<std::fs::File>,
    },
}

/// Becomes the only meloet of this user, or hands the song file to the one that runs and ends
/// here, before anything two would fight over is started.
fn first_or_hand_over() -> (Only, Option<std::path::PathBuf>) {
    let handed = single::Handed::from_start();
    let runtime = meloet_ai::Options::from_env().runtime_dir;
    match single::start(runtime.as_deref(), single::my_uid(), &handed) {
        single::Start::First(first) => (Only::First(Arc::new(first)), handed.song),
        single::Start::Handed => std::process::exit(0),
        single::Start::NoAnswer(e) => {
            eprintln!("meloet: another meloet is running and does not answer: {e}");
            std::process::exit(1);
        }
        single::Start::Alone { why, lock } => {
            eprintln!("meloet: cannot check for another meloet: {why}");
            (Only::Alone { _lock: lock }, handed.song)
        }
    }
}

/// What a later meloet handed over: the song is opened, and the window comes to the front.
fn listen_for_later(
    first: &single::First,
    core: Weak<dyn CoreHandle>,
    window: Arc<OnceLock<WebviewWindow>>,
) {
    let listened = first.listen(single::my_uid(), move |handed| {
        if let (Some(song), Some(core)) = (handed.song, core.upgrade()) {
            core.open_given(song);
        }
        if let Some(window) = window.get() {
            os::window::to_front(window, handed.token);
        }
    });
    if let Err(e) = listened {
        eprintln!("meloet: no thread for a second meloet: {e}");
    }
}

fn main() {
    os::webprocess::set_env();
    clear_mp3_tuning();
    #[cfg(feature = "dev-hooks")]
    devhooks::read_env();
    let (only, song) = first_or_hand_over();
    let first = match &only {
        Only::First(first) => Some(first.clone()),
        Only::Alone { .. } => None,
    };
    let core = Arc::new(meloet_core::Core::start(
        meloet_core::CoreOptions::from_env(),
    ));
    start_ai_link(&core);
    let shell_side: Core = core.clone();
    let window_side = shell_side.clone();
    let main_window: Arc<OnceLock<WebviewWindow>> = Arc::default();
    if let Some(song) = song {
        shell_side.open_given(song);
    }
    if let Some(first) = &first {
        listen_for_later(first, Arc::downgrade(&shell_side), main_window.clone());
    }
    tauri::Builder::default()
        .manage(shell_side)
        .invoke_handler(tauri::generate_handler![
            hello,
            subscribe,
            snapshot,
            send,
            post,
            clock,
            #[cfg(feature = "dev-hooks")]
            measure_enabled,
            #[cfg(feature = "dev-hooks")]
            measure_report,
            #[cfg(feature = "dev-hooks")]
            ui_script,
            takes::take_notes,
            takes::voice_pitch,
            takes::peaks,
            takes::lane,
            takes::history_rows,
            takes::live_notes,
            takes::plugin_params,
            frame::window_watch,
            frame::window_minimize,
            frame::window_toggle_maximize,
            frame::window_close,
            frame::window_quit,
            frame::window_set_title,
            frame::window_start_move
        ])
        .setup(move |app| {
            if let Some(first) = &first {
                app.manage(first.clone());
            }
            if let Some(window) = app.get_webview_window("main") {
                let _ = main_window.set(window.clone());
                frame::follow(&window);
                follow_scale(&window_side, window.clone());
                follow_screen(&window_side, &window);
                #[cfg(feature = "dev-hooks")]
                devhooks::apply_window_size(&window);
                os::webprocess::watch(&window);
                os::logind::watch(&window, Arc::downgrade(&window_side));
                let (app_handle, shell_window) = (app.handle().clone(), window.clone());
                let weak = Arc::downgrade(&window_side);
                let ending = first.clone();
                window_side.set_shell(Box::new(move |request| {
                    shell_request(
                        &app_handle,
                        &shell_window,
                        &weak,
                        ending.as_deref(),
                        request,
                    );
                }));
                // The core decides when meloet ends (after asking about unsaved changes), and
                // ends it through `ShellRequest::Exit`; the web process is stopped only then.
                // With no page to ask on, the changes go to the recovery file instead.
                let (closing, ending_app) = (window_side.clone(), app.handle().clone());
                window.on_window_event(move |event| {
                    if let WindowEvent::CloseRequested { api, .. } = event {
                        api.prevent_close();
                        if os::webprocess::gone() {
                            end_without_asking(&ending_app, closing.clone());
                        } else {
                            closing.close_requested();
                            os::webprocess::close_asked();
                        }
                    }
                });
                // Files held over the window and let go of there (an SF2 file to add, audio
                // files to bring in). The core decides what they are and keeps their paths;
                // the screen shows what the core says, and for audio files works out from the
                // pointer's place where in the song they go.
                let (dropping, dragged) = (window_side.clone(), window.clone());
                window.on_window_event(move |event| {
                    if let WindowEvent::DragDrop(drag) = event {
                        match drag {
                            DragDropEvent::Enter { paths, position } => {
                                dropping.files_over(paths.clone());
                                let (x, y) = page_px(position, drag_units(&dragged));
                                dropping.files_at(x, y);
                            }
                            DragDropEvent::Over { position } => {
                                let (x, y) = page_px(position, drag_units(&dragged));
                                dropping.files_at(x, y);
                            }
                            DragDropEvent::Drop { paths, position } => {
                                let (x, y) = page_px(position, drag_units(&dragged));
                                dropping.files_at(x, y);
                                dropping.files_dropped(paths.clone());
                            }
                            DragDropEvent::Leave => dropping.files_left(),
                            // The enum may grow.
                            _ => {}
                        }
                    }
                });
            }
            os::webprocess::exit_on_signals(app.handle(), window_side.clone());
            Ok(())
        })
        .on_page_load(|_webview, payload| {
            if payload.event() == PageLoadEvent::Started {
                PAGE.fetch_add(1, Relaxed);
            }
            #[cfg(feature = "dev-hooks")]
            devhooks::on_page_load(_webview, payload);
        })
        .build(tauri::generate_context!())
        .expect("failed to run meloet")
        .run(move |_app, event| {
            if let RunEvent::Exit = event {
                if let Only::First(first) = &only {
                    first.end();
                }
                os::webprocess::end();
                core.stop();
            }
        });
}

#[cfg(test)]
mod drops {
    use tauri::PhysicalPosition;

    use super::page_px;

    #[test]
    fn a_drag_in_px_of_the_page() {
        let at = |x, y, units| page_px(&PhysicalPosition::new(x, y), units);
        // Linux, and Windows at 100 %.
        assert_eq!(at(0.0, 0.0, 1.0), (0, 0));
        assert_eq!(at(640.0, 399.6, 1.0), (640, 400));
        // Windows at 125 % and 150 %: the same place of the page, in more physical px.
        assert_eq!(at(800.0, 500.0, 1.25), (640, 400));
        assert_eq!(at(960.0, 600.0, 1.5), (640, 400));
        assert_eq!(at(1919.0, 1199.0, 1.5), (1279, 799));
        // 150 % with the text size at 125 %.
        assert_eq!(at(1200.0, 750.0, 1.875), (640, 400));
        // A place left of or above the page, as OLE may give at its edge.
        assert_eq!(at(-3.0, -1.0, 1.5), (-2, -1));
    }
}

#[cfg(test)]
mod embedded_page {
    use tauri::utils::assets::AssetKey;

    /// The page as this build carries it inside the program, written out file by file so that
    /// `scripts/check-release.sh` can look for the development hooks in it.
    #[test]
    #[ignore = "a check of the release: writes the page to MELOET_ASSETS_OUT"]
    fn write_the_embedded_page() {
        let out = std::path::PathBuf::from(
            std::env::var_os("MELOET_ASSETS_OUT").expect("MELOET_ASSETS_OUT names a folder"),
        );
        let context: tauri::Context<tauri::Wry> = tauri::generate_context!();
        let assets = context.assets();
        let keys: Vec<String> = assets.iter().map(|(key, _)| key.into_owned()).collect();
        assert!(!keys.is_empty(), "no page inside the program");
        for key in keys {
            let bytes = assets
                .get(&AssetKey::from(key.as_str()))
                .unwrap_or_else(|| panic!("{key} does not read"));
            let path = out.join(key.trim_start_matches('/'));
            std::fs::create_dir_all(path.parent().expect("a folder")).unwrap();
            std::fs::write(&path, &bytes).unwrap();
        }
    }
}
