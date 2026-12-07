//! The plugins of an export: processes of their own, apart from the ones the playing engine
//! sounds through (docs/architecture.md 22-11, 22-20).
//!
//! [`export_seats`] is the one way the export's engine gets its plugins. It starts a
//! process for each kind of plugin (the same rule as [`super::hosts`]: one process for a
//! key, started one at a time), loads every plugin with the state it is given, and hands
//! back what the engine takes in its seats.

use std::path::PathBuf;
use std::sync::Arc;

use meloet_engine::{Effect, Instrument, PluginBlock, PluginWatch};
use meloet_model::{PluginOutputs, PluginPlace};
use meloet_plugin::{HostKind, PluginKey, PluginRole};

use meloet_engine::{PluginEffect, PluginInstrument};

use super::hosts::{
    CapturedSound, HostError, HostOptions, Hosts, LoadSpec, OutputSet, SlotId, StartState,
    output_settings, wait,
};

/// One plugin of the song, as the export is to load it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportPlugin {
    pub place: PluginPlace,
    /// For the person, when it does not load or stops.
    pub name: Arc<str>,
    pub key: PluginKey,
    pub bundle: PathBuf,
    /// What the bundle was scanned in: what the plugin sounds in.
    pub host: HostKind,
    /// Everything the plugin says of itself; empty: as it starts.
    pub state: Vec<u8>,
    /// The settings of its output sets, as the song has them.
    pub outputs: PluginOutputs,
}

/// What the export wants of its plugin processes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportWant {
    /// The song's plugins that sound: not the ones that have stopped or are not found.
    pub plugins: Vec<ExportPlugin>,
    /// The rate of the export's engine, which is the rate the playing engine runs at.
    pub sample_rate: u32,
    /// The export's engine never asks for a longer block. The plugins are made ready for
    /// `HostOptions::geometry.max_frames`, as the playing ones are; a longer block than that
    /// goes to a plugin in pieces.
    pub max_frames: u32,
}

/// The plugins of an export, ready for its engine. Dropping this ends their processes; what
/// was taken out of `instruments` and `effects` must be dropped before.
pub struct ExportSeats {
    /// By where they sit in the song; the engine's builder knows the seat of each place.
    pub instruments: Vec<(PluginPlace, Box<dyn Instrument>)>,
    pub effects: Vec<(PluginPlace, Box<dyn Effect>)>,
    /// A plugin says it cannot run faster than it plays (LV2 `lv2:isLive`): the export's
    /// thread is to pace its blocks by the clock.
    pub realtime: bool,
    /// What tells that a plugin answered no more.
    pub watches: Vec<(PluginPlace, Arc<PluginWatch>)>,
    /// Each plugin's place in the processes, and the output sets it said it has.
    slots: Vec<(PluginPlace, SlotId, Vec<OutputSet>)>,
    /// The processes. Last, so that the seats still here go first.
    hosts: Option<Hosts>,
}

impl ExportSeats {
    /// For a song without plugins.
    pub fn none() -> ExportSeats {
        ExportSeats {
            instruments: Vec::new(),
            effects: Vec::new(),
            realtime: false,
            watches: Vec::new(),
            slots: Vec::new(),
            hosts: None,
        }
    }

    /// The output sets the plugin at `place` said it has; `None` when no plugin is there.
    pub fn output_sets(&self, place: PluginPlace) -> Option<&[OutputSet]> {
        (self.slots.iter())
            .find(|(p, _, _)| *p == place)
            .map(|(_, _, sets)| &sets[..])
    }

    fn slot_of(&self, place: PluginPlace) -> Result<(&Hosts, SlotId), HostError> {
        let hosts = self.hosts.as_ref().ok_or(HostError::UnknownSlot)?;
        let slot = (self.slots.iter()).find(|(p, _, _)| *p == place);
        Ok((hosts, slot.ok_or(HostError::UnknownSlot)?.1))
    }

    /// From the next block on, the plugin at `place` keeps the sound of each of its output
    /// sets alone for `frames` frames ([`Hosts::capture`]). Waits for the answer.
    pub fn capture(&self, place: PluginPlace, frames: u64) -> Result<(), HostError> {
        let (hosts, id) = self.slot_of(place)?;
        wait(|done| hosts.capture(id, frames, done))
    }

    /// What [`ExportSeats::capture`] kept. Waits for the answer.
    pub fn captured(&self, place: PluginPlace) -> Result<Vec<CapturedSound>, HostError> {
        let (hosts, id) = self.slot_of(place)?;
        wait(|done| hosts.captured(id, done))
    }

    /// The process ids of the export's plugin processes that run now.
    pub fn pids(&self) -> Vec<u32> {
        let processes = self.hosts.as_ref().map(Hosts::processes);
        (processes.iter().flatten().map(|p| p.pid)).collect()
    }

    /// A plugin that answered no more. The export's thread looks after every block; with
    /// one the export has failed.
    pub fn stopped(&self) -> Option<PluginPlace> {
        (self.watches.iter()).find_map(|(place, watch)| watch.stopped().then_some(*place))
    }
}

impl std::fmt::Debug for ExportSeats {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ExportSeats")
            .field("instruments", &self.instruments.len())
            .field("effects", &self.effects.len())
            .field("realtime", &self.realtime)
            .finish()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExportPluginError {
    /// Never given: songs with plugins can be exported.
    NotYet,
    /// A process could not be started. The message is for the log.
    Start(String),
    /// This plugin did not load, or did not take its state.
    Load { place: PluginPlace, name: Arc<str> },
}

/// Starts the export's plugin processes and loads every plugin of `want` into them.
///
/// - **Thread**: the export's own thread, before its first block. It waits for the
///   processes to start and for every plugin to load (seconds), so never the core thread
///   and never an audio thread.
/// - **`block`**: the `PluginBlock` of the export's engine (`EngineHandle::plugin_block`),
///   not the playing engine's: the seats read the song position of the export from it.
/// - **Waiting**: a seat handed back waits for its process in every block until the answer
///   is there. The block's deadline is not used and a late block is never left silent, so
///   two runs of the same song give the same file. The only limit is
///   `meloet_plugin::ipc::HANG_MS`: a plugin that holds a block that long has stopped
///   ([`ExportSeats::stopped`]), and the export fails as a whole. The processes run
///   offline (VST3 `kOffline`, LV2 `freeWheeling`) and take no realtime priority.
/// - **States**: `ExportPlugin::state` is filled by the caller, on the core thread, before
///   the export's thread starts: what the playing plugin says its state is now
///   (`Hosts::state`, as saving the song asks it), and for one that does not answer what
///   the `Doc` holds (`PluginRef::state`).
/// - **Output sets**: an instrument takes `ExportPlugin::outputs` from its first block, the
///   settings the `Doc` has (docs/architecture.md 20-15); an insert the default.
pub fn export_seats(
    options: &HostOptions,
    want: ExportWant,
    block: Arc<PluginBlock>,
) -> Result<ExportSeats, ExportPluginError> {
    let mut seats = ExportSeats::none();
    if want.plugins.is_empty() {
        return Ok(seats);
    }
    // What stops is read from the watches; the export's thread has no use for news.
    let hosts = Hosts::start_offline(options.clone(), |_| {});
    for plugin in want.plugins {
        let ExportPlugin {
            place,
            name,
            key,
            bundle,
            host,
            state,
            outputs,
        } = plugin;
        let spec = LoadSpec {
            key,
            bundle,
            host,
            sample_rate: want.sample_rate,
            outputs: match place {
                PluginPlace::Instrument(_) => output_settings(&outputs),
                PluginPlace::Insert(..) => output_settings(&PluginOutputs::default()),
            },
            role: match place {
                PluginPlace::Instrument(_) => PluginRole::Instrument,
                PluginPlace::Insert(..) => PluginRole::Effect,
            },
        };
        let state = if state.is_empty() {
            StartState::Fresh
        } else {
            StartState::Bytes(state)
        };
        let loaded = wait(|done| hosts.load_with(spec, state, block.clone(), done)).map_err(
            |e| match e {
                HostError::Start(why) => ExportPluginError::Start(why),
                _ => ExportPluginError::Load { place, name },
            },
        )?;
        seats.realtime |= loaded.plugin.live;
        seats.watches.push((place, loaded.watch));
        (seats.slots).push((place, loaded.id, loaded.plugin.outputs));
        match place {
            PluginPlace::Instrument(_) => {
                let instrument = Box::new(PluginInstrument(loaded.slot));
                seats.instruments.push((place, instrument));
            }
            PluginPlace::Insert(..) => {
                (seats.effects).push((place, Box::new(PluginEffect(loaded.slot))));
            }
        }
    }
    seats.hosts = Some(hosts);
    Ok(seats)
}

#[cfg(test)]
mod tests {
    use meloet_model::TrackId;
    use meloet_plugin::ipc::Geometry;

    use super::*;

    fn options() -> HostOptions {
        HostOptions {
            exe: PathBuf::from("/nowhere/meloet-plughost"),
            env: Vec::new(),
            geometry: Geometry {
                max_frames: 1024,
                channels: 2,
                slots: 16,
                to_plugin_events: 256,
                from_plugin_events: 64,
            },
            wine: None,
        }
    }

    fn want(plugins: Vec<ExportPlugin>) -> ExportWant {
        ExportWant {
            plugins,
            sample_rate: 48_000,
            max_frames: 1024,
        }
    }

    #[test]
    fn a_song_without_plugins_needs_no_process() {
        let block = Arc::new(PluginBlock::default());
        let seats = export_seats(&options(), want(Vec::new()), block).unwrap();
        assert!(seats.instruments.is_empty() && seats.effects.is_empty());
        assert!(!seats.realtime);
        assert_eq!(seats.stopped(), None);
    }

    #[test]
    fn a_process_that_does_not_start_is_told() {
        let plugin = ExportPlugin {
            place: PluginPlace::Instrument(TrackId(5)),
            name: "Surge XT".into(),
            key: "lv2:https://surge-synthesizer.github.io/lv2/surge-xt"
                .parse()
                .unwrap(),
            bundle: PathBuf::from("/usr/lib/lv2/Surge XT.lv2"),
            host: HostKind::Native,
            state: Vec::new(),
            outputs: PluginOutputs::default(),
        };
        let block = Arc::new(PluginBlock::default());
        assert!(matches!(
            export_seats(&options(), want(vec![plugin]), block).unwrap_err(),
            ExportPluginError::Start(_)
        ));
    }
}
