//! The MMDevice API (Windows' audio endpoints), through COM.

mod com;
mod list;
pub(crate) mod watcher;

/// cpal's host on Windows.
pub(crate) const SOUND_SYSTEM: &str = "WASAPI";

#[cfg(test)]
mod tests;
