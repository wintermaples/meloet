//! Where meloet's socket may be, and what to tell when it could not be reached.

use std::fmt::Write as _;
use std::path::PathBuf;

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

/// The lines put after the fixed words: at which step it failed, what was tried, and how
/// the bridge was started.
pub fn report(stage: &str, tried: &[String]) -> String {
    let mut text = format!("[meloet-mcp {}] step: {stage}", env!("CARGO_PKG_VERSION"));
    for line in tried {
        let _ = write!(text, "\n- {line}");
    }
    let or_unset = |name: &str| var(name).unwrap_or_else(|| "(not set)".into());
    let cwd =
        std::env::current_dir().map_or_else(|e| format!("({e})"), |d| d.display().to_string());
    let _ = write!(
        text,
        "\nstarted with: {} pid={} cwd={cwd}",
        crate::os::who(),
        std::process::id()
    );
    let (always, when_set) = crate::os::report_vars();
    for name in always {
        let _ = write!(text, "\n  {name}={}", or_unset(name));
    }
    for name in when_set {
        if let Some(value) = var(name) {
            let _ = write!(text, "\n  {name}={value}");
        }
    }
    text.push_str("\nsettings files read: none (the bridge only looks for the socket)");
    text
}
