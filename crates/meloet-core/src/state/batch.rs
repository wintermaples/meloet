//! A batch of steps that become one step or are taken back (`crate::play::batch`), and the
//! inputs that wait while one is open (docs/architecture.md 24-16 A). The AI link opens and
//! closes them (`AiAsk::Begin`, `Commit`, `Rollback`, `Propose`; `state/ai.rs`).
//!
//! The same queue holds what comes while a 「フリーズ」 or a 「トラックを複製」 waits for the
//! states of the track's plugins (`Play::copy_waits`): its step is made when they have
//! answered, and what a person or the AI link did after asking for it comes after it in the
//! history. No batch begins during such a wait, and none begins under an open batch: what
//! would begin either waits.

use std::collections::VecDeque;

use meloet_midi::Button;
use meloet_protocol::{Command, TransportCommand};

use super::{Effect, Input, Model, PluginSaid, StateAsk};
use crate::ai::AiAsk;
use crate::exporting::ExportNews;
use crate::play::batch::BatchMark;

/// A batch with no ask for this long was left open by an asker that is gone: meloet closes
/// it and takes it back. The asks of a batch follow each other within milliseconds.
const BATCH_IDLE_US: u64 = 2_000_000;

/// How many inputs wait for an open batch at most: one more, and the batch is closed and
/// taken back rather than an input let go.
const HELD: usize = 256;

/// The open batch (`AiAsk::Begin`).
#[derive(Debug)]
pub(super) struct Batch {
    pub(super) id: u64,
    pub(super) mark: BatchMark,
    /// `Play::song_place` after the batch's last ask: any other place, and someone else has
    /// changed the song or its history.
    pub(super) place: (u32, u64),
    /// When its last ask came, on the clock of [`Model::set_now`].
    pub(super) asked_us: u64,
}

/// The jobs of 「大きさをそろえる」 (`state/level.rs`), whose measurement ends in a step.
const LEVEL_JOB_IDS: std::ops::Range<u64> = super::level::LEVEL_JOBS..super::bounce::BOUNCE_JOBS;

/// What an input does while a batch is open, or while a step (a freeze, a duplicate) waits
/// for the states of plugins.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Hold {
    /// It neither changes the song or its history nor depends on one that waits.
    Pass,
    /// It may change the song or its history: it waits for the batch to be closed, and for
    /// the step that waits for states.
    Wait,
    /// It waits for a batch only. A wait for states lets it through: it is the answer that
    /// wait is for, a step of what was done in a plugin before, or the transport's stop,
    /// which never waits for a plugin.
    Batch,
    /// It waits for states only. Under a batch its handler passes it over, or it is an
    /// ask of the batch's own.
    States,
    /// meloet is asked to end: the batch is taken back and the wait for states is over,
    /// then it is served after what waits.
    End,
}

/// Every input is named: one added later does not build until it is said here whether its
/// handler, or what follows every input after it, can make a step.
fn hold_of(input: &Input) -> Hold {
    match input {
        // Play and stop: no step of their own.
        Input::Command(Command::Transport(TransportCommand::PlayStop))
        | Input::KeyboardButton(Button::Play | Button::Stop) => Hold::Batch,
        Input::Command(_)
        | Input::KeyboardButton(_)
        | Input::KeyboardFader { .. }
        | Input::KeyboardKnob { .. }
        | Input::KnobLearned { .. }
        | Input::OpenGiven(_)
        | Input::Audio(_)
        | Input::MidiRead { .. }
        | Input::LevelListened { .. }
        | Input::PieceLoaded(..)
        | Input::OnsetsListened { .. } => Hold::Wait,
        // Each setting of the file goes as the intent that changes it by hand would.
        Input::SettingsFileRead(_) => Hold::Wait,
        Input::PluginSaid { said, .. } => match answers_only(said) {
            true => Hold::Pass,
            false => Hold::Batch,
        },
        // What the leveling waits for. How far its job is comes many times and passes.
        Input::Export(ExportNews::Measured { job, .. }) => match LEVEL_JOB_IDS.contains(job) {
            true => Hold::Wait,
            false => Hold::Pass,
        },
        Input::CloseRequested | Input::PcEnding => Hold::End,
        // A recording, and a save, an open or a question about the song, never meet an
        // open batch: none begins over them, and what starts them waits.
        Input::Record(_)
        | Input::VocalsStarted { .. }
        | Input::VocalsNotStarted
        | Input::VocalsWritten(_)
        | Input::VocalFaults { .. }
        | Input::VocalsCannotGoOn { .. }
        | Input::SongFilePicked(_)
        | Input::FolderPicked(_)
        | Input::SaveAsPicked(_)
        | Input::SavePlaceLooked(_)
        | Input::SongSaved { .. }
        | Input::SongNotSaved
        | Input::SongRead { .. }
        | Input::SongUnreadable { .. }
        | Input::RecoveryFound(_) => Hold::Pass,
        // Their steps wait in their handlers.
        Input::Tick | Input::Export(_) => Hold::Pass,
        // A key of the step input writes a note, or is passed over under a batch.
        Input::StepKey { .. } => Hold::States,
        Input::Ai(ask) => match reads_only(ask) {
            true => Hold::Pass,
            false => Hold::States,
        },
        // They ask for a file or keep one; the step is made by an input that waits.
        Input::FilesOver(_)
        | Input::FilesLeft
        | Input::FilesDropped(_)
        | Input::FilesAt { .. }
        | Input::AudioPicked(_)
        | Input::MidiPicked(_)
        | Input::MaterialTrial(_) => Hold::Pass,
        Input::KeyboardAdded(_)
        | Input::KeyboardRemoved { .. }
        | Input::KeyboardPlayed { .. }
        | Input::KeyboardTrouble(_)
        | Input::Devices(_)
        | Input::AudioOpened { .. }
        | Input::AudioOpenFailed { .. }
        | Input::AudioFrames(_)
        | Input::LatencySample { .. }
        | Input::SoundHeard
        | Input::ScreenSpace { .. }
        | Input::SongOpened
        | Input::AudioLost
        | Input::AudioXruns { .. }
        | Input::AudioRetry
        | Input::AudioSystemLost
        | Input::MidiStopped
        | Input::MidiBack
        | Input::Played { .. }
        | Input::KeyWhileLoading
        | Input::SoundLoaded(_)
        | Input::SoundUnreadable(_)
        | Input::PluginsStart { .. }
        | Input::StartupBegin
        | Input::Startup(_)
        | Input::PluginScan(_)
        | Input::PluginPlacePicked(_)
        | Input::PluginLoaded { .. }
        | Input::PluginUnreadable { .. }
        | Input::PluginStopped { .. }
        | Input::PluginsLost
        | Input::Sf2Loaded(_)
        | Input::Sf2Unreadable(_)
        | Input::Sf2Picked(_)
        | Input::Sf2Added(_)
        | Input::Sf2NotAdded { .. }
        | Input::InputOpened { .. }
        | Input::InputOpenFailed { .. }
        | Input::InputLost
        | Input::DiskTooSlow
        | Input::SavingAudio { .. }
        | Input::AudioDelays(_)
        | Input::MicClipped
        | Input::TooLoud { .. }
        | Input::LatencyAnswer { .. }
        | Input::AiPort(_)
        | Input::Held(_)
        | Input::AudioMaking(_)
        | Input::VoiceListened { .. }
        | Input::Pack(_)
        | Input::ScreenUp
        | Input::NewVersion(_)
        | Input::ReferencePicked(_)
        | Input::Reference(_)
        | Input::SongLoudness(_)
        | Input::SettingsExportPicked(_)
        | Input::SettingsExportWritten(_)
        | Input::SettingsImportPicked(_)
        | Input::BounceBusy { .. }
        | Input::CompareLoudness { .. }
        | Input::MaterialFolderPicked(_)
        | Input::MaterialsScan(_)
        | Input::PieceUnreadable(_)
        | Input::SfzPicked(_)
        | Input::SfzAdded(_)
        | Input::SfzNotAdded { .. }
        | Input::SfzUnplayable { .. }
        | Input::EarCopy(_)
        | Input::MidiOutputs(_) => Hold::Pass,
    }
}

/// The asks of the AI link that change neither the song nor its history and open or close
/// no batch. Every ask is named: one added later does not build until it is said here.
fn reads_only(ask: &AiAsk) -> bool {
    match ask {
        AiAsk::Proposals
        | AiAsk::KeyNames { .. }
        | AiAsk::ParamsSet { .. }
        | AiAsk::ParamTexts { .. }
        | AiAsk::PluginParams { .. }
        | AiAsk::PluginState { .. }
        | AiAsk::StatePut { .. }
        | AiAsk::Preset { .. }
        | AiAsk::Pointed
        | AiAsk::Voice { .. } => true,
        AiAsk::AddTrack { .. }
        | AiAsk::Undo
        | AiAsk::Begin { .. }
        | AiAsk::InBatch { .. }
        | AiAsk::Commit { .. }
        | AiAsk::Rollback { .. }
        | AiAsk::Propose { .. }
        | AiAsk::Screen(_)
        | AiAsk::ScreenWhen { .. }
        | AiAsk::SetInstrument { .. }
        | AiAsk::PutEffect { .. }
        | AiAsk::SetPluginParam { .. }
        | AiAsk::SetPluginParams { .. }
        | AiAsk::SetEffectParams { .. }
        | AiAsk::SetPluginState { .. }
        | AiAsk::Save
        | AiAsk::SaveAs { .. }
        | AiAsk::Open { .. }
        | AiAsk::NewSong
        | AiAsk::SaveMuteSet { .. }
        | AiAsk::RecallMuteSet { .. }
        | AiAsk::DeleteMuteSet { .. }
        | AiAsk::RenameMuteSet { .. }
        | AiAsk::ImportAudio { .. }
        | AiAsk::SetPluginOutput { .. }
        | AiAsk::Rule(_) => false,
    }
}

/// What a plugin says that makes no step and stands in no order with what does: answers to
/// asks, and values to show. The rest (its window, a parameter moved by hand, its state)
/// can end in a step.
fn answers_only(said: &PluginSaid) -> bool {
    matches!(
        said,
        PluginSaid::Editor(_)
            | PluginSaid::Outputs(_)
            | PluginSaid::Param(_)
            | PluginSaid::ParamsChanged
            | PluginSaid::Params { .. }
            | PluginSaid::KeyNames(_)
            | PluginSaid::FilesDraggedOut(_)
            | PluginSaid::Texts { .. }
            | PluginSaid::State {
                ask: StateAsk::Read,
                ..
            }
    )
}

#[derive(Debug, Default)]
pub(super) struct BatchSide {
    pub(super) open: Option<Batch>,
    /// The inputs that wait, in the order they came.
    held: VecDeque<Input>,
    /// How many inputs ever waited, and how many of them were taken to be served.
    held_in: u64,
    held_out: u64,
    /// The last batch meloet closed by itself and took back.
    pub(super) taken_back: Option<u64>,
}

impl Model {
    pub(super) fn batch_open(&self) -> bool {
        self.batch.open.is_some()
    }

    /// When the open batch counts as left open.
    pub(super) fn batch_due_us(&self) -> Option<u64> {
        (self.batch.open.as_ref()).map(|b| b.asked_us.saturating_add(BATCH_IDLE_US))
    }

    /// meloet closes the open batch by itself: what it did is taken back, where it can be.
    fn end_batch(&mut self, effects: &mut Vec<Effect>) {
        if let Some(left) = self.batch.open.take()
            && self.play.rewind_batch(left.mark, left.place, effects)
        {
            self.batch.taken_back = Some(left.id);
        }
    }

    /// When the plugins a step waits for count as ones that cannot say their states.
    pub(super) fn states_due_us(&self) -> Option<u64> {
        self.play.copy_due_us()
    }

    /// The step that waits for the states of plugins is made now, with what they have said.
    fn end_states_wait(&mut self, effects: &mut Vec<Effect>) {
        if let Some(notice) = self.play.end_copy_wait(effects) {
            self.notice = Some(notice);
        }
    }

    /// Before every input: `input` when it is to be handled now. While a batch is open,
    /// what may change the song or its history waits instead, so that the batch can still
    /// become one step or be taken back; it is served in the order it came once the batch
    /// is closed ([`Model::take_held`]). A batch left open, one that more waits for than
    /// can, and one open when meloet is asked to end are closed and taken back here.
    ///
    /// While a step waits for the states of plugins, what may change the song or its
    /// history waits the same way, to come after that step. A wait the plugins did not
    /// answer in time, one that more waits for than can, and one under way when meloet is
    /// asked to end are over here: the step is made with what was said.
    pub(super) fn hold_for_batch(
        &mut self,
        input: Input,
        effects: &mut Vec<Effect>,
    ) -> Option<Input> {
        if self.batch_due_us().is_some_and(|at| at <= self.now_us) {
            self.end_batch(effects);
        }
        if self.states_due_us().is_some_and(|at| at <= self.now_us) {
            self.end_states_wait(effects);
        }
        let hold = hold_of(&input);
        let (batch, states) = (self.batch.open.is_some(), self.play.copy_waits());
        debug_assert!(!(batch && states), "a batch and a wait for states at once");
        // What waits already goes first.
        let behind = !self.batch.held.is_empty();
        let waits = match hold {
            Hold::Pass => false,
            Hold::Wait | Hold::End => batch || states || behind,
            Hold::Batch => batch || (behind && !states),
            Hold::States => !batch && (states || behind),
        };
        if !waits {
            return Some(input);
        }
        if hold == Hold::End || self.batch.held.len() >= HELD {
            self.end_batch(effects);
            self.end_states_wait(effects);
        }
        self.batch.held.push_back(input);
        self.batch.held_in += 1;
        None
    }

    /// Whether the song and its history are where the open batch left them. An input that
    /// passed the batch and still made a step leaves them elsewhere.
    #[cfg(test)]
    pub(super) fn batch_in_place(&self) -> bool {
        (self.batch.open.as_ref()).is_none_or(|b| b.place == self.play.song_place())
    }

    /// The next input that waited, once no batch is open and no step waits for the states
    /// of plugins, as an [`Input::Held`] to handle now.
    pub fn take_held(&mut self) -> Option<Input> {
        if self.batch.open.is_some() || self.play.copy_waits() {
            return None;
        }
        let held = self.batch.held.pop_front()?;
        self.batch.held_out += 1;
        Some(Input::Held(Box::new(held)))
    }

    /// How many inputs ever waited, and how many of them were taken to be served: the input
    /// that made the first number `n` is served once the second is `n`.
    pub fn held_counts(&self) -> (u64, u64) {
        (self.batch.held_in, self.batch.held_out)
    }
}

#[cfg(test)]
mod tests;
