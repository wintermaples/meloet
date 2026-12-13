//! The pure rules: an input comes in, the state changes, and a list of things to do comes back.
//! Nothing here touches a device, a file or a thread.

mod ai;
mod ai_point;
mod aihelp;
mod audio;
mod batch;
mod bounce;
mod buttons;
mod clash;
mod commands;
mod earcopy;
mod export;
mod freeze;
mod level;
mod macros;
mod materials;
mod midi_import;
mod mix_match;
mod outside;
mod pack;
mod plugins;
mod recovery;
mod reference;
mod settings_file;
mod sfz;
mod songs;
mod startup;
mod ties;
mod typed;
mod unadd;
mod updates;
mod view;
mod vocal;

#[cfg(test)]
pub(crate) use bounce::BOUNCE_JOBS;
pub use bounce::BounceAsk;
pub(crate) use bounce::{is_alone_job, is_bake_job};
#[cfg(test)]
pub(crate) use level::LEVEL_JOBS;
pub use materials::MaterialTrialNews;
pub use midi_import::MidiGoes;

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use meloet_devices::{DevicesPicture, Endpoint, sort_for_choice};
use meloet_midi::Keyboard;
use meloet_model::mixer::Missing;
use meloet_model::{
    AudioSource, BuiltinInstrument, GmFamily, InstrumentRef, Note, PluginPlace, Song, StripId,
    TrackKind, VocalInput,
};
use meloet_plugin::ScanCache;
use meloet_plugin::wire::{KeyName, OutputSet, ParamInfo, ParamNow, TextValue};
use meloet_protocol::{
    AppState, Availability, Band, ChooserView, ChosenState, Command, EffectRef, FileDropView,
    Friendly, Hint, HistoryRow, InstrumentKind, KeyboardView, LibraryView, LinkKind, LiveNotes,
    LiveNotesSnapshot, LowerBandView, MeterSize, MissingRef, MissingView, ParamTable, ParamValues,
    PluginRole, PluginWindowKind, QuantizeSettings, RecordFormat, RecoveryCause, ScanView,
    SettingsDialogView, ShelfMode, ShelfView, SongFile, SongView, SoundRef, StandIn, StatusMessage,
    Theme, TrackKindView, TrackView, Unusable, UpdatesView, VelocityFixed,
};
use meloet_soundfiles::sf2store::{self, Sf2Info, Sf2Key};

use crate::added;
use crate::audiofiles;
use crate::audiofiles::keeper::AudioNews;
use crate::catalog::Catalog;
use crate::instruments;

use crate::feed::EngineOp;
use crate::layout::{self, Bands, BottomBand, FoldWhy, SidePanel, WindowSize};
use crate::play::{
    ClipGains, Cut, Heard, HeardRun, HeldNow, OpenInput, Play, Played, PlugState, RecordReport,
    VocalFileAsk, keys,
};
use crate::plugins::{ScanJob, ScanNews};
use crate::settings::{SCALES, Settings, SoundSettings};
use crate::vocalrec::{RecNote, Written};
use plugins::Plugins;
use view::endpoint_view;

pub use pack::{PackAsk, PackStart};
pub use recovery::{QUIET_US, RecoveryStart};
pub(crate) use recovery::{cause_file, cause_view};

/// The buffer size meloet asks for. What really runs is `AudioView::actual_frames`.
pub const REQUESTED_FRAMES: u32 = crate::settings::DEFAULT_BUFFER;
/// What 「バッファ ▾」 and 「サンプルレート ▾」 of the advanced sound settings list.
pub use crate::settings::{BUFFER_CHOICES, SAMPLE_RATE_CHOICES};
pub use vocal::Delays;
pub const AUDIO_SYSTEM: &str = meloet_devices::SOUND_SYSTEM;
/// The user guide 「使い方をひらく」 opens, in Japanese and in English. The only place they are
/// written.
pub const USER_GUIDE_URL: &str =
    "https://github.com/wintermaples/meloet/blob/main/docs/user/README.ja.md";
pub const USER_GUIDE_URL_EN: &str =
    "https://github.com/wintermaples/meloet/blob/main/docs/user/README.en.md";
/// Key to sound is about this many buffers (docs/architecture.md 4).
const LATENCY_BUFFERS: f32 = 2.5;
/// Measured key-to-sound times that make up the shown average.
const LATENCY_SAMPLES: usize = 16;
const START_VIEWPORT: (f32, f32) = (1280.0, 800.0);
/// How many times a stream that ended on its own is opened again before meloet waits for the
/// outputs to change or for the user.
const AUDIO_RETRIES: u32 = 4;

/// The wait before try number `attempt` (1, 2, …) to connect again: 0.5 s, 1 s, 2 s, 4 s, then
/// every 5 s. Used for the stream, PipeWire and the keyboard input alike.
pub fn retry_delay(attempt: u32) -> Duration {
    let ms = 500u64.saturating_mul(1 << attempt.saturating_sub(1).min(4));
    Duration::from_millis(ms.min(5_000))
}

#[derive(Debug, Clone, PartialEq)]
pub enum Input {
    Command(Command),
    KeyboardAdded(Keyboard),
    KeyboardRemoved {
        id: String,
    },
    /// A key went down on a keyboard other than the one played before.
    KeyboardPlayed {
        id: String,
    },
    /// Why a keyboard that is plugged in may not be heard: all the reasons the keyboard input
    /// sees now (only on Windows).
    KeyboardTrouble(Vec<meloet_midi::Trouble>),
    /// A button pressed on a keyboard's button port.
    KeyboardButton(meloet_midi::Button),
    /// A keyboard's fader (CC 7) moved to `value`, 0..=127.
    KeyboardFader {
        value: u8,
    },
    /// A tied keyboard knob was turned to `value`, 0..=127: its newest value.
    KeyboardKnob {
        channel: u8,
        cc: u8,
        value: u8,
    },
    /// The first knob turned while `KeysCommand::LearnKnob` waited.
    KnobLearned {
        channel: u8,
        cc: u8,
    },
    Devices(DevicesPicture),
    /// The answer to [`Effect::OpenOutput`].
    AudioOpened {
        node_name: String,
        sample_rate: u32,
    },
    /// The other answer to [`Effect::OpenOutput`].
    AudioOpenFailed {
        node_name: String,
    },
    /// Frames per block of the open stream; `None` until its first block.
    AudioFrames(Option<u32>),
    /// One measured key-to-DAC time of the open stream.
    LatencySample {
        ms: f32,
    },
    /// Played sound went over -60 dBFS.
    SoundHeard,
    /// From the shell: what the screen the window is on can give to the inside of the window,
    /// in logical px (the work area minus the window frame).
    ScreenSpace {
        width: f32,
        height: f32,
    },
    /// A song was opened. The new song at start counts too; [`Model::new`] does it itself.
    SongOpened,
    /// The open stream ended on its own (the output went away, PipeWire broke the connection).
    AudioLost,
    /// Xruns the open stream had since it was opened.
    AudioXruns {
        count: u64,
    },
    /// The time from [`Effect::RetryAudio`] has passed.
    AudioRetry,
    /// The connection to PipeWire broke. The next [`Input::Devices`] means it is back.
    AudioSystemLost,
    /// The keyboard input stopped by itself. Every held key and pedal counts as released.
    MidiStopped,
    /// The keyboard input runs (again); every keyboard there has been reported since.
    MidiBack,
    /// What the engine says about a recording.
    Record(RecordReport),
    /// What the engine says was played outside a recording, in order, and what is held on
    /// the keyboards after it.
    Played {
        items: Vec<Played>,
        held: HeldNow,
    },
    /// A key went down while [`Model::wants_loading_key`].
    KeyWhileLoading,
    /// Nothing but the time and the heard position given with [`Model::set_now`].
    Tick,
    /// From the shell: the window's close button, or anything else that asks to end.
    CloseRequested,
    /// The answer to [`Effect::PickSongFile`]; `None` when it was put away.
    SongFilePicked(Option<PathBuf>),
    /// The answer to [`Effect::PickFolder`]; `None` when it was put away.
    FolderPicked(Option<PathBuf>),
    /// The answer to [`Effect::PickSaveAs`]: the folder and name typed, as one path. `None`
    /// when it was put away.
    SaveAsPicked(Option<PathBuf>),
    /// The answer to [`Effect::LookAtSavePlace`]. `None`: the path names no place for a song.
    SavePlaceLooked(Option<SavePlace>),
    /// An answer to [`Effect::SaveSong`]: the song as it is now is in `path`, named `name`.
    SongSaved {
        path: PathBuf,
        name: String,
    },
    /// The other answer to [`Effect::SaveSong`].
    SongNotSaved,
    /// An answer to [`Effect::ReadSong`]. `path` is the song's file, also when the song came
    /// from the copy kept beside it.
    SongRead {
        path: PathBuf,
        song: Box<Song>,
        from_previous: bool,
    },
    /// The other answer to [`Effect::ReadSong`]. `previous`: the copy kept beside it reads.
    /// `newer`: the file is a song of that version, written by a newer meloet.
    SongUnreadable {
        path: PathBuf,
        previous: bool,
        newer: Option<u32>,
    },
    /// At the start: the recovery folder had a file.
    RecoveryFound(Box<RecoveryStart>),
    /// The PC is ending (a signal, logind). Answered with [`Effect::WriteRecovery`] with
    /// `ending`, or [`Effect::EndingReady`] when there is nothing to write.
    PcEnding,
    /// An answer to [`Effect::LoadSound`]: the samples of the instrument are in memory.
    SoundLoaded(BuiltinInstrument),
    /// The other answer to [`Effect::LoadSound`]: they do not read.
    SoundUnreadable(BuiltinInstrument),
    /// There is a scanner. `cache`: what the scan file held. `first`: there was no scan file,
    /// so the scan that starts now shows its count.
    PluginsStart {
        cache: Box<ScanCache>,
        first: bool,
    },
    /// What the scanner says about a scan asked for with [`Effect::ScanPlugins`].
    PluginScan(ScanNews),
    /// meloet starts: before anything else, the startup commands start.
    StartupBegin,
    /// What became of a start asked for with [`Effect::StartStartupCommand`].
    Startup(crate::startup::StartupNews),
    /// The answer to [`Effect::PickPluginPlace`]; `None` when the window was put away.
    PluginPlacePicked(Option<PathBuf>),
    /// An answer to [`Effect::LoadPlugin`] and to [`Effect::ReloadPlugin`]: the plugin is
    /// ready to be put into the engine (`EngineOp::Plug`).
    PluginLoaded {
        ticket: u64,
    },
    /// The other answer to them: it did not load.
    PluginUnreadable {
        ticket: u64,
    },
    /// The process of the plugin loaded under `ticket` answers no more. A recording goes on.
    PluginStopped {
        ticket: u64,
    },
    /// The engine was made anew, without the plugins the old one held.
    PluginsLost,
    /// From the plugins' thread: something the plugin loaded under `ticket` did by itself,
    /// or its answer to an [`Effect::AskPlugin`].
    PluginSaid {
        ticket: u64,
        said: PluginSaid,
    },
    /// An answer to [`Effect::LoadSf2`]: the samples of the preset are in memory.
    Sf2Loaded(Sf2Key),
    /// The other answer to [`Effect::LoadSf2`]: they do not read.
    Sf2Unreadable(Sf2Key),
    /// The answer to [`Effect::PickSf2`]; `None` when the window was put away.
    Sf2Picked(Option<PathBuf>),
    /// An answer to [`Effect::AddSf2`]: the file is in meloet's folder, and this is what it
    /// holds.
    Sf2Added(Box<Sf2Info>),
    /// The other answer to [`Effect::AddSf2`]: the file of this name does not read.
    Sf2NotAdded {
        file: String,
    },
    /// From the shell: files are held over the window.
    FilesOver(Vec<PathBuf>),
    /// From the shell: they were taken out of the window again, or the drag was given up.
    FilesLeft,
    /// From the shell: they were let go of over the window.
    FilesDropped(Vec<PathBuf>),
    /// From the shell: where the pointer is while files are held over the window, in px of
    /// the page. Comes after `FilesOver`, with every move, and before `FilesDropped`.
    FilesAt {
        x: i32,
        y: i32,
    },
    /// An answer to [`Effect::OpenInput`]: the input runs, with this many channels, at the
    /// output's rate.
    InputOpened {
        node_name: String,
        channels: u16,
        sample_rate: u32,
    },
    /// The other answer to [`Effect::OpenInput`].
    InputOpenFailed {
        node_name: String,
    },
    /// The open input ended on its own (the microphone was pulled out).
    InputLost,
    /// Frames of vocal clips were not read from the disk in time, and were silence.
    DiskTooSlow,
    /// How far a save that puts audio files into the song's folder is: `done` of `total`
    /// files, `done_bytes` of `total_bytes`. At most 4 times a second, while it goes on.
    SavingAudio {
        done: u32,
        total: u32,
        done_bytes: u64,
        total_bytes: u64,
    },
    /// What the PC says of its delays now; `None` while the input is not open.
    AudioDelays(Option<Delays>),
    /// The input of a metered vocal track reached 0 dB.
    MicClipped,
    /// From the telemetry thread, once a play at most: the song is too loud
    /// ([`crate::tooloud`]). `by_db`: the limiter's mean reduction, or the largest overshoot
    /// of 0 dBFS without one.
    TooLoud {
        by_db: f32,
        limiter: bool,
    },
    /// An answer to [`Effect::StartVocalRecording`]: the files are there, under these names
    /// (in the order asked; another name where one was taken).
    VocalsStarted {
        names: Vec<String>,
    },
    /// The other answer to [`Effect::StartVocalRecording`]: no file could be made.
    VocalsNotStarted,
    /// The answer to [`Effect::StopVocalRecording`]: what the disk writer wrote.
    VocalsWritten(Box<Written>),
    /// While vocals are recorded: how many times the input skipped, and how many blocks
    /// the ring to the disk had no room for, so far.
    VocalFaults {
        gaps: u32,
        dropped: u32,
    },
    /// The files reached the size a wav file can have, or the disk refused: the recording
    /// is to stop.
    VocalsCannotGoOn {
        reason: meloet_protocol::DiskStop,
    },
    /// The answer to [`Effect::LatencyClick`]: what the round trip of the click took more
    /// than the PC says, in microseconds; `None`: it did not come back.
    LatencyAnswer {
        x_us: Option<f64>,
    },
    /// The answer to [`Effect::PickAudio`]; empty when the window was put away.
    AudioPicked(Vec<PathBuf>),
    /// From the AI socket's thread: what the port is doing now.
    AiPort(meloet_protocol::AiPort),
    /// From the AI link: a write. The answer is kept for [`Model::take_ai_answer`].
    Ai(crate::ai::AiAsk),
    /// An input that waited for a batch of the AI link, to be handled now
    /// ([`Model::take_held`]).
    Held(Box<Input>),
    /// From the thread that reads audio files in: the answers to [`Effect::BringAudio`],
    /// [`Effect::WatchAudio`] and [`Effect::FindAudio`].
    Audio(AudioNews),
    /// From the thread that makes the audio of stretched and pitched clips: every clip
    /// whose audio is being made or waits to be, for 「音を作っています」.
    AudioMaking(Vec<crate::maker::MakerJob>),
    /// The answer to [`Effect::ListenVoice`].
    VoiceListened {
        key: crate::voice::VoiceKey,
        done: crate::voice::VoiceDone,
    },
    /// The answer to [`Effect::ListenOnsets`].
    OnsetsListened {
        key: crate::onsets::OnsetKey,
        done: crate::onsets::OnsetsDone,
    },
    /// From the export's worker and from the shell: the answers to [`Effect::Export`].
    Export(crate::exporting::ExportNews),
    /// The answer to [`Effect::Bounce`] when the AI link's export runs: the job did not start.
    BounceBusy {
        job: u64,
    },
    /// From the thread that fetches the sound pack: the answers to [`Effect::Pack`].
    Pack(meloet_soundfiles::fetch::PackNews),
    /// The page subscribed and is up.
    ScreenUp,
    /// The answer to [`Effect::CheckUpdates`]: a version newer than this meloet ("0.4.0").
    NewVersion(String),
    /// The PC handed over a song file to open (a double click, `meloet <file>`).
    OpenGiven(PathBuf),
    /// A key pressed (`down`) or let go on a keyboard or the PC keyboard while
    /// [`Model::step_input_on`], at the velocity it sounded with.
    StepKey {
        key: u8,
        velocity: u8,
        down: bool,
    },
    /// The answer to [`Effect::PickReference`]; `None` when the window was put away.
    ReferencePicked(Option<PathBuf>),
    /// From the thread that makes the reference ready: the answer to
    /// [`Effect::PrepareReference`].
    Reference(crate::reference::ReferenceNews),
    /// From the telemetry thread: the song's integrated loudness (LUFS) in the play going on,
    /// once enough of it was measured (`meloet_analysis::live::Readings::song_lufs`).
    SongLoudness(f32),
    /// The answer to [`Effect::PickSettingsExport`]; `None` when the window was put away.
    SettingsExportPicked(Option<PathBuf>),
    /// The answer to [`Effect::WriteSettingsFile`]: whether the file was written.
    SettingsExportWritten(bool),
    /// The answer to [`Effect::PickSettingsImport`]; `None` when the window was put away.
    SettingsImportPicked(Option<PathBuf>),
    /// The answer to [`Effect::ReadSettingsFile`]; `None`: the file does not read as a
    /// meloet settings file.
    SettingsFileRead(Option<Box<crate::settings_file::SettingsFile>>),
    /// The answer to [`Effect::PickMidi`]; `None` when the window was put away.
    MidiPicked(Option<PathBuf>),
    /// The answer to [`Effect::ReadMidi`]: the file's `name` (without its folder), and the
    /// file, `None` when it is no MIDI file meloet reads; `too_many` when that is because it
    /// holds more notes than a read takes (`meloet_smf::import::MAX_READ_NOTES`).
    /// `goes` and `serial`: as [`Effect::ReadMidi`] gave them.
    MidiRead {
        name: String,
        origin: u64,
        goes: MidiGoes,
        file: Option<Box<meloet_smf::smf::Smf>>,
        too_many: bool,
        serial: u32,
    },
    /// From the telemetry thread: the insert compared under `serial` makes the sound this many
    /// dB louder (`meloet_analysis::live::Readings::compare`).
    CompareLoudness {
        serial: u32,
        louder_db: f32,
    },
    /// The answer to [`Effect::PickMaterialFolder`]; `None` when the window was put away.
    MaterialFolderPicked(Option<PathBuf>),
    /// From the thread that looks through the folders ([`Effect::ScanMaterials`]).
    MaterialsScan(crate::materials::ScanNews),
    /// The answer to [`Effect::PrepareMaterial`].
    MaterialTrial(MaterialTrialNews),
    /// The answer to [`Effect::ListenLevel`].
    LevelListened {
        key: crate::level::LevelKey,
        done: crate::level::LevelDone,
    },
    /// The answer to [`Effect::LoadPiece`]: the piece is in memory, with what was found in it.
    PieceLoaded(
        crate::samplerstore::PieceKey,
        crate::samplerstore::PieceFacts,
    ),
    /// The other answer to [`Effect::LoadPiece`]: its file is not there or does not read.
    PieceUnreadable(crate::samplerstore::PieceKey),
    /// The answer to [`Effect::PickSfz`]; `None` when the window was put away.
    SfzPicked(Option<PathBuf>),
    /// An answer to [`Effect::AddSfz`]: the copy is in meloet's folder, and this is what it
    /// holds.
    SfzAdded(Box<meloet_soundfiles::sfzstore::SfzInfo>),
    /// The other answer to [`Effect::AddSfz`].
    SfzNotAdded {
        file: String,
        problem: meloet_protocol::SfzProblem,
    },
    /// The other answer to [`Effect::LoadSf2`] for an SFZ file: its samples did not read.
    SfzUnplayable {
        key: Sf2Key,
        problem: meloet_protocol::SfzProblem,
    },
    /// The answer to [`Effect::EarCopy`].
    EarCopy(crate::earcopy::EarNews),
    /// From the MIDI thread: the ports meloet can send to, all of them.
    MidiOutputs(Vec<meloet_midi::OutPort>),
}

/// What a loaded plugin tells: its window, its parameters, its state.
#[derive(Debug, Clone, PartialEq)]
pub enum PluginSaid {
    /// What window it has, as the plugin itself says once it is loaded. Comes before its
    /// [`Input::PluginLoaded`].
    Editor(PluginWindowKind),
    /// The output sets it has, as its plugin host says once it is loaded
    /// (docs/architecture.md 20-15). Comes before its [`Input::PluginLoaded`].
    Outputs(Vec<OutputSet>),
    /// The window asked for with [`PluginAsk::OpenWindow`] is on the screen.
    WindowOpened {
        width: u32,
        height: u32,
        larger_than_screen: bool,
    },
    /// It could not be made, or the plugin did not hear the ask.
    WindowFailed,
    WindowResized {
        width: u32,
        height: u32,
        larger_than_screen: bool,
    },
    /// The person closed the window with its own button, or the plugin did.
    WindowClosed,
    /// The keyboard came to the window: the person is in the plugin.
    WindowEntered,
    WindowLeft,
    /// A parameter has this value now: moved in the plugin's window, or the answer to
    /// [`PluginAsk::SetParam`].
    Param(ParamNow),
    /// Any of its parameters may have another value now.
    ParamsChanged,
    /// The answer to [`PluginAsk::Params`].
    Params {
        ask: u64,
        params: Vec<ParamInfo>,
    },
    /// The answer to [`PluginAsk::State`]. `None`: it could not say.
    State {
        ask: StateAsk,
        state: Option<Arc<[u8]>>,
    },
    /// The names it gives its keys, lowest key first, as it said when it was loaded and
    /// each time they changed since. `None`: it has no way to name them.
    KeyNames(Option<Vec<KeyName>>),
    /// The answer to [`PluginAsk::PutState`]: it took the state, and this is its state now
    /// (as it says it); or it refused the state, or its process is gone (it stopped while
    /// taking it, or before).
    StatePut(Result<Arc<[u8]>, crate::plugins::hosts::HostError>),
    /// The answer to [`PluginAsk::ReadText`]. `None`: the text does not read as a value.
    TextRead {
        param: u32,
        read: Option<TextValue>,
    },
    /// The answer to [`PluginAsk::Texts`]: one for each value, `None` where the plugin has
    /// no text.
    Texts {
        ask: u64,
        texts: Vec<Option<String>>,
    },
    /// The person took hold of a parameter in the plugin's window (`on`), or let go of it
    /// (VST3 `beginEdit` / `endEdit`, LV2 `ui:touch`, else 0.5 s after the last change).
    /// While held the plugin passes over the automation of it by itself. `t_us`: when the
    /// plugin said it, CLOCK_MONOTONIC in microseconds (docs/architecture.md 21-9, 21-10).
    ParamTouch {
        param: u32,
        on: bool,
        t_us: u64,
    },
    /// What a [`PluginSaid::Param`] moved in the window was, for writing it into a lane.
    /// Comes right after that `Param`. `heard`: what the listener heard when the plugin said
    /// it (its `t_us` on the engine's clock), as for a key (docs/architecture.md 21-9).
    ParamMoved {
        param: u32,
        value: f64,
        heard: Option<crate::play::Heard>,
    },
    /// How often the person took hold of a parameter or loaded a program while in the
    /// window (every `ParamTouch` with `on` counts). Comes right before its `WindowLeft`.
    WindowTouches {
        touches: u32,
    },
    /// It dragged these files out of its window, and the person let go of them where
    /// nothing took them, outside its plugin host: over meloet, it may be. Paths as the plugin
    /// host says them; they may be gone already (a plugin under Wine only).
    FilesDraggedOut(Vec<PathBuf>),
}

/// What is asked of a loaded plugin. Asks of one plugin are answered in the order they
/// were made.
#[derive(Debug, Clone, PartialEq)]
pub enum PluginAsk {
    /// Open its window, or bring it to the front. [`PluginSaid::WindowOpened`] or
    /// [`PluginSaid::WindowFailed`] follows a window that was not there. `next`: the plugin
    /// (by its ticket) whose window the same press brings to the front right after this one
    /// (`RaisePluginWindows`); its process is let take the front by this one's
    /// (docs/architecture.md 20-14).
    OpenWindow { title: String, next: Option<u64> },
    /// Nothing follows.
    CloseWindow,
    /// List its parameters. Answer with [`PluginSaid::Params`] and the same `ask`.
    Params { ask: u64 },
    /// `value` is 0..=1. Answer with [`PluginSaid::Param`]: the value as the plugin took it.
    SetParam { param: u32, value: f64 },
    /// Its whole state. Answer with [`PluginSaid::State`].
    State(StateAsk),
    /// Give it this whole state, then ask for its state. Answer with
    /// [`PluginSaid::StatePut`].
    PutState { state: Arc<[u8]> },
    /// What value the typed text stands for. Answer with [`PluginSaid::TextRead`].
    ReadText { param: u32, text: String },
    /// The texts it shows for these values of a parameter (each 0..=1), without setting
    /// anything. Answer with [`PluginSaid::Texts`] and the same `ask`.
    Texts {
        ask: u64,
        param: u32,
        values: Vec<f64>,
    },
    /// The parameters panel shows the plugin now (`on`), or no longer does. While it does,
    /// a [`PluginSaid::Param`] comes for what the lanes do to its parameters
    /// (docs/architecture.md 21-8).
    Watch { on: bool },
}

/// What a state is asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StateAsk {
    /// Before anything is changed in a plugin the song has "as it starts": what undo puts
    /// back.
    Base,
    /// For the AI link, which reads the state as it is now.
    Read,
    /// Around a state the AI link puts in: once just before the put, and again after it
    /// while the plugin may not have taken it in yet; the AI link's ticket of the put.
    Put(u64),
    /// As the person comes into the plugin's window; the number of the visit.
    Entered(u64),
    /// As the visit ends.
    Left(u64),
    /// After this parameter was set from the parameters panel, for the step. `puts`: how
    /// many states had been put back into the plugin by then; an answer that comes after
    /// another one was put back is of no use. `ai`: the set of the AI link this step is
    /// for, whose end it tells.
    Param {
        param: u32,
        puts: u32,
        ai: Option<u64>,
    },
    /// For the copy 「トラックを複製」 makes of its track; the number of the duplicate.
    Copy(u64),
    /// For the step of the shelf's 「決める」 that made the auditioned plugin a track's
    /// instrument, which is to hold its state. `at`: the song and the number of its `Doc`
    /// right after that step; `puts` as for `Param`.
    Confirm { at: (u32, u64), puts: u32 },
    /// For 「設定ごとお気に入りに…」; the number of the ask.
    Favorite(u64),
}

/// Where [`Effect::SaveSong`] writes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SaveTo {
    /// Over the song's file.
    File(PathBuf),
    /// A new song folder in this folder; `None`: in the songs folder.
    NewFolder(Option<PathBuf>),
    /// Over the song named `name` in `folder` (`<folder>/<name>/<name>.meloet`), another
    /// song's, into its folder (「上書きする」). A new song folder in `folder`, as
    /// [`SaveTo::NewFolder`] makes it, when that song is not there any more, or when its audio
    /// folder holds other audio under a name this song can play
    /// ([`AudioStore::clashes`](crate::audiofiles::AudioStore::clashes)).
    Over { folder: PathBuf, name: String },
}

/// What is at the place the PC's save window gave (`<folder>/<name>`, read as
/// `split_save_as` in `service.rs` reads it).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SavePlace {
    /// No song of that name: a new song folder is made there. `name` as typed.
    New { folder: PathBuf, name: String },
    /// Another song of that name (`<folder>/<name>/<name>.meloet`); `name` as the song's
    /// folder has it.
    Song { folder: PathBuf, name: String },
    /// The open song's own file.
    Own,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Effect {
    /// Open the stream on this node (closing the one that is open). Answer with
    /// [`Input::AudioOpened`] or [`Input::AudioOpenFailed`].
    OpenOutput {
        node_name: String,
    },
    CloseOutput,
    /// Play the test tone on the open stream.
    TestTone,
    /// The keyboards are gone: let go of what they held and forget the held keys. The song's
    /// notes keep sounding.
    AllNotesOff,
    SaveSettings(Box<Settings>),
    /// Keep the song files opened or saved lately (`crate::recent`) in the state folder.
    SaveRecentSongs(Vec<PathBuf>),
    /// Keep 「自分で残したもの」 of the effects (`crate::presets`) next to the settings.
    SavePresets(Box<crate::presets::UserPresets>),
    /// Keep the plugins kept with their settings (`crate::plugin_favorites`) next to the
    /// settings.
    SavePluginFavorites(Box<crate::plugin_favorites::PluginFavorites>),
    /// Answer with [`Input::AudioRetry`] after this long.
    RetryAudio {
        after: Duration,
    },
    /// Only while a stream is open; [`Input::AudioOpened`] sends everything again. The ops of
    /// the instruments, the play target and the mixer are for the engine at any time.
    Engine(EngineOp),
    LiveNotes(LiveNotes),
    /// Answer with [`Input::SongSaved`] or [`Input::SongNotSaved`].
    SaveSong {
        song: Box<Song>,
        to: SaveTo,
    },
    /// The PC's open window. Answer with [`Input::SongFilePicked`].
    PickSongFile,
    /// The PC's folder window. Answer with [`Input::FolderPicked`].
    PickFolder,
    /// The PC's save window. Answer with [`Input::SaveAsPicked`].
    PickSaveAs {
        /// The song's name; with `again`, the name as it was typed.
        name: String,
        /// Shown again, in this folder with `name` filled in as it is. `None`: where the song's
        /// new folder goes, with the name a save there gives the song.
        again: Option<PathBuf>,
        /// 「保存する」 of a song that has no file yet: with no window to show, the song is
        /// saved as one press of Save in it would save it.
        first: bool,
    },
    /// Look at the place the save window gave. Answer with [`Input::SavePlaceLooked`].
    LookAtSavePlace(PathBuf),
    /// Read the song at `path`, or with `previous` the copy kept beside it. Answer with
    /// [`Input::SongRead`] or [`Input::SongUnreadable`].
    ReadSong {
        path: PathBuf,
        previous: bool,
    },
    /// meloet may end now.
    Exit,
    /// Write the recovery file. `ending`: the PC is ending and waits for it.
    WriteRecovery {
        song: Box<Song>,
        path: Option<PathBuf>,
        cause: RecoveryCause,
        ending: bool,
    },
    /// Remove the recovery file and the kept one.
    RemoveRecovery,
    /// The recovery file becomes the kept file ("戻さない"): what it holds stays as it is,
    /// and the next write makes a new recovery file beside it.
    SetRecoveryAside,
    /// The recovery file and the kept file change places.
    SwapRecovery,
    /// Remove the kept file only ("消す").
    RemoveKeptRecovery,
    /// The PC is ending and there is nothing to write.
    EndingReady,
    /// Show the file in the PC's file manager.
    ShowFile(PathBuf),
    /// Open this address (`https://`) in the PC's browser.
    OpenUrl(String),
    /// Open this file with the PC's own app for it.
    OpenFile(PathBuf),
    /// Write the note on the use of AI beside what an export wrote
    /// ([`crate::aihelp::note_path`]), off the core thread. Nothing is answered.
    WriteAiNote {
        shown: PathBuf,
        several: bool,
        language: meloet_model::Language,
        text: String,
    },
    /// Look for a new version of meloet, off the core thread. Answer with
    /// [`Input::NewVersion`] when there is one.
    CheckUpdates,
    /// Read the samples of the instrument into memory, off the core thread. Answer with
    /// [`Input::SoundLoaded`] or [`Input::SoundUnreadable`].
    LoadSound(BuiltinInstrument),
    /// Let go of the samples of the instrument, read or still to be read. Instruments that
    /// sound with them keep them until they are gone themselves.
    DropSound(BuiltinInstrument),
    /// Run this scan off the core thread. Answer with [`Input::PluginScan`], ending with
    /// `ScanNews::Done`.
    ScanPlugins(Box<ScanJob>),
    /// Start the startup command `id` (`crate::startup::Startup::start`); `run` numbers this
    /// start. Answer with [`Input::Startup`] when it could not start or when it ended.
    StartStartupCommand {
        id: u32,
        run: u32,
        line: String,
        wine: bool,
    },
    /// Stop what the startup command `id` started, as at meloet's end.
    StopStartupCommand {
        id: u32,
    },
    /// Write the scan file, off the core thread.
    SavePluginScan(Box<ScanCache>),
    /// The PC's folder window for a place to look for plugins in. Answer with
    /// [`Input::PluginPlacePicked`].
    PickPluginPlace,
    /// Load the plugin of `key` from `bundle` into a process, off the core thread, with
    /// `state`, for a stream of `sample_rate`. Answer with [`Input::PluginLoaded`] or
    /// [`Input::PluginUnreadable`]. The loaded plugin waits for `EngineOp::Plug` or
    /// [`Effect::DropPlugin`].
    LoadPlugin {
        ticket: u64,
        key: Arc<str>,
        bundle: PathBuf,
        /// What the bundle was scanned in: what the plugin sounds in.
        host: meloet_plugin::HostKind,
        state: PlugState,
        sample_rate: u32,
        /// The settings of its output sets from its first block on.
        outputs: meloet_model::PluginOutputs,
        /// Where it goes: a track's (or the shelf's) instrument, or an insert slot's effect.
        role: meloet_plugin::PluginRole,
    },
    /// The plugin loaded under `ticket` is not put into the engine after all: let go of it.
    DropPlugin {
        ticket: u64,
    },
    /// Give the plugin loaded under `ticket` this state.
    SetPluginState {
        ticket: u64,
        state: Arc<[u8]>,
    },
    /// The settings of the output sets of the plugin loaded under `ticket` are these from
    /// now on (docs/architecture.md 20-15).
    SetPluginOutputs {
        ticket: u64,
        outputs: meloet_model::PluginOutputs,
    },
    /// Start a new process for the stopped plugin loaded under `ticket`, at `sample_rate`,
    /// with the state remembered for it. Answer as for [`Effect::LoadPlugin`], with the same
    /// ticket.
    ReloadPlugin {
        ticket: u64,
        sample_rate: u32,
    },
    /// Ask the plugin loaded under `ticket`, off the core thread. Answers come as
    /// [`Input::PluginSaid`].
    AskPlugin {
        ticket: u64,
        ask: PluginAsk,
    },
    /// Values of the table the parameters panel shows, for the messages Channel.
    ParamValues(ParamValues),
    /// Read the samples of the preset into memory, off the core thread. Answer with
    /// [`Input::Sf2Loaded`] or [`Input::Sf2Unreadable`].
    LoadSf2(Sf2Key),
    /// Let go of the samples of the preset, as [`Effect::DropSound`].
    DropSf2(Sf2Key),
    /// The PC's open window for an SF2 file. Answer with [`Input::Sf2Picked`].
    PickSf2,
    /// Where files with audio among them are held or were let go of
    /// (`Event::FileDrag`, `Event::FileDrop`), and MIDI files a plugin dragged out
    /// (`Event::PluginDrop`), for the messages Channel.
    FileEvent(meloet_protocol::Event),
    /// Read the SF2 file and copy it into meloet's folder, off the core thread. Answer with
    /// [`Input::Sf2Added`] or [`Input::Sf2NotAdded`].
    AddSf2(PathBuf),
    /// The SF2 file of this name is removed: list it no more and let go of its samples now
    /// (before any engine op after this effect), and delete meloet's copy off the core thread.
    RemoveSf2(String),
    /// Open the PC's input on this node, at the rate of the open output (closing the one
    /// that is open). `sink_monitor`: the node is a sink, and its monitor is the input.
    /// Answer with [`Input::InputOpened`] or [`Input::InputOpenFailed`].
    OpenInput {
        node_name: String,
        sink_monitor: bool,
    },
    CloseInput,
    /// Make the files of a recording in the work folder and start writing the input into
    /// them, before the engine is told to record. Answer with [`Input::VocalsStarted`] or
    /// [`Input::VocalsNotStarted`]. `x_us`: what the round trip takes more than the PC says.
    /// `taken`: the names of the song's audio table, which a new file must not get.
    StartVocalRecording {
        files: Vec<VocalFileAsk>,
        format: RecordFormat,
        x_us: i64,
        taken: Vec<String>,
    },
    /// Write what is still on its way and close the files. Answer with
    /// [`Input::VocalsWritten`].
    StopVocalRecording,
    /// Write the note about the recording going on (`work/rec.json`).
    WriteRecNote(Box<RecNote>),
    RemoveRecNote,
    /// Files of a recording that holds nothing to keep: take them out of the work folder.
    DropVocalFiles(Vec<String>),
    /// Start or stop keeping what the input hears, for the latency measurement.
    LatencyListen(bool),
    /// Play one click and listen for it. Answer with [`Input::LatencyAnswer`].
    LatencyClick,
    /// The PC's open window for audio files (`many`: more than one may be chosen). Answer
    /// with [`Input::AudioPicked`].
    PickAudio {
        many: bool,
    },
    /// Copy the files into the work place and find out what they are, off the core
    /// thread. `taken`: names a new file must not get. Answer with `AudioNews::Brought`.
    BringAudio {
        ticket: u64,
        paths: Vec<PathBuf>,
        taken: Vec<String>,
    },
    /// The audio table of the song with this serial, and the rate of the open stream: say
    /// which files are there (`AudioNews::States`), and make ready what is not.
    WatchAudio {
        serial: u32,
        sources: Vec<Arc<AudioSource>>,
        sample_rate: Option<u32>,
    },
    /// 「さがす…」: take the file at `path` for the missing `source`. Answer with
    /// `AudioNews::Found`.
    FindAudio {
        source: Arc<AudioSource>,
        path: PathBuf,
    },
    /// 「ノーマライズ」: the loudest sample of the frames each clip plays, off the core
    /// thread. Answer with `AudioNews::Measured`.
    MeasureAudio {
        ticket: u64,
        played: Vec<meloet_model::PlayedFrames>,
    },
    /// 「逆にする」: a file of the frames each clip plays, backwards, in the work place, under
    /// the name given (or one like it), off the core thread. `taken`: names a new file must
    /// not get. Answer with `AudioNews::Reversed`.
    ReverseAudio {
        ticket: u64,
        played: Vec<(meloet_model::PlayedFrames, String)>,
        taken: Vec<String>,
    },
    /// The song is let go of: empty the work place of audio (docs/architecture.md 22-4).
    ClearWorkAudio,
    /// For the export's worker and its window for a place. Answer with [`Input::Export`].
    Export(crate::exporting::ExportAsk),
    /// 「音のクリップにする」 and 「クリップをつなげる」 of vocal clips:
    /// render the job into a file of the work place, as the export renders and writes a
    /// file; its news come as [`Input::Export`].
    /// [`Input::BounceBusy`] when the AI link's export runs.
    Bounce(bounce::BounceAsk),
    /// Look for the pitch of a take's audio on a thread of its own, giving up
    /// the one asked for before. Answer with [`Input::VoiceListened`].
    ListenVoice(crate::voice::VoiceAsk),
    /// Look for the onsets of a take's audio on a thread of its own, giving up
    /// the ones asked for before. Answer with [`Input::OnsetsListened`].
    ListenOnsets(crate::onsets::OnsetAsk),
    /// 「音のクリップにする」, 「クリップをつなげる」: the thread that reads audio files in takes
    /// the file at `temp` (the work place) for the song under the name wanted, or one like it.
    /// `taken`: names a new file must not get. Answer with `AudioNews::Adopted`.
    TakeBounced {
        ticket: u64,
        temp: PathBuf,
        wanted: String,
        taken: Vec<String>,
    },
    /// For the thread that fetches the sound pack. Answers come as [`Input::Pack`].
    Pack(PackAsk),
    /// Open (`true`) or close the AI link's socket. Its thread answers with [`Input::AiPort`].
    AiLink(bool),
    /// 「モノで聞く」, for the engine that plays only (never an export's): only
    /// while a stream is open; [`Input::AudioOpened`] says it again.
    MonoListen(bool),
    /// The PC's open window for the reference: `AUDIO_EXTENSIONS`. Answer with
    /// [`Input::ReferencePicked`].
    PickReference,
    /// Make the file at `path` ready to be heard at `rate`, off the core thread; a later
    /// ticket gives up the one before. Answer with [`Input::Reference`].
    PrepareReference {
        ticket: u64,
        path: PathBuf,
        rate: u32,
    },
    /// The reference's audio for the read-ahead thread and the engine that plays (never an
    /// export's): its ring and its one clip; `None`: none. Only while a stream is open at
    /// its rate; [`Input::AudioOpened`] has it said again.
    ReferenceAudio(Option<crate::reference::Prepared>),
    /// The 「参考曲」 toggle and the reference's gain (linear), for the engine that plays.
    /// Only while a stream is open; said again after [`Input::AudioOpened`].
    ReferenceHeard {
        on: bool,
        gain: f32,
    },
    /// The PC's save window for a settings file. Answer with [`Input::SettingsExportPicked`].
    /// `again`: shown again in the folder of this path with its name filled in.
    PickSettingsExport {
        again: Option<PathBuf>,
    },
    /// The PC's open window for a settings file. Answer with [`Input::SettingsImportPicked`].
    PickSettingsImport,
    /// Write `text` to `path` as the settings are written (`settings_file::write`). Answer
    /// with [`Input::SettingsExportWritten`].
    WriteSettingsFile {
        path: PathBuf,
        text: String,
    },
    /// Read the settings file at `path` (`settings_file::read`). Answer with
    /// [`Input::SettingsFileRead`].
    ReadSettingsFile(PathBuf),
    /// The PC's open window for a MIDI file. Answer with [`Input::MidiPicked`].
    PickMidi,
    /// Read the MIDI file at `path` (`meloet_smf::import::read_path`), to go in at `origin`
    /// as `goes` says. Answer with [`Input::MidiRead`].
    /// `serial`: `Play::serial` of the song the file is read for.
    ReadMidi {
        path: PathBuf,
        origin: u64,
        goes: MidiGoes,
        serial: u32,
    },
    /// The PC's folder window for a folder of materials. Answer with
    /// [`Input::MaterialFolderPicked`].
    PickMaterialFolder,
    /// Look through `folders` for audio files, at most `room` in all, off the core thread; a
    /// later ticket gives up the one before. Answers come as [`Input::MaterialsScan`].
    ScanMaterials {
        ticket: u64,
        folders: Vec<PathBuf>,
        room: usize,
    },
    /// Make a trial ready, off the core thread; a later ticket gives up the one before.
    /// Answer with [`Input::MaterialTrial`].
    PrepareMaterial {
        ticket: u64,
        ask: crate::materials::TrialAsk,
    },
    /// The trial on the engine's sample seat, at the next beat while the song moves. For an
    /// open stream only.
    PlayMaterial(std::sync::Arc<meloet_sound::material::MaterialSound>),
    /// Find the sung words of a take's audio on a thread of its own (`level::listen`).
    /// Answer with [`Input::LevelListened`].
    ListenLevel(crate::level::LevelFileAsk),
    /// Read a piece of a file of the song's audio into memory, with its onsets, for the
    /// sounds made of it. Answer with [`Input::PieceLoaded`] or [`Input::PieceUnreadable`].
    LoadPiece(crate::samplerstore::PieceKey),
    /// Let go of the piece: no sound wants it any more.
    DropPiece(crate::samplerstore::PieceKey),
    /// Keep the templates (`crate::templates`) next to the settings.
    SaveTemplates(Box<crate::templates::Templates>),
    /// The PC's open window for an SFZ file. Answer with [`Input::SfzPicked`].
    PickSfz,
    /// Copy the SFZ file and its samples into meloet's folder, off the core thread. Answer
    /// with [`Input::SfzAdded`] or [`Input::SfzNotAdded`].
    AddSfz(PathBuf),
    /// Keep the macros (`crate::macros`) next to the settings.
    SaveMacros(Box<crate::macros::Macros>),
    ReplayGoing(meloet_protocol::ReplayGoing),
    /// Read a part of the song, find its notes and make it heard slower, off the core thread
    /// (`earcopy::make`); a later ticket gives up the one before, and `None` only gives it
    /// up. Answer with [`Input::EarCopy`].
    EarCopy {
        ticket: u64,
        ask: Option<crate::earcopy::EarAsk>,
    },
    /// The part made for the ear-copy desk on the engine's sample seat, again and again from
    /// its head. For an open stream only.
    PlayEarCopy(std::sync::Arc<meloet_sound::material::MaterialSound>),
    /// The sending side learns the ports there are now.
    MidiOutPorts(Vec<meloet_midi::OutPort>),
    /// The MIDI clock goes to this port (`OutPort::id`) from now on; `None`: nowhere.
    MidiClock(Option<String>),
}

pub struct Model {
    play: Play,
    /// A song was opened and nothing has been done since: the status line says what it is.
    new_song_unsaid: bool,
    /// The empty arrange hint was put away.
    empty_dismissed: bool,
    scale: u16,
    theme: Theme,
    /// 「鳴っている音を光らせる」: a meloet setting.
    note_glow: bool,
    viewport: (f32, f32),
    /// `None` until the shell tells.
    screen: Option<(f32, f32)>,
    bands: Bands,
    /// Something that just happened, for the status line. Gone at the next thing the user does.
    notice: Option<StatusMessage>,
    /// `StatusMessage::DiskTooSlow` was said since the song started to move.
    disk_slow_said: bool,
    /// `StatusMessage::TooLoud`, with the serial of the song it was found in:
    /// said until 「閉じる」, 「下げる」, the next play or another song. A notice and a
    /// recording come before it.
    too_loud: Option<(u32, StatusMessage)>,
    /// It was found in this play already: not again until the next.
    too_loud_found: bool,
    /// The song moved after the last input: a play that starts is told apart from one that
    /// goes on.
    was_moving: bool,
    /// `StatusMessage::SavingAudio`, while the save that said it goes on.
    saving_audio: Option<StatusMessage>,
    /// A key was played on the track with this instrument while it was being read: the
    /// status line says so until it is read or the keys play something else.
    loading_said: Option<InstrumentRef>,
    dialog: Option<SettingsDialogView>,
    highlighted: Option<String>,
    hint: Option<Hint>,
    /// The chooser decided an output; the next played sound shows the hint.
    hint_armed: bool,
    hint_dismissed: bool,
    /// Oldest first.
    keyboards: Vec<Keyboard>,
    /// The id of the keyboard played last, while it is plugged in.
    played: Option<String>,
    lost: Option<String>,
    /// 「キーで弾く」 is on: the PC keyboard, as a keyboard (`state/typed.rs`).
    typed: Option<Keyboard>,
    /// `None` until the first picture. Outputs are kept in chooser order.
    devices: Option<DevicesPicture>,
    chosen: Option<String>,
    chosen_name: Option<String>,
    /// The chosen output was ready at some point of this run: not ready is then `Missing`,
    /// before that `NotPlugged`.
    chosen_was_ready: bool,
    /// The output a test tone opened, while the chooser or the settings dialog is up.
    preview: Option<String>,
    /// The node the last `OpenOutput` asked for and no `CloseOutput` took back.
    wanted: Option<String>,
    /// A node that failed to open. Not tried again until the devices change or the user asks.
    failed: Option<String>,
    open: Option<OpenStream>,
    actual_frames: Option<u32>,
    latencies: VecDeque<f32>,
    xruns: u64,
    /// Opens in a row of the stream that ended on its own; 0 once a stream runs.
    audio_retries: u32,
    /// The stream ended on its own and every try to open it again failed. Until the outputs
    /// change or a stream runs, the status line says the output went away.
    audio_gave_up: bool,
    /// PipeWire cannot be reached.
    audio_system_down: bool,
    /// While the keyboard input starts again: the ids it has reported so far. `None` while the
    /// input runs.
    midi_restarting: Option<Vec<String>>,
    /// Why a keyboard that is plugged in may not be heard, as the keyboard input last said.
    keyboard_trouble: Vec<meloet_midi::Trouble>,
    /// A song was opened and the running buffer has not been looked at since.
    buffer_unsaid: bool,
    /// The fixed buffer size as last known; `None` when it was not fixed. Kept while the stream
    /// is reopened, so the same size on the next stream is not said again.
    buffer_fixed_seen: Option<u32>,
    files: songs::Files,
    recovery: recovery::Recovery,
    /// The time given with `set_now`, µs.
    now_us: u64,
    /// A meloet setting, not part of the song.
    velocity_fixed: VelocityFixed,
    fader: buttons::Fader,
    knobs: ties::Knobs,
    /// The starred instruments of the shelf. A meloet setting too.
    favorites: Vec<BuiltinInstrument>,
    plugins: Plugins,
    startup: startup::Startup,
    catalog: Catalog,
    /// `Plugins::rows_rev` when the catalog last took in what the scan knows.
    rows_seen: u64,
    /// The files held over the window.
    file_drop: Option<FileDropView>,
    /// Esc while files were held over the window: letting go of them adds nothing.
    drop_cancelled: bool,
    /// Where the pointer was last while files were held over the window.
    drop_at: (i32, i32),
    /// Counts the drops with audio files; `Event::FileDrop::drop`.
    drop_serial: u32,
    /// Audio files that were let go of over the window and wait for the screen to say where
    /// that is in the song (`AudioCommand::DropAudio`).
    pending_drop: Option<PendingDrop>,
    /// `ArrangeView::tall_track`, with the serial of the song the track is in.
    tall_track: Option<(u32, u32)>,
    /// Several files were let go of over the window and their SF2 files are being added.
    sf2_batch: Option<Sf2Batch>,
    /// The advanced sound settings.
    sound: SoundSettings,
    input: vocal::InputSide,
    delays: Option<Delays>,
    latency: Option<vocal::LatencyDialog>,
    /// 「モニター」 was turned on once in this run: the status line said how late the voice is.
    monitor_said: bool,
    audio: audio::AudioSide,
    /// 「音のクリップにする」.
    bounce: bounce::BounceSide,
    /// When baked sounds are made and stand in.
    freeze: freeze::FreezeBaker,
    export: crate::exporting::Exporting,
    pack: pack::PackSide,
    ai: ai::AiSide,
    batch: batch::BatchSide,
    /// 「新しい版をたしかめる」: a meloet setting.
    check_updates: bool,
    updates: updates::UpdatesSide,
    /// 「音の動きを見せる」: a meloet setting.
    spectrum: bool,
    /// 「歌詞の帯」 and 「再生中に歌詞を大きく出す」, meloet settings.
    lyrics: crate::settings::LyricsSettings,
    /// 「表示 ▸ コードの帯」, a meloet setting.
    chords_lane: bool,
    /// The keys set in 「キーの一覧」, a meloet setting.
    shortcuts: crate::shortcuts::Shortcuts,
    /// 「モノで聞く」: only for listening; not kept anywhere, off at the start.
    mono_listen: bool,
    reference: reference::ReferenceSide,
    /// 「ことば / Language」 as the settings have it.
    language: Option<meloet_protocol::Language>,
    /// The PC's language: the screen's until one is chosen. Japanese unless told
    /// ([`Model::with_pc_language`]).
    pc_language: meloet_protocol::Language,
    /// 「チューナー」: a meloet setting.
    tuner: bool,
    midi: midi_import::MidiSide,
    materials: materials::MaterialSide,
    level: level::LevelSide,
    mix_match: mix_match::MixMatchSide,
    /// 「スペクトル」 of the drawn EQ: a meloet setting.
    eq_spectrum: bool,
    unadd: unadd::UnaddSide,
    clash: clash::ClashSide,
    ai_help: aihelp::AiHelpSide,
    ear: earcopy::EarSide,
    outside: outside::OutsideSide,
    ai_point: ai_point::PointSide,
    /// What 「箱に詰める」 would make of the song now, while the export dialog is at it.
    pack_plan: Option<crate::exporting::pack::PackPlan>,
    /// Kept as read, for the file: the engine takes it only at start.
    render_threads: crate::render_threads::RenderThreads,
}

/// Audio files let go of over the window (`Model::pending_drop`).
#[derive(Debug)]
struct PendingDrop {
    id: u32,
    /// As they were held.
    paths: Vec<PathBuf>,
    /// The first MIDI file among them.
    midi: Option<PathBuf>,
}

/// The SF2 files of one drop of several files, said as one once the last is answered.
#[derive(Debug, Default)]
struct Sf2Batch {
    /// Answers still to come.
    waiting: u32,
    /// The files added, in the order they were held, with what `Sf2Added` says of each.
    added: Vec<(String, u32, u32)>,
    /// The files not added: no SF2 file, or one that did not read.
    skipped: u32,
    /// The first file that did not read.
    unreadable: Option<String>,
}

struct OpenStream {
    node_name: String,
    sample_rate: u32,
}

impl Model {
    #[cfg(test)]
    pub(crate) fn play(&self) -> &Play {
        &self.play
    }

    #[cfg(test)]
    pub(crate) fn play_mut(&mut self) -> &mut Play {
        &mut self.play
    }

    #[cfg(feature = "dev-hooks")]
    pub(crate) fn memory_counts(&self) -> serde_json::Value {
        self.play.memory_counts()
    }

    pub fn new(settings: Settings) -> Model {
        let scale = if SCALES.contains(&settings.scale) {
            settings.scale
        } else {
            crate::settings::DEFAULT_SCALE
        };
        let mut model = Model {
            play: Play::new(settings.metronome, settings.count_in_bars)
                .with_overdub(settings.overdub)
                .with_click(settings.click),
            new_song_unsaid: true,
            empty_dismissed: false,
            scale,
            theme: settings.theme,
            note_glow: settings.note_glow,
            viewport: START_VIEWPORT,
            screen: None,
            bands: Bands::new(window(START_VIEWPORT, scale)).with_chosen(settings.panes),
            notice: None,
            disk_slow_said: false,
            too_loud: None,
            too_loud_found: false,
            was_moving: false,
            saving_audio: None,
            loading_said: None,
            dialog: None,
            highlighted: None,
            hint: None,
            hint_armed: false,
            hint_dismissed: false,
            keyboards: Vec::new(),
            played: None,
            lost: None,
            typed: None,
            devices: None,
            chosen_name: settings.output_name.filter(|_| settings.output.is_some()),
            chosen: settings.output,
            chosen_was_ready: false,
            preview: None,
            wanted: None,
            failed: None,
            open: None,
            actual_frames: None,
            latencies: VecDeque::with_capacity(LATENCY_SAMPLES),
            buffer_unsaid: true,
            buffer_fixed_seen: None,
            xruns: 0,
            audio_retries: 0,
            audio_gave_up: false,
            audio_system_down: false,
            midi_restarting: None,
            keyboard_trouble: Vec::new(),
            files: songs::Files::default(),
            recovery: recovery::Recovery::default(),
            now_us: 0,
            velocity_fixed: VelocityFixed {
                on: settings.velocity_fixed,
                value: settings.fixed_velocity.clamp(1, 127),
            },
            fader: buttons::Fader::default(),
            knobs: ties::Knobs::default(),
            favorites: settings.favorites,
            plugins: Plugins::new(crate::plugvars::var, settings.plugin_places),
            startup: startup::Startup::new(settings.startup_commands),
            catalog: Catalog::new(settings.shelf),
            rows_seen: 0,
            file_drop: None,
            drop_cancelled: false,
            drop_at: (0, 0),
            drop_serial: 0,
            pending_drop: None,
            tall_track: None,
            sf2_batch: None,
            sound: settings.sound,
            input: vocal::InputSide::default(),
            delays: None,
            latency: None,
            monitor_said: false,
            audio: audio::AudioSide::default(),
            bounce: bounce::BounceSide::default(),
            freeze: freeze::FreezeBaker::default(),
            export: crate::exporting::Exporting::default()
                .with_artist(settings.export_artist.clone()),
            pack: pack::PackSide::new(settings.pack_fetch),
            ai: ai::AiSide::new(settings.ai_link),
            batch: batch::BatchSide::default(),
            check_updates: settings.check_updates,
            updates: updates::UpdatesSide::default(),
            spectrum: settings.spectrum,
            lyrics: settings.lyrics,
            chords_lane: settings.chords_lane,
            shortcuts: settings.shortcuts.clone(),
            mono_listen: false,
            reference: reference::ReferenceSide::default(),
            language: settings.language,
            pc_language: meloet_protocol::Language::Ja,
            tuner: settings.tuner,
            midi: midi_import::MidiSide::default(),
            materials: materials::MaterialSide::new(settings.materials.clone()),
            level: level::LevelSide::default(),
            mix_match: mix_match::MixMatchSide::default(),
            eq_spectrum: settings.eq_spectrum,
            unadd: unadd::UnaddSide::default(),
            clash: clash::ClashSide::default(),
            ai_help: aihelp::AiHelpSide::default(),
            ear: earcopy::EarSide::default(),
            outside: outside::OutsideSide::new(settings.midi_clock.clone()),
            ai_point: ai_point::PointSide::default(),
            pack_plan: None,
            render_threads: settings.render_threads,
        };
        model.start_names();
        model
    }

    /// `pc`: the PC's language ([`crate::language::of_pc`]), the screen's while none was
    /// chosen. The new song nobody touched yet takes its names.
    pub fn with_pc_language(mut self, pc: meloet_protocol::Language) -> Model {
        self.pc_language = pc;
        self.start_names();
        self
    }

    fn start_names(&mut self) {
        let names = crate::language::names(self.language());
        self.play.set_names(names, true);
    }

    /// The language of the screen.
    pub fn language(&self) -> meloet_protocol::Language {
        self.language.unwrap_or(self.pc_language)
    }

    /// `files`: the SF2 files that were added before, as meloet's folder has them.
    pub fn with_sf2(mut self, files: Vec<Sf2Info>) -> Model {
        self.play
            .set_sf2_presets(files.iter().flat_map(sf2_keys).collect());
        self.catalog.set_sf2(files);
        self
    }

    /// `files`: the SFZ files that were added before.
    pub fn with_sfz(mut self, files: Vec<meloet_soundfiles::sfzstore::SfzInfo>) -> Model {
        self.play
            .set_sfz_files(files.iter().map(|f| Sf2Key::sfz(&f.file)).collect());
        self.catalog.set_sfz(files);
        self
    }

    /// `installed`: the sampled instruments the sound pack of this PC has.
    pub fn with_sounds(mut self, installed: Vec<BuiltinInstrument>) -> Model {
        self.play.set_installed_sounds(installed);
        self
    }

    /// `usual`: the places that are always looked in for plugins, in place of the ones the
    /// environment gives.
    pub fn with_plugin_places(mut self, usual: Vec<PathBuf>) -> Model {
        self.plugins.set_usual(usual);
        self
    }

    /// The Wine of the plugin hosts, which runs the startup commands of Windows.
    pub fn with_wine(mut self, wine: Option<crate::plugins::WineOptions>) -> Model {
        self.startup.set_wine(wine);
        self
    }

    /// Whether [`Input::SoundHeard`] would change anything now.
    pub fn wants_sound(&self) -> bool {
        self.hint_armed && !self.hint_dismissed
    }

    /// What the analysis thread works: the bands while 「音の動きを見せる」 is on or the mixer
    /// is open (its 「仕上げのメーター」 has them too), the loudness while the mixer is open,
    /// the pitch of the vocal track the input meter shows while 「チューナー」 is on (and,
    /// while the piano roll is open and the song moves: the guide line).
    pub fn analysis_wants(&self) -> meloet_analysis::live::Wants {
        let mixer = self.mixer_is_open();
        let guide_line = self.play.is_moving() && self.bands.bottom_is_open(BottomBand::PianoRoll);
        meloet_analysis::live::Wants {
            spectrum: self.spectrum || mixer,
            // The song's loudness is what a reference is made as loud as.
            loudness: mixer || self.reference_ready(),
            tuner: (self.tuner || guide_line)
                .then(|| self.play.shown_vocal())
                .flatten(),
            reference: self.spectrum && self.reference_heard(),
            tuner_x_us: self.latency_x_us(),
        }
    }

    /// Whether [`Input::KeyWhileLoading`] would change anything now: a key played now is
    /// silent, and the status line does not say why yet.
    pub fn wants_loading_key(&self) -> bool {
        let loading = self.play.target_loading();
        loading.is_some() && loading != self.loading_said
    }

    pub fn handle(&mut self, input: Input) -> Vec<Effect> {
        let mut effects = Vec::new();
        let mut tone_on = None;
        #[cfg(test)]
        let went_round = matches!(input, Input::Held(_));
        // What waits for a batch of the AI link is handled later; only time passes now.
        let input = match input {
            Input::Held(held) => *held,
            input => (self.hold_for_batch(input, &mut effects)).unwrap_or(Input::Tick),
        };
        #[cfg(test)]
        let passed_batch = !went_round && !matches!(input, Input::Ai(_));
        match input {
            Input::Command(command) => tone_on = self.command(command, &mut effects),
            Input::KeyboardAdded(keyboard) => {
                if let Some(seen) = &mut self.midi_restarting {
                    seen.push(keyboard.id.clone());
                }
                self.keyboards.retain(|k| k.id != keyboard.id);
                self.keyboards.push(keyboard);
                self.lost = None;
            }
            Input::KeyboardRemoved { id } => {
                if self.remove_keyboard(&id) {
                    self.play.played_keys_lost();
                    effects.push(Effect::AllNotesOff);
                }
            }
            Input::KeyboardPlayed { id } => {
                if self.all_keyboards().any(|k| k.id == id) {
                    self.played = Some(id);
                }
            }
            Input::KeyboardTrouble(trouble) => self.keyboard_trouble = trouble,
            Input::KeyboardButton(button) => {
                if let Some(command) = self.button_command(button) {
                    tone_on = self.command(command, &mut effects);
                }
            }
            Input::KeyboardFader { value } => self.keyboard_fader(value, &mut effects),
            Input::KeyboardKnob { channel, cc, value } => {
                self.keyboard_knob(channel, cc, value, &mut effects);
            }
            Input::KnobLearned { channel, cc } => self.knob_learned(channel, cc, &mut effects),
            Input::Devices(mut picture) => {
                sort_for_choice(&mut picture.outputs);
                self.devices = Some(picture);
                self.devices_changed_for_input();
                self.failed = None;
                self.audio_retries = 0;
                self.audio_gave_up = false;
                self.audio_system_down = false;
            }
            Input::AudioOpened {
                node_name,
                sample_rate,
            } => {
                if self.wanted.as_deref() == Some(&node_name) {
                    self.audio_gave_up = false;
                    self.open = Some(OpenStream {
                        node_name,
                        sample_rate,
                    });
                    self.play.stream_opened(&mut effects);
                    effects.push(Effect::MonoListen(self.mono_listen));
                    self.reference_opened();
                    self.ear_opened();
                    self.play.set_plug_rate(sample_rate, &mut effects);
                }
            }
            Input::AudioOpenFailed { node_name } => {
                if self.wanted.as_deref() == Some(&node_name) {
                    self.wanted = None;
                    self.open = None;
                    self.failed = Some(node_name);
                    if self.audio_retries > 0 {
                        self.retry_audio(&mut effects);
                    }
                }
            }
            Input::AudioFrames(frames) => {
                if self.open.is_some() {
                    self.actual_frames = frames.filter(|f| *f > 0);
                    if self.actual_frames.is_some() {
                        self.audio_retries = 0;
                    }
                }
            }
            Input::AudioLost => {
                if self.open.is_some() {
                    self.failed = self.wanted.clone();
                    self.retry_audio(&mut effects);
                }
            }
            Input::AudioXruns { count } => {
                if self.open.is_some() {
                    self.xruns = count;
                    self.freeze_xruns(count);
                }
            }
            Input::AudioRetry => {
                if self.audio_retries > 0 {
                    self.failed = None;
                }
            }
            Input::AudioSystemLost => self.audio_system_down = true,
            Input::MidiStopped => {
                self.keyboard_trouble.clear();
                if self.midi_restarting.is_none() {
                    self.midi_restarting = Some(Vec::new());
                    self.play.keys_lost(&mut effects);
                    self.play.played_keys_lost();
                    effects.push(Effect::AllNotesOff);
                }
            }
            Input::MidiBack => {
                if let Some(seen) = self.midi_restarting.take() {
                    let gone: Vec<String> = self
                        .keyboards
                        .iter()
                        .filter(|k| !seen.contains(&k.id))
                        .map(|k| k.id.clone())
                        .collect();
                    for id in gone {
                        self.remove_keyboard(&id);
                    }
                }
            }
            Input::LatencySample { ms } => {
                if self.open.is_some() && ms.is_finite() {
                    if self.latencies.len() == LATENCY_SAMPLES {
                        self.latencies.pop_front();
                    }
                    self.latencies.push_back(ms);
                }
            }
            Input::SoundHeard => {
                if self.wants_sound() {
                    self.hint = Some(Hint::SoundCameOut);
                    self.hint_armed = false;
                }
            }
            Input::ScreenSpace { width, height } => {
                if width.is_finite() && height.is_finite() && width > 0.0 && height > 0.0 {
                    self.screen = Some((width, height));
                    self.lower_scale_for_screen(&mut effects);
                }
            }
            Input::SongOpened => {
                self.buffer_unsaid = true;
                self.new_song_unsaid = true;
            }
            Input::Record(report) => self.play.report(report, &mut effects),
            Input::Played { items, held } => self.play.played(&items, held),
            Input::KeyWhileLoading => self.loading_said = self.play.target_loading(),
            Input::Tick => {
                // The fader's step waits for the batch, as the person's intents do.
                if !self.batch_open() {
                    self.fader_due(&mut effects);
                    self.knob_due(&mut effects);
                }
                self.play.overdub_due(&mut effects);
            }
            // Taken out of its wrapping above.
            Input::Held(_) => {}
            Input::CloseRequested
            | Input::SongFilePicked(_)
            | Input::FolderPicked(_)
            | Input::SaveAsPicked(_)
            | Input::SavePlaceLooked(_)
            | Input::SongSaved { .. }
            | Input::SongNotSaved
            | Input::SongRead { .. }
            | Input::SongUnreadable { .. } => self.song_input(input, &mut effects),
            Input::RecoveryFound(start) => self.recovery_start(*start, &mut effects),
            Input::PcEnding => self.pc_ending(&mut effects),
            Input::SoundLoaded(instrument) => self.play.sound_loaded(instrument, &mut effects),
            Input::SoundUnreadable(instrument) => {
                self.play.sound_unreadable(instrument, &mut effects);
            }
            Input::PluginsStart { cache, first } => {
                self.plugins.start(*cache, first, &mut effects);
            }
            Input::StartupBegin => self.startup.begin(self.now_us, &mut effects),
            Input::Startup(news) => self.startup.news(news),
            Input::PluginScan(news) => {
                if let Some(n) = self.plugins.news(news, self.now_us, &mut effects) {
                    self.notice = Some(n);
                }
            }
            Input::PluginPlacePicked(place) => {
                if let Some(place) = place
                    && self.plugins.place_picked(place, &mut effects)
                {
                    effects.push(Effect::SaveSettings(self.settings()));
                }
            }
            Input::PluginLoaded { ticket } => self.play.plugin_loaded(ticket, &mut effects),
            Input::PluginUnreadable { ticket } => {
                if let Some(n) = self.play.plugin_unreadable(ticket, &mut effects) {
                    self.notice = Some(n);
                }
            }
            Input::PluginStopped { ticket } => {
                self.play.plugin_stopped(ticket, &mut effects);
                // The stop is the newer news.
                if self.notice.as_ref().is_some_and(asked_to_see) {
                    self.notice = None;
                }
            }
            Input::PluginsLost => self.play.plugs_lost(&mut effects),
            Input::PluginSaid { ticket, said } => {
                if let Some(n) = self.play.plugin_said(ticket, said, &mut effects) {
                    self.notice = Some(n);
                }
                self.ai_puts_ended();
                if let Some(n) = self.play.take_window_failed() {
                    self.notice = Some(n);
                }
            }
            Input::Sf2Loaded(key) => self.play.sf2_loaded(&key, &mut effects),
            Input::Sf2Unreadable(key) => {
                (self.catalog).sf2_unreadable(&key.file, key.bank, key.program);
                self.play.sf2_unreadable(&key, &mut effects);
            }
            Input::Sf2Picked(path) => {
                // The SF2 window offers SFZ files too.
                match path {
                    Some(path) if meloet_soundfiles::looks_like_kontakt(&path) => {
                        self.notice = Some(StatusMessage::KontaktInstrument);
                    }
                    Some(path) => {
                        self.unadd.adding(1);
                        if meloet_soundfiles::sfzstore::looks_like_sfz(&path) {
                            effects.push(Effect::AddSfz(path));
                        } else {
                            effects.push(Effect::AddSf2(path));
                        }
                    }
                    None => {}
                }
            }
            Input::Sf2Added(info) => {
                self.unadd.answered();
                self.sf2_added(*info, &mut effects);
            }
            Input::Sf2NotAdded { file } => {
                self.unadd.answered();
                match &mut self.sf2_batch {
                    Some(batch) => {
                        batch.skipped += 1;
                        batch.unreadable.get_or_insert(file);
                        self.sf2_answered();
                    }
                    None => self.notice = Some(StatusMessage::Sf2Unreadable { file }),
                }
            }
            Input::FilesOver(paths) => {
                self.drop_cancelled = false;
                self.pending_drop = None;
                let sf2 = paths.iter().filter(|p| sf2store::looks_like_sf2(p)).count() as u32;
                let first_audio = paths.iter().find(|p| audiofiles::looks_like_audio(p));
                let audio = (paths.iter())
                    .filter(|p| audiofiles::looks_like_audio(p))
                    .count() as u32;
                let first_midi = paths
                    .iter()
                    .find(|p| meloet_smf::import::looks_like_midi(p));
                let midi = (paths.iter())
                    .filter(|p| meloet_smf::import::looks_like_midi(p))
                    .count() as u32;
                let first = first_audio.or(first_midi).or(paths.first());
                // Several MIDI files at once go nowhere (user).
                let midi_in = u32::from(midi == 1);
                let sfz = (paths.iter())
                    .filter(|p| meloet_soundfiles::sfzstore::looks_like_sfz(p))
                    .count() as u32;
                self.file_drop = first.map(|path| FileDropView {
                    name: meloet_smf::import::file_name(path),
                    addable: sf2 + audio + midi_in + sfz > 0,
                    files: paths.len() as u32,
                    sf2,
                    audio,
                    midi,
                    sfz,
                });
            }
            Input::FilesAt { x, y } => {
                self.drop_at = (x, y);
                if self
                    .file_drop
                    .as_ref()
                    .is_some_and(|d| d.audio > 0 || d.midi == 1)
                {
                    effects.push(Effect::FileEvent(meloet_protocol::Event::FileDrag { x, y }));
                }
            }
            Input::FilesLeft => {
                self.file_drop = None;
                self.drop_cancelled = false;
            }
            Input::FilesDropped(paths) => {
                self.file_drop = None;
                let cancelled = std::mem::take(&mut self.drop_cancelled);
                // Every SF2 file, in the order they were held; the others are passed over
                // (spec 3, 89-10).
                if !cancelled && !self.play.busy() {
                    // Said at once; the answers of the files that are added come later and
                    // take its place.
                    if paths
                        .iter()
                        .any(|p| meloet_soundfiles::looks_like_kontakt(p))
                    {
                        self.notice = Some(StatusMessage::KontaktInstrument);
                    }
                    // The audio files wait for the screen to say where they were let go of.
                    let (audio, paths): (Vec<PathBuf>, Vec<PathBuf>) =
                        (paths.into_iter()).partition(|p| audiofiles::looks_like_audio(p));
                    let (mut midi, paths): (Vec<PathBuf>, Vec<PathBuf>) =
                        (paths.into_iter()).partition(|p| meloet_smf::import::looks_like_midi(p));
                    if midi.len() > 1 {
                        midi.clear();
                    }
                    if !audio.is_empty() || !midi.is_empty() {
                        self.drop_serial = self.drop_serial.wrapping_add(1);
                        let (x, y) = self.drop_at;
                        effects.push(Effect::FileEvent(meloet_protocol::Event::FileDrop {
                            drop: self.drop_serial,
                            x,
                            y,
                        }));
                        self.pending_drop = Some(PendingDrop {
                            id: self.drop_serial,
                            paths: audio,
                            midi: midi.pop(),
                        });
                    }
                    let (sfz, paths): (Vec<PathBuf>, Vec<PathBuf>) = (paths.into_iter())
                        .partition(|p| meloet_soundfiles::sfzstore::looks_like_sfz(p));
                    self.unadd.adding(sfz.len());
                    effects.extend(sfz.into_iter().map(Effect::AddSfz));
                    let (sf2, others): (Vec<PathBuf>, Vec<PathBuf>) =
                        paths.into_iter().partition(|p| sf2store::looks_like_sf2(p));
                    if sf2.len() + others.len() > 1 && !sf2.is_empty() {
                        self.sf2_batch = Some(Sf2Batch {
                            waiting: sf2.len() as u32,
                            skipped: others.len() as u32,
                            ..Sf2Batch::default()
                        });
                    }
                    self.unadd.adding(sf2.len());
                    effects.extend(sf2.into_iter().map(Effect::AddSf2));
                }
            }
            Input::InputOpened {
                node_name,
                channels,
                sample_rate,
            } => {
                let open = OpenInput {
                    channels,
                    sample_rate,
                };
                self.input_opened(&node_name, open);
            }
            Input::InputOpenFailed { node_name } => {
                self.input_gone(Some(&node_name), &mut effects);
            }
            Input::InputLost => {
                let lost = self.input_lost_notice();
                self.input_gone(None, &mut effects);
                if self.play.recording_vocals() {
                    self.play.stop_recording(&mut effects);
                    if lost.is_some() {
                        self.notice = lost;
                    }
                }
            }
            Input::AudioDelays(delays) => self.delays = delays,
            Input::DiskTooSlow => {
                if self.play.is_moving() && !self.disk_slow_said {
                    self.disk_slow_said = true;
                    self.notice = Some(StatusMessage::DiskTooSlow);
                }
            }
            Input::SavingAudio {
                done,
                total,
                done_bytes,
                total_bytes,
            } => {
                if self.saving() {
                    self.saving_audio = Some(StatusMessage::SavingAudio {
                        done,
                        total,
                        done_bytes,
                        total_bytes,
                    });
                }
            }
            Input::MicClipped => {
                if !self.play.busy() {
                    self.notice = Some(StatusMessage::MicTooLoud);
                }
            }
            Input::TooLoud { by_db, limiter } => {
                if !self.too_loud_found {
                    self.too_loud_found = true;
                    let notice = crate::tooloud::notice(by_db, limiter);
                    self.too_loud = Some((self.play.serial(), notice));
                }
            }
            Input::VocalsStarted { names } => {
                let path = self.files.path.clone();
                self.play
                    .vocals_started(names, path.as_deref(), &mut effects);
            }
            Input::VocalsNotStarted => {
                if let Some(keys) = self.play.vocals_not_started() {
                    self.notice = Some(StatusMessage::VocalsNotRecorded { keys });
                    if !keys {
                        self.play.stop_recording(&mut effects);
                    }
                }
            }
            Input::VocalsWritten(written) => {
                let ours = self.play.recording_vocals();
                let skipped = written.gap_count.saturating_add(written.dropped_blocks);
                // A recording the stream went away under says so now that its take is in.
                if let Some((cut, take)) = self.play.vocals_written(*written, &mut effects) {
                    self.notice = Some(self.cut_notice(cut, take));
                } else if ours
                    && skipped > 0
                    && !matches!(self.notice, Some(StatusMessage::InputLost { .. }))
                {
                    self.notice = Some(StatusMessage::RecordingGaps { count: skipped });
                }
            }
            Input::VocalFaults { gaps, dropped } => self.play.vocal_faults(gaps, dropped),
            Input::VocalsCannotGoOn { reason } => {
                if self.play.recording_vocals() {
                    self.play.vocals_cut(Cut::Disk(reason));
                    self.play.stop_recording(&mut effects);
                }
            }
            Input::LatencyAnswer { x_us } => self.latency_answer(x_us, &mut effects),
            Input::AudioPicked(paths) => self.audio_picked(paths, &mut effects),
            Input::Audio(news) => self.audio_news(news),
            Input::AudioMaking(jobs) => self.play.set_audio_making(jobs),
            Input::VoiceListened { key, done } => self.play.voice_listened(key, done),
            Input::OnsetsListened { key, done } => self.play.onsets_listened(key, done),
            Input::Export(news) => {
                if !self.level_export_news(&news, &mut effects)
                    && !self.mix_match_news(&news, &mut effects)
                    && !self.clash_export_news(&news)
                {
                    let was_done = self.export.exported().is_some();
                    self.export_news(news);
                    self.ai_note_beside_export(was_done, &mut effects);
                }
            }
            Input::BounceBusy { job } => self.bounce_refused(job),
            Input::Pack(news) => self.pack_news(news, &mut effects),
            Input::ScreenUp => {
                // The page that held a drag is gone: its release never comes.
                self.play.cancel_mix_preview(&mut effects);
                self.pack_screen_up(&mut effects);
                self.songs_screen_up(&mut effects);
                self.updates_screen_up(&mut effects);
                self.materials_screen_up(&mut effects);
            }
            Input::NewVersion(version) => self.new_version_found(version),
            Input::OpenGiven(path) => self.open_given(path, &mut effects),
            Input::AiPort(port) => self.ai.port_said(port),
            Input::Ai(ask) => {
                // The AI link reads and writes the song as it is heard, and a batch that
                // begins is marked after the keyboard's values are steps.
                self.commit_keyboard(&mut effects);
                self.ai_ask(ask, &mut effects);
            }
            // A batch of the AI link is one step: what is played meanwhile writes nothing.
            Input::StepKey { down: true, .. } if self.batch_open() => {}
            Input::StepKey {
                key,
                velocity,
                down,
            } => {
                let said = self.play.step_key(key, velocity, down, &mut effects);
                let written = matches!(
                    self.notice,
                    Some(StatusMessage::OutOfScale { .. } | StatusMessage::NotesNotWritten)
                );
                if said.is_some() || (down && written) {
                    self.notice = said;
                }
            }
            Input::ReferencePicked(path) => self.reference_picked(path),
            Input::Reference(news) => self.reference_news(news),
            Input::SongLoudness(lufs) => self.song_loudness(lufs),
            Input::CompareLoudness { serial, louder_db } => {
                self.play.compare_loudness(serial, louder_db);
            }
            Input::SettingsExportPicked(path) => self.settings_export_picked(path, &mut effects),
            Input::SettingsExportWritten(written) => self.settings_export_written(written),
            Input::SettingsImportPicked(path) => self.settings_import_picked(path, &mut effects),
            Input::SettingsFileRead(file) => self.settings_file_read(file, &mut effects),
            Input::MidiPicked(path) => self.midi_picked(path, &mut effects),
            Input::MidiRead {
                name,
                origin,
                goes,
                file,
                too_many,
                serial,
            } => {
                // Read for a song that is not there any more.
                if serial == self.play.serial() {
                    self.midi_read(name, origin, goes, file, too_many, &mut effects);
                }
            }
            Input::MaterialFolderPicked(path) => self.material_folder_picked(path, &mut effects),
            Input::MaterialsScan(news) => self.materials_scan_news(news),
            Input::MaterialTrial(news) => self.material_trial_news(news, &mut effects),
            Input::LevelListened { key, done } => self.level_listened(key, done, &mut effects),
            Input::PieceLoaded(key, facts) => {
                let (said, made) = self.play.piece_loaded(&key, facts, &mut effects);
                self.sampler_answer(said, made, &mut effects);
            }
            Input::PieceUnreadable(key) => {
                if let Some(said) = self.play.piece_unreadable(&key, &mut effects) {
                    self.notice = Some(said);
                }
            }
            Input::SfzPicked(_)
            | Input::SfzAdded(_)
            | Input::SfzNotAdded { .. }
            | Input::SfzUnplayable { .. } => self.sfz_input(input, &mut effects),
            Input::EarCopy(news) => self.ear_news(news),
            Input::MidiOutputs(ports) => self.midi_outputs(ports, &mut effects),
        }
        self.settle_export(&mut effects);
        self.settle_updates();
        if !self.play.is_moving() {
            self.disk_slow_said = false;
        }
        // A play that starts finds anew; what the one before found is put away.
        if self.play.is_moving() && !self.was_moving {
            self.too_loud = None;
            self.too_loud_found = false;
        }
        self.was_moving = self.play.is_moving();
        if !self.saving() {
            self.saving_audio = None;
        }
        self.refresh_catalog();
        if !self.bands.side_is_open(SidePanel::Shelf) {
            self.play.shelf_closed(&mut effects);
        }
        self.materials_follow(self.bands.side_is_open(SidePanel::Shelf), &mut effects);
        self.settle(&mut effects);
        self.settle_input(&mut effects);
        let input = self.open_input();
        self.play.sync_voices(input, &mut effects);
        let path = self.files.path.clone();
        self.play.note_vocals(path.as_deref(), &mut effects);
        if self.open.is_none() {
            let cut = if self.audio_system_down {
                Cut::AudioSystem
            } else {
                Cut::Output
            };
            self.play.stop_sample(&mut effects);
            let was_recording = self.play.is_recording();
            let take = self.play.stream_gone(&mut effects);
            match take {
                Some(take) if was_recording => self.notice = Some(self.cut_notice(cut, take)),
                // Vocals wait for the disk writer: said when their take is in the song.
                _ => self.play.vocals_cut(cut),
            }
        }
        self.watch_buffer();
        self.play.sync_silent(&mut effects);
        self.play.sync_target(&mut effects);
        self.freeze_follow(&mut effects);
        self.play.sync_freeze(&mut effects);
        self.freeze_said();
        self.play.sync_heard_song(&mut effects);
        self.play.sync_heard_proposal(&mut effects);
        self.play.want_eq_watch(self.eq_watch_wanted());
        self.play.sync_mix(&mut effects);
        self.mix_match_follow(&mut effects);
        self.play.sync_plugs(&mut effects);
        self.play.sync_state_puts(&mut effects);
        self.play.sync_windows(&mut effects);
        self.play.sync_panel(&mut effects);
        self.play.sync_sample(&mut effects);
        self.play.sync_sounds(&mut effects);
        self.play.sync_automation(&mut effects);
        if let Some(n) = self.play.take_auto_notice() {
            self.notice = Some(n);
        }
        if self.loading_said != self.play.target_loading() {
            self.loading_said = None;
        }
        self.audio_follow(&mut effects);
        // A file just brought in for a sound wants its piece.
        self.play.sync_pieces(&mut effects);
        self.midi_follow();
        self.bounce_follow(&mut effects);
        // A sound whose piece was read while a recording ran is a step: it waits for the
        // batch too.
        if !self.batch_open() {
            let (said, made) = self.play.sampler_follow(&mut effects);
            self.sampler_answer(said, made, &mut effects);
        }
        // A baked sound that was just made is heard at once.
        self.play.sync_freeze(&mut effects);
        self.freeze_said();
        self.play.want_voice(&mut effects);
        self.play.follow_retake(&mut effects);
        self.play.follow_take_table(&mut effects);
        self.play.want_onsets(&mut effects);
        // A groove that waited for its onsets is a step: it waits for the batch too.
        if !self.batch_open() {
            self.play.groove_follow(&mut effects);
        }
        if let Some(n) = self.play.take_groove_notice() {
            self.notice = Some(n);
        }
        self.reference_follow(&mut effects);
        self.ear_follow(&mut effects);
        self.close_when_recorded(&mut effects);
        // The recovery file never holds a part of a batch.
        if !self.batch_open() {
            self.recovery_tick(&mut effects);
        }
        #[cfg(test)]
        assert!(
            !passed_batch || self.batch_in_place(),
            "an input that did not wait for the open batch made a step"
        );
        if effects.iter().any(|e| matches!(e, Effect::AllNotesOff)) {
            self.play.step_keys_lost();
        }
        (self.play).step_follow(self.bands.bottom_is_open(BottomBand::PianoRoll));
        if tone_on.is_some() && tone_on == self.wanted {
            effects.push(Effect::TestTone);
        }
        let play = &self.play;
        (self.startup).follow(self.now_us, &mut effects, |ticket| {
            play.plugin_waits(ticket)
        });
        effects
    }

    /// 「1 音ずつ」 is on: the keys played are said with [`Input::StepKey`].
    pub fn step_input_on(&self) -> bool {
        self.play.step_input_on()
    }

    /// The vocal tracks whose input is metered now, in the order of the song.
    pub fn metered_vocals(&self) -> Vec<(meloet_model::TrackId, VocalInput)> {
        self.play.metered_vocals()
    }

    pub fn set_uid_seed(&mut self, seed: u64) {
        self.play.set_uid_seed(seed);
    }

    /// Xruns of the open stream since it was opened.
    pub fn xruns(&self) -> u64 {
        self.xruns
    }

    /// The time and what the listener hears, before each input. `heard` only while a stream
    /// is open.
    pub fn set_now(&mut self, t_us: u64, heard: Option<Heard>) {
        self.now_us = t_us;
        self.play.set_now(t_us, heard);
    }

    /// The run of the transport the listener is in, read with `heard`
    /// (`meloet_engine::Recorded::Recent`).
    pub fn set_heard_run(&mut self, run: Option<HeardRun>) {
        self.play.set_heard_run(run);
    }

    /// Whether the transport moves or a recording is under way: the engine's reports are then
    /// read often.
    pub fn is_moving(&self) -> bool {
        self.play.is_moving()
    }

    pub fn live_notes(&self) -> LiveNotesSnapshot {
        self.play.live_snapshot()
    }

    pub fn take_notes(&self, id: u32) -> Option<Vec<u8>> {
        self.play.take_notes(id)
    }

    pub fn voice_pitch(&self, take: u32) -> Option<Vec<u8>> {
        self.play.voice_pitch(take)
    }

    /// Where the peaks of an audio file of the song are; `None` for an `audio` that is no
    /// file's. A file that is being read has them in memory (`PeaksPlace::Growing`).
    pub fn peaks_place(&self, audio: u32) -> Option<crate::peaks::PeaksPlace> {
        self.play.peaks_place(audio)
    }

    /// The points of a lane of the song as it is now; `None` for a `lane_id` that is no
    /// lane's.
    pub fn lane(&self, lane_id: u32) -> Option<Vec<u8>> {
        self.play.lane(lane_id)
    }

    /// The rows `from ..= to` of the history band that there are (rows count from 1).
    pub fn history_rows(&self, from: u32, to: u32) -> Vec<HistoryRow> {
        self.play.history_rows(from, to)
    }

    fn output_name(&self) -> String {
        self.chosen_name
            .clone()
            .or_else(|| self.chosen.clone())
            .unwrap_or_default()
    }

    /// Forgets a keyboard that went away. Returns whether it was there.
    fn remove_keyboard(&mut self, id: &str) -> bool {
        let Some(i) = self.keyboards.iter().position(|k| k.id == id) else {
            return false;
        };
        let gone = self.keyboards.remove(i);
        if self.played.as_ref() == Some(&gone.id) {
            self.played = None;
        }
        if self.keyboards.is_empty() {
            self.lost = Some(gone.name);
        }
        true
    }

    /// Asks to open the stream again later, unless it has been tried enough.
    fn retry_audio(&mut self, effects: &mut Vec<Effect>) {
        if self.audio_retries < AUDIO_RETRIES {
            self.audio_retries += 1;
            effects.push(Effect::RetryAudio {
                after: retry_delay(self.audio_retries),
            });
        } else {
            self.audio_retries = 0;
            self.audio_gave_up = true;
        }
    }

    /// `AudioCommand::RetakeLine`: the range and the place from the list, the list's
    /// track selected, then play or record as the buttons do. A song that moves stops first
    /// when it is to record, so that the recording starts where the list says.
    fn retake_line(&mut self, line: u32, record: bool, can_play: bool, effects: &mut Vec<Effect>) {
        let Some((track, from)) = self.play.retake_line(line) else {
            return;
        };
        if record && self.play.is_moving() {
            self.play.play_stop(can_play, effects);
        }
        let before = self.play.selected_vocal();
        self.play.select_track(track.0, false);
        self.no_input_if_vocal_selected(before);
        self.play.locate(from, effects);
        if record {
            let input = self.open_input();
            let setup = input.map(|i| (i, self.sound.record_format, self.latency_x_us()));
            self.notice = self
                .play
                .record(can_play, setup, effects)
                .or(self.notice.take());
        } else if !self.play.is_moving() {
            self.play.play_stop(can_play, effects);
        }
    }

    /// Whether the drawn EQ shows the sound behind its line: the parameters panel is in front
    /// and 「スペクトル」 is on (the panel then shows the selected built-in EQ, if any).
    fn eq_watch_wanted(&self) -> bool {
        self.eq_spectrum && self.bands.layout().side_front == Some(SidePanel::Params)
    }

    fn mixer_is_open(&self) -> bool {
        let open = self.bands.layout().bottom;
        open.iter().any(|b| b.band == BottomBand::Mixer)
    }

    /// An insert or an instrument was selected: its panel or its window, and what the
    /// status line says.
    fn selected(&mut self, selecting: crate::play::Selecting, effects: &mut Vec<Effect>) {
        if selecting.panel {
            self.bands.show_side(SidePanel::Params);
        }
        if let Some(slot) = selecting.window {
            self.play.open_plugin_window(Some(slot), effects);
        }
        if selecting.notice.is_some() {
            self.notice = selecting.notice;
        }
    }

    /// Takes in what the scan knows, when that changed since the catalog last looked: the
    /// rows of the shelf, and which plugins of the song this PC has.
    fn refresh_catalog(&mut self) {
        let rev = self.plugins.rows_rev();
        if rev != self.rows_seen {
            self.rows_seen = rev;
            self.catalog.set_plugins(self.plugins.cache());
            self.play.set_known_plugins(self.catalog.bundles());
        }
    }

    /// The file is in meloet's folder: the shelf opens on its instruments with the file's
    /// heading unfolded, and the tracks that name it sound with it.
    fn sf2_added(&mut self, info: Sf2Info, effects: &mut Vec<Effect>) {
        let kits = (info.presets.iter())
            .filter(|p| p.family() == GmFamily::DrumKit)
            .count() as u32;
        let presets = info.presets.len() as u32 - kits;
        match &mut self.sf2_batch {
            Some(batch) => {
                batch.added.push((info.file.clone(), presets, kits));
                self.sf2_answered();
            }
            None => {
                self.notice = Some(StatusMessage::Sf2Added {
                    file: info.file.clone(),
                    presets,
                    kits,
                    skipped: 0,
                });
            }
        }
        self.play
            .sf2_added(&info.file, sf2_keys(&info).collect(), effects);
        self.catalog.sf2_added(info);
        let lists_instruments = self.bands.side_is_open(SidePanel::Shelf)
            && !matches!(
                self.shelf_view(&self.library_view()).mode,
                ShelfMode::InsertEffect { .. } | ShelfMode::ReplaceEffect { .. }
            );
        if !lists_instruments && self.play.open_shelf(ShelfMode::NewTrack, effects) {
            self.bands.show_side(SidePanel::Shelf);
        }
    }

    /// One file of `sf2_batch` was answered: after the last, the status line says what came
    /// of them all.
    fn sf2_answered(&mut self) {
        let Some(batch) = &mut self.sf2_batch else {
            return;
        };
        batch.waiting = batch.waiting.saturating_sub(1);
        if batch.waiting > 0 {
            return;
        }
        let Some(batch) = self.sf2_batch.take() else {
            return;
        };
        let skipped = batch.skipped;
        self.notice = match (batch.added.len(), batch.added.into_iter().next()) {
            (1, Some((file, presets, kits))) => Some(StatusMessage::Sf2Added {
                file,
                presets,
                kits,
                skipped,
            }),
            (added, Some((first, _, _))) => Some(StatusMessage::Sf2AddedMany {
                added: added as u32,
                first,
                skipped,
            }),
            (_, None) => batch
                .unreadable
                .map(|file| StatusMessage::Sf2Unreadable { file }),
        };
    }

    fn toggle_band(&mut self, band: Band) {
        let mixer_was_open = self.mixer_is_open();
        let fold = self.bands.toggle(band_of(band));
        // Said once as the mixer opens; a band folded for it is said instead.
        if !mixer_was_open && self.mixer_is_open() {
            self.notice = (self.play.mixer_passes_by()).or_else(|| self.play.automation_moving());
        }
        if let Some(fold) = fold {
            let folded = bottom_band(fold.band);
            self.notice = Some(match fold.why {
                FoldWhy::Third => StatusMessage::BandFoldedThird {
                    opened: band,
                    folded,
                },
                FoldWhy::TooLow => StatusMessage::BandFoldedToOpen {
                    opened: band,
                    folded,
                },
            });
        }
    }

    /// A song was opened: says so when it uses sounds this PC does not have (spec 6).
    /// Puts what `play` gives into the status line; `None` leaves the line as it is.
    fn say(&mut self, play: impl FnOnce(&mut Play) -> Option<StatusMessage>) {
        if let Some(n) = play(&mut self.play) {
            self.notice = Some(n);
        }
    }

    /// A click on a clip made a vocal track the selected one: with no input, says so as a
    /// click on its header does.
    fn no_input_if_vocal_selected(&mut self, before: Option<meloet_model::TrackId>) {
        let now = self.play.selected_vocal();
        if now.is_some_and(|v| before != Some(v)) && !self.has_input() {
            self.notice = Some(StatusMessage::NoInput);
        }
    }

    #[cfg(test)]
    pub(super) fn say_missing(&mut self) {
        self.say_missing_but(&[]);
    }

    /// A song was opened: says so when it uses sounds this PC does not have (spec 6), but not
    /// of the SF2 and SFZ files of `adding`, which come from the song's pack, nor
    /// of tracks that sound from a baked sound that came in it.
    pub(super) fn say_missing_but(&mut self, adding: &[String]) {
        let library = self.library_view();
        let sounds = self.play.available_sounds();
        let ids: Vec<meloet_model::TrackId> =
            self.play.song().doc.tracks.iter().map(|t| t.id).collect();
        let packed: Vec<meloet_model::TrackId> = (ids.into_iter())
            .filter(|t| self.play.packed_holds(*t))
            .collect();
        let doc = &self.play.song().doc;
        let pack = (doc.tracks.iter())
            .filter(|t| {
                added::stand_in(&t.instrument, &library, &sounds) == Some(StandIn::PackMissing)
            })
            .count() as u32;
        let mut missing = added::missing(doc, &library, self.plugins.home());
        missing.retain(|m| match m {
            MissingView::Sf2 { file, .. } | MissingView::Sfz { file, .. } => !adding.contains(file),
            _ => true,
        });
        let scanning = matches!(self.plugins.view().scan, ScanView::Running { .. });
        let plugin = (missing.iter()).find_map(|m| match m {
            MissingView::Plugin {
                key,
                name,
                role: PluginRole::Instrument,
                ..
            } if !scanning => Some((key.clone(), name.clone())),
            _ => None,
        });
        if pack > 0 {
            self.notice = Some(StatusMessage::SoundsMissing { tracks: pack });
        } else if let Some(MissingView::Sf2 { file, tracks }) = missing.first().cloned() {
            self.notice = Some(StatusMessage::Sf2Missing { file, tracks });
        } else if let Some((name, tracks)) = plugin.and_then(|(key, name)| {
            let tracks = (doc.tracks.iter())
                .filter(|t| matches!(&t.instrument, InstrumentRef::Plugin(p) if *p.key == *key))
                .filter(|t| !packed.contains(&t.id))
                .count() as u32;
            (tracks > 0).then_some((name, tracks))
        }) {
            self.notice = Some(StatusMessage::PluginMissing { name, tracks });
        } else if let Some((file, tracks)) = missing.into_iter().find_map(|m| match m {
            MissingView::Sfz { file, tracks } => Some((file, tracks)),
            _ => None,
        }) {
            self.notice = Some(StatusMessage::SfzMissing { file, tracks });
        }
    }

    /// Lays the bands out for the window as it is now. A band folded here was folded because
    /// the window, in px at 100 %, got lower.
    fn fit_window(&mut self) {
        if let Some(band) = self.fit_bands() {
            self.notice = Some(StatusMessage::BandFoldedWindowLow { band });
        }
    }

    /// Lays the bands out for the window and the zoom as they are now. Returns the band folded.
    fn fit_bands(&mut self) -> Option<Band> {
        self.bands
            .set_window(window(self.viewport, self.scale))
            .map(bottom_band)
    }

    /// The smallest window at this zoom fits the screen. 100 is the smallest zoom there is, so
    /// it always counts as fitting; so does everything while the screen is not known.
    fn scale_fits(&self, percent: u16) -> bool {
        let min = layout::min_window(percent);
        percent == SCALES[0]
            || self.screen.is_none_or(|(width, height)| {
                min.width <= f64::from(width) && min.height <= f64::from(height)
            })
    }

    fn lower_scale_for_screen(&mut self, effects: &mut Vec<Effect>) {
        if self.scale_fits(self.scale) {
            return;
        }
        let from = self.scale;
        let fitting = SCALES
            .iter()
            .rev()
            .find(|&&s| s < from && self.scale_fits(s));
        self.scale = fitting.copied().unwrap_or(SCALES[0]);
        self.notice = Some(StatusMessage::ScaleLoweredForScreen {
            from,
            to: self.scale,
        });
        self.fit_window();
        effects.push(Effect::SaveSettings(self.settings()));
    }

    fn choose(&mut self, output: String, effects: &mut Vec<Effect>) {
        self.chosen_name = self.endpoint(&output).map(|e| e.name.clone());
        self.chosen = Some(output);
        self.chosen_was_ready = false;
        self.failed = None;
        self.audio_gave_up = false;
        self.preview = None;
        effects.push(Effect::SaveSettings(self.settings()));
    }

    /// Brings everything that follows from the rest back in line, and asks for the stream the
    /// state now calls for.
    fn settle(&mut self, effects: &mut Vec<Effect>) {
        if !self.chooser_shown() {
            self.highlighted = None;
        } else if self
            .highlighted
            .as_ref()
            .is_none_or(|id| self.choosable(id).is_none())
        {
            self.highlighted = self
                .outputs()
                .iter()
                .find(|e| is_choosable(e))
                .map(|e| e.id.clone());
        }

        let previewing = self.chooser_shown() || self.dialog.is_some();
        if self
            .preview
            .as_ref()
            .is_some_and(|id| !previewing || self.choosable(id).is_none())
        {
            self.preview = None;
        }

        if let Some(name) = self.chosen_endpoint().map(|e| e.name.clone()) {
            self.chosen_name = Some(name);
        }
        if self.chosen_ready() {
            self.chosen_was_ready = true;
        }

        let target = self
            .preview
            .as_ref()
            .and_then(|id| self.choosable(id))
            .or_else(|| self.chosen_endpoint().filter(|_| self.chosen_ready()))
            .and_then(|e| e.node_name.clone())
            .filter(|node| self.failed.as_ref() != Some(node))
            .filter(|_| !self.audio_system_down);
        if target != self.wanted {
            // The sound goes somewhere else, or nowhere: nothing is auditioned across that.
            self.play.end_audition(effects);
            match &target {
                Some(node_name) => effects.push(Effect::OpenOutput {
                    node_name: node_name.clone(),
                }),
                None => effects.push(Effect::CloseOutput),
            }
            self.wanted = target;
            self.open = None;
            self.actual_frames = None;
            self.latencies.clear();
            self.xruns = 0;
            self.freeze_stream_anew();
            self.input_reset(effects);
        }
    }

    /// Says that the PC fixes the buffer when a song was opened and when the fixed size changed
    /// (spec 6). Only for the chosen output's stream, not for a test tone on another one.
    fn watch_buffer(&mut self) {
        if self.chosen.is_none() || self.preview.is_some() {
            return;
        }
        let (Some(actual), Some(rate)) = (
            self.actual_frames,
            self.open.as_ref().map(|o| o.sample_rate),
        ) else {
            return;
        };
        let forced = self.devices.as_ref().and_then(|d| d.clock.force_quantum);
        let requested = self.sound.buffer;
        let fixed = (actual != requested && forced == Some(actual)).then_some(actual);
        if fixed.is_some() && (self.buffer_unsaid || fixed != self.buffer_fixed_seen) {
            self.notice = Some(StatusMessage::BufferFixed {
                actual,
                requested,
                latency_ms: estimate_ms(actual, rate),
                latency_ms_at_requested: estimate_ms(requested, rate),
            });
        }
        self.buffer_unsaid = false;
        self.buffer_fixed_seen = fixed;
    }

    fn settings(&self) -> Box<Settings> {
        Box::new(Settings {
            output: self.chosen.clone(),
            output_name: self.chosen_name.clone(),
            scale: self.scale,
            theme: self.theme,
            note_glow: self.note_glow,
            export_artist: self.export.artist().to_owned(),
            metronome: self.play.metronome(),
            click: self.play.click_settings(),
            count_in_bars: self.play.count_in_bars(),
            velocity_fixed: self.velocity_fixed.on,
            fixed_velocity: self.velocity_fixed.value,
            overdub: self.play.overdub(),
            ai_link: self.ai.on,
            check_updates: self.check_updates,
            favorites: self.favorites.clone(),
            plugin_places: self.plugins.added_places().to_vec(),
            shelf: self.catalog.settings().clone(),
            sound: self.sound.clone(),
            pack_fetch: self.pack.wanted,
            spectrum: self.spectrum,
            lyrics: self.lyrics,
            chords_lane: self.chords_lane,
            shortcuts: self.shortcuts.clone(),
            language: self.language,
            tuner: self.tuner,
            panes: self.bands.chosen(),
            materials: self.material_settings(),
            eq_spectrum: self.eq_spectrum,
            midi_clock: self.outside.clock.clone(),
            render_threads: self.render_threads,
            startup_commands: self.startup.settings(),
        })
    }

    /// The plugins of the song that sound, by the ticket each was loaded under.
    pub fn plugin_tickets(&self) -> Vec<(PluginPlace, u64)> {
        self.play.plugin_tickets()
    }

    /// The parameters of the plugin the parameters panel shows, when `table` is still the
    /// number of its table.
    pub fn plugin_params(&self, table: u32) -> Option<ParamTable> {
        self.play.plugin_params(table)
    }

    /// When an [`Input::Tick`] is wanted next, as the time given with `set_now`: a window
    /// that is slow to open is said then, or parameter values held back are sent.
    pub fn wake_at_us(&self) -> Option<u64> {
        let waits = match self.batch_due_us() {
            Some(due) => Some(due),
            None => [
                self.fader_wake_us(),
                self.knob_wake_us(),
                self.states_due_us(),
            ]
            .into_iter()
            .flatten()
            .min(),
        };
        [
            self.play.wake_at_us(),
            waits,
            self.material_wake_us(),
            self.startup.wait_until_us(),
        ]
        .into_iter()
        .flatten()
        .min()
    }

    /// A sample plays: [`Input::Tick`] is wanted now and then, to end it.
    pub fn sample_playing(&self) -> bool {
        self.play.sample_playing()
    }

    /// The instruments, the play target and the mixer, for an engine that has none yet.
    pub fn engine_seats(&mut self) -> Vec<EngineOp> {
        self.play.engine_seats()
    }

    /// The engine's track of each track of the song, in the order of the song.
    pub fn track_seats(&self) -> Vec<Option<usize>> {
        self.play.track_seats()
    }

    /// The engine's bus of each folder of the song, in the order of the folders.
    pub fn folder_seats(&self) -> Vec<Option<usize>> {
        self.play.folder_seats()
    }

    /// How many returns after B there are up to the last one the song has.
    pub fn returns_past_b(&self) -> u8 {
        let last = self.play.song().doc.returns.lettered().last();
        last.map_or(0, |(bus, _)| bus.index().saturating_sub(1) as u8)
    }

    /// The velocity every key played takes now, if it is fixed.
    pub fn fixed_velocity(&self) -> Option<u8> {
        self.velocity_fixed.on.then_some(self.velocity_fixed.value)
    }

    /// No clip has been in the song yet, the chosen output plays, nothing is being recorded, and
    /// no other hint is up.
    fn empty_hint(&self) -> bool {
        self.hint.is_none()
            && !self.empty_dismissed
            && self.open.is_some()
            && self.preview.is_none()
            && !self.chooser_shown()
            && !self.play.is_recording()
            && !self.play.had_clip()
    }

    fn outputs(&self) -> &[Endpoint] {
        self.devices.as_ref().map_or(&[], |d| &d.outputs)
    }

    fn endpoint(&self, id: &str) -> Option<&Endpoint> {
        self.outputs().iter().find(|e| e.id == id)
    }

    fn choosable(&self, id: &str) -> Option<&Endpoint> {
        self.endpoint(id).filter(|e| is_choosable(e))
    }

    fn chosen_endpoint(&self) -> Option<&Endpoint> {
        self.endpoint(self.chosen.as_deref()?)
    }

    fn chosen_ready(&self) -> bool {
        self.chosen_endpoint()
            .is_some_and(|e| is_choosable(e) && e.availability != meloet_devices::Availability::No)
    }

    fn chosen_state(&self) -> Option<ChosenState> {
        self.chosen.as_ref()?;
        self.devices.as_ref()?;
        Some(if self.chosen_ready() {
            ChosenState::Ready
        } else if self.chosen_was_ready {
            ChosenState::Missing
        } else {
            ChosenState::NotPlugged
        })
    }

    /// The keyboard played last; before any key, the one plugged in last.
    fn active_keyboard(&self) -> Option<&Keyboard> {
        self.played
            .as_ref()
            .and_then(|id| self.all_keyboards().find(|k| &k.id == id))
            .or_else(|| self.all_keyboards().last())
    }

    fn chooser_shown(&self) -> bool {
        self.chosen.is_none() && self.all_keyboards().next().is_some()
    }

    /// Esc in the sound settings: from 「くわしい設定」 back to the first page, from the first page closed (the draft is dropped).
    fn settings_back(&mut self) -> bool {
        match &mut self.dialog {
            Some(dialog) if dialog.advanced_open => dialog.advanced_open = false,
            Some(_) => self.dialog = None,
            None => return false,
        }
        true
    }
}

fn estimate_ms(frames: u32, sample_rate: u32) -> f32 {
    LATENCY_BUFFERS * frames as f32 / sample_rate.max(1) as f32 * 1000.0
}

/// meloet can play through it without changing a PC-wide setting: it has a node, and the PC has
/// its Route on now (an endpoint without a Route counts as on).
fn is_choosable(endpoint: &Endpoint) -> bool {
    endpoint.unusable().is_none()
}

/// The viewport is CSS px; the band rules work in px at 100 %.
fn window(viewport: (f32, f32), scale: u16) -> WindowSize {
    let factor = 100.0 / f64::from(scale);
    WindowSize {
        width: f64::from(viewport.0) * factor,
        height: f64::from(viewport.1) * factor,
    }
}

fn band_of(band: Band) -> layout::Band {
    match band {
        Band::PianoRoll => BottomBand::PianoRoll.into(),
        Band::Mixer => BottomBand::Mixer.into(),
        Band::History => BottomBand::History.into(),
        Band::Shelf => SidePanel::Shelf.into(),
        Band::Params => SidePanel::Params.into(),
    }
}

fn bottom_band(band: BottomBand) -> Band {
    match band {
        BottomBand::PianoRoll => Band::PianoRoll,
        BottomBand::Mixer => Band::Mixer,
        BottomBand::History => Band::History,
    }
}

fn sf2_keys(info: &Sf2Info) -> impl Iterator<Item = Sf2Key> + '_ {
    let file: Arc<str> = info.file.as_str().into();
    info.presets.iter().map(move |p| Sf2Key {
        file: file.clone(),
        bank: p.bank,
        program: p.program,
    })
}

pub(crate) fn model_vocal_input(input: meloet_protocol::VocalInput) -> VocalInput {
    match input {
        meloet_protocol::VocalInput::Mono1 => VocalInput::Mono1,
        meloet_protocol::VocalInput::Mono2 => VocalInput::Mono2,
        meloet_protocol::VocalInput::Stereo12 => VocalInput::Stereo12,
    }
}

pub(crate) fn vocal_input_view(input: VocalInput) -> meloet_protocol::VocalInput {
    match input {
        VocalInput::Mono1 => meloet_protocol::VocalInput::Mono1,
        VocalInput::Mono2 => meloet_protocol::VocalInput::Mono2,
        VocalInput::Stereo12 => meloet_protocol::VocalInput::Stereo12,
    }
}

/// The notices that answer "show me": the summary of a mixer just opened (it names the
/// stopped plugins itself) and the word of a plugin's window just opened.
fn asked_to_see(notice: &StatusMessage) -> bool {
    matches!(
        notice,
        StatusMessage::MixerPassesBy { .. }
            | StatusMessage::PluginWindowsOpen { .. }
            | StatusMessage::PluginWindowLarge { .. }
    )
}

#[cfg(test)]
pub(crate) mod added_tests;
#[cfg(test)]
mod audio_tests;
#[cfg(test)]
mod click_tests;
#[cfg(test)]
mod input_level_tests;
#[cfg(test)]
mod language_tests;
#[cfg(test)]
mod midi_import_tests;
#[cfg(test)]
mod mono_tests;
#[cfg(test)]
mod pack_tests;
#[cfg(test)]
mod packed_tests;
#[cfg(test)]
mod panes_tests;
#[cfg(test)]
mod plugin_tests;
#[cfg(test)]
mod settings_and_old_ids_tests;
#[cfg(test)]
mod sfz_tests;
#[cfg(test)]
mod shortcuts_tests;
#[cfg(test)]
mod speed;
#[cfg(test)]
mod startup_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tooloud_tests;
#[cfg(test)]
mod tuner_tests;
#[cfg(test)]
mod typed_tests;
#[cfg(test)]
mod unadd_tests;
#[cfg(test)]
mod vocal_tests;
