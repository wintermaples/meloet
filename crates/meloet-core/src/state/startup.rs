//! The rules of the startup commands (docs/architecture.md 20-18): the list of the settings,
//! what each is doing in this run, and the wait at start. `crate::startup` runs them.

use meloet_protocol::{StartupCommandState, StartupCommandView};

use super::Effect;
use crate::plugins::WineOptions;
use crate::settings::StartupCommand;
use crate::startup::StartupNews;

#[derive(Debug)]
pub(super) struct Startup {
    list: Vec<Entry>,
    next_id: u32,
    /// This meloet runs startup commands (`crate::startup::SUPPORTED`).
    runs: bool,
    /// The Wine of the plugin hosts.
    wine: Option<WineOptions>,
    /// The commands were started at start ([`Startup::begin`]).
    begun: bool,
    /// The scan and the plugin loads wait until then.
    wait_until_us: Option<u64>,
    /// The [`Effect::ScanPlugins`] and [`Effect::LoadPlugin`] that wait, in their order.
    held: Vec<Effect>,
}

#[derive(Debug)]
struct Entry {
    id: u32,
    command: StartupCommand,
    /// Never `Unsupported`: that is read from what this meloet can run ([`Startup::view`]).
    state: StartupCommandState,
    /// The number of its last start; news of an earlier one is old.
    run: u32,
}

impl Startup {
    pub(super) fn new(commands: Vec<StartupCommand>) -> Startup {
        let mut startup = Startup {
            list: Vec::new(),
            next_id: 1,
            runs: crate::startup::SUPPORTED,
            wine: None,
            begun: false,
            wait_until_us: None,
            held: Vec::new(),
        };
        for command in commands {
            startup.push(command);
        }
        startup
    }

    pub(super) fn set_wine(&mut self, wine: Option<WineOptions>) {
        self.wine = wine;
    }

    #[cfg(test)]
    pub(super) fn set_runs(&mut self, runs: bool) {
        self.runs = runs;
    }

    fn push(&mut self, command: StartupCommand) {
        self.list.push(Entry {
            id: self.next_id,
            command,
            state: StartupCommandState::NotStarted,
            run: 0,
        });
        self.next_id += 1;
    }

    pub(super) fn wine_usable(&self) -> bool {
        self.runs && self.wine.as_ref().is_some_and(WineOptions::seems_usable)
    }

    fn runnable(&self, entry: &Entry) -> bool {
        self.runs && (!entry.command.wine || self.wine_usable())
    }

    /// At start, before anything else: every command this meloet can run is started, and the
    /// scan and the plugin loads wait for the longest wait of those. Once a run.
    pub(super) fn begin(&mut self, now_us: u64, effects: &mut Vec<Effect>) {
        if std::mem::replace(&mut self.begun, true) {
            return;
        }
        let mut wait_s = 0;
        for i in 0..self.list.len() {
            if self.runnable(&self.list[i]) {
                wait_s = wait_s.max(self.list[i].command.wait_s);
                self.start(i, effects);
            }
        }
        self.wait_until_us = (wait_s > 0).then(|| now_us + u64::from(wait_s) * 1_000_000);
    }

    fn start(&mut self, i: usize, effects: &mut Vec<Effect>) {
        let entry = &mut self.list[i];
        entry.run += 1;
        entry.state = StartupCommandState::Running;
        effects.push(Effect::StartStartupCommand {
            id: entry.id,
            run: entry.run,
            line: entry.command.line.clone(),
            wine: entry.command.wine,
        });
    }

    fn index_of(&self, id: u32) -> Option<usize> {
        self.list.iter().position(|e| e.id == id)
    }

    /// `AddStartupCommand`. True when the list changed.
    pub(super) fn add(&mut self, line: &str, wine: bool, wait_s: u32) -> bool {
        let Some(command) = StartupCommand::new(line, wine, wait_s) else {
            return false;
        };
        self.push(command);
        true
    }

    /// `SetStartupCommand`: a running command goes on as it was started. True when the list
    /// changed.
    pub(super) fn set(&mut self, id: u32, line: &str, wine: bool, wait_s: u32) -> bool {
        let (Some(i), Some(command)) = (self.index_of(id), StartupCommand::new(line, wine, wait_s))
        else {
            return false;
        };
        let entry = &mut self.list[i];
        entry.command != command && {
            entry.command = command;
            true
        }
    }

    /// `RemoveStartupCommand`: what it started is stopped as at meloet's end. True when the
    /// list changed.
    pub(super) fn remove(&mut self, id: u32, effects: &mut Vec<Effect>) -> bool {
        let Some(i) = self.index_of(id) else {
            return false;
        };
        let entry = self.list.remove(i);
        if entry.run > 0 {
            effects.push(Effect::StopStartupCommand { id });
        }
        true
    }

    /// `RunStartupCommand`.
    pub(super) fn run(&mut self, id: u32, effects: &mut Vec<Effect>) {
        let Some(i) = self.index_of(id) else {
            return;
        };
        if self.runnable(&self.list[i]) && self.list[i].state != StartupCommandState::Running {
            self.start(i, effects);
        }
    }

    pub(super) fn news(&mut self, news: StartupNews) {
        let (id, run, state) = match news {
            StartupNews::Failed { id, run, reason } => {
                (id, run, StartupCommandState::StartFailed { reason })
            }
            StartupNews::Ended { id, run, code } => (id, run, StartupCommandState::Ended { code }),
        };
        if let Some(entry) = self.list.iter_mut().find(|e| e.id == id && e.run == run) {
            entry.state = state;
        }
    }

    pub(super) fn settings(&self) -> Vec<StartupCommand> {
        self.list.iter().map(|e| e.command.clone()).collect()
    }

    pub(super) fn view(&self) -> Vec<StartupCommandView> {
        (self.list.iter())
            .map(|entry| StartupCommandView {
                id: entry.id,
                line: entry.command.line.clone(),
                wine: entry.command.wine,
                wait_s: entry.command.wait_s,
                state: match &entry.state {
                    StartupCommandState::Running => StartupCommandState::Running,
                    _ if !self.runnable(entry) => StartupCommandState::Unsupported,
                    state => state.clone(),
                },
            })
            .collect()
    }

    pub(super) fn wait_until_us(&self) -> Option<u64> {
        self.wait_until_us
    }

    /// At the end of every input: once the wait is over, what waited goes on, but a load
    /// whose plugin no longer waits for it (`still_loading` says no); while it lasts, the
    /// scans and the plugin loads of `effects` wait.
    pub(super) fn follow(
        &mut self,
        now_us: u64,
        effects: &mut Vec<Effect>,
        still_loading: impl Fn(u64) -> bool,
    ) {
        match self.wait_until_us {
            Some(until) if now_us >= until => {
                self.wait_until_us = None;
                effects.extend(self.held.drain(..).filter(|effect| match effect {
                    Effect::LoadPlugin { ticket, .. } => still_loading(*ticket),
                    _ => true,
                }));
            }
            Some(_) => {
                let (held, rest) = std::mem::take(effects).into_iter().partition(|effect| {
                    matches!(effect, Effect::ScanPlugins(_) | Effect::LoadPlugin { .. })
                });
                *effects = rest;
                self.held.extend::<Vec<Effect>>(held);
            }
            None => {}
        }
    }
}
