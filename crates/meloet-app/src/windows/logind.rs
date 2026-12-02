use std::sync::Weak;

use crate::core_handle::CoreHandle;

/// No lock before the PC ends here yet.
pub fn watch(_: Weak<dyn CoreHandle>) {}
