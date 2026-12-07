//! A Linux path as Wine's Windows side names it.

use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WinPathError {
    /// Not an absolute path.
    Relative,
    /// Not UTF-8.
    NotText,
}

/// The Windows path under Wine of `path`: inside `drive_c` (the prefix's `drive_c` folder)
/// on `C:`, anywhere else on `Z:`.
pub fn to_windows(_path: &Path, _drive_c: Option<&Path>) -> Result<String, WinPathError> {
    Err(WinPathError::NotText)
}
