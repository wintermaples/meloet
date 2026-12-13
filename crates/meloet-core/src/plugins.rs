//! Plugins: where they are looked for, what the scan found and what stopped it
//! (docs/architecture.md 20-4).
//!
//! The rules are `crate::state`'s (`state/plugins.rs`): they take intents and the scanner's
//! news and answer with scans to run. [`scanner`] runs them, one child process for each
//! bundle. [`hosts`] keeps the processes plugins sound in. [`wine`]: Windows plugins on Linux.

pub mod export;
pub mod hosts;
pub(crate) mod housed;
pub mod scanner;
pub mod wine;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
use linux as os;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows as os;

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::Duration;

use meloet_plugin::scan::{self, BundleRecord, ScanCache};

pub use wine::WineOptions;

const HOST_EXE: &str = "meloet-plughost";

/// What the core needs to scan for plugins and to run them.
#[derive(Debug, Clone)]
pub struct PluginOptions {
    /// The `meloet-plughost` binary.
    pub host_exe: PathBuf,
    /// Where the scan file lives. `None`: nothing is read or written.
    pub cache_dir: Option<PathBuf>,
    /// The places that are always looked in and cannot be removed. With `wine` and its prefix
    /// there, the places of the prefix are among them.
    pub usual_places: Vec<PathBuf>,
    /// How long after its last `Probing` a scanning child is given up on.
    pub scan_timeout: Duration,
    /// Set for every child, on top of meloet's own environment.
    pub child_env: Vec<(OsString, OsString)>,
    /// Scanning waits until the screen first subscribes (its page is up), at most
    /// `SCAN_WAITS_FOR_SCREEN` in `service.rs`, so the window comes up before hundreds of
    /// children start and end. Under LLDB (VS Code), children started while WebKit loaded its
    /// libraries made LLDB show its own stop in the dynamic loader as a pause.
    pub wait_for_screen: bool,
    /// What runs Windows plugins under Wine; `None`: Windows bundles are not scanned and
    /// their plugins do not load (docs/architecture.md 20-17).
    pub wine: Option<WineOptions>,
}

impl PluginOptions {
    /// The host binary beside meloet's own, the usual places of Linux and the cache folder,
    /// and Wine when it is there ([`WineOptions::from_env`]). `None` when the binary is not
    /// there: meloet then runs without plugins.
    pub fn from_env() -> Option<PluginOptions> {
        let host_exe = std::env::current_exe()
            .ok()?
            .with_file_name(format!("{HOST_EXE}{}", std::env::consts::EXE_SUFFIX));
        if !host_exe.is_file() {
            eprintln!("meloet: {} is not there; no plugins", host_exe.display());
            return None;
        }
        let wine = WineOptions::from_env();
        let mut usual_places = scan::default_places(crate::plugvars::var);
        // Not before the prefix is there, so that a PC with Wine and no Windows plugin lists
        // no places of a prefix it has not got (docs/architecture.md 20-17).
        let prefix = wine.iter().filter(|wine| wine.prefix_is_there());
        usual_places.extend(prefix.flat_map(WineOptions::places));
        Some(PluginOptions {
            host_exe,
            cache_dir: scan::cache_dir(),
            usual_places,
            scan_timeout: Duration::from_secs(scan::SCAN_TIMEOUT_S),
            child_env: Vec::new(),
            wait_for_screen: true,
            wine,
        })
    }
}

/// One scan for the scanner.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScanJob {
    pub id: u64,
    pub what: ScanWhat,
    /// What was known when the scan was asked for.
    pub known: ScanCache,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScanWhat {
    /// Every bundle in these places whose files changed since `known`, and with `all`
    /// (「もう一度スキャン」) the unchanged ones too, with the plugins and the bundles that
    /// stopped a scan before. Without `all`, a plugin or a bundle that stopped a scan and has
    /// not changed is passed over.
    Places { places: Vec<PathBuf>, all: bool },
    /// One stopped plugin of a bundle again, or with no `id` the whole bundle.
    Retry { path: PathBuf, id: Option<String> },
}

/// What the scanner tells about the job it runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScanNews {
    /// The places were looked through: `total` bundles are scanned now, and the bundles of
    /// `gone` are in these places no more.
    Counted {
        job: u64,
        total: u32,
        gone: Vec<PathBuf>,
    },
    /// One bundle was scanned; this is its record from now on.
    Bundle {
        job: u64,
        record: Box<BundleRecord>,
    },
    Done {
        job: u64,
    },
}

/// `path` as the screen shows it: the home folder written as "~", the parts joined by this
/// OS's separator (`meloet_soundfiles::fetch::shown`).
pub(crate) fn shown_path(path: &Path, home: Option<&Path>) -> String {
    meloet_soundfiles::fetch::shown(path, home)
}

/// `shown` (a path written with `/`) as [`shown_path`] writes it on this OS: `~\音楽\曲.wav` on
/// Windows.
#[cfg(test)]
pub(crate) fn shown_here(shown: &str) -> String {
    shown.replace('/', std::path::MAIN_SEPARATOR_STR)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_home_folder_is_shown_as_a_tilde() {
        let home = Path::new("/home/me");
        let shown = |path: &str, home| shown_path(Path::new(path), home);
        assert_eq!(shown("/home/me/.lv2", Some(home)), shown_here("~/.lv2"));
        assert_eq!(shown("/home/me", Some(home)), "~");
        assert_eq!(
            shown("/home/me/音楽/はじめての曲.wav", Some(home)),
            shown_here("~/音楽/はじめての曲.wav")
        );
        // A path outside the home folder is shown as it is.
        assert_eq!(shown("/home/meme/.lv2", Some(home)), "/home/meme/.lv2");
        assert_eq!(shown("/usr/lib/lv2", Some(home)), "/usr/lib/lv2");
        assert_eq!(shown("/home/me/.lv2", None), "/home/me/.lv2");
    }

    #[cfg(windows)]
    #[test]
    fn a_shown_path_on_windows_has_backslashes_all_the_way() {
        let home = Path::new(r"C:\Users\me");
        let shown = |path: &str| shown_path(Path::new(path), Some(home));
        assert_eq!(
            shown(r"C:\Users\me\音楽\はじめての曲.wav"),
            r"~\音楽\はじめての曲.wav"
        );
        assert_eq!(
            shown("C:/Users/me/音楽/はじめての曲.wav"),
            r"~\音楽\はじめての曲.wav"
        );
        assert_eq!(
            shown(r"C:\Users\me\AppData\Local\meloet\sounds"),
            r"~\AppData\Local\meloet\sounds"
        );
        assert_eq!(shown(r"D:\曲\a.wav"), r"D:\曲\a.wav");
    }
}
