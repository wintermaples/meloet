//! WebView2's processes: the browser process that owns the web view, the renderer that runs the
//! page, the GPU process and helpers. tauri 2.12.5 and wry 0.57.2 do not listen to WebView2's
//! `ProcessFailed`; meloet does. Nothing is set for the web view (`set_env`).
//!
//! A renderer that ends while meloet runs is loaded again (`ICoreWebView2::Reload`), and the
//! page takes the whole state from the core again (hello → subscribe → snapshot), by the rule
//! Linux keeps (`crate::crashes`): when it keeps ending, it is left alone for a while. Until it
//! is loaded again there is no page to ask about unsaved changes, so closing the window ends
//! meloet the way the PC's ending does (see [`gone`]). The reload is asked from a timer of the
//! main window, after WebView2's callback has returned.
//!
//! A renderer that does not answer is only written to stderr, and the GPU process comes back by
//! itself. A browser process that ends takes the web view with it for good: the recovery file
//! is written and meloet ends without asking (`crate::end_without_asking`).
//!
//! With the development hooks, the page's console can go to stderr (`devhooks::page_log`).

use std::cell::{Cell, RefCell};
use std::panic::AssertUnwindSafe;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::Instant;

use tauri::webview::PlatformWebview;
use tauri::{AppHandle, Manager, WebviewWindow};
use webview2_com::Microsoft::Web::WebView2::Win32::{
    COREWEBVIEW2_PROCESS_FAILED_KIND, COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED,
    COREWEBVIEW2_PROCESS_FAILED_KIND_GPU_PROCESS_EXITED,
    COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED,
    COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_UNRESPONSIVE,
    COREWEBVIEW2_PROCESS_FAILED_REASON, COREWEBVIEW2_PROCESS_FAILED_REASON_CRASHED,
    COREWEBVIEW2_PROCESS_FAILED_REASON_LAUNCH_FAILED,
    COREWEBVIEW2_PROCESS_FAILED_REASON_OUT_OF_MEMORY,
    COREWEBVIEW2_PROCESS_FAILED_REASON_PROFILE_DELETED,
    COREWEBVIEW2_PROCESS_FAILED_REASON_TERMINATED, COREWEBVIEW2_PROCESS_FAILED_REASON_UNEXPECTED,
    COREWEBVIEW2_PROCESS_FAILED_REASON_UNRESPONSIVE, ICoreWebView2,
    ICoreWebView2ProcessFailedEventArgs, ICoreWebView2ProcessFailedEventArgs2,
};
use webview2_com::ProcessFailedEventHandler;
use windows::core::Interface;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::WindowsAndMessaging::{KillTimer, SetTimer, USER_TIMER_MINIMUM};

use crate::core_handle::CoreHandle;
use crate::crashes::{CRASH_WINDOW, Crashes};

pub fn set_env() {}

/// The timers of the main window that load the page again: at once, and after giving up.
const RELOAD: usize = 0x6d65_6c70;
const RETRY: usize = 0x6d65_6c71;

/// Set when the page's renderer ended, cleared when the page is asked to load again.
static GONE: AtomicBool = AtomicBool::new(false);

// The web view and its window live on the main thread only.
thread_local! {
    static VIEW: RefCell<Option<ICoreWebView2>> = const { RefCell::new(None) };
    static WINDOW: Cell<HWND> = const { Cell::new(std::ptr::null_mut()) };
    static ENDING: Cell<bool> = const { Cell::new(false) };
    static CRASHES: RefCell<Crashes> = const { RefCell::new(Crashes::new()) };
}

/// Main thread only (the setup hook), where `with_webview` runs before it returns.
pub fn watch(window: &WebviewWindow) {
    #[cfg(feature = "dev-hooks")]
    super::devhooks::page_log(window);
    match window.hwnd() {
        Ok(hwnd) => WINDOW.set(hwnd.0),
        Err(e) => {
            eprintln!("meloet: cannot watch the web view's processes: {e}");
            return;
        }
    }
    let app = window.app_handle().clone();
    let asked = window.with_webview(move |platform| {
        if let Err(e) = listen(&platform, app) {
            eprintln!("meloet: cannot watch the web view's processes: {e}");
        }
    });
    if let Err(e) = asked {
        eprintln!("meloet: cannot watch the web view's processes: {e}");
    }
}

fn listen(platform: &PlatformWebview, app: AppHandle) -> windows::core::Result<()> {
    // SAFETY: COM calls on the main thread, which Tauri hands the web view to. WebView2 keeps
    // the handler (and `app` in it) until the web view is closed, and calls it on this thread.
    unsafe {
        let view = platform.controller().CoreWebView2()?;
        let handler = ProcessFailedEventHandler::create(Box::new(move |_, args| {
            if let Some(args) = args {
                // A panic stays here: it must not unwind into WebView2.
                let _ = std::panic::catch_unwind(AssertUnwindSafe(|| failed(&args, &app)));
            }
            Ok(())
        }));
        let mut token = 0;
        view.add_ProcessFailed(&handler, &mut token)?;
        VIEW.with(|v| *v.borrow_mut() = Some(view));
    }
    Ok(())
}

/// Inside WebView2's callback: nothing here calls the web view.
fn failed(args: &ICoreWebView2ProcessFailedEventArgs, app: &AppHandle) {
    if ENDING.get() {
        return;
    }
    let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
    // SAFETY: the event's arguments, on the thread of the callback; `kind` is writable.
    if let Err(e) = unsafe { args.ProcessFailedKind(&mut kind) } {
        eprintln!("meloet: a process of the web view ended (kind unknown: {e})");
        return;
    }
    match kind {
        COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED => {
            eprintln!("meloet: the page's process ended{}", details(args));
            page_ended();
        }
        COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_UNRESPONSIVE => {
            eprintln!("meloet: the page does not answer");
        }
        COREWEBVIEW2_PROCESS_FAILED_KIND_GPU_PROCESS_EXITED => {}
        COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED => {
            eprintln!(
                "meloet: the web view's browser process ended{}; meloet ends",
                details(args)
            );
            ENDING.set(true);
            GONE.store(true, Relaxed);
            match app.try_state::<crate::Core>() {
                Some(core) => crate::end_without_asking(app, core.inner().clone()),
                None => app.exit(0),
            }
        }
        // A frame's own renderer (meloet's page has no frames) and the helpers: the page stays.
        other => eprintln!(
            "meloet: a process of the web view ended (kind {}){}",
            other.0,
            details(args)
        ),
    }
}

/// Counts an end, and loads the page again unless it keeps ending.
fn page_ended() {
    GONE.store(true, Relaxed);
    if CRASHES.with(|c| c.borrow_mut().count(Instant::now())) {
        set_timer(RELOAD, USER_TIMER_MINIMUM);
    } else {
        eprintln!("meloet: the page keeps ending; it is tried again in 30 s");
        set_timer(RETRY, CRASH_WINDOW.as_millis() as u32);
    }
}

/// Sets one of the two timers in place of either. Main thread only.
fn set_timer(timer: usize, after_ms: u32) {
    let window = WINDOW.get();
    // SAFETY: timers of the main window, on its thread; one that is not set is passed over. Its
    // message loop calls `load_again` later.
    unsafe {
        for set in [RELOAD, RETRY] {
            KillTimer(window, set);
        }
        if SetTimer(window, timer, after_ms, Some(load_again)) == 0 {
            eprintln!(
                "meloet: the page cannot be loaded again: {}",
                std::io::Error::last_os_error()
            );
        }
    }
}

/// The timers of `page_ended`, from the main window's message loop. A load that cannot be asked
/// is tried again after `CRASH_WINDOW`.
unsafe extern "system" fn load_again(window: HWND, _: u32, timer: usize, _: u32) {
    // SAFETY: the window and the timer Windows called this for.
    unsafe { KillTimer(window, timer) };
    let _ = std::panic::catch_unwind(|| {
        if ENDING.get() {
            return;
        }
        let Some(view) = VIEW.with(|v| v.borrow().clone()) else {
            return;
        };
        // SAFETY: a COM call on the web view's thread, outside its callbacks.
        match unsafe { view.Reload() } {
            Ok(()) => GONE.store(false, Relaxed),
            Err(e) => {
                eprintln!(
                    "meloet: the page cannot be loaded again ({e}); it is tried again in 30 s"
                );
                set_timer(RETRY, CRASH_WINDOW.as_millis() as u32);
            }
        }
    });
}

/// ` (crashed, exit code 1)`, or nothing when WebView2 does not say.
fn details(args: &ICoreWebView2ProcessFailedEventArgs) -> String {
    let Ok(args) = args.cast::<ICoreWebView2ProcessFailedEventArgs2>() else {
        return String::new();
    };
    let (mut reason, mut code) = (COREWEBVIEW2_PROCESS_FAILED_REASON::default(), 0);
    // SAFETY: the event's arguments, on the thread of the callback; both values are writable.
    let read = unsafe {
        args.Reason(&mut reason)
            .and_then(|()| args.ExitCode(&mut code))
    };
    match read {
        Ok(()) => format!(" ({}, exit code {code})", reason_word(reason)),
        Err(_) => String::new(),
    }
}

fn reason_word(reason: COREWEBVIEW2_PROCESS_FAILED_REASON) -> String {
    let word = match reason {
        COREWEBVIEW2_PROCESS_FAILED_REASON_UNEXPECTED => "unexpected",
        COREWEBVIEW2_PROCESS_FAILED_REASON_UNRESPONSIVE => "unresponsive",
        COREWEBVIEW2_PROCESS_FAILED_REASON_TERMINATED => "terminated",
        COREWEBVIEW2_PROCESS_FAILED_REASON_CRASHED => "crashed",
        COREWEBVIEW2_PROCESS_FAILED_REASON_LAUNCH_FAILED => "launch failed",
        COREWEBVIEW2_PROCESS_FAILED_REASON_OUT_OF_MEMORY => "out of memory",
        COREWEBVIEW2_PROCESS_FAILED_REASON_PROFILE_DELETED => "profile deleted",
        other => return format!("reason {}", other.0),
    };
    word.to_string()
}

/// Main thread only. Nothing is loaded again once meloet ends. Safe to call more than once.
pub fn end() {
    ENDING.set(true);
    let window = WINDOW.get();
    for timer in [RELOAD, RETRY] {
        // SAFETY: timers of the main window, on its thread; one that is not set is passed over.
        unsafe { KillTimer(window, timer) };
    }
    drop(VIEW.with(|v| v.borrow_mut().take()));
}

/// Whether there is no page that could answer: its renderer ended and the page has not been
/// asked to load again. Any thread.
pub fn gone() -> bool {
    GONE.load(Relaxed)
}

pub fn exit_on_signals(_: &AppHandle, _: Arc<dyn CoreHandle>) {}
