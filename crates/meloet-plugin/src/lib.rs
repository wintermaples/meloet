//! What meloet and its plugin host process (`meloet-plughost`) share, whatever the plugin
//! format (docs/architecture.md 20).
//!
//! - [`key`]: the exact key of a plugin and the key the shelf merges rows by (20-5).
//! - [`hostkind`]: whether a plugin sounds in the host process of this OS or under Wine.
//! - [`category`]: the kinds of the shelf, from what a plugin says about itself (spec 3, 14-A).
//! - [`scan`]: what a scan found, and the file it is kept in (20-4).
//! - [`ipc`]: the shared memory the sound crosses in, its wakes and its rings (20-2).
//! - [`wire`]: the messages of the control socket; everything that is not sound.
//! - [`launch`]: starting the host process with what it is handed.
//! - [`presets`]: where a plugin's presets are and how VST3 and LV2 preset files are read
//!   and written.
//! - [`surge`]: Surge XT's patch inside a plugin state, its patch files and its modulation.
//! - [`winpath`]: a Linux path as Wine names it.
//! - [`wine`]: Windows plugins on Linux, through meloet's own Windows host process under Wine.

pub mod category;
pub mod hostkind;
pub mod ipc;
pub mod key;
pub mod launch;
pub mod presets;
pub mod scan;
pub mod surge;
pub mod wine;
pub mod winpath;
pub mod wire;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
use linux as os;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows as os;

pub use category::{EffectCategory, InstrumentCategory, Lv2Ports, PluginKind, PluginRole};
pub use hostkind::HostKind;
pub use key::{MergeKey, PluginFormat, PluginKey};
pub use scan::{
    BundleRecord, BundleStamp, EditorKind, PluginInfo, ScanCache, StopReason, StoppedEntry,
};
