use std::ffi::OsString;

/// Not read here yet: no usual places and no home folder.
pub(super) fn var(_: &str) -> Option<OsString> {
    None
}
