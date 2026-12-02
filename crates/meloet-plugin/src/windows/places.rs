use std::ffi::OsString;
use std::path::PathBuf;

/// Not supported yet: no usual places; only the ones a person adds.
pub fn default_places(_: impl Fn(&str) -> Option<OsString>) -> Vec<PathBuf> {
    Vec::new()
}
