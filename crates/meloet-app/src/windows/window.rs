use std::sync::Mutex;

use tauri::WebviewWindow;

/// Nothing around the inside of the window is known here yet.
pub fn decorations(_: &WebviewWindow) -> Option<(f64, f64)> {
    Some((0.0, 0.0))
}

/// Not written here yet: a later meloet never hands over on this OS.
pub fn to_front(_: &WebviewWindow, _: Option<String>) {}

/// Tells the page when the window is maximized or put back, from Tauri's resize events.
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
                crate::frame::tell(now);
            }
        }
    });
}
