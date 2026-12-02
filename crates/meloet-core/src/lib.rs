//! The owner of the state: intents and device news come in, rev-numbered patches go out.
//!
//! - [`state`]: the pure rules. No threads, no devices.
//! - [`hub`]: the state the screens see, its rev, and the sinks, behind one lock.
//! - [`Core`]: the threads (MIDI, device watcher, audio, telemetry) around the two.
//! - [`plugins`]: the scan for plugins and the processes they sound in.

mod added;
pub mod ai;
pub mod ai_point;
pub mod aihelp;
pub mod analysis;
pub mod audiofiles;
mod catalog;
mod convert;
pub mod earcopy;
pub mod export;
mod hearing;
mod hub;
mod instruments;
pub mod language;
pub mod layout;
pub mod level;
pub mod macros;
pub mod made;
pub mod maker;
pub mod materials;
#[cfg(feature = "dev-hooks")]
pub mod measure;
pub mod midi;
mod mixbook;
pub mod onsets;
mod patterns;
pub mod pcm;
pub mod peaks;
pub mod play;
pub mod plugin_favorites;
pub mod plugins;
pub mod presets;
pub mod readahead;
pub mod recent;
pub mod recovery;
pub mod reference;
pub mod render_threads;
pub mod samplerstore;
#[cfg(test)]
mod seen;
mod service;
pub mod settings;
pub mod settings_file;
pub mod sf2store;
pub mod sfzstore;
pub mod shortcuts;
pub mod songfile;
mod sounds;
pub mod state;
pub mod templates;
pub mod tooloud;
pub mod updates;
pub mod vocalrec;
pub mod voice;

pub use hub::{MessageSink, TelemetrySink};
pub use service::{Core, CoreOptions, MadeCounts, ShellRequest, ShellSink};
