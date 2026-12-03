//! The WebKit web process, which draws the screen in a process of its own.
//!
//! When the connection to meloet closes, WebKitGTK 2.52 tidies its GL contexts away before the
//! web process ends, and with the NVIDIA driver that tidying can crash inside EGL. meloet never
//! lets it get there: before it ends, it kills the web process (SIGKILL, through
//! `webkit_web_view_terminate_web_process`), which leaves nothing that needs tidying. The song
//! lives in the core, in this process, so nothing of it is lost with the web process.
//!
//! A web process that ends by itself while meloet runs is started again with the page, which
//! takes the whole state from the core again (hello → subscribe → snapshot). A page that does
//! not answer for a while is ended and loaded again the same way. When the page keeps ending,
//! it is left alone for a while; meanwhile there is no page to ask about unsaved changes, so
//! closing the window ends meloet the way the PC's ending does (see [`gone`]).

use std::cell::{Cell, RefCell};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::time::{Duration, Instant};

use tauri::{AppHandle, WebviewWindow};
use webkit2gtk::{LoadEvent, WebProcessTerminationReason, WebViewExt};

use crate::core_handle::CoreHandle;

/// JavaScriptCore options for the page, as the environment WebKitWebProcess inherits.
/// WebKitGTK collects the page in idle time with young-only (Eden) collections only, and in
/// one long-lived page at 60 Hz the full collection almost never comes: what each frame held
/// for a moment piles up in the old space (+0.7..0.8 MB/s of RSS while playing or recording).
/// Without generations every one of those idle collections is full: about 3 a second, mostly
/// 1..3 ms each.
/// The page is drawn without the compositor: with it, a key waits for the compositor's next
/// frame (8..10 ms more to the screen at p50) and an open mixer costs more. A value set from outside wins, to compare.
const JSC_OPTIONS: &[(&str, &str)] = &[
    ("JSC_useGenerationalGC", "0"),
    ("WEBKIT_DISABLE_COMPOSITING_MODE", "1"),
];

/// Called first in `main`, before any thread exists.
pub fn set_env() {
    for (name, value) in JSC_OPTIONS {
        if std::env::var_os(name).is_none() {
            // SAFETY: called first in main, before any thread exists.
            unsafe { std::env::set_var(name, value) };
        }
    }
}

/// More crashes than this within `CRASH_WINDOW` and the page is not loaded again until
/// `CRASH_WINDOW` has passed.
const CRASH_LIMIT: usize = 3;
const CRASH_WINDOW: Duration = Duration::from_secs(30);
/// A page that has not answered this long counts as gone.
const SILENT_GONE: Duration = Duration::from_secs(5);
/// A page that has not answered this long is ended and loaded again (counted as a crash).
const SILENT_RELOAD: Duration = Duration::from_secs(10);

/// Set when the page is not loaded again any more; cleared when a page starts to load.
static GAVE_UP: AtomicBool = AtomicBool::new(false);
/// When the web process stopped answering (`meloet_os::clock::monotonic_us`), 0 while it
/// answers.
static SILENT_SINCE: AtomicU64 = AtomicU64::new(0);

// GTK objects live on the main thread only.
thread_local! {
    static VIEW: RefCell<Option<webkit2gtk::WebView>> = const { RefCell::new(None) };
    static ENDING: Cell<bool> = const { Cell::new(false) };
    static CRASHES: RefCell<Vec<Instant>> = const { RefCell::new(Vec::new()) };
}

/// Main thread only (the setup hook), so that the WebView is kept before anything can end.
pub fn watch(window: &WebviewWindow) {
    let asked = window.with_webview(|platform| {
        let view = platform.inner();
        view.connect_web_process_terminated(on_terminated);
        view.connect_is_web_process_responsive_notify(on_responsive_changed);
        view.connect_load_changed(|_, event| {
            if event == LoadEvent::Started {
                GAVE_UP.store(false, Relaxed);
                SILENT_SINCE.store(0, Relaxed);
            }
        });
        VIEW.with(|v| *v.borrow_mut() = Some(view));
    });
    if let Err(e) = asked {
        eprintln!("meloet: cannot watch the web process: {e}");
    }
}

/// Whether there is no page that could answer: the page is not loaded again any more, or the
/// web process has not answered for `SILENT_GONE`. Any thread.
pub fn gone() -> bool {
    page_gone(
        GAVE_UP.load(Relaxed),
        SILENT_SINCE.load(Relaxed),
        meloet_os::clock::monotonic_us(),
    )
}

fn page_gone(gave_up: bool, silent_since_us: u64, now_us: u64) -> bool {
    gave_up
        || (silent_since_us != 0
            && now_us.saturating_sub(silent_since_us) >= SILENT_GONE.as_micros() as u64)
}

fn on_terminated(view: &webkit2gtk::WebView, reason: WebProcessTerminationReason) {
    if ENDING.get() || reason == WebProcessTerminationReason::TerminatedByApi {
        return;
    }
    eprintln!("meloet: web process terminated: {reason:?}");
    load_again(view);
}

/// Counts a crash, and loads the page again unless it keeps crashing. The silence of the web
/// process that ended is over.
fn load_again(view: &webkit2gtk::WebView) {
    SILENT_SINCE.store(0, Relaxed);
    let now = Instant::now();
    let again = CRASHES.with(|c| {
        let mut c = c.borrow_mut();
        c.retain(|t| now.duration_since(*t) < CRASH_WINDOW);
        c.push(now);
        c.len() <= CRASH_LIMIT
    });
    if again {
        view.reload();
        return;
    }
    eprintln!("meloet: the web process keeps ending; the page is tried again in 30 s");
    GAVE_UP.store(true, Relaxed);
    let view = view.clone();
    gtk::glib::timeout_add_local_once(CRASH_WINDOW, move || {
        if !ENDING.get() && GAVE_UP.load(Relaxed) {
            view.reload();
        }
    });
}

fn on_responsive_changed(view: &webkit2gtk::WebView) {
    if view.is_web_process_responsive() {
        SILENT_SINCE.store(0, Relaxed);
        return;
    }
    let since = meloet_os::clock::monotonic_us().max(1);
    SILENT_SINCE.store(since, Relaxed);
    let view = view.clone();
    gtk::glib::timeout_add_local_once(SILENT_RELOAD, move || {
        if ENDING.get() || SILENT_SINCE.load(Relaxed) != since {
            return;
        }
        eprintln!("meloet: the page has not answered for 10 s; its web process is ended");
        // `on_terminated` passes over an end asked for here.
        view.terminate_web_process();
        load_again(&view);
    });
}

/// Main thread only. Kills the web process before meloet ends. Safe to call more than once.
pub fn end() {
    ENDING.set(true);
    if let Some(view) = VIEW.with(|v| v.borrow_mut().take()) {
        view.terminate_web_process();
    }
}

/// SIGTERM, SIGINT and SIGHUP: the PC is ending (`crate::end_without_asking`).
pub fn exit_on_signals(app: &AppHandle, core: Arc<dyn CoreHandle>) {
    for signal in [libc::SIGTERM, libc::SIGINT, libc::SIGHUP] {
        let (app, core) = (app.clone(), core.clone());
        gtk::glib::unix_signal_add_local(signal, move || {
            crate::end_without_asking(&app, core.clone());
            gtk::glib::ControlFlow::Continue
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_is_gone_once_given_up_or_silent_for_a_while() {
        let s = 1_000_000;
        assert!(!page_gone(false, 0, 100 * s), "it answers");
        assert!(page_gone(true, 0, 100 * s), "not loaded again");
        assert!(!page_gone(false, 98 * s, 100 * s), "silent for a moment");
        assert!(page_gone(false, 95 * s, 100 * s));
        assert!(
            !page_gone(false, 101 * s, 100 * s),
            "a clock read before the silence"
        );
    }
}
