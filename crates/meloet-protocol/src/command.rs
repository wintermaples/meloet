//! The intents of `Command`, one enum per feature. Each is a variant of `Command`
//! marked `untagged`, so an intent is one flat object on the wire, as if `Command`
//! were one enum: `{"type": "openExport"}`. An intent's name is in one enum only.

use crate::Command;

mod ai;
mod automation;
mod effects;
mod export;
mod keys;
mod mixer;
mod plugins;
mod song;
mod timeline;
mod tracks;
mod transport;

pub use ai::AiCommand;
pub use automation::AutomationCommand;
pub use effects::EffectsCommand;
pub use export::ExportCommand;
pub use keys::KeysCommand;
pub use mixer::MixerCommand;
pub use plugins::PluginsCommand;
pub use song::SongCommand;
pub use timeline::TimelineCommand;
pub use tracks::TracksCommand;
pub use transport::TransportCommand;

impl From<AiCommand> for Command {
    fn from(command: AiCommand) -> Self {
        Command::Ai(command)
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

impl From<PluginsCommand> for Command {
    fn from(command: PluginsCommand) -> Self {
        Command::Plugins(command)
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
