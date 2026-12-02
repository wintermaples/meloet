//! Not written for Windows yet: no picker is shown, and nothing is opened.

use std::path::PathBuf;

use tauri::WebviewWindow;

use crate::pcwindow::Pick;

/// The window counts as put away.
pub fn pick(
    _: &WebviewWindow,
    _: Pick,
    _: &'static str,
    _: Option<PathBuf>,
    answer: impl FnOnce(Vec<PathBuf>) + 'static,
) {
    answer(Vec::new());
}

pub fn show_file(_: PathBuf) {}

pub fn open_url(_: String) {}

pub fn open_file(_: PathBuf) {}
