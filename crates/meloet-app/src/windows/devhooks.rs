use std::path::PathBuf;

pub fn snapshot(_: tauri::webview::PlatformWebview, _: PathBuf, exit: Option<tauri::AppHandle>) {
    eprintln!("MELOET_SNAPSHOT: only on Linux (webkit2gtk)");
    if let Some(app) = exit {
        app.exit(1);
    }
}
