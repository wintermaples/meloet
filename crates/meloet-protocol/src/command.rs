//! The intents: `Command`, one enum per feature, and how an intent is read by its `type`.

use std::fmt;
use std::sync::OnceLock;

use serde::de::{self, DeserializeOwned, Deserializer};
use serde::{Deserialize, Serialize};
use serde_json::Value;

mod ai;
mod arrange;
mod audio;
mod automation;
mod effects;
mod export;
mod keys;
mod mixer;
mod notes;
mod plugins;
mod shelf;
mod song;
mod timeline;
mod tracks;
mod transport;
mod workspace;

pub use ai::AiCommand;
pub use arrange::ArrangeCommand;
pub use audio::AudioCommand;
pub use automation::AutomationCommand;
pub use effects::EffectsCommand;
pub use export::ExportCommand;
pub use keys::KeysCommand;
pub use mixer::MixerCommand;
pub use notes::NotesCommand;
pub use plugins::PluginsCommand;
pub use shelf::ShelfCommand;
pub use song::SongCommand;
pub use timeline::TimelineCommand;
pub use tracks::TracksCommand;
pub use transport::TransportCommand;
pub use workspace::WorkspaceCommand;

/// Writes `Command` as it is given, and beside it what reads an intent by its feature: the
/// `From` of each feature's enum, the table of the names each one reads, and the reading of
/// one feature's enum.
macro_rules! features {
    (
        $(#[$meta:meta])*
        pub enum Command {
            $($variant:ident($feature:ident),)*
        }
    ) => {
        $(#[$meta])*
        pub enum Command {
            $($variant($feature),)*
        }

        $(
            impl From<$feature> for Command {
                fn from(command: $feature) -> Self {
                    Command::$variant(command)
                }
            }
        )*

        #[derive(Clone, Copy)]
        enum Feature {
            $($variant,)*
        }

        /// Every intent name with its feature, sorted by name; made once.
        fn table() -> &'static [(&'static str, Feature)] {
            static TABLE: OnceLock<Vec<(&'static str, Feature)>> = OnceLock::new();
            TABLE.get_or_init(|| {
                let mut table = Vec::new();
                $(
                    let names = names_of::<$feature>();
                    table.extend(names.iter().map(|&name| (name, Feature::$variant)));
                )*
                table.sort_unstable_by_key(|&(name, _)| name);
                table
            })
        }

        fn read_as(feature: Feature, value: Value) -> Result<Command, serde_json::Error> {
            match feature {
                $(Feature::$variant => $feature::deserialize(value).map(Command::$variant),)*
            }
        }

        /// The intent names of each feature's enum, as serde reads them.
        #[cfg(test)]
        pub(crate) fn feature_names() -> Vec<(&'static str, &'static [&'static str])> {
            vec![$((stringify!($feature), names_of::<$feature>()),)*]
        }
    };
}

features! {
    /// Screen → Rust. Intent only; Rust decides what the state becomes.
    ///
    /// The intents of a feature are an enum of their own (`command/<feature>.rs`). On the wire
    /// an intent is one flat object, `{"type": "setGain", …}`, as if `Command` were one enum:
    /// it is written untagged, and read by its `type` (its keys in any order), which only one
    /// feature's enum has. When an intent does not read, the error names its `type` and says
    /// what that feature's enum found wrong.
    ///
    /// - A track is named by `TrackView::id` in every intent, never by its number: the numbers
    ///   change when tracks are added, deleted or moved, and an intent sent just before that
    ///   must not land on another track. An intent for a track that is gone does nothing.
    /// - Each of these that changes the song is one step, and does nothing while counting in
    ///   or recording: `ArrangeCommand::RepeatClips`; `AudioCommand::{NormalizeClips,
    ///   ReverseClips, BounceToAudio, BounceTrack, CancelBounce, SetComp, ClearComp}`;
    ///   `AutomationCommand::AddFadeOut`; `EffectsCommand::{ApplyPreset, SavePreset,
    ///   DeletePreset, SetSoundKnob}`; `ExportCommand::PlayExported`;
    ///   `KeysCommand::{TypedKeys, TypedKey, SetArp}`; `MixerCommand::{LowerAllTracks,
    ///   DismissTooLoud}`; `NotesCommand::{ScaleVelocity, RampVelocity, RandomVelocity,
    ///   Legato, AddNotesAt, PlayPattern, AddPattern}`; `SongCommand::{OpenRecent,
    ///   ClearRecent}`; `TimelineCommand::{DuplicateSection, DeleteSection, InsertSpace}`;
    ///   `TracksCommand::DuplicateTrack`; `TransportCommand::{SetClick, KeepPlayed}`;
    ///   `WorkspaceCommand::{OpenUserGuide, SetCheckUpdates, OpenReleasePage,
    ///   DismissNewVersion, SetNoteGlow, SetSpectrum, SetMonoListen, SetLanguage}`.
    #[derive(Debug, Clone, PartialEq, Serialize)]
    #[cfg_attr(test, derive(ts_rs::TS))]
    #[serde(untagged)]
    pub enum Command {
        Ai(AiCommand),
        Arrange(ArrangeCommand),
        Audio(AudioCommand),
        Automation(AutomationCommand),
        Effects(EffectsCommand),
        Export(ExportCommand),
        Keys(KeysCommand),
        Mixer(MixerCommand),
        Notes(NotesCommand),
        Plugins(PluginsCommand),
        Shelf(ShelfCommand),
        Song(SongCommand),
        Timeline(TimelineCommand),
        Tracks(TracksCommand),
        Transport(TransportCommand),
        Workspace(WorkspaceCommand),
    }
}

impl<'de> Deserialize<'de> for Command {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = Value::deserialize(deserializer)?;
        let (name, feature) = match value.get("type") {
            Some(Value::String(name)) => {
                let table = table();
                match table.binary_search_by_key(&name.as_str(), |&(name, _)| name) {
                    Ok(at) => table[at],
                    Err(_) => {
                        return Err(de::Error::custom(format_args!(
                            "no intent is named `{name}`"
                        )));
                    }
                }
            }
            Some(other) => {
                return Err(de::Error::custom(format_args!(
                    "not an intent: `type` is {}, not a string",
                    kind(other)
                )));
            }
            None if value.is_object() => {
                return Err(de::Error::custom("not an intent: no `type`"));
            }
            None => {
                return Err(de::Error::custom(format_args!(
                    "not an intent: {}, not an object",
                    kind(&value)
                )));
            }
        };
        read_as(feature, value).map_err(|e| de::Error::custom(format_args!("`{name}`: {e}")))
    }
}

fn kind(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "a boolean",
        Value::Number(_) => "a number",
        Value::String(_) => "a string",
        Value::Array(_) => "an array",
        Value::Object(_) => "an object",
    }
}

/// The names a feature's enum reads in `type`: the list its derive hands to `unknown_variant`
/// for a name it does not have.
fn names_of<T: DeserializeOwned>() -> &'static [&'static str] {
    #[derive(Debug)]
    struct Names(&'static [&'static str]);
    impl fmt::Display for Names {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            write!(f, "{:?}", self.0)
        }
    }
    impl std::error::Error for Names {}
    impl de::Error for Names {
        fn custom<M: fmt::Display>(_: M) -> Self {
            Names(&[])
        }
        fn unknown_variant(_: &str, expected: &'static [&'static str]) -> Self {
            Names(expected)
        }
    }
    let probe = de::value::MapDeserializer::<_, Names>::new(std::iter::once(("type", "")));
    T::deserialize(probe).err().map_or(&[], |names| names.0)
}
