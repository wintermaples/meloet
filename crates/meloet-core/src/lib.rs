//! The owner of the state: intents and device news come in, rev-numbered patches go out.
//!
//! - [`state`]: the pure rules. No threads, no devices.
//! - [`hub`]: the state the screens see, its rev, and the sinks, behind one lock.
//! - [`Core`]: the threads (MIDI, device watcher, audio, telemetry) around the two.
//! - [`plugins`]: the scan for plugins and the processes they sound in.

mod added;
pub mod ai;
// round 14 AI4
pub mod ai_point;
pub mod analysis;
pub mod audiofiles;
mod catalog;
// round 14 E12
pub mod earcopy;
pub mod export;
mod hub;
mod instruments;
pub mod language;
pub mod layout;
pub mod level;
pub mod made;
pub mod maker;
// round 14 X3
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
// round 13 P3
pub mod reference;
// round 14 E4
pub mod render_threads;
pub mod samplerstore;
#[cfg(test)]
mod seen;
mod service;
pub mod settings;
pub mod settings_file;
// round 14 F2
pub mod sf2store;
// round 14 X6
pub mod sfzstore;
pub mod shortcuts;
pub mod songfile;
mod sounds;
pub mod state;
pub mod templates;
// round 14 F5
pub mod macros;
pub mod tooloud;
pub mod updates;
pub mod vocalrec;
// round 14 N7
pub mod aihelp;
pub mod voice;

pub use hub::{MessageSink, TelemetrySink};
pub use service::{Core, CoreOptions, MadeCounts, ShellRequest, ShellSink};
