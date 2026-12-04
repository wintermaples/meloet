//! Not written for Windows yet: nothing is set for the web view, watched or stopped.

use std::sync::Arc;

use tauri::{AppHandle, WebviewWindow};

use crate::core_handle::CoreHandle;

pub fn set_env() {}
pub fn watch(_: &WebviewWindow) {}
pub fn end() {}

/// The page is never watched here.
pub fn gone() -> bool {
    false
}

pub fn exit_on_signals(_: &AppHandle, _: Arc<dyn CoreHandle>) {}
