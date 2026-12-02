//! Not supported yet: no VST3 library is loaded here, and no view goes into a window.

use std::path::Path;

use meloet_plugin::EditorKind;
use vst3::ComPtr;
use vst3::Steinberg::{IPlugView, IPluginFactory, kNotImplemented, tresult};

pub const EMBEDDED: EditorKind = EditorKind::Unsupported;

pub const NOT_EMBEDDED: &str = "plugin windows: not supported on this OS";

/// # Safety
/// None needed: nothing is loaded.
pub unsafe fn factory(_: &Path) -> Result<*mut IPluginFactory, String> {
    Err(format!("VST3: {}", meloet_os::unsupported()))
}

/// # Safety
/// None needed: the view is not asked.
pub unsafe fn embeds(_: &ComPtr<IPlugView>) -> bool {
    false
}

/// # Safety
/// None needed: the view is not asked.
pub unsafe fn attach(_: &ComPtr<IPlugView>, _: u32) -> tresult {
    kNotImplemented
}
