//! Where meloet's socket may be, and what to tell when it could not be reached.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use crate::os::uid;

pub struct Place {
    pub path: PathBuf,
    /// How the path was found, for the report.
    pub from: &'static str,
}

pub fn var(name: &str) -> Option<String> {
    let value = std::env::var_os(name).filter(|v| !v.is_empty())?;
    Some(value.to_string_lossy().into_owned())
}

/// The places to try, in order.
pub fn places() -> Vec<Place> {
    crate::os::places()
}

/// What is at a path that could not be connected to.
pub fn seen(path: &Path) -> String {
    let what = |path: &Path| match std::fs::symlink_metadata(path) {
        Ok(m) if crate::os::is_socket(&m.file_type()) => "a socket".to_owned(),
        Ok(m) if m.is_dir() => "a folder".to_owned(),
        Ok(_) => "there, but not a socket".to_owned(),
        Err(e) => format!("not seen ({:?}: {e})", e.kind()),
    };
    let folder = path.parent().map(what).unwrap_or_default();
    format!("the path is {}; its folder is {folder}", what(path))
}

/// The lines put after the fixed words: at which step it failed, what was tried, and how
/// the bridge was started.
pub fn report(stage: &str, tried: &[String]) -> String {
    let mut text = format!("[meloet-mcp {}] step: {stage}", env!("CARGO_PKG_VERSION"));
    for line in tried {
        let _ = write!(text, "\n- {line}");
    }
    let or_unset = |name: &str| var(name).unwrap_or_else(|| "(not set)".into());
    let uid = uid().map_or_else(|| "(unknown)".into(), |uid| uid.to_string());
    let cwd =
        std::env::current_dir().map_or_else(|e| format!("({e})"), |d| d.display().to_string());
    let _ = write!(
        text,
        "\nstarted with: uid={uid} pid={} cwd={cwd}",
        std::process::id()
    );
    for name in ["XDG_RUNTIME_DIR", "HOME", "USER", "PATH"] {
        let _ = write!(text, "\n  {name}={}", or_unset(name));
    }
    for name in ["SNAP", "FLATPAK_ID", "container", "APPIMAGE"] {
        if let Some(value) = var(name) {
            let _ = write!(text, "\n  {name}={value}");
        }
    }
    text.push_str("\nsettings files read: none (the bridge only looks for the socket)");
    text
}
