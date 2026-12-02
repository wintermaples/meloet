//! The intents of `Command`, one enum per feature, and an intent read from JSON that Rust
//! did not write ([`Command::read`]).

use std::fmt;

use serde::Deserialize;
use serde::de::{self, DeserializeOwned, Deserializer};

use crate::Command;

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

impl From<AiCommand> for Command {
    fn from(command: AiCommand) -> Self {
        Command::Ai(command)
    }
}

impl From<ArrangeCommand> for Command {
    fn from(command: ArrangeCommand) -> Self {
        Command::Arrange(command)
    }
}

impl From<AudioCommand> for Command {
    fn from(command: AudioCommand) -> Self {
        Command::Audio(command)
    }
}

impl From<AutomationCommand> for Command {
    fn from(command: AutomationCommand) -> Self {
        Command::Automation(command)
    }
}

impl From<EffectsCommand> for Command {
    fn from(command: EffectsCommand) -> Self {
        Command::Effects(command)
    }
}

impl From<ExportCommand> for Command {
    fn from(command: ExportCommand) -> Self {
        Command::Export(command)
    }
}

impl From<KeysCommand> for Command {
    fn from(command: KeysCommand) -> Self {
        Command::Keys(command)
    }
}

impl From<MixerCommand> for Command {
    fn from(command: MixerCommand) -> Self {
        Command::Mixer(command)
    }
}

impl From<NotesCommand> for Command {
    fn from(command: NotesCommand) -> Self {
        Command::Notes(command)
    }
}

impl From<PluginsCommand> for Command {
    fn from(command: PluginsCommand) -> Self {
        Command::Plugins(command)
    }
}

impl From<ShelfCommand> for Command {
    fn from(command: ShelfCommand) -> Self {
        Command::Shelf(command)
    }
}

impl From<SongCommand> for Command {
    fn from(command: SongCommand) -> Self {
        Command::Song(command)
    }
}

impl From<TimelineCommand> for Command {
    fn from(command: TimelineCommand) -> Self {
        Command::Timeline(command)
    }
}

impl From<TracksCommand> for Command {
    fn from(command: TracksCommand) -> Self {
        Command::Tracks(command)
    }
}

impl From<TransportCommand> for Command {
    fn from(command: TransportCommand) -> Self {
        Command::Transport(command)
    }
}

impl From<WorkspaceCommand> for Command {
    fn from(command: WorkspaceCommand) -> Self {
        Command::Workspace(command)
    }
}

impl Command {
    /// An intent from JSON that Rust did not write itself (the screen's `send`, the
    /// development hooks). When it does not read, the text names the `type` that was read and,
    /// for an intent that is there, what its feature's enum says: the field that is missing or
    /// of the wrong kind. serde's own text says only that no feature took it.
    pub fn read<'de, D>(input: D) -> Result<Command, String>
    where
        D: Deserializer<'de> + Copy,
    {
        if let Ok(command) = Command::deserialize(input) {
            return Ok(command);
        }
        #[derive(Deserialize)]
        struct Tag {
            #[serde(rename = "type")]
            name: String,
        }
        let name = Tag::deserialize(input)
            .map_err(|e| format!("not an intent: {e}"))?
            .name;
        read_feature(&name, input).unwrap_or_else(|| Err(format!("no intent is named `{name}`")))
    }
}

macro_rules! features {
    ($($variant:ident($feature:ident)),* $(,)?) => {
        /// The intent names of each feature's enum, as serde reads them.
        #[cfg(test)]
        pub(crate) fn feature_names() -> Vec<(&'static str, &'static [&'static str])> {
            vec![$((stringify!($feature), names_of::<$feature>())),*]
        }

        /// `name` read as the intent of the feature that has it; `None` when none has it.
        fn read_feature<'de, D>(name: &str, input: D) -> Option<Result<Command, String>>
        where
            D: Deserializer<'de> + Copy,
        {
            $(
                if names_of::<$feature>().contains(&name) {
                    return Some(
                        ($feature::deserialize(input))
                            .map(Command::$variant)
                            .map_err(|e| format!("`{name}`: {e}")),
                    );
                }
            )*
            None
        }
    };
}

features!(
    Keys(KeysCommand),
    Notes(NotesCommand),
    Mixer(MixerCommand),
    Effects(EffectsCommand),
    Workspace(WorkspaceCommand),
    Transport(TransportCommand),
    Arrange(ArrangeCommand),
    Automation(AutomationCommand),
    Timeline(TimelineCommand),
    Tracks(TracksCommand),
    Audio(AudioCommand),
    Shelf(ShelfCommand),
    Plugins(PluginsCommand),
    Song(SongCommand),
    Ai(AiCommand),
    Export(ExportCommand),
);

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
