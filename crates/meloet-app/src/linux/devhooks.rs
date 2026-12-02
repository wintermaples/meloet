//! The development hooks that need WebKitGTK and GTK.

use std::path::PathBuf;
use std::time::Duration;

/// Writes the PNG, and with `exit` ends the app after it.
pub fn snapshot(
    platform: tauri::webview::PlatformWebview,
    path: PathBuf,
    exit: Option<tauri::AppHandle>,
) {
    use webkit2gtk::{SnapshotOptions, SnapshotRegion, WebViewExt};

    platform.inner().snapshot(
        SnapshotRegion::Visible,
        SnapshotOptions::NONE,
        gio::Cancellable::NONE,
        move |result| {
            let written = result.map_err(|e| e.to_string()).and_then(|surface| {
                let mut file = std::fs::File::create(&path).map_err(|e| e.to_string())?;
                surface.write_to_png(&mut file).map_err(|e| e.to_string())
            });
            let code = match written {
                Ok(()) => {
                    eprintln!("MELOET_SNAPSHOT: wrote {}", path.display());
                    0
                }
                Err(e) => {
                    eprintln!("MELOET_SNAPSHOT: {e}");
                    1
                }
            };
            if let Some(app) = exit {
                app.exit(code);
            }
        },
    );
}

/// Main thread only, right after the PC's window titled `title` was shown.
pub fn after_pc_window(title: &'static str) {
    use gtk::prelude::{Cast, GtkWindowExt, WidgetExt};

    let Some(path) = std::env::var_os("MELOET_PCWINDOW_SHOT").map(PathBuf::from) else {
        return;
    };
    gtk::glib::timeout_add_local_once(Duration::from_millis(1500), move || {
        let shown: Vec<gtk::Window> = gtk::Window::list_toplevels()
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Window>().ok())
            .filter(|w| w.title().as_deref() == Some(title) && w.is_visible())
            .collect();
        eprintln!(
            "MELOET_PCWINDOW_SHOT: {} window(s) titled {title:?}",
            shown.len()
        );
        let Some(window) = shown.first() else {
            return;
        };
        let (width, height) = (window.allocated_width(), window.allocated_height());
        eprintln!(
            "MELOET_PCWINDOW_SHOT: {width}x{height}, mapped {}",
            window.is_mapped()
        );
        let drawn = cairo::ImageSurface::create(cairo::Format::ARgb32, width, height)
            .map_err(|e| e.to_string())
            .and_then(|surface| {
                let cr = cairo::Context::new(&surface).map_err(|e| e.to_string())?;
                window.draw(&cr);
                drop(cr);
                let mut file = std::fs::File::create(&path).map_err(|e| e.to_string())?;
                surface.write_to_png(&mut file).map_err(|e| e.to_string())
            });
        match drawn {
            Ok(()) => eprintln!("MELOET_PCWINDOW_SHOT: wrote {}", path.display()),
            Err(e) => eprintln!("MELOET_PCWINDOW_SHOT: {e}"),
        }
    });
}
