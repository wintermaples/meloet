//! The variables of this process that the usual plugin places and the home folder shown as
//! "~" are made from (`meloet_plugin::scan::default_places`, `state::plugins::Plugins::new`,
//! the places of meloet's Wine prefix in `plugins::wine`).

use std::ffi::OsString;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
use linux as os;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows as os;

/// The variable `name` as the plugin places read it; `None` for any other name.
pub fn var(name: &str) -> Option<OsString> {
    os::var(name)
}
