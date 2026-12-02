//! LV2 is read on Linux only.

use std::path::Path;

use meloet_plugin::{PluginInfo, PluginKey};

use crate::formats::{Activation, Candidate, Loaded};

fn not_here() -> String {
    format!("LV2: {}", meloet_os::unsupported())
}

pub fn list(_: &Path) -> Result<Vec<Candidate>, String> {
    Err(not_here())
}

pub fn probe(_: &Path, _: &str) -> Result<PluginInfo, String> {
    Err(not_here())
}

pub fn load(_: &PluginKey, _: &Path, _: Activation) -> Result<Loaded, String> {
    Err(not_here())
}
