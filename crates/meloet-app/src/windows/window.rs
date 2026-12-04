use std::sync::Mutex;

use tauri::{UserAttentionType, WebviewWindow};
use windows_sys::Win32::UI::WindowsAndMessaging::SetForegroundWindow;

/// Nothing around the inside of the window is known here yet.
pub fn decorations(_: &WebviewWindow) -> Option<(f64, f64)> {
    Some((0.0, 0.0))
}

/// Brings the window to the front, which the later meloet let this process do
/// (`single::connect`). When Windows does not let it, the window flashes in the taskbar: tao's
/// own `set_focus` would press Alt for the person instead.
pub fn to_front(window: &WebviewWindow, _: Option<String>) {
    let on_main = window.clone();
    let asked = window.run_on_main_thread(move || {
        let _ = on_main.unminimize();
        // SAFETY: the window's own handle, on the thread that made it.
        let front = (on_main.hwnd()).is_ok_and(|hwnd| unsafe { SetForegroundWindow(hwnd.0) } != 0);
        if !front {
            let _ = on_main.request_user_attention(Some(UserAttentionType::Informational));
        }
    });
    if let Err(e) = asked {
        eprintln!("meloet: cannot bring the window to the front: {e}");
    }
}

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
