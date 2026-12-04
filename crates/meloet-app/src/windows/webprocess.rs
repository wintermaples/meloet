//! Not written for Windows yet: nothing is set for the web view, and its processes are neither
//! watched nor stopped. With the development hooks, the page's console can go to stderr
//! (`devhooks::page_log`).

use std::sync::Arc;

use tauri::{AppHandle, WebviewWindow};

use crate::core_handle::CoreHandle;

pub fn set_env() {}

pub fn watch(_window: &WebviewWindow) {
    #[cfg(feature = "dev-hooks")]
    super::devhooks::page_log(_window);
}

pub fn end() {}

/// The page is never watched here.
pub fn gone() -> bool {
    false
}

pub fn exit_on_signals(_: &AppHandle, _: Arc<dyn CoreHandle>) {}
