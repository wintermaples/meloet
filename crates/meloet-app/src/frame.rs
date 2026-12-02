//! The window's frame, drawn by the page (B-106): the window has no decorations, and the menu
//! bar's row holds the title, the window's buttons and the place that moves the window.
//!
//! With the title bar GTK draws, every focus change made GTK draw the bar's icons again through
//! glycin, which forks the whole meloet process: with about 1 GB of sounds loaded the sound
//! stopped for about 20 ms (`docs/measurements/2026-12-03-multicore.md` section 4). The resize
//! edges of an undecorated window come from tauri-runtime-wry 2.12.3
//! (`undecorated_resizing.rs`: 5 px inside the window's edges, not while maximized).

use std::sync::Mutex;

use tauri::ipc::Channel;
use tauri::{AppHandle, WebviewWindow};

/// The newest page's channel for "the window is maximized now". A page loaded again replaces it.
static MAXIMIZED: Mutex<Option<Channel<bool>>> = Mutex::new(None);

fn tell(maximized: bool) {
    if let Some(channel) = MAXIMIZED.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
        let _ = channel.send(maximized);
    }
}

/// The page listens for whether the window is maximized: once now, then at every change.
#[tauri::command]
pub fn window_watch(window: WebviewWindow, maximized: Channel<bool>) {
    let _ = maximized.send(window.is_maximized().unwrap_or(false));
    *MAXIMIZED.lock().unwrap_or_else(|e| e.into_inner()) = Some(maximized);
}

#[tauri::command]
pub fn window_minimize(window: WebviewWindow) {
    if let Err(e) = window.minimize() {
        eprintln!("meloet: cannot minimize the window: {e}");
    }
}

#[tauri::command]
pub fn window_toggle_maximize(window: WebviewWindow) {
    let done = match window.is_maximized() {
        Ok(true) => window.unmaximize(),
        Ok(false) => window.maximize(),
        Err(e) => Err(e),
    };
    if let Err(e) = done {
        eprintln!("meloet: cannot maximize or restore the window: {e}");
    }
}

/// The same way as the desktop's close: `CloseRequested` first, which the core answers (it asks
/// about unsaved changes, and ends meloet through `ShellRequest::Exit`).
#[tauri::command]
pub fn window_close(window: WebviewWindow) {
    if let Err(e) = window.close() {
        eprintln!("meloet: cannot close the window: {e}");
    }
}

/// Ends meloet at once, without the core: the page's close while the core cannot be reached
/// (there is no song on the screen to ask about).
#[tauri::command]
pub fn window_quit(app: AppHandle) {
    app.exit(0);
}

/// The window's title for the task bar and the desktop's window list, the same as the title in
/// the menu bar's row.
#[tauri::command]
pub fn window_set_title(window: WebviewWindow, title: String) {
    if let Err(e) = window.set_title(&title) {
        eprintln!("meloet: cannot set the window's title: {e}");
    }
}

/// Called while the mouse button is down: the desktop moves the window until it is let go.
#[tauri::command]
pub fn window_start_move(window: WebviewWindow) {
    if let Err(e) = window.start_dragging() {
        eprintln!("meloet: cannot move the window: {e}");
    }
}

/// Tells the page when the window is maximized or put back. Main thread only (the setup hook).
#[cfg(target_os = "linux")]
pub fn follow(window: &WebviewWindow) {
    use gtk::gdk::WindowState;
    use gtk::prelude::WidgetExt;

    match window.gtk_window() {
        Ok(gtk_window) => {
            gtk_window.connect_window_state_event(|_, event| {
                if event.changed_mask().contains(WindowState::MAXIMIZED) {
                    tell(event.new_window_state().contains(WindowState::MAXIMIZED));
                }
                gtk::glib::Propagation::Proceed
            });
        }
        Err(e) => eprintln!("meloet: cannot follow the window's state: {e}"),
    }
}

#[cfg(not(target_os = "linux"))]
pub fn follow(window: &WebviewWindow) {
    let resized = window.clone();
    let last = Mutex::new(None);
    window.on_window_event(move |event| {
        if let tauri::WindowEvent::Resized(_) = event
            && let Ok(now) = resized.is_maximized()
        {
            let mut last = last.lock().unwrap_or_else(|e| e.into_inner());
            if *last != Some(now) {
                *last = Some(now);
                tell(now);
            }
        }
    });
}
