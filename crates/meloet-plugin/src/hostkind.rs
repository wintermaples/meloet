//! Which kind of host process a bundle is scanned in and its plugins sound in.

use serde::{Deserialize, Serialize};

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default, Serialize, Deserialize,
)]
#[serde(rename_all = "lowercase")]
pub enum HostKind {
    /// `meloet-plughost` built for this OS.
    #[default]
    Native,
    /// The Windows build of `meloet-plughost` under Wine, on Linux (`crate::wine`).
    Wine,
}

impl HostKind {
    pub fn is_native(&self) -> bool {
        *self == HostKind::Native
    }
}
