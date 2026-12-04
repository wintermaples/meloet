//! The MMDevice API (Windows' audio endpoints), through COM.

mod com;
mod list;
pub(crate) mod watcher;

#[cfg(test)]
mod tests;
