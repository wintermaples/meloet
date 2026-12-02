//! What the window needs of GTK.

use tauri::WebviewWindow;

/// What the window's own size counts besides its inside, in logical px: the title bar and the
/// shadows where GTK draws them itself (Wayland), nothing where the window manager does.
/// `None` before the window is on the screen. Only on the main thread.
pub fn decorations(window: &WebviewWindow) -> Option<(f64, f64)> {
    use gtk::prelude::WidgetExt;

    // Both are allocations of the same layout pass, so they agree even in the middle of a drag;
    // the size of the newest configure event may be one pass ahead of the webview.
    let whole = window.gtk_window().ok()?;
    let inside = crate::content_size(window)?;
    let (width, height) = (
        f64::from(whole.allocated_width()),
        f64::from(whole.allocated_height()),
    );
    (width >= inside.width && height >= inside.height)
        .then_some((width - inside.width, height - inside.height))
}

/// Brings the window to the front, with the token the desktop gave a later meloet.
pub fn to_front(window: &WebviewWindow, token: Option<String>) {
    use gtk::prelude::GtkWindowExt;

    let on_main = window.clone();
    let asked = window.run_on_main_thread(move || {
        let _ = on_main.unminimize();
        match on_main.gtk_window() {
            Ok(gtk_window) => {
                // The token the desktop gave the later meloet: without it, a Wayland desktop
                // may only say that meloet wants attention.
                if let Some(token) = &token {
                    gtk_window.set_startup_id(token);
                }
                gtk_window.present();
            }
            Err(_) => {
                let _ = on_main.set_focus();
            }
        }
    });
    if let Err(e) = asked {
        eprintln!("meloet: cannot bring the window to the front: {e}");
    }
}

/// Tells the page when the window is maximized or put back. Main thread only (the setup hook).
pub fn follow(window: &WebviewWindow) {
    use gtk::gdk::WindowState;
    use gtk::prelude::WidgetExt;

    match window.gtk_window() {
        Ok(gtk_window) => {
            gtk_window.connect_window_state_event(|_, event| {
                if event.changed_mask().contains(WindowState::MAXIMIZED) {
                    crate::frame::tell(event.new_window_state().contains(WindowState::MAXIMIZED));
                }
                gtk::glib::Propagation::Proceed
            });
        }
        Err(e) => eprintln!("meloet: cannot follow the window's state: {e}"),
    }
}
