//! The intents of `Command`, one enum per feature. Each is a variant of `Command`
//! marked `untagged`, so an intent is one flat object on the wire, as if `Command`
//! were one enum: `{"type": "openExport"}`. An intent's name is in one enum only.

use crate::Command;

mod automation;
mod effects;
mod export;
mod mixer;
mod plugins;
mod timeline;

pub use automation::AutomationCommand;
pub use effects::EffectsCommand;
pub use export::ExportCommand;
pub use mixer::MixerCommand;
pub use plugins::PluginsCommand;
pub use timeline::TimelineCommand;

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

impl From<TimelineCommand> for Command {
    fn from(command: TimelineCommand) -> Self {
        Command::Timeline(command)
    }
}
