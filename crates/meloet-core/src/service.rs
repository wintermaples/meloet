//! The moving part: the threads around the pure rules.
//!
//! Only the core thread changes the state. The MIDI thread, the device watcher and the
//! telemetry thread send it what they learn over one channel. The core thread owns the MIDI
//! input and the device watcher, and starts them again when they stop by themselves.

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicI16, AtomicU8, AtomicU16, AtomicU64, Ordering::Relaxed};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use meloet_analysis::live::{Analysis, Readings};
use meloet_devices::{DeviceWatcher, DevicesError, DevicesEvent};
use meloet_engine::{
    AudioOutput, Chord, Engine, EngineCommand, EngineConfig, EngineHandle, EngineMeters,
    Instrument, InstrumentEvent, LatencyRecord, MidiFeed, MidiIn, OutputTarget, Recorded,
    RunningOutput, Sequence, TrackSet, TransportClock, monotonic_us, stream_ring,
};
use meloet_midi::{MidiEvent, MidiInput, MidiMessage, MidiOptions, MidiOutput, MidiSink};
use meloet_model::TempoMap;
use meloet_model::mixer::with_plugin_state;
use meloet_model::record::{HeldControls, RecEventKind};
use meloet_model::{
    BuiltinInstrument, InstrumentGroup, InstrumentRef, PluginOutputs, PluginPlace, Song,
};
use meloet_plugin::wire::Notice;
use meloet_plugin::{HostKind, PluginKey, PluginRole, ScanCache};
use meloet_protocol::{
    Command, Event, HistoryRow, KeysCommand, LiveNotesSnapshot, ParamTable, Snapshot,
    TELEMETRY_NO_VALUE, Telemetry, TransportCommand, TransportReading, TransportState,
};
use meloet_songfile::recovery;
use meloet_sound::phrases::{self, PhrasePlayer};
use meloet_sound::sampler::{LoadError, SampleBank};
use meloet_soundfiles::Library;
use meloet_soundfiles::fetch::{Fetcher, PackNews};
use meloet_soundfiles::sf2store::{self, Sf2Done, Sf2Store};

use crate::ai::{
    AiAnswer, AiAsk, AiLevels, AiMeasure, AiOutputLevels, AiOutputsMeasure, AiRefusal, AiRender,
    AiRendered, AiSong, AiSwitch,
};
use crate::audiofiles::keeper::AudioNews;
use crate::audiofiles::{AudioStore, Settling};
use crate::exporting::{CaptureProblem, ExportAsk, ExportNews};
use crate::feed::mixbook::{self, MixBook};
use crate::feed::{EngineOp, Spot, VoiceSpec, auto_lanes, click_command, sequence_event};
use crate::hub::{Hub, MessageSink, TelemetrySink};
use crate::instruments;
use crate::made::{MadeKey, MadePlan, only_audio_differs, seat_audio};
use crate::maker::{MadeNews, Maker};
#[cfg(feature = "dev-hooks")]
use crate::measure::{self, KeyToSound, MemoryLog, PluginLog};
use crate::pcm::{FeedClip, PcmStore};
use crate::play::{
    AUDITION_SEAT, Heard, HeardRun, HeldNow, MAX_TRACKS, Played, PlayedAt, PlugState, RecordReport,
};
use crate::plugins::hosts::{
    DEFAULT_GEOMETRY, HostError, HostNews, HostOptions, Hosts, LoadSpec, Loaded, ParamNow,
    PresetAsk, PresetSaid, SlotId, StartState, output_settings,
};
use crate::plugins::housed::{HousedEffect, HousedInstrument, Which};
use crate::plugins::scanner::Scanner;
use crate::plugins::{PluginOptions, ScanJob, ScanNews};
use crate::readahead::ReadAhead;
use crate::samplerstore::SamplerStore;
use crate::settings::{self, Settings};
use crate::state::{
    Effect, Input, Model, PackAsk, PackStart, PluginAsk, PluginSaid, RecoveryStart, SavePlace,
    SaveTo, retry_delay,
};
use crate::tooloud;

const TELEMETRY_TICK: Duration = Duration::from_micros(16_667);
/// How often at most the status line is told that the microphone is too loud.
const MIC_LOUD_EVERY: Duration = Duration::from_secs(3);
/// How long scanning waits for the screen at most (`PluginOptions::wait_for_screen`).
const SCAN_WAITS_FOR_SCREEN: Duration = Duration::from_secs(10);
/// How often the core thread reads the engine's reports while the transport moves.
const MOVING_TICK: Duration = Duration::from_millis(15);
/// How often the core thread looks at the engine's rings when no message wakes it.
const HOUSEKEEPING: Duration = Duration::from_millis(100);
/// How often it gives the engine the commands that wait for room in its ring
/// (`Audio::flush`): well under a block of 256 frames.
const FLUSH_TICK: Duration = Duration::from_millis(2);
/// -60 dBFS.
const SOUND_THRESHOLD: f32 = 0.001;
const LOAD_STEP: u16 = 10;
/// The song's loudness goes to the core thread when it moved by this much (0.01
/// LU) and the last went at least this long ago.
const SONG_LUFS_STEP: u16 = 5;
const SONG_LUFS_EVERY: Duration = Duration::from_millis(500);
/// As those, for how much louder the compared insert makes the sound (0.01 dB).
const COMPARE_STEP: u16 = 5;
const COMPARE_EVERY: Duration = Duration::from_millis(250);
/// A key-to-sound time above this is a key that waited for a stream, not a measurement.
const LATENCY_SANE_US: u64 = 1_000_000;
/// How long a save waits for the plugins of the song to say their states. One that has not
/// answered by then is saved with the last state the song knows of it.
const STATE_WAIT: Duration = Duration::from_secs(3);

#[derive(Debug, Clone)]
pub struct CoreOptions {
    /// Where `settings.json` lives. `None`: nothing is read or saved.
    pub config_dir: Option<PathBuf>,
    /// Where `key-to-sound.json` goes. `None`: nothing is recorded.
    #[cfg(feature = "dev-hooks")]
    pub measure_dir: Option<PathBuf>,
    /// `None`: no keyboard input.
    pub midi: Option<MidiOptions>,
    /// Watch the outputs and inputs (PipeWire).
    pub devices: bool,
    /// Allow opening an output stream.
    pub audio: bool,
    /// Where a song's first save makes its folder. `None`: the first save fails.
    pub songs_dir: Option<PathBuf>,
    /// Where the recovery file lives. `None`: none is read or written.
    pub state_dir: Option<PathBuf>,
    /// A pack in one folder used in place of the fetched one (`meloet_soundfiles::pinned_dir`). `None`
    /// and no `pack`: only the computed instruments sound.
    pub sounds_dir: Option<PathBuf>,
    /// Where the sound pack is fetched to, and from where. `None`: nothing is fetched.
    pub pack: Option<meloet_soundfiles::PackOptions>,
    /// Where 「新しい版をたしかめる」 looks. `None`: meloet never looks.
    pub updates: Option<crate::updates::Options>,
    /// `None`: no plugins; nothing is scanned and no process is started.
    pub plugins: Option<PluginOptions>,
    /// Where added SF2 files are copied to. `None`: none is listed, and none can be added.
    pub sf2_dir: Option<PathBuf>,
    /// Where what can be made again is kept (`$XDG_CACHE_HOME/meloet`): the peaks of the
    /// audio files in `peaks/`, the decoded and resampled audio in `audio/`. `None`:
    /// nothing is kept; only plain wav files at the rate of the stream sound, and no
    /// waveform is drawn.
    pub cache_dir: Option<PathBuf>,
    /// The PC's language: the screen's while the person chose none.
    pub pc_language: meloet_protocol::Language,
}

/// The pack as the start found it, and the thread that fetches it.
struct PackStarted {
    /// The instruments fetched before.
    found: Vec<(BuiltinInstrument, PathBuf)>,
    start: PackStart,
    fetcher: Fetcher,
}

impl PackStarted {
    /// `pinned`: what a pack in one folder has; those instruments are not fetched.
    fn look(
        options: &meloet_soundfiles::PackOptions,
        pinned: &[(BuiltinInstrument, PathBuf)],
        state_dir: Option<PathBuf>,
        tx: &Sender<Msg>,
    ) -> Option<PackStarted> {
        let catalog = meloet_soundfiles::fetch::start_catalog(
            &options.root,
            &options.built_in,
            &options.trust,
        )?;
        let mut covered: Vec<String> = pinned.iter().map(|(b, _)| b.name().to_owned()).collect();
        if !pinned.is_empty() {
            covered.push(meloet_soundfiles::catalog::COMMON_ID.to_owned());
        }
        let disk = meloet_soundfiles::fetch::Disk {
            root: options.root.clone(),
            covered,
        };
        let start = PackStart {
            instruments: catalog.instruments().collect(),
            outlook: disk.outlook(&catalog),
            pack_bytes: catalog.bytes(),
            place: meloet_soundfiles::fetch::shown(
                &options.root,
                meloet_os::dirs::home_dir().as_deref(),
            ),
        };
        let found = disk.instruments(&catalog);
        let mut fetch = meloet_soundfiles::fetch::Options::new(disk, state_dir);
        fetch.trust = options.trust.clone();
        fetch.online = options.online.clone();
        fetch.https_only = options.https_only;
        let tx = Mutex::new(tx.clone());
        let tell = move |news| {
            let _ = lock(&tx).send(Msg::Pack(news));
        };
        let fetcher = Fetcher::spawn(fetch, catalog, Box::new(tell))
            .inspect_err(|e| eprintln!("meloet: no thread to fetch the sound pack: {e}"))
            .ok()?;
        Some(PackStarted {
            found,
            start,
            fetcher,
        })
    }
}

/// What the core asks of the shell. Answer the windows with [`Core::song_file_picked`] and
/// [`Core::folder_picked`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShellRequest {
    /// The PC's open window for a song file, starting in `folder`.
    PickSongFile { folder: Option<PathBuf> },
    /// The PC's folder window, starting in `folder`.
    PickFolder { folder: Option<PathBuf> },
    /// The PC's save window ("名前をつけて保存"), starting in `folder` with `name` filled in:
    /// the name a save there gives the song. Answer with [`Core::save_as_picked`].
    PickSaveAs {
        folder: Option<PathBuf>,
        name: String,
    },
    /// End meloet: everything that had to be asked or saved is done.
    Exit,
    /// Show this file in the PC's file manager.
    ShowFile { path: PathBuf },
    /// The PC's folder window for a place to look for plugins in, starting in `folder`.
    /// Answer with [`Core::plugin_place_picked`].
    PickPluginPlace { folder: Option<PathBuf> },
    /// The PC's open window for an SF2 file, starting in `folder`. Answer with
    /// [`Core::sf2_picked`].
    PickSf2 { folder: Option<PathBuf> },
    /// The PC's open window for audio files (`AUDIO_EXTENSIONS`), starting in `folder`.
    /// `many`: more than one may be chosen. Answer with [`Core::audio_picked`].
    PickAudio { folder: Option<PathBuf>, many: bool },
    /// Where an export goes: the PC's save window, starting in `folder` with `name` filled
    /// in (what is there is written over, so the window asks), or with `folder_only` the
    /// folder window. Answer with [`Core::export_place_picked`].
    PickExportPlace {
        folder: Option<PathBuf>,
        name: String,
        folder_only: bool,
    },
    /// The PC's open window for a png or a jpg, the picture of an export's 「曲の情報」,
    /// starting in `folder`. Answer with [`Core::export_picture_picked`].
    PickExportPicture { folder: Option<PathBuf> },
    /// Open this address (`https://` only) in the PC's browser.
    OpenUrl { url: String },
    /// Open this file with the PC's own app for it (「PC のプレーヤーで聞く」).
    OpenFile { path: PathBuf },
    /// The PC's open window for the reference (`AUDIO_EXTENSIONS`), starting in `folder`.
    /// Answer with [`Core::reference_picked`].
    PickReference { folder: Option<PathBuf> },
    /// The PC's save window for a settings file, starting in `folder` with `name` filled in
    /// (what is there is written over, so the window asks). Answer with
    /// [`Core::settings_export_picked`].
    PickSettingsExport {
        folder: Option<PathBuf>,
        name: String,
    },
    /// The PC's open window for a settings file (`.json`), starting in `folder`. Answer with
    /// [`Core::settings_import_picked`].
    PickSettingsImport { folder: Option<PathBuf> },
    /// The PC's open window for a standard MIDI file (`.mid`, `.midi`), starting in
    /// `folder`. Answer with [`Core::midi_picked`].
    PickMidi { folder: Option<PathBuf> },
    /// The PC's folder window for a folder of the shelf's materials, starting in `folder`.
    /// Answer with [`Core::material_folder_picked`].
    PickMaterialFolder { folder: Option<PathBuf> },
    /// The PC's open window for an SFZ file, starting in `folder`. Answer with
    /// [`Core::sfz_picked`].
    PickSfz { folder: Option<PathBuf> },
}

/// Called on the core thread; must not wait for the main thread.
pub type ShellSink = Box<dyn Fn(ShellRequest) + Send>;

impl CoreOptions {
    /// Everything on, with the directories and the MIDI options the environment gives.
    pub fn from_env() -> CoreOptions {
        CoreOptions {
            config_dir: settings::config_dir(),
            #[cfg(feature = "dev-hooks")]
            measure_dir: measure::dir_from_env(),
            midi: Some(MidiOptions::from_env()),
            devices: true,
            audio: true,
            songs_dir: meloet_songfile::songs_dir(),
            state_dir: recovery::dir(),
            sounds_dir: meloet_soundfiles::pinned_dir(),
            pack: meloet_soundfiles::PackOptions::from_env(),
            updates: crate::updates::Options::from_env(settings::config_dir()),
            plugins: PluginOptions::from_env(),
            sf2_dir: sf2store::dir(),
            cache_dir: meloet_os::dirs::cache_dir(),
            pc_language: crate::language::of_pc(),
        }
    }

    /// No device and no file: only the rules and the hub.
    pub fn offline() -> CoreOptions {
        CoreOptions {
            config_dir: None,
            #[cfg(feature = "dev-hooks")]
            measure_dir: None,
            midi: None,
            devices: false,
            audio: false,
            songs_dir: None,
            state_dir: None,
            sounds_dir: None,
            pack: None,
            updates: None,
            plugins: None,
            sf2_dir: None,
            cache_dir: None,
            pc_language: meloet_protocol::Language::Ja,
        }
    }
}

enum Msg {
    /// The reply gets the rev after the input was handled.
    Input(Input, Option<Sender<u64>>),
    /// From the telemetry thread: frames per block of the stream of `epoch`.
    Frames {
        epoch: u64,
        actual: Option<u32>,
    },
    /// From the telemetry thread: the stream of `epoch` ended by itself.
    StreamLost {
        epoch: u64,
    },
    /// From the telemetry thread: xruns of the stream of `epoch` since it opened.
    Xruns {
        epoch: u64,
        count: u64,
    },
    /// The MIDI thread moved a keyboard's fader; the newest value is in `Shared::fader`.
    Fader,
    /// The MIDI thread saw a knob turned; what came is in `Shared::knobs`.
    Knobs,
    /// The MIDI thread ended by itself.
    MidiStopped {
        reason: String,
    },
    /// The device watcher lost PipeWire and ended.
    DevicesLost,
    LiveNotes(Sender<LiveNotesSnapshot>),
    TakeNotes(u32, Sender<Option<Vec<u8>>>),
    VoicePitch(u32, Sender<Option<Vec<u8>>>),
    /// From a thread that looked for the pitch of a take.
    Voice(crate::voice::VoiceKey, crate::voice::VoiceDone),
    /// From a thread that looked for the onsets of a take.
    Onsets(crate::onsets::OnsetKey, crate::onsets::OnsetsDone),
    /// From a thread that found the sung words of a take.
    Level(crate::level::LevelKey, crate::level::LevelDone),
    Lane(u32, Sender<Option<Vec<u8>>>),
    MadeCounts(Sender<MadeCounts>),
    PeaksPlace(u32, Sender<Option<crate::peaks::PeaksPlace>>),
    PcmStore(Arc<dyn PcmStore>),
    HistoryRows(u32, u32, Sender<Vec<HistoryRow>>),
    PluginParams(u32, Sender<Option<ParamTable>>),
    /// Told once the recovery file holds the song, or there was nothing to write.
    PcEnding(Sender<()>),
    /// From the thread that reads the sounds: the answer to [`Effect::LoadSound`].
    SoundRead {
        instrument: BuiltinInstrument,
        read: Result<Arc<SampleBank>, LoadError>,
    },
    /// From the thread that makes the audio of stretched clips.
    Made(MadeNews),
    /// From the thread that fetches the sound pack.
    Pack(PackNews),
    /// From the thread that looks for a new version of meloet.
    NewVersion(String),
    /// From the scanner's threads.
    Scan(ScanNews),
    /// The screen subscribed: its page is up.
    ScreenReady,
    /// From the thread of the plugin processes.
    Plugins(HostNews),
    /// From the thread of the plugin processes: the answer to [`Effect::LoadPlugin`] and to
    /// [`Effect::ReloadPlugin`].
    PluginLoaded {
        ticket: u64,
        loaded: Result<Loaded, HostError>,
    },
    /// From the thread that reads SF2 files.
    Sf2(Sf2Done),
    /// A look at the worker, for a test.
    #[cfg(test)]
    Peek(Box<dyn FnOnce(&mut Worker) + Send>),
    /// The AI link reads the song.
    AiSong(Sender<AiSong>),
    /// The AI link writes.
    Ai(AiAsk, Sender<AiAnswer>),
    /// The AI link measures: the job's id or why not, then its news on `news`.
    AiMeasure {
        ask: AiMeasure,
        news: Sender<ExportNews>,
        reply: Sender<Result<AiJob, AiRefusal>>,
    },
    /// The AI link measures the output sets of a plugin, as `AiMeasure` goes.
    AiMeasureOutputs {
        ask: AiOutputsMeasure,
        news: Sender<ExportNews>,
        reply: Sender<Result<AiJob, AiRefusal>>,
    },
    /// The AI link renders into files: the job's id or why not, then its news on `news`.
    AiRender {
        ask: AiRender,
        news: Sender<ExportNews>,
        reply: Sender<Result<AiJob, AiRefusal>>,
    },
    /// The AI link gives a measurement or a rendering up.
    AiDrop(u64),
    AiSwitch(AiSwitch),
    Stop,
    /// From the thread that reads the pieces of the song's own sounds.
    Piece(
        crate::samplerstore::PieceKey,
        Result<Arc<crate::samplerstore::Piece>, String>,
    ),
}

/// What the MIDI thread and the PC keyboard (on the core thread) write, and the telemetry
/// thread reads.
#[derive(Default)]
struct Held {
    /// The keyboards by number, and what each holds of the controllers.
    sources: sources::KeySources,
    keys_low: AtomicU64,
    keys_high: AtomicU64,
    last_velocity: AtomicU8,
    sustain: AtomicU8,
    modulation: AtomicU8,
    bend: AtomicI16,
}

impl Held {
    fn controls(&self) -> HeldControls {
        HeldControls {
            sustain: self.sustain.load(Relaxed),
            bend: self.bend.load(Relaxed),
            modulation: self.modulation.load(Relaxed),
        }
    }

    fn now(&self) -> HeldNow {
        let keys = u128::from(self.keys_low.load(Relaxed))
            | u128::from(self.keys_high.load(Relaxed)) << 64;
        HeldNow {
            keys,
            controls: self.controls(),
        }
    }

    fn note(&self, event: MidiEvent) {
        let key = |note: u8| {
            let cell = if note < 64 {
                &self.keys_low
            } else {
                &self.keys_high
            };
            (cell, 1u64 << (note % 64))
        };
        match event {
            MidiEvent::NoteOn { note, velocity } => {
                let (cell, bit) = key(note.min(127));
                cell.fetch_or(bit, Relaxed);
                self.last_velocity.store(velocity, Relaxed);
            }
            MidiEvent::NoteOff { note, .. } => {
                let (cell, bit) = key(note.min(127));
                cell.fetch_and(!bit, Relaxed);
            }
            MidiEvent::Control {
                controller: 64,
                value,
            } => self.sustain.store(value, Relaxed),
            MidiEvent::Control {
                controller: 1,
                value,
            } => self.modulation.store(value, Relaxed),
            MidiEvent::Control { .. } => {}
            MidiEvent::PitchBend { value } => self.bend.store(value, Relaxed),
        }
    }

    fn release_all(&self) {
        self.keys_low.store(0, Relaxed);
        self.keys_high.store(0, Relaxed);
        self.sustain.store(0, Relaxed);
        self.modulation.store(0, Relaxed);
        self.bend.store(0, Relaxed);
    }
}

/// What the core thread writes about the stream, for the MIDI and the telemetry thread.
#[derive(Default)]
struct StreamFacts {
    open: AtomicBool,
    /// Goes up at every open and close, so a late report about an older stream can be told.
    epoch: AtomicU64,
    /// `EngineMeters::callbacks` when the stream was opened.
    callbacks_at_open: AtomicU64,
    /// `EngineMeters::streams_lost` when the stream was opened.
    lost_at_open: AtomicU64,
    /// `EngineMeters::xruns` when the stream was opened.
    xruns_at_open: AtomicU64,
    /// The engine's track of each track of the song, in the order of the song: the meters go
    /// to the screen in that order. Only the core thread and the telemetry thread lock it.
    track_seats: Mutex<Vec<Option<usize>>>,
    /// The engine's bus of each folder of the song, as `track_seats`.
    folder_seats: Mutex<Vec<Option<usize>>>,
    /// How many returns after B the meters go to the screen for: up to the
    /// last one the song has.
    returns_past_b: std::sync::atomic::AtomicU8,
    /// The core thread wants one `SoundHeard`.
    wants_sound: AtomicBool,
    /// The core thread wants one `KeyWhileLoading`.
    wants_loading_key: AtomicBool,
}

struct Shared {
    held: Held,
    /// The velocity every NoteOn played takes; 0 while not fixed. The core thread writes it,
    /// the MIDI thread reads it.
    fixed_velocity: AtomicU8,
    stream: StreamFacts,
    stop: AtomicBool,
    /// The engine's clock; a new one when the engine is made anew.
    clock: Mutex<Arc<TransportClock>>,
    /// The tempo map the engine was last sent and its number, for the meter thread to read
    /// the clock with.
    tempo_map: Mutex<(Arc<TempoMap>, u32)>,
    shell: Mutex<Option<ShellSink>>,
    /// The newest value of a keyboard's fader that the core thread has not read yet, or
    /// [`NO_FADER`]. Many moves of the fader are one [`Msg::Fader`] while the core is busy.
    fader: AtomicU16,
    /// The open input's meters and the vocal tracks they are read for. The core thread
    /// writes it, the telemetry thread reads it.
    mics: Mutex<Option<input::MicFacts>>,
    /// The PC keyboard was played or turned off since the MIDI thread last said which
    /// keyboard is played: it says so at its next key, even of the same keyboard.
    typed_played: AtomicBool,
    /// 「1 音ずつ」 is on: every key played is also said to the core thread
    /// ([`Input::StepKey`]). The core thread writes it.
    step_input: AtomicBool,
    /// The keyboard knobs: the core thread writes which are tied, the MIDI thread their
    /// values.
    knobs: ties::KnobWatch,
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

struct Running {
    core: JoinHandle<()>,
    telemetry: JoinHandle<()>,
}

/// [`Core::made_counts`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MadeCounts {
    /// Audio that clips need and that is not made yet (`Maker::waiting`).
    pub waiting: usize,
    /// Made audio that clips of the song play now.
    pub playing: usize,
    /// Times made audio came in, or went, over what a track was sounding
    /// (`ReadStats::splices`).
    pub splices: u64,
}

pub struct Core {
    hub: Arc<Hub>,
    tx: Sender<Msg>,
    shared: Arc<Shared>,
    running: Mutex<Option<Running>>,
}

impl Core {
    /// Starts the threads. A part that cannot start (no ALSA sequencer, no PipeWire) is left
    /// out: it never shows up in the state, and the rest works.
    pub fn start(options: CoreOptions) -> Core {
        let settings = options
            .config_dir
            .as_deref()
            .map_or_else(Settings::default, settings::load);
        let (tx, rx) = mpsc::channel();
        let pinned = options
            .sounds_dir
            .as_deref()
            .map_or_else(Vec::new, meloet_soundfiles::read_pinned);
        let pack = options
            .pack
            .as_ref()
            .and_then(|pack| PackStarted::look(pack, &pinned, options.state_dir.clone(), &tx));
        let library = {
            let tx = tx.clone();
            let done = move |instrument, read| {
                let _ = tx.send(Msg::SoundRead { instrument, read });
            };
            let mut files = pinned;
            files.extend(pack.as_ref().map_or_else(Vec::new, |p| p.found.clone()));
            Library::open(files, Box::new(done))
        };
        let sf2 = {
            let tx = Mutex::new(tx.clone());
            let done = move |done| {
                let _ = lock(&tx).send(Msg::Sf2(done));
            };
            Sf2Store::open(options.sf2_dir.clone(), Box::new(done))
        };
        let wishes = (settings.sound.buffer, settings.sound.sample_rate);
        let workers = crate::render_threads::chosen(settings.render_threads);
        let mut model = Model::new(settings)
            .with_pc_language(options.pc_language)
            .with_sounds(library.installed());
        let mut fetcher = None;
        if let Some(pack) = pack {
            model = model.with_pack(pack.start);
            fetcher = Some(pack.fetcher);
        }
        let mut model = model
            .with_sf2(sf2.files().to_vec())
            .with_sfz(sf2.sfz_files().to_vec())
            .with_cache_dir(options.cache_dir.clone())
            .with_export_dirs(crate::exporting::ExportDirs {
                home: meloet_os::dirs::home_dir(),
                usual: options.songs_dir.clone(),
            })
            .with_song_places(
                options.songs_dir.clone(),
                (options.state_dir.as_deref()).map_or_else(Vec::new, crate::recent::load),
            )
            .with_user_presets(
                (options.config_dir.as_deref()).map_or_else(Default::default, crate::presets::load),
            )
            .with_plugin_favorites(
                (options.config_dir.as_deref())
                    .map_or_else(Default::default, crate::plugin_favorites::load),
            )
            .with_templates(
                (options.config_dir.as_deref())
                    .map_or_else(Default::default, crate::templates::load),
            )
            .with_macros(
                (options.config_dir.as_deref()).map_or_else(Default::default, crate::macros::load),
            );
        let audio_store = Arc::new(
            crate::audiofiles::AudioStore::new(options.state_dir.clone())
                .with_cache(options.cache_dir.clone()),
        );
        let keeper = {
            let tx = tx.clone();
            let tell = move |news| {
                let _ = tx.send(Msg::Input(Input::Audio(news), None));
            };
            crate::audiofiles::keeper::Keeper::spawn(audio_store.clone(), tell)
                .inspect_err(|e| eprintln!("meloet: no thread for the audio files: {e}"))
                .ok()
        };
        let maker = {
            let tx = tx.clone();
            let tell = move |news| {
                let _ = tx.send(Msg::Made(news));
            };
            Maker::spawn(audio_store.clone(), tell)
                .inspect_err(|e| eprintln!("meloet: no thread to make audio for clips: {e}"))
                .ok()
        };
        // For the measurements that need a loop with no cable: the monitor of this sink is
        // the input.
        #[cfg(feature = "dev-hooks")]
        if let Some(sink) = std::env::var("MELOET_INPUT_SINK_MONITOR")
            .ok()
            .filter(|s| !s.is_empty())
        {
            model = model.with_input_stand_in(&sink);
        }
        model.set_uid_seed(recovery::now_ms() ^ u64::from(std::process::id()) << 40);
        let wine = options.plugins.as_ref().and_then(|p| p.wine.clone());
        if let Some(plugin_options) = &options.plugins {
            model = model.with_plugin_places(plugin_options.usual_places.clone());
        }
        model = model.with_wine(wine.clone());
        let startup = {
            let tx = Mutex::new(tx.clone());
            let startup_options = crate::startup::StartupOptions {
                state_dir: options.state_dir.clone(),
                wine,
            };
            crate::startup::Startup::new(startup_options, move |news| {
                let _ = lock(&tx).send(Msg::Input(Input::Startup(news), None));
            })
        };
        let hub = Arc::new(Hub::new(model.view()));
        let parts = Engine::new(EngineConfig {
            sample_rate: 48_000,
            max_tracks: MAX_TRACKS,
            workers,
            ..EngineConfig::default()
        });
        let shared = Arc::new(Shared {
            held: Held::default(),
            fixed_velocity: AtomicU8::new(model.fixed_velocity().unwrap_or(0)),
            stream: StreamFacts::default(),
            stop: AtomicBool::new(false),
            clock: Mutex::new(parts.handle.clock().clone()),
            tempo_map: Mutex::new(map_of(&parts.handle)),
            shell: Mutex::new(None),
            fader: AtomicU16::new(NO_FADER),
            mics: Mutex::new(None),
            typed_played: AtomicBool::new(false),
            step_input: AtomicBool::new(false),
            knobs: ties::KnobWatch::default(),
        });
        let meters = parts.handle.meters().clone();
        *lock(&shared.stream.track_seats) = model.track_seats();
        *lock(&shared.stream.folder_seats) = model.folder_seats();
        (shared.stream.returns_past_b).store(model.returns_past_b(), Relaxed);

        let links = Links {
            hub: hub.clone(),
            shared: shared.clone(),
            tx: tx.clone(),
        };
        let plugins = options.plugins.as_ref().map(|plugin_options| {
            if let Some(wine) = &plugin_options.wine {
                wine.sweep_stale();
            }
            let scan_tx = Mutex::new(tx.clone());
            let scanner = Scanner::start(plugin_options, move |news| {
                let _ = lock(&scan_tx).send(Msg::Scan(news));
            });
            let host_tx = tx.clone();
            let host_options = HostOptions {
                exe: plugin_options.host_exe.clone(),
                env: plugin_options.child_env.clone(),
                geometry: DEFAULT_GEOMETRY,
                wine: plugin_options.wine.clone(),
            };
            let hosts = Hosts::start(host_options.clone(), move |news| {
                let _ = host_tx.send(Msg::Plugins(news));
            });
            let dir = plugin_options.cache_dir.as_deref();
            let mut cache = dir.map_or_else(ScanCache::default, ScanCache::load);
            // Without Wine the Windows plugins found before are not offered, as they cannot load.
            if plugin_options.wine.is_none() {
                cache.bundles.retain(|bundle| bundle.host.is_native());
            }
            let (gone_tx, gone_rx) = mpsc::channel();
            PluginSide {
                scanner,
                hosts,
                options: host_options,
                start: Some(Input::PluginsStart {
                    cache: Box::new(cache),
                    first: !dir.is_some_and(ScanCache::is_saved),
                }),
                held: plugin_options.wait_for_screen.then(Vec::new),
                ready: HashMap::new(),
                ids: HashMap::new(),
                gone_tx,
                gone_rx,
            }
        });
        // Sends to outside devices only where keyboards are listened to.
        let midi_out = options.midi.as_ref().and_then(|_| {
            MidiOutput::start()
                .inspect_err(|e| eprintln!("meloet: no MIDI output: {e}"))
                .ok()
        });
        let midi = options.midi.and_then(|midi_options| {
            MidiInput::start_boxed(midi_options.clone(), links.midi_sink(parts.midi_in))
                .inspect_err(|(e, _)| eprintln!("meloet: no keyboard input: {e}"))
                .ok()
                .map(|input| Midi {
                    options: midi_options,
                    state: MidiState::Running(input),
                })
        });
        // Without PipeWire at start, it is tried again quietly on the core thread: nothing has
        // stopped, so nothing is said.
        let devices = options.devices.then(|| match links.device_watcher() {
            Ok(watcher) => DevicesState::Running { _watcher: watcher },
            Err(_) => DevicesState::Waiting {
                attempt: 1,
                at: Instant::now(),
            },
        });

        let mut audio = Audio::new(
            parts.engine,
            parts.handle,
            options.audio,
            library,
            sf2,
            model.engine_seats(),
            wishes,
        )
        .with_midi_out(midi_out)
        .with_store(audio_store.clone())
        .with_maker(maker)
        .with_samplers({
            let tx = Mutex::new(tx.clone());
            let done = move |key, read| {
                let _ = lock(&tx).send(Msg::Piece(key, read));
            };
            SamplerStore::new(audio_store.clone(), Box::new(done))
        });
        audio.analysis.want(model.analysis_wants());
        let readings = audio.analysis.readings().clone();
        let core = {
            let worker = Worker {
                hub: hub.clone(),
                shared: shared.clone(),
                audio,
                model,
                input: {
                    #[cfg_attr(not(feature = "dev-hooks"), allow(unused_mut))]
                    let mut input = input::InputSide::new(options.state_dir.clone());
                    #[cfg(feature = "dev-hooks")]
                    {
                        input.measure_dir = options.measure_dir.clone();
                    }
                    input
                },
                audio_store,
                keeper,
                song_told: None,
                voice_stop: None,
                voice_tx: tx.clone(),
                onsets_stop: None,
                exports: export::Exports::new(options.state_dir.as_deref()),
                fetcher,
                updates: options.updates.clone(),
                config_dir: options.config_dir.clone(),
                songs_dir: options.songs_dir.clone(),
                state_dir: options.state_dir.clone(),
                recovery: options.state_dir.clone().map(recovery::Writer::start),
                ending: Vec::new(),
                #[cfg(feature = "dev-hooks")]
                key_to_sound: options.measure_dir.clone().map(KeyToSound::new),
                #[cfg(feature = "dev-hooks")]
                plugin_log: options.measure_dir.clone().map(PluginLog::new),
                #[cfg(feature = "dev-hooks")]
                memory_log: options.measure_dir.clone().map(MemoryLog::new),
                links,
                midi,
                devices,
                audio_retry_at: None,
                plugins,
                startup: Some(startup),
                ai_switch: None,
                ai_jobs: 0,
                held_replies: VecDeque::new(),
                held_asks: VecDeque::new(),
                typed: typed::TypedHands::default(),
                reference_ticket: Arc::default(),
                material_tickets: materials::MaterialTickets::default(),
                ear_stop: None,
            };
            std::thread::Builder::new()
                .name("meloet-core".into())
                .spawn(move || worker.run(rx))
                .expect("failed to start the core thread")
        };

        let telemetry = {
            let (hub, shared, tx) = (hub.clone(), shared.clone(), tx.clone());
            std::thread::Builder::new()
                .name("meloet-telemetry".into())
                .spawn(move || telemetry_loop(&hub, &shared, &meters, &readings, &tx))
                .expect("failed to start the telemetry thread")
        };

        Core {
            hub,
            tx,
            shared,
            running: Mutex::new(Some(Running { core, telemetry })),
        }
    }

    /// The whole state and its rev.
    pub fn snapshot(&self) -> Snapshot {
        self.hub.snapshot()
    }

    /// Applies an intent and waits until it is done. Returns the rev after it (unchanged when
    /// nothing changed).
    pub fn send(&self, command: impl Into<Command>) -> u64 {
        self.input(Input::Command(command.into()))
    }

    /// Applies an intent without waiting: for what must not keep the screen waiting, as the
    /// keys of the PC keyboard. Intents posted and sent are taken in the order they come.
    pub fn post(&self, command: impl Into<Command>) {
        let input = Input::Command(command.into());
        let _ = self.tx.send(Msg::Input(input, None));
    }

    /// What the screen the window is on can give to the inside of the window, in logical px.
    /// Only the shell knows it. Does not wait.
    pub fn set_screen_space(&self, width: f32, height: f32) {
        let input = Input::ScreenSpace { width, height };
        let _ = self.tx.send(Msg::Input(input, None));
    }

    /// Where requests for the shell go. Without one, the windows count as put away and
    /// nothing ends.
    pub fn set_shell(&self, shell: ShellSink) {
        *lock(&self.shared.shell) = Some(shell);
    }

    /// The window's close button. Does not wait: meloet ends through [`ShellRequest::Exit`],
    /// after asking about unsaved changes.
    pub fn close_requested(&self) {
        let _ = self.tx.send(Msg::Input(Input::CloseRequested, None));
    }

    /// The answer to [`ShellRequest::PickSongFile`]. Does not wait.
    pub fn song_file_picked(&self, path: Option<PathBuf>) {
        let _ = self.tx.send(Msg::Input(Input::SongFilePicked(path), None));
    }

    /// The answer to [`ShellRequest::PickFolder`]. Does not wait.
    pub fn folder_picked(&self, path: Option<PathBuf>) {
        let _ = self.tx.send(Msg::Input(Input::FolderPicked(path), None));
    }

    /// The answer to [`ShellRequest::PickPluginPlace`]. Does not wait.
    pub fn plugin_place_picked(&self, path: Option<PathBuf>) {
        let input = Input::PluginPlacePicked(path);
        let _ = self.tx.send(Msg::Input(input, None));
    }

    /// The answer to [`ShellRequest::PickSf2`]. Does not wait.
    pub fn sf2_picked(&self, path: Option<PathBuf>) {
        let _ = self.tx.send(Msg::Input(Input::Sf2Picked(path), None));
    }

    /// The answer to [`ShellRequest::PickSfz`]. Does not wait.
    pub fn sfz_picked(&self, path: Option<PathBuf>) {
        let _ = self.tx.send(Msg::Input(Input::SfzPicked(path), None));
    }

    /// The answer to [`ShellRequest::PickReference`]; `None` when the window was put away.
    /// Does not wait.
    pub fn reference_picked(&self, path: Option<PathBuf>) {
        let _ = self.tx.send(Msg::Input(Input::ReferencePicked(path), None));
    }

    /// The answer to [`ShellRequest::PickSettingsExport`]; `None` when the window was put
    /// away. Does not wait.
    pub fn settings_export_picked(&self, path: Option<PathBuf>) {
        let input = Input::SettingsExportPicked(path);
        let _ = self.tx.send(Msg::Input(input, None));
    }

    /// The answer to [`ShellRequest::PickSettingsImport`]; `None` when the window was put
    /// away. Does not wait.
    pub fn settings_import_picked(&self, path: Option<PathBuf>) {
        let input = Input::SettingsImportPicked(path);
        let _ = self.tx.send(Msg::Input(input, None));
    }

    /// The answer to [`ShellRequest::PickMidi`]; `None` when the window was put away. Does
    /// not wait.
    pub fn midi_picked(&self, path: Option<PathBuf>) {
        let _ = self.tx.send(Msg::Input(Input::MidiPicked(path), None));
    }

    /// The answer to [`ShellRequest::PickMaterialFolder`]; `None` when the window was put
    /// away. Does not wait.
    pub fn material_folder_picked(&self, path: Option<PathBuf>) {
        let _ = (self.tx).send(Msg::Input(Input::MaterialFolderPicked(path), None));
    }

    /// The answer to [`ShellRequest::PickAudio`]: the files chosen, none when the window
    /// was put away. Does not wait.
    pub fn audio_picked(&self, paths: Vec<PathBuf>) {
        let _ = self.tx.send(Msg::Input(Input::AudioPicked(paths), None));
    }

    /// Files are held over the window. Does not wait.
    pub fn files_over(&self, paths: Vec<PathBuf>) {
        let _ = self.tx.send(Msg::Input(Input::FilesOver(paths), None));
    }

    /// The files held over the window were taken out of it, or the drag was given up. Does
    /// not wait.
    pub fn files_left(&self) {
        let _ = self.tx.send(Msg::Input(Input::FilesLeft, None));
    }

    /// The files held over the window were let go of there. Does not wait.
    pub fn files_dropped(&self, paths: Vec<PathBuf>) {
        let _ = self.tx.send(Msg::Input(Input::FilesDropped(paths), None));
    }

    /// Where the pointer is while files are held over the window, in px of the page from
    /// the top left corner of the window's inside: after `files_over`, with every move, and
    /// before `files_dropped`. Does not wait.
    pub fn files_at(&self, x: i32, y: i32) {
        let _ = self.tx.send(Msg::Input(Input::FilesAt { x, y }, None));
    }

    /// A song file the PC handed over (a double click, `meloet <file>`): opened once the
    /// screen is up, asking first about unsaved changes as 「ひらく」 does. Does not wait.
    pub fn open_given(&self, path: PathBuf) {
        let _ = self.tx.send(Msg::Input(Input::OpenGiven(path), None));
    }

    /// The answer to [`ShellRequest::PickSaveAs`]: the folder and the name typed, as one path.
    /// Does not wait.
    pub fn save_as_picked(&self, path: Option<PathBuf>) {
        let _ = self.tx.send(Msg::Input(Input::SaveAsPicked(path), None));
    }

    /// The answer to [`ShellRequest::PickExportPlace`]. Does not wait.
    pub fn export_place_picked(&self, path: Option<PathBuf>) {
        let news = crate::exporting::ExportNews::PlacePicked(path);
        let _ = self.tx.send(Msg::Input(Input::Export(news), None));
    }

    /// The answer to [`ShellRequest::PickExportPicture`]. Does not wait: the picture is read
    /// on a thread of its own.
    pub fn export_picture_picked(&self, path: Option<PathBuf>) {
        let tx = self.tx.clone();
        let tell = move |picked| {
            let news = crate::exporting::ExportNews::PicturePicked(picked);
            let _ = tx.send(Msg::Input(Input::Export(news), None));
        };
        let Some(path) = path else {
            tell(None);
            return;
        };
        let read = std::thread::Builder::new()
            .name("meloet-picture".into())
            .spawn({
                let (tell, path) = (tell.clone(), path.clone());
                move || {
                    let read = meloet_export::tags::read_picture(&path);
                    tell(Some((path, read)));
                }
            });
        if let Err(e) = read {
            eprintln!("meloet: cannot start reading the picture: {e}");
            let unread = Err(meloet_export::info::PictureProblem::Unreadable);
            tell(Some((path, unread)));
        }
    }

    /// From this call on, every patch reaches `messages` in rev order: a snapshot taken after
    /// `subscribe` returns misses nothing.
    pub fn subscribe(&self, messages: MessageSink, telemetry: TelemetrySink) {
        self.hub.subscribe(messages, telemetry);
        let _ = self.tx.send(Msg::ScreenReady);
    }

    /// As [`Core::subscribe`] for the shell's own use: the patches only, and the screen does
    /// not count as up for it.
    pub fn listen(&self, messages: MessageSink) {
        self.hub.subscribe(messages, Box::new(|_| false));
    }

    /// Stops every thread, closes the stream, and writes what is left to write. Dropping the
    /// core does the same.
    pub fn stop(&self) {
        let running = self
            .running
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take();
        let Some(running) = running else {
            return;
        };
        let _ = self.tx.send(Msg::Stop);
        let _ = running.core.join();
        self.shared.stop.store(true, Relaxed);
        let _ = running.telemetry.join();
    }

    /// Every note of the recording going on, as of the last `liveNotes` message.
    pub fn live_notes(&self) -> LiveNotesSnapshot {
        let (reply, answer) = mpsc::channel();
        if self.tx.send(Msg::LiveNotes(reply)).is_err() {
            return LiveNotesSnapshot {
                seq: 0,
                recording: None,
                notes: Vec::new(),
            };
        }
        answer.recv().unwrap_or(LiveNotesSnapshot {
            seq: 0,
            recording: None,
            notes: Vec::new(),
        })
    }

    /// The PC is ending: writes the recovery file when there are unsaved changes (a recording
    /// is stopped and put in the song first). Returns whether that was done within `timeout`.
    pub fn pc_ending(&self, timeout: Duration) -> bool {
        let (reply, done) = mpsc::channel();
        if self.tx.send(Msg::PcEnding(reply)).is_err() {
            return false;
        }
        done.recv_timeout(timeout).is_ok()
    }

    /// The take binary (docs/architecture.md 3-4) of a take in the song as it is now.
    pub fn take_notes(&self, id: u32) -> Option<Vec<u8>> {
        let (reply, answer) = mpsc::channel();
        self.tx.send(Msg::TakeNotes(id, reply)).ok()?;
        answer.recv().ok().flatten()
    }

    /// The voice binary (`meloet_protocol::VoicePitch`) of a vocal take of the song as it is
    /// now; `None` while its pitch is not found.
    pub fn voice_pitch(&self, take: u32) -> Option<Vec<u8>> {
        let (reply, answer) = mpsc::channel();
        self.tx.send(Msg::VoicePitch(take, reply)).ok()?;
        answer.recv().ok().flatten()
    }

    /// The peaks binary (`meloet_protocol::Peaks`) of an audio file of the song as it is
    /// now: the peaks `first .. first + count` of `level` that there are. `None` for an
    /// `audio` that is no file's, and while its peaks are not made. The core thread only
    /// says where the peaks are; they are read on the caller's thread.
    pub fn peaks(&self, audio: u32, level: u8, first: u32, count: u32) -> Option<Vec<u8>> {
        let (reply, answer) = mpsc::channel();
        self.tx.send(Msg::PeaksPlace(audio, reply)).ok()?;
        answer.recv().ok()??.reply(audio, level, first, count)
    }

    /// For a test that brings its own audio files: the read-ahead thread opens the vocal
    /// clips through `store` from now on, not through the song's own places.
    pub fn set_pcm_store(&self, store: Arc<dyn PcmStore>) {
        let _ = self.tx.send(Msg::PcmStore(store));
    }

    /// For tests and an export that waits: what the making of audio for clips is at.
    pub fn made_counts(&self) -> MadeCounts {
        let (reply, answer) = mpsc::channel();
        let _ = self.tx.send(Msg::MadeCounts(reply));
        answer.recv().unwrap_or_default()
    }

    /// The points of a lane (`meloet_protocol::LanePoints`) of the song as it is now; `None`
    /// for a `lane_id` that is no lane's.
    pub fn lane(&self, lane_id: u32) -> Option<Vec<u8>> {
        let (reply, answer) = mpsc::channel();
        self.tx.send(Msg::Lane(lane_id, reply)).ok()?;
        answer.recv().ok().flatten()
    }

    /// The rows `from ..= to` of the history band that there are (rows count from 1).
    pub fn history_rows(&self, from: u32, to: u32) -> Vec<HistoryRow> {
        let (reply, answer) = mpsc::channel();
        if self.tx.send(Msg::HistoryRows(from, to, reply)).is_err() {
            return Vec::new();
        }
        answer.recv().unwrap_or_default()
    }

    /// The parameters of the plugin the parameters panel shows, when `table` is still
    /// `SelectedPlugin::table`: the screen has another table by now otherwise, and fetches
    /// that one.
    pub fn plugin_params(&self, table: u32) -> Option<ParamTable> {
        let (reply, answer) = mpsc::channel();
        self.tx.send(Msg::PluginParams(table, reply)).ok()?;
        answer.recv().ok().flatten()
    }

    /// Where the switch 「AI とつなぐ」 goes: at once with how it is, and again with every
    /// change. Does not wait.
    pub fn set_ai_switch(&self, switch: AiSwitch) {
        let _ = self.tx.send(Msg::AiSwitch(switch));
    }

    /// What the AI link's socket is doing. Does not wait.
    pub fn ai_port(&self, port: meloet_protocol::AiPort) {
        let _ = self.tx.send(Msg::Input(Input::AiPort(port), None));
    }

    /// The song as it is now, for the AI link. `None` once the core has ended.
    pub fn ai_song(&self) -> Option<AiSong> {
        let (reply, answer) = mpsc::channel();
        self.tx.send(Msg::AiSong(reply)).ok()?;
        answer.recv().ok()
    }

    /// A write of the AI link, as one step. Waits until it is done.
    pub fn ai(&self, ask: AiAsk) -> AiAnswer {
        let (reply, answer) = mpsc::channel();
        if self.tx.send(Msg::Ai(ask, reply)).is_err() {
            return AiAnswer::Refused(AiRefusal::Closing);
        }
        answer
            .recv()
            .unwrap_or(AiAnswer::Refused(AiRefusal::Closing))
    }

    /// Renders `ask` through the export's engine and measures it, on the caller's thread.
    /// `progress` hears 0..=100 as it goes; when `cancelled` says so, the job is given up.
    pub fn ai_measure(
        &self,
        ask: AiMeasure,
        progress: &mut dyn FnMut(u8),
        cancelled: &dyn Fn() -> bool,
    ) -> Result<AiLevels, AiRefusal> {
        let (news_tx, news) = mpsc::channel();
        let (reply, answer) = mpsc::channel();
        let msg = Msg::AiMeasure {
            ask,
            news: news_tx,
            reply,
        };
        self.tx.send(msg).map_err(|_| AiRefusal::Closing)?;
        let job = answer.recv().map_err(|_| AiRefusal::Closing)??;
        loop {
            if cancelled() {
                let _ = self.tx.send(Msg::AiDrop(job.id));
                return Err(AiRefusal::Cannot("it was cancelled".into()));
            }
            match news.recv_timeout(Duration::from_millis(100)) {
                Ok(ExportNews::Counted { percent, .. }) => progress(percent),
                Ok(ExportNews::Measured {
                    passes, analysis, ..
                }) => {
                    let mut passes = passes.into_iter();
                    let master = passes.next().ok_or(AiRefusal::Closing)?;
                    let muted = (job.tracks.iter()).filter(|t| t.2).map(|t| t.0);
                    let muted = muted.collect();
                    let tracks = job.tracks.into_iter().zip(passes);
                    return Ok(AiLevels {
                        sample_rate: job.sample_rate,
                        master,
                        tracks: tracks.map(|((n, name, _), p)| (n, name, p)).collect(),
                        muted,
                        analysis,
                    });
                }
                Ok(ExportNews::Failed { reason, .. }) => {
                    return Err(AiRefusal::ExportFailed(format!("{reason:?}")));
                }
                Ok(_) | Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return Err(AiRefusal::Closing),
            }
        }
    }

    /// Renders the track of `ask` alone through the export's engine and measures each output
    /// set of its instrument plugin alone, on the caller's thread. As [`Core::ai_measure`]
    /// for `progress` and `cancelled`.
    pub fn ai_measure_outputs(
        &self,
        ask: AiOutputsMeasure,
        progress: &mut dyn FnMut(u8),
        cancelled: &dyn Fn() -> bool,
    ) -> Result<AiOutputLevels, AiRefusal> {
        let (news_tx, news) = mpsc::channel();
        let (reply, answer) = mpsc::channel();
        let msg = Msg::AiMeasureOutputs {
            ask,
            news: news_tx,
            reply,
        };
        self.tx.send(msg).map_err(|_| AiRefusal::Closing)?;
        let job = answer.recv().map_err(|_| AiRefusal::Closing)??;
        loop {
            if cancelled() {
                let _ = self.tx.send(Msg::AiDrop(job.id));
                return Err(AiRefusal::Cannot("it was cancelled".into()));
            }
            match news.recv_timeout(Duration::from_millis(100)) {
                Ok(ExportNews::Counted { percent, .. }) => progress(percent),
                Ok(ExportNews::Measured { captured, .. }) => {
                    let sets = captured
                        .ok_or(AiRefusal::Closing)?
                        .map_err(capture_refusal)?;
                    let (number, name, _) = job.tracks.into_iter().next().unwrap_or_default();
                    return Ok(AiOutputLevels {
                        sample_rate: job.sample_rate,
                        track: (number, name),
                        sets,
                    });
                }
                Ok(ExportNews::Failed { reason, .. }) => {
                    return Err(AiRefusal::ExportFailed(format!("{reason:?}")));
                }
                Ok(_) | Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return Err(AiRefusal::Closing),
            }
        }
    }

    /// Renders `ask` into files through the export's engine, on the caller's thread. As
    /// [`Core::ai_measure`] for `progress` and `cancelled`.
    pub fn ai_render(
        &self,
        ask: AiRender,
        progress: &mut dyn FnMut(u8),
        cancelled: &dyn Fn() -> bool,
    ) -> Result<AiRendered, AiRefusal> {
        let (news_tx, news) = mpsc::channel();
        let (reply, answer) = mpsc::channel();
        let msg = Msg::AiRender {
            ask,
            news: news_tx,
            reply,
        };
        self.tx.send(msg).map_err(|_| AiRefusal::Closing)?;
        let job = answer.recv().map_err(|_| AiRefusal::Closing)??;
        let (mut peak_db, mut seconds) = (None, 0);
        loop {
            if cancelled() {
                let _ = self.tx.send(Msg::AiDrop(job.id));
                return Err(AiRefusal::Cannot("it was cancelled".into()));
            }
            match news.recv_timeout(Duration::from_millis(100)) {
                Ok(ExportNews::Counted {
                    percent,
                    peak_db: peak,
                    length_s,
                    ..
                }) => {
                    progress(percent);
                    peak_db = peak;
                    seconds = length_s;
                }
                Ok(ExportNews::Finished { files, .. }) => {
                    return Ok(AiRendered {
                        files,
                        sample_rate: job.sample_rate,
                        seconds: f64::from(seconds),
                        peak_db,
                    });
                }
                Ok(ExportNews::Failed { reason, .. }) => {
                    return Err(AiRefusal::ExportFailed(format!("{reason:?}")));
                }
                Ok(_) | Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return Err(AiRefusal::Closing),
            }
        }
    }

    fn input(&self, input: Input) -> u64 {
        let (reply, rev) = mpsc::channel();
        if self.tx.send(Msg::Input(input, Some(reply))).is_err() {
            return self.hub.rev();
        }
        rev.recv().unwrap_or_else(|_| self.hub.rev())
    }
}

impl Drop for Core {
    fn drop(&mut self) {
        self.stop();
    }
}

/// A measuring job of the AI link as it was given out: the tracks are numbered and named as
/// the song had them then, and whether it muted them.
struct AiJob {
    id: u64,
    sample_rate: u32,
    tracks: Vec<(u32, String, bool)>,
}

/// What the sinks of the MIDI thread and the device watcher need, to make new ones.
struct Links {
    hub: Arc<Hub>,
    shared: Arc<Shared>,
    tx: Sender<Msg>,
}

impl Links {
    /// Keys go straight to the engine and the screen; plug changes, buttons and the fader go
    /// to the core thread.
    fn midi_sink(&self, mut midi_in: MidiFeed) -> MidiSink {
        let (hub, shared, tx) = (self.hub.clone(), self.shared.clone(), self.tx.clone());
        let mut last_played = String::new();
        let mut hands = keys::Hands::default();
        let mut numbers = sources::SourceCache::default();
        Box::new(move |message: MidiMessage| match message {
            MidiMessage::Event {
                keyboard,
                channel,
                event,
                t_us,
            } => {
                let source = numbers.of(&shared.held.sources, &keyboard);
                if let MidiEvent::Control { controller, value } = event
                    && let release = hands.lets_go(&keyboard, controller, value)
                    && let Some(tell) = shared.knobs.saw(channel, controller, value, release)
                {
                    // The instrument hears no more of this controller: what the keyboard
                    // holds of it is let go first.
                    if hands.holds(&keyboard, controller) {
                        let rest = MidiEvent::Control {
                            controller,
                            value: 0,
                        };
                        hands.saw(&keyboard, rest);
                        shared.held.sources.saw(source, rest);
                        play_key(rest, t_us, source, &shared, &mut midi_in, &hub, &tx);
                    }
                    if tell {
                        let _ = tx.send(Msg::Knobs);
                    }
                    return;
                }
                let reset = match event {
                    MidiEvent::Control {
                        controller: keys::FADER,
                        value,
                    } => {
                        if shared.fader.swap(u16::from(value), Relaxed) == NO_FADER {
                            let _ = tx.send(Msg::Fader);
                        }
                        return;
                    }
                    MidiEvent::Control {
                        controller: keys::ALL_NOTES_OFF,
                        ..
                    } => Some(false),
                    MidiEvent::Control {
                        controller: keys::RESET_ALL_CONTROLLERS,
                        ..
                    } => Some(true),
                    _ => None,
                };
                if let Some(reset) = reset {
                    for event in hands.let_go(&keyboard, reset) {
                        shared.held.sources.saw(source, event);
                        play_key(event, t_us, source, &shared, &mut midi_in, &hub, &tx);
                    }
                    return;
                }
                hands.saw(&keyboard, event);
                shared.held.sources.saw(source, event);
                let event = fixed(event, shared.fixed_velocity.load(Relaxed));
                play_key(event, t_us, source, &shared, &mut midi_in, &hub, &tx);
                // Only a change of keyboard goes to the core thread.
                if matches!(event, MidiEvent::NoteOn { .. })
                    && (shared.typed_played.swap(false, Relaxed) | (keyboard != last_played))
                {
                    last_played = keyboard;
                    let id = last_played.clone();
                    let _ = tx.send(Msg::Input(Input::KeyboardPlayed { id }, None));
                }
            }
            MidiMessage::Added(keyboard) => {
                let _ = tx.send(Msg::Input(Input::KeyboardAdded(keyboard), None));
            }
            MidiMessage::Button { button, .. } => {
                let _ = tx.send(Msg::Input(Input::KeyboardButton(button), None));
            }
            MidiMessage::Removed { id } => {
                // What the keyboard held is let go where it was pulled out, on the tracks
                // that take it: a recording going on has its keys end there.
                let source = numbers.of(&shared.held.sources, &id);
                let t_us = meloet_engine::monotonic_us();
                for event in hands.let_go(&id, true) {
                    play_key(event, t_us, source, &shared, &mut midi_in, &hub, &tx);
                }
                shared.held.sources.let_go(source);
                hands.forget(&id);
                if id == last_played {
                    last_played.clear();
                }
                let _ = tx.send(Msg::Input(Input::KeyboardRemoved { id }, None));
            }
            MidiMessage::Overrun => {
                // A release may have been dropped: every keyboard lets go here, as one pulled
                // out does, and stays.
                let t_us = meloet_engine::monotonic_us();
                for (keyboard, events) in hands.let_go_every() {
                    let source = numbers.of(&shared.held.sources, &keyboard);
                    for event in events {
                        play_key(event, t_us, source, &shared, &mut midi_in, &hub, &tx);
                    }
                }
                shared.held.sources.let_go_all();
            }
            MidiMessage::Ready => {
                let _ = tx.send(Msg::Input(Input::MidiBack, None));
            }
            MidiMessage::Outputs(ports) => {
                let _ = tx.send(Msg::Input(Input::MidiOutputs(ports), None));
            }
            MidiMessage::Trouble(trouble) => {
                let _ = tx.send(Msg::Input(Input::KeyboardTrouble(trouble), None));
            }
            MidiMessage::Stopped { reason } => {
                // The next thread reports every keyboard again, the played one too.
                last_played.clear();
                hands.clear();
                shared.held.sources.let_go_all();
                let _ = tx.send(Msg::MidiStopped { reason });
            }
        })
    }

    fn device_watcher(&self) -> Result<DeviceWatcher, DevicesError> {
        let tx = self.tx.clone();
        DeviceWatcher::start(move |event| {
            let _ = tx.send(match event {
                DevicesEvent::Picture(picture) => Msg::Input(Input::Devices(picture), None),
                DevicesEvent::Lost => Msg::DevicesLost,
            });
        })
    }
}

/// The keyboard input, started again after it stops by itself.
struct Midi {
    options: MidiOptions,
    state: MidiState,
}

enum MidiState {
    Running(MidiInput),
    /// `attempt` counts the tries of this series, starting at 1.
    Waiting {
        sink: MidiSink,
        attempt: u32,
        at: Instant,
    },
    /// The sink went with a thread that could not give it back.
    Gone,
}

impl Midi {
    fn stopped(&mut self, reason: &str) {
        eprintln!("meloet: the keyboard input stopped: {reason}");
        let state = std::mem::replace(&mut self.state, MidiState::Gone);
        self.state = match state {
            MidiState::Running(input) => match input.into_sink() {
                Some(sink) => MidiState::Waiting {
                    sink,
                    attempt: 1,
                    at: Instant::now() + retry_delay(1),
                },
                None => {
                    eprintln!("meloet: the keyboard input cannot start again");
                    MidiState::Gone
                }
            },
            other => other,
        };
    }

    fn tick(&mut self, now: Instant) {
        if !matches!(&self.state, MidiState::Waiting { at, .. } if *at <= now) {
            return;
        }
        let MidiState::Waiting { sink, attempt, .. } =
            std::mem::replace(&mut self.state, MidiState::Gone)
        else {
            return;
        };
        self.state = match MidiInput::start_boxed(self.options.clone(), sink) {
            Ok(input) => MidiState::Running(input),
            Err((e, sink)) => {
                if attempt == 1 {
                    eprintln!("meloet: the keyboard input does not start again yet: {e}");
                }
                match sink {
                    Some(sink) => MidiState::Waiting {
                        sink,
                        attempt: attempt + 1,
                        at: now + retry_delay(attempt + 1),
                    },
                    None => MidiState::Gone,
                }
            }
        };
    }

    /// The engine was made anew: the keys must go into its ring from now on.
    fn feed(&mut self, sink: MidiSink) {
        let state = std::mem::replace(&mut self.state, MidiState::Gone);
        self.state = match state {
            MidiState::Running(input) => {
                drop(input.into_sink());
                match MidiInput::start_boxed(self.options.clone(), sink) {
                    Ok(input) => MidiState::Running(input),
                    Err((_, Some(sink))) => MidiState::Waiting {
                        sink,
                        attempt: 1,
                        at: Instant::now() + retry_delay(1),
                    },
                    Err((_, None)) => MidiState::Gone,
                }
            }
            MidiState::Waiting { attempt, at, .. } => MidiState::Waiting { sink, attempt, at },
            MidiState::Gone => MidiState::Waiting {
                sink,
                attempt: 1,
                at: Instant::now(),
            },
        };
    }
}

/// The device watcher, connected again after PipeWire comes back.
enum DevicesState {
    /// Held for its drop, which stops the thread.
    Running {
        _watcher: DeviceWatcher,
    },
    Waiting {
        attempt: u32,
        at: Instant,
    },
}

/// What the AI link is told when the output sets of a track could not be measured.
fn capture_refusal(problem: CaptureProblem) -> AiRefusal {
    match problem {
        CaptureProblem::NotLoaded => AiRefusal::PluginNotLoaded,
        CaptureProblem::TooLong { sets, longest_s } => {
            AiRefusal::CaptureTooLong { sets, longest_s }
        }
        CaptureProblem::Cannot(why) => AiRefusal::Cannot(why),
    }
}

/// A key, pedal or bend to the instruments of the tracks that take keyboard `source` (so to
/// a recording too; 0: the PC keyboard, which the selected track takes), to the meters and to
/// the screen.
fn play_key(
    event: MidiEvent,
    t_us: u64,
    source: u8,
    shared: &Shared,
    midi_in: &mut MidiFeed,
    hub: &Hub,
    tx: &Sender<Msg>,
) {
    // Keys played while no stream runs must not sound when one opens.
    if shared.stream.open.load(Relaxed) {
        let _ = midi_in.push(MidiIn {
            event: instrument_event(event),
            t_us,
            source,
        });
        let stream = &shared.stream;
        if matches!(event, MidiEvent::NoteOn { .. })
            && stream.wants_loading_key.load(Relaxed)
            && stream.wants_loading_key.swap(false, Relaxed)
        {
            let _ = tx.send(Msg::Input(Input::KeyWhileLoading, None));
        }
    }
    shared.held.note(event);
    hub.event(protocol_event(event, t_us));
    if shared.step_input.load(Relaxed) {
        let step = match event {
            MidiEvent::NoteOn { note, velocity } => Some((note, velocity, velocity > 0)),
            MidiEvent::NoteOff { note, .. } => Some((note, 0, false)),
            _ => None,
        };
        if let Some((key, velocity, down)) = step {
            let _ = tx.send(Msg::Input(
                Input::StepKey {
                    key,
                    velocity,
                    down,
                },
                None,
            ));
        }
    }
}

/// [`Shared::fader`] when no value waits.
const NO_FADER: u16 = u16::MAX;

/// A NoteOn at the fixed velocity, when there is one (`fixed` 1..=127; 0: not fixed).
/// Done first on the MIDI thread, so the sound, the recording, the meter and the screen all get
/// the same value.
fn fixed(event: MidiEvent, fixed: u8) -> MidiEvent {
    match event {
        MidiEvent::NoteOn { note, .. } if fixed > 0 => MidiEvent::NoteOn {
            note,
            velocity: fixed,
        },
        other => other,
    }
}

fn instrument_event(event: MidiEvent) -> InstrumentEvent {
    match event {
        MidiEvent::NoteOn { note, velocity } => InstrumentEvent::NoteOn { note, velocity },
        MidiEvent::NoteOff { note, .. } => InstrumentEvent::NoteOff { note },
        MidiEvent::Control { controller, value } => InstrumentEvent::Control { controller, value },
        MidiEvent::PitchBend { value } => InstrumentEvent::PitchBend { value },
    }
}

fn protocol_event(event: MidiEvent, t_us: u64) -> Event {
    match event {
        MidiEvent::NoteOn { note, velocity } => Event::Note {
            on: true,
            note,
            velocity,
            t_us,
        },
        MidiEvent::NoteOff { note, velocity } => Event::Note {
            on: false,
            note,
            velocity,
            t_us,
        },
        MidiEvent::Control { controller, value } => Event::Control {
            controller,
            value,
            t_us,
        },
        MidiEvent::PitchBend { value } => Event::Bend { value, t_us },
    }
}

/// The engine and its stream. One engine for the whole run: a new output gets the same one.
/// Only if a stream never gives it back is a new one made.
struct Audio {
    handle: EngineHandle,
    /// Here while no stream runs.
    engine: Option<Engine>,
    stream: Option<RunningOutput>,
    allowed: bool,
    /// The ring into an engine made anew, for the MIDI thread.
    rebuilt: Option<MidiFeed>,
    /// What the engine has on its tracks, to put it on an engine made anew.
    seats: SeatBook,
    /// What the engine has in its mixer, for the same.
    mix: MixBook,
    /// The samples the instruments are made with.
    sounds: Library,
    /// The same for the presets of the added SF2 files.
    sf2: Sf2Store,
    /// The same for the sounds of the song's audio; `None` until
    /// `with_samplers` (a test without one has them silent).
    samplers: Option<SamplerStore>,
    /// The frames and the rate asked of the PC (the advanced sound settings).
    wish_frames: u32,
    wish_rate: u32,
    /// Which keyboards sound where, for the same as `seats`.
    key_routes: meloet_engine::KeyRoutes,
    /// The seats that sound the input, for the same as `seats`.
    voices: Vec<(usize, VoiceSpec)>,
    /// The seats told `EngineOp::Frozen`, and whether on, for the same.
    frozen: Vec<(usize, bool)>,
    /// The seats whose voice has its effects in the engine (`service/voicefx.rs`).
    voice_fx: Vec<usize>,
    /// The vocal clips of the seats, for every stream that opens and every map that comes.
    clips: Vec<SeatClips>,
    /// The reference's ring is in the engine and the thread, for the stream that runs.
    reference_live: bool,
    /// The song's audio table as last told.
    sources: Arc<Vec<Arc<meloet_model::AudioSource>>>,
    store: Arc<AudioStore>,
    readahead: ReadAhead,
    analysis: Analysis,
    /// `EngineMeters::stream_missing` as last written to the log.
    missing_logged: u64,
    /// `AudioStore::generation` as last looked at.
    store_seen: u64,
    /// The song's tempo as last told: what the engine's map was made of.
    timeline: Option<Arc<meloet_model::Timeline>>,
    /// The thread that makes the audio of stretched and pitched clips (22-19 pass 2).
    maker: Option<Maker>,
    /// The audio it said is in the cache, of what the clips need now.
    made: HashSet<MadeKey>,
    /// What it was last asked for: the key and the clip of every plan, and the song's audio.
    wanted: (Vec<(MadeKey, u32)>, Vec<[u8; 16]>),
    /// The plans may be other ones than `wanted`.
    plans_changed: bool,
    /// Files found with other contents whose made audio is not let go of yet.
    redone: Vec<[u8; 16]>,
    /// A test runs the engine's blocks itself, as a stream of this rate would
    /// (`Audio::open_by_hand`).
    #[cfg(test)]
    by_hand: Option<u32>,
    outside: outside::OutsideOut,
}

/// The vocal clips of a seat.
struct SeatClips {
    seat: usize,
    clips: Vec<Arc<meloet_model::song::Clip>>,
    /// What is to be made for them, for the stream that runs.
    plans: Vec<MadePlan>,
    /// What the read-ahead thread has of them, while `live`.
    feeds: Vec<FeedClip>,
    /// The engine of the stream that runs has a ring for the seat.
    live: bool,
}

/// What the engine was given: the instrument of each of its tracks (the audition track is the
/// last), the instrument tried out on one of them, and the track the keys play.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SeatBook {
    pub own: Vec<Option<InstrumentRef>>,
    pub trial: Option<(usize, InstrumentRef)>,
    pub target: Option<usize>,
}

impl SeatBook {
    pub(crate) fn new() -> SeatBook {
        SeatBook {
            own: vec![None; AUDITION_SEAT + 1],
            trial: None,
            target: Some(0),
        }
    }

    /// Takes in an op about instruments or the play target. Returns false for any other op.
    pub(crate) fn note(&mut self, op: &EngineOp) -> bool {
        match op {
            EngineOp::Instrument { seat, instrument } => {
                // As in the engine: on a seat with a trial, it takes the place of the tried one.
                match (&mut self.trial, self.own.get_mut(*seat)) {
                    (Some((s, tried)), _) if s == seat => *tried = instrument.clone(),
                    (_, Some(own)) => *own = Some(instrument.clone()),
                    _ => {}
                }
            }
            EngineOp::TryInstrument { seat, instrument } => match self.own.get_mut(*seat) {
                Some(Some(_)) => self.trial = Some((*seat, instrument.clone())),
                // As in the engine: with nothing to set aside, it is the seat's own.
                Some(own) => *own = Some(instrument.clone()),
                None => {}
            },
            EngineOp::EndTrial { seat, keep } => {
                if let Some((_, tried)) = self.trial.take_if(|(s, _)| s == seat)
                    && *keep
                {
                    self.own[*seat] = Some(tried);
                }
            }
            EngineOp::MoveInstrument { from, to } => {
                if from != to && *from < self.own.len() && *to < self.own.len() {
                    self.own[*to] = self.own[*from].take();
                    if self.target == Some(*from) {
                        self.target = Some(*to);
                    }
                }
            }
            EngineOp::ClearSeat { seat } => {
                if let Some(own) = self.own.get_mut(*seat) {
                    *own = None;
                    self.trial = self.trial.take().filter(|(s, _)| s != seat);
                }
            }
            EngineOp::PlayTarget { seat } => self.target = *seat,
            _ => return false,
        }
        true
    }

    /// The ops that bring an empty engine to this.
    fn ops(&self) -> Vec<EngineOp> {
        let mut ops: Vec<EngineOp> = self
            .own
            .iter()
            .enumerate()
            .filter_map(|(seat, own)| {
                own.clone()
                    .map(|instrument| EngineOp::Instrument { seat, instrument })
            })
            .collect();
        if let Some((seat, instrument)) = self.trial.clone() {
            ops.push(EngineOp::TryInstrument { seat, instrument });
        }
        ops.push(EngineOp::PlayTarget { seat: self.target });
        ops
    }
}

impl Audio {
    fn new(
        engine: Engine,
        mut handle: EngineHandle,
        allowed: bool,
        sounds: Library,
        sf2: Sf2Store,
        seats: Vec<EngineOp>,
        (wish_frames, wish_rate): (u32, u32),
    ) -> Audio {
        // Until `with_store` gives the core's own: a store that has no file.
        let store = Arc::new(AudioStore::new(None));
        let analysis = Analysis::spawn(handle.take_analysis());
        let mut audio = Audio {
            handle,
            engine: Some(engine),
            stream: None,
            allowed,
            rebuilt: None,
            seats: SeatBook::new(),
            mix: MixBook::default(),
            sounds,
            sf2,
            samplers: None,
            wish_frames,
            wish_rate,
            key_routes: meloet_engine::KeyRoutes::default(),
            voices: Vec::new(),
            frozen: Vec::new(),
            voice_fx: Vec::new(),
            clips: Vec::new(),
            reference_live: false,
            sources: Arc::default(),
            readahead: ReadAhead::spawn(store.clone()),
            store,
            analysis,
            missing_logged: 0,
            store_seen: 0,
            timeline: None,
            maker: None,
            made: HashSet::new(),
            wanted: Default::default(),
            plans_changed: false,
            redone: Vec::new(),
            #[cfg(test)]
            by_hand: None,
            outside: outside::OutsideOut::default(),
        };
        if let Some(wants) = audio.handle.take_stream_wants() {
            audio.readahead.set_wants(wants);
        }
        for op in seats {
            audio.op(op);
        }
        audio
    }

    /// The rate of the stream that runs the engine; `None`: none does.
    fn running(&self) -> Option<u32> {
        #[cfg(test)]
        if self.by_hand.is_some() {
            return self.by_hand;
        }
        self.stream.as_ref().map(|s| s.sample_rate())
    }

    /// For a test that is the stream: from now on the engine is told everything a running
    /// one is, and the test calls its blocks (`self.engine`).
    #[cfg(test)]
    pub(crate) fn open_by_hand(&mut self, rate: u32) {
        if let Some(engine) = &mut self.engine {
            engine.prepare(rate);
        }
        self.readahead.clear();
        for entry in self.clips.iter_mut() {
            entry.live = false;
        }
        self.reference_live = false;
        self.by_hand = Some(rate);
    }

    /// The place the audio files are opened from, shared with the rest of the core.
    fn with_store(mut self, store: Arc<AudioStore>) -> Audio {
        store.set_sources(source_names(&self.sources));
        self.readahead.set_store(store.clone());
        self.store = store;
        self
    }

    fn with_maker(mut self, maker: Option<Maker>) -> Audio {
        self.maker = maker;
        self
    }

    fn with_samplers(mut self, samplers: SamplerStore) -> Audio {
        self.samplers = Some(samplers);
        self
    }

    /// Asks the maker for what the clips need now, when that is another list than it was
    /// last asked for. What is no longer in it is given up there.
    fn want_made(&mut self) {
        self.let_go_of_made();
        if !std::mem::take(&mut self.plans_changed) {
            return;
        }
        let plans: Vec<MadePlan> = (self.clips.iter())
            .flat_map(|c| c.plans.iter().cloned())
            .collect();
        let uids: Vec<[u8; 16]> = self.sources.iter().map(|s| s.uid).collect();
        let wanted = (plans.iter().map(|p| (p.key, p.clip)).collect(), uids);
        if wanted == self.wanted {
            return;
        }
        // Only what is wanted counts as made: the maker says again what the cache has.
        self.made.retain(|key| plans.iter().any(|p| p.key == *key));
        if let Some(maker) = &self.maker {
            maker.want(plans, wanted.1.clone());
        }
        self.wanted = wanted;
    }

    /// Audio the clips wait for is in the cache: the seats that play it get it, laid over
    /// what sounds.
    fn made_ready(&mut self, keys: Vec<MadeKey>) {
        let wanted = |key: &MadeKey| self.wanted.0.iter().any(|(k, _)| k == key);
        let new: Vec<MadeKey> = (keys.into_iter())
            .filter(|key| wanted(key) && !self.made.contains(key))
            .collect();
        self.made.extend(new.iter().copied());
        let seats: Vec<usize> = (self.clips.iter())
            .filter(|c| c.plans.iter().any(|p| new.contains(&p.key)))
            .map(|c| c.seat)
            .collect();
        for seat in seats {
            self.send_clips(seat, false);
        }
    }

    /// Made audio that a clip plays was not in the cache any more (somebody emptied it):
    /// the clips play their files again, and the maker looks at what is there.
    fn follow_made(&mut self) {
        let stats = self.readahead.stats();
        if stats.made_lost.swap(false, Relaxed) {
            self.made.clear();
            self.resend_clips();
            if let Some(maker) = &self.maker {
                maker.retry();
            }
        }
    }

    /// The vocal clips of a seat as the song has them now.
    fn clips_op(&mut self, seat: usize, clips: Vec<Arc<meloet_model::song::Clip>>) {
        match self.clips.iter_mut().find(|c| c.seat == seat) {
            Some(entry) => entry.clips = clips,
            None => self.clips.push(SeatClips {
                seat,
                clips,
                plans: Vec::new(),
                feeds: Vec::new(),
                live: false,
            }),
        }
        self.send_clips(seat, false);
    }

    /// Makes the engine's table and the read-ahead thread's clips of a seat for the stream
    /// that runs, and sends both: the thread first, so that it has the clips when the
    /// engine asks for them. `anew`: the thread starts again whatever the clips are (another
    /// map, files that can be opened now).
    fn send_clips(&mut self, seat: usize, anew: bool) {
        let Some(rate) = self.running() else {
            return;
        };
        let Some(at) = self.clips.iter().position(|c| c.seat == seat) else {
            return;
        };
        let map = self.handle.tempo_map().0.clone();
        let entry = &mut self.clips[at];
        let timeline = self.timeline.as_deref();
        let seat_audio = seat_audio(timeline, &map, rate, &entry.clips, &self.made);
        let (table, feeds) = (seat_audio.table, seat_audio.feeds);
        entry.plans = seat_audio.plans;
        self.plans_changed = true;
        if feeds.is_empty() {
            let was_live = std::mem::take(&mut entry.live);
            entry.feeds.clear();
            if entry.clips.is_empty() {
                self.clips.remove(at);
            }
            if was_live {
                self.readahead.set_track(seat, None, Vec::new());
                self.push(EngineCommand::SetClips {
                    track: seat,
                    table: None,
                    refeed: true,
                });
                self.push(EngineCommand::SetStream {
                    track: seat,
                    reader: None,
                });
            }
            return;
        }
        // Other audio for the same clips comes in over what sounds, by the thread alone.
        let splice = !anew && entry.live && only_audio_differs(&entry.feeds, &feeds);
        let refeed = !splice && (anew || !entry.live || feeds != entry.feeds);
        let mut reader = None;
        if !entry.live {
            let (writer, engine_end) = stream_ring(rate);
            self.readahead
                .set_track(seat, Some((writer, rate)), feeds.clone());
            reader = Some(Box::new(engine_end));
            entry.live = true;
        } else if splice {
            self.readahead.splice_clips(seat, feeds.clone());
        } else if refeed {
            self.readahead.set_clips(seat, feeds.clone());
        }
        entry.feeds = feeds;
        if reader.is_some() {
            self.push(EngineCommand::SetStream {
                track: seat,
                reader,
            });
        }
        self.push(EngineCommand::SetClips {
            track: seat,
            table: Some(Box::new(table)),
            refeed,
        });
        if splice {
            self.push(EngineCommand::SpliceClips { track: seat });
        }
    }

    /// Every seat's clips again, from their start: after another map, and when files may
    /// be opened that could not be before.
    fn resend_clips(&mut self) {
        let seats: Vec<usize> = self.clips.iter().map(|c| c.seat).collect();
        for seat in seats {
            self.send_clips(seat, true);
        }
    }

    /// The seat was emptied, its ring with it.
    fn clips_gone(&mut self, seat: usize) {
        if let Some(at) = self.clips.iter().position(|c| c.seat == seat)
            && self.clips.remove(at).live
        {
            self.readahead.set_track(seat, None, Vec::new());
        }
        self.plans_changed = true;
    }

    /// The store may have files now that it did not have (one was decoded or found, the
    /// song's folder is another one): the seats that were fed silence for a file that was
    /// not there are read again from where the song is. The others go on as they are.
    fn follow_store(&mut self) {
        let now = self.store.generation();
        if now == self.store_seen {
            return;
        }
        self.store_seen = now;
        // A file that was not there to make audio from may be there now.
        if let Some(maker) = &self.maker {
            maker.retry();
        }
        let unopened = self.readahead.stats().unopened.seats();
        if unopened.is_empty() {
            return;
        }
        self.readahead.store_changed();
        for seat in unopened {
            self.send_clips(seat, true);
        }
    }

    /// Files that were found with other contents (`AudioStore::drop_cache`): the audio made
    /// for their clips from what they held before leaves the cache, before the maker is
    /// told the plans, and the clips play the files until it is made again. A file whose
    /// clips have no plans now (no stream runs) waits for them while the song has it.
    fn let_go_of_made(&mut self) {
        self.redone.extend(self.store.take_redone());
        if self.redone.is_empty() {
            return;
        }
        let (mut seats, mut done) = (Vec::new(), Vec::new());
        for entry in &self.clips {
            for plan in entry.plans.iter().filter(|p| self.redone.contains(&p.uid)) {
                if let Some(path) = self.store.made_path(&plan.key) {
                    let _ = std::fs::remove_file(path);
                }
                done.push(plan.uid);
                if self.made.remove(&plan.key) && !seats.contains(&entry.seat) {
                    seats.push(entry.seat);
                }
            }
        }
        let sources = &self.sources;
        (self.redone).retain(|u| !done.contains(u) && sources.iter().any(|s| s.uid == *u));
        // Anew: the read-ahead thread lets go of the files it holds open.
        for seat in seats {
            self.send_clips(seat, true);
        }
        if let (false, Some(maker)) = (done.is_empty(), &self.maker) {
            maker.retry();
        }
    }

    /// Writes down the frames of vocal clips that were not read in time, when there are
    /// more than at the last look. Returns whether there were.
    fn log_missing(&mut self) -> bool {
        let missing = self.handle.meters().stream_missing();
        if missing <= self.missing_logged {
            return false;
        }
        let more = missing - self.missing_logged;
        eprintln!("meloet: {more} frames of vocal clips were not read in time ({missing})");
        self.missing_logged = missing;
        true
    }

    /// While the engine is here: lets it take in the commands that wait, so that the
    /// instruments are on their tracks before the next stream prepares them.
    fn settle(&mut self) {
        if let Some(engine) = &mut self.engine {
            loop {
                engine.settle();
                let retired = self.handle.drop_retired();
                let waited = self.handle.waiting();
                self.handle.flush();
                if retired == 0 && waited == 0 {
                    break;
                }
            }
        }
    }

    /// Gives the engine the commands that waited for room in its ring, as many as fit now.
    /// Returns whether some still wait.
    fn flush(&mut self) -> bool {
        if self.handle.waiting() == 0 {
            return false;
        }
        // The audio thread reads no command while a ring of what it is done with is full.
        self.handle.drop_retired();
        self.handle.flush() > 0
    }

    /// What a method of the handle gave back for want of room waits for it, in its place
    /// among the commands (`EngineHandle::queue`).
    fn keep(&mut self, sent: Result<(), EngineCommand>) {
        if let Err(command) = sent {
            self.handle.queue(command);
        }
    }

    /// `EngineOp::KeyRoutes`, with the keyboards as numbers: for the engine also when no
    /// stream runs.
    fn set_key_routes(&mut self, routes: meloet_engine::KeyRoutes) {
        self.key_routes = routes;
        if self.stream.is_none() && self.engine.is_none() {
            // The engine is lost; the one made in its place gets what is kept here.
            return;
        }
        self.push(EngineCommand::SetKeyRoutes { routes });
        self.settle();
    }

    /// An op about instruments, the play target or the mixer: for the engine also when no
    /// stream runs.
    fn seat_op(&mut self, op: EngineOp) {
        self.seats.note(&op);
        self.mix.note(&op);
        if let EngineOp::ClearSeat { seat } = &op {
            self.clips_gone(*seat);
            self.frozen.retain(|(s, _)| s != seat);
            // The engine lets go of the voice's effects with the seat.
            self.voice_fx.retain(|s| s != seat);
        }
        if self.stream.is_none() && self.engine.is_none() {
            // The engine is lost; the one made in its place gets what the book says.
            return;
        }
        self.send_seat_op(op);
        self.settle();
    }

    /// An instrument as it can sound now: silent while its samples are still to be read.
    fn make(&self, instrument: &InstrumentRef) -> Box<dyn Instrument> {
        if let Some(made) = self.make_outside(instrument) {
            return made;
        }
        let samples = match instrument {
            InstrumentRef::Builtin(b) => self.sounds.samples(*b),
            InstrumentRef::Sf2(preset) => self.sf2.samples(preset),
            InstrumentRef::Plugin(_) => meloet_soundfiles::Samples::NotRead,
            InstrumentRef::Sampler(sound) => match &self.samplers {
                Some(samplers) => samplers.samples(sound),
                None => meloet_soundfiles::Samples::NotRead,
            },
            InstrumentRef::Sfz(sfz) => self.sf2.samples_sfz(sfz),
            InstrumentRef::Outside(_) => meloet_soundfiles::Samples::NotRead,
        };
        instruments::make(instrument, samples)
    }

    /// `EngineOp::Plug` for an instrument: a loaded plugin goes on the seat, as its own or,
    /// with `trial`, as the one tried on it.
    fn plug_instrument(&mut self, seat: usize, trial: bool, plugin: Box<dyn Instrument>) {
        if self.stream.is_none() && self.engine.is_none() {
            // The engine is lost. The plugin is let go of here, and loaded again for the
            // engine made in its place.
            return;
        }
        let sent = if trial {
            self.handle.try_instrument(seat, plugin)
        } else {
            self.handle.swap_instrument(seat, plugin)
        };
        if let Err(command) = sent {
            self.push(command);
        }
        self.settle();
    }

    /// `EngineOp::Plug` for an effect.
    fn plug_effect(
        &mut self,
        strip: crate::feed::StripSeat,
        slot: usize,
        plugin: Box<dyn meloet_engine::Effect>,
    ) {
        if self.stream.is_none() && self.engine.is_none() {
            return;
        }
        let strip = mixbook::mix_strip(strip);
        if let Err(command) = self.handle.set_effect(strip, slot, Some(plugin)) {
            self.push(command);
        }
        self.settle();
    }

    fn send_seat_op(&mut self, op: EngineOp) {
        let command = match op {
            EngineOp::Instrument { seat, instrument } => {
                match self.handle.swap_instrument(seat, self.make(&instrument)) {
                    Ok(()) => return,
                    Err(command) => command,
                }
            }
            EngineOp::TryInstrument { seat, instrument } => {
                match self.handle.try_instrument(seat, self.make(&instrument)) {
                    Ok(()) => return,
                    Err(command) => command,
                }
            }
            EngineOp::EndTrial { seat, keep } => EngineCommand::EndTrial { track: seat, keep },
            EngineOp::MoveInstrument { from, to } => EngineCommand::MoveInstrument { from, to },
            EngineOp::ClearSeat { seat } => EngineCommand::ClearTrack { track: seat },
            EngineOp::PlayTarget { seat: Some(track) } => EngineCommand::SetPlayTarget { track },
            EngineOp::PlayTarget { seat: None } => EngineCommand::ClearPlayTarget,
            EngineOp::Insert {
                strip,
                slot,
                insert,
            } => {
                let effect = insert.as_ref().and_then(mixbook::make);
                let strip = mixbook::mix_strip(strip);
                match self.handle.set_effect(strip, slot, effect) {
                    Ok(()) => return,
                    Err(command) => command,
                }
            }
            op => match mixbook::command(&op) {
                Some(command) => command,
                None => return,
            },
        };
        self.push(command);
    }

    /// Sends a command, also when no stream runs. No command is lost, or the engine and the
    /// song no longer agree: one the ring has no room for waits in the handle, and goes in
    /// as the audio thread makes room (`Audio::flush`) or, with the engine here, at once.
    fn push(&mut self, command: EngineCommand) {
        self.handle.queue(command);
        if self.stream.is_none() && self.handle.waiting() > 0 {
            self.settle();
        }
    }

    fn open(&mut self, node_name: &str, facts: &StreamFacts) -> Option<u32> {
        self.close(facts);
        if !self.allowed {
            return None;
        }
        let engine = self.engine.take().unwrap_or_else(|| {
            eprintln!("meloet: the engine was lost with an earlier stream; making a new one");
            self.handle.drop_retired();
            let (engine, feed) = self.handle.rebuild();
            self.rebuilt = Some(feed);
            self.engine = Some(engine);
            if let Some(wants) = self.handle.take_stream_wants() {
                self.readahead.set_wants(wants);
            }
            if let Some(reader) = self.handle.take_analysis() {
                self.analysis.set_reader(reader);
            }
            self.clock_again();
            for op in self.mix.ops().into_iter().chain(self.seats.ops()) {
                self.send_seat_op(op);
                self.settle();
            }
            let routes = self.key_routes;
            self.push(EngineCommand::SetKeyRoutes { routes });
            self.settle();
            for (seat, voice) in self.voices.clone() {
                self.push(voice_command(seat, Some(voice)));
                self.settle();
            }
            for (track, on) in self.frozen.clone() {
                self.push(EngineCommand::SetFrozen { track, on });
                self.settle();
            }
            self.voice_fx_anew();
            self.settle();
            self.engine.take().expect("put there above")
        });
        let target = OutputTarget {
            node_name: node_name.to_owned(),
        };
        match AudioOutput::open_at(&target, self.wish_frames, Some(self.wish_rate), engine) {
            Ok(stream) => {
                let sample_rate = stream.sample_rate();
                let meters = self.handle.meters();
                facts.callbacks_at_open.store(meters.callbacks(), Relaxed);
                facts.lost_at_open.store(meters.streams_lost(), Relaxed);
                facts.xruns_at_open.store(meters.xruns(), Relaxed);
                facts.epoch.fetch_add(1, Relaxed);
                facts.open.store(true, Relaxed);
                self.stream = Some(stream);
                // The rings of the stream before are for its sample rate. The new ones are
                // made with the tempo map that the rules send next.
                self.readahead.clear();
                for entry in self.clips.iter_mut() {
                    entry.live = false;
                }
                self.reference_live = false;
                Some(sample_rate)
            }
            Err(e) => {
                eprintln!("meloet: cannot open {node_name}: {e}");
                self.engine = e.engine.map(|engine| *engine);
                None
            }
        }
    }

    fn close(&mut self, facts: &StreamFacts) {
        if let Some(stream) = self.stream.take() {
            // Nothing is made for a stream that is gone: the next one may run at another rate.
            for entry in self.clips.iter_mut() {
                entry.plans.clear();
            }
            self.plans_changed = true;
            facts.open.store(false, Relaxed);
            facts.epoch.fetch_add(1, Relaxed);
            self.engine = stream.close();
            self.settle();
        }
    }

    fn command(&mut self, command: EngineCommand) {
        // Without a stream the command would wait in the ring and act when one opens.
        if self.running().is_some() {
            self.handle.queue(command);
        }
    }

    fn op(&mut self, op: EngineOp) {
        let command = match op {
            EngineOp::Instrument { .. }
            | EngineOp::TryInstrument { .. }
            | EngineOp::EndTrial { .. }
            | EngineOp::MoveInstrument { .. }
            | EngineOp::ClearSeat { .. }
            | EngineOp::PlayTarget { .. }
            | EngineOp::Strip { .. }
            | EngineOp::Sends { .. }
            | EngineOp::Knobs { .. }
            | EngineOp::Insert { .. }
            | EngineOp::Param { .. }
            | EngineOp::Bypass { .. }
            | EngineOp::MoveInsert { .. }
            | EngineOp::Arp { .. }
            | EngineOp::Key { .. }
            | EngineOp::TrackFolder { .. }
            | EngineOp::ClearFolder { .. }
            | EngineOp::ListenSlot { .. }
            | EngineOp::FolderOut { .. }
            | EngineOp::WatchSlot { .. }
            | EngineOp::ListenTrim { .. } => {
                self.seat_op(op);
                return;
            }
            // The core thread names the keyboards by number first (`Audio::set_key_routes`).
            EngineOp::KeyRoutes { .. } => return,
            EngineOp::Play { from } => EngineCommand::Play { from },
            EngineOp::Record {
                from,
                count_in_beats,
                muted,
            } => EngineCommand::Record {
                from,
                count_in_beats,
                muted,
            },
            EngineOp::RecordHere { muted } => EngineCommand::RecordHere { muted },
            EngineOp::RecordMuted { muted } => EngineCommand::SetRecordMuted { muted },
            EngineOp::RecordRange { start, end } => EngineCommand::RecordRange { start, end },
            EngineOp::Stop { t_us } => EngineCommand::Stop { t_us },
            EngineOp::Locate { tick } => EngineCommand::Locate { tick },
            EngineOp::JumpAt { at, to } => EngineCommand::JumpAt { at, to },
            EngineOp::Timeline { timeline } => {
                // Made here, off the audio thread; the engine only swaps it in.
                let map = Arc::new(TempoMap::new(&timeline));
                self.timeline = Some(timeline);
                if self.running().is_some() {
                    self.handle.queue_tempo_map(map);
                    // The clips are at other frames now.
                    let (map, map_gen) = self.handle.tempo_map();
                    self.readahead.set_map(map.clone(), map_gen);
                    self.resend_clips();
                }
                return;
            }
            EngineOp::Loop { start, end, on } => EngineCommand::SetLoop { start, end, on },
            EngineOp::Metronome { on } => EngineCommand::SetMetronome { on },
            EngineOp::Click { settings } => click_command(settings),
            EngineOp::Audition {
                track,
                keys,
                velocity,
            } => EngineCommand::Audition {
                track,
                keys: Chord::new(&keys),
                velocity,
            },
            EngineOp::AuditionOff => EngineCommand::AuditionOff,
            EngineOp::PlaySample { instrument } => {
                if self.running().is_some() {
                    let phrase = phrases::for_group(instrument.group());
                    let player = PhrasePlayer::new(self.make(&instrument), phrase);
                    let sent = self.handle.play_sample(Box::new(player));
                    self.keep(sent);
                }
                return;
            }
            EngineOp::PlayPattern { instrument, hits } => {
                if self.running().is_some() {
                    let player = PhrasePlayer::hits(self.make(&instrument), hits);
                    let sent = self.handle.play_sample(Box::new(player));
                    self.keep(sent);
                }
                return;
            }
            // The worker gives these the loaded plugin (`Worker::plug`).
            EngineOp::Plug { .. } | EngineOp::PlugSample { .. } => return,
            EngineOp::Voice { seat, voice } => {
                self.voices.retain(|(s, _)| *s != seat);
                self.voices.extend(voice.map(|v| (seat, v)));
                if self.stream.is_some() || self.engine.is_some() {
                    self.push(voice_command(seat, voice));
                    self.voice_fx(seat, voice.map(|v| v.fx));
                    self.settle();
                }
                return;
            }
            EngineOp::Clips { seat, clips } => {
                self.clips_op(seat, clips);
                return;
            }
            EngineOp::Frozen { seat, on } => {
                self.frozen.retain(|(s, _)| *s != seat);
                self.frozen.push((seat, on));
                if self.stream.is_some() || self.engine.is_some() {
                    self.push(EngineCommand::SetFrozen { track: seat, on });
                    self.settle();
                }
                return;
            }
            EngineOp::AudioSources { sources } => {
                self.store.set_sources(source_names(&sources));
                self.sources = sources;
                self.plans_changed = true;
                return;
            }
            EngineOp::StopSample => EngineCommand::StopSample,
            EngineOp::SilentTracks { tracks } => EngineCommand::SetSilentTracks {
                tracks: tracks.into_iter().collect::<TrackSet>(),
            },
            EngineOp::KeyOnly { tracks } => EngineCommand::SetKeyOnlyTracks {
                tracks: tracks.into_iter().collect::<TrackSet>(),
            },
            EngineOp::Automation { seat, lanes } => {
                if self.running().is_some() {
                    let sent = self.handle.set_automation(seat, auto_lanes(lanes));
                    self.keep(sent);
                }
                return;
            }
            EngineOp::HoldLane { seat, target, on } => EngineCommand::HoldLane {
                track: seat,
                target,
                on,
            },
            EngineOp::MasterAutomation { lanes } => {
                if self.running().is_some() {
                    let sent = self.handle.set_master_automation(auto_lanes(lanes));
                    self.keep(sent);
                }
                return;
            }
            EngineOp::HoldMasterLane { on } => EngineCommand::HoldMasterLane { on },
            EngineOp::Sequence { track, events } => {
                if self.running().is_some() {
                    let sequence = Sequence::new(events.into_iter().map(sequence_event).collect());
                    let sent = self.handle.swap_sequence(track, sequence);
                    self.keep(sent);
                }
                return;
            }
            EngineOp::GrowSequence { track, events } => {
                if self.running().is_some() {
                    let sequence = Sequence::new(events.into_iter().map(sequence_event).collect());
                    let sent = self.handle.grow_sequence(track, sequence);
                    self.keep(sent);
                }
                return;
            }
        };
        self.command(command);
    }
}

/// The audio table as the place that opens the files takes it.
fn source_names(sources: &[Arc<meloet_model::AudioSource>]) -> Vec<([u8; 16], String)> {
    sources.iter().map(|s| (s.uid, s.file.clone())).collect()
}

fn voice_command(seat: usize, voice: Option<VoiceSpec>) -> EngineCommand {
    EngineCommand::SetVoice {
        track: seat,
        voice: voice.map(|v| {
            let channels = v.input.channels();
            meloet_engine::Voice {
                left: channels[0],
                right: channels[channels.len() - 1],
                on: v.on,
            }
        }),
    }
}

fn record_report(
    r: Recorded,
    held: &Held,
    routes: &meloet_engine::KeyRoutes,
    file_frame: Option<f64>,
) -> Option<RecordReport> {
    Some(match r {
        Recorded::Started { from, .. } => {
            // A track that takes one keyboard starts with what that keyboard holds.
            let all = held.controls();
            let of = |from: u8| held.sources.held(from, all);
            RecordReport::Started {
                from,
                held: of(routes.target_from),
                also_held: routes
                    .also
                    .map(|route| route.map_or(all, |(_, from)| of(from))),
            }
        }
        Recorded::Event {
            event,
            t_us,
            tick,
            lap,
            routes,
        } => RecordReport::Event {
            kind: rec_event_kind(event)?,
            t_us,
            tick,
            lap,
            routes,
        },
        Recorded::Rolling { frame, tick } => RecordReport::Rolling {
            frame,
            tick,
            file_frame,
        },
        Recorded::LapChanged { lap, frame, .. } => RecordReport::LapChanged {
            lap,
            frame,
            file_frame,
        },
        Recorded::Stopped {
            t_us, tick, lap, ..
        } => RecordReport::Stopped { t_us, tick, lap },
        Recorded::Recent { .. } | Recorded::RecentEnd { .. } => return None,
    })
}

fn rec_event_kind(event: InstrumentEvent) -> Option<RecEventKind> {
    Some(match event {
        InstrumentEvent::NoteOn { note, velocity } => RecEventKind::NoteOn {
            key: note,
            velocity,
        },
        InstrumentEvent::NoteOff { note } => RecEventKind::NoteOff { key: note },
        InstrumentEvent::Control { controller, value } => RecEventKind::Cc {
            number: controller,
            value,
        },
        InstrumentEvent::PitchBend { value } => RecEventKind::PitchBend(value),
        InstrumentEvent::AllNotesOff => return None,
    })
}

/// What the engine says of the keys played outside a recording (`Recorded::Recent`).
fn played_report(r: &Recorded) -> Option<Played> {
    let place = |at: meloet_engine::RecentAt| PlayedAt {
        tick: at.tick,
        lap: at.lap,
    };
    match *r {
        Recorded::Recent {
            event,
            t_us,
            run,
            at,
        } => rec_event_kind(event).map(|kind| Played::Key {
            kind,
            t_us,
            run,
            at: at.map(place),
        }),
        Recorded::RecentEnd { run, t_us, at } => Some(Played::RunEnded {
            run,
            t_us,
            at: at.map(place),
        }),
        _ => None,
    }
}

fn transport_state(s: meloet_engine::TransportState) -> TransportState {
    match s {
        meloet_engine::TransportState::Stopped => TransportState::Stopped,
        meloet_engine::TransportState::CountIn => TransportState::CountIn,
        meloet_engine::TransportState::Playing => TransportState::Playing,
        meloet_engine::TransportState::Recording => TransportState::Recording,
    }
}

struct Worker {
    model: Model,
    hub: Arc<Hub>,
    shared: Arc<Shared>,
    audio: Audio,
    config_dir: Option<PathBuf>,
    songs_dir: Option<PathBuf>,
    state_dir: Option<PathBuf>,
    recovery: Option<recovery::Writer>,
    /// Waiting for the recovery file, for the PC ending.
    ending: Vec<Sender<()>>,
    #[cfg(feature = "dev-hooks")]
    key_to_sound: Option<KeyToSound>,
    #[cfg(feature = "dev-hooks")]
    plugin_log: Option<PluginLog>,
    #[cfg(feature = "dev-hooks")]
    memory_log: Option<MemoryLog>,
    links: Links,
    midi: Option<Midi>,
    devices: Option<DevicesState>,
    audio_retry_at: Option<Instant>,
    plugins: Option<PluginSide>,
    /// The programs started with meloet (`crate::startup`); taken when the core ends.
    startup: Option<crate::startup::Startup>,
    input: input::InputSide,
    /// Shared with the read-ahead thread (22-8) and with the thread of the audio files.
    audio_store: Arc<AudioStore>,
    /// The thread that reads audio files in.
    keeper: Option<crate::audiofiles::keeper::Keeper>,
    /// The song and the folder of its file that `audio_store` was last told.
    song_told: Option<(u32, Option<PathBuf>)>,
    /// Set to give up the pitch that is being looked for.
    voice_stop: Option<Arc<AtomicBool>>,
    /// Where the thread that looks for it answers.
    voice_tx: Sender<Msg>,
    /// Set to give up the onsets that are being looked for.
    onsets_stop: Option<Arc<AtomicBool>>,
    /// The jobs of the export, each on its thread.
    exports: export::Exports,
    /// The thread that fetches the sound pack.
    fetcher: Option<Fetcher>,
    /// Where 「新しい版をたしかめる」 looks.
    updates: Option<crate::updates::Options>,
    /// Where the switch 「AI とつなぐ」 goes.
    ai_switch: Option<AiSwitch>,
    /// The AI link's jobs given out.
    ai_jobs: u64,
    /// Who waits for the rev of an intent that waits for a batch of the AI link, with the
    /// intent's number among those that ever waited.
    held_replies: VecDeque<(u64, mpsc::Sender<u64>)>,
    /// Who waits for the answers to the asks of the AI link that wait (for a step that
    /// waits for the states of plugins), in the order the asks came.
    held_asks: VecDeque<mpsc::Sender<AiAnswer>>,
    /// What the PC keyboard holds.
    typed: typed::TypedHands,
    /// The ticket of the reference being made ready; the thread of an older one gives up.
    reference_ticket: Arc<std::sync::atomic::AtomicU64>,
    material_tickets: materials::MaterialTickets,
    /// Set when the part the ear-copy desk's thread works on is no longer wanted.
    ear_stop: Option<Arc<AtomicBool>>,
}

/// The threads behind the plugins. Dropped when the core ends: scanning children are killed,
/// the scan file is written and every plugin process is ended.
struct PluginSide {
    scanner: Scanner,
    hosts: Hosts,
    /// What `hosts` was started with: an export starts processes of its own the same way.
    options: HostOptions,
    /// Given to the rules when the core thread starts.
    start: Option<Input>,
    /// `Some` until the screen is up (`PluginOptions::wait_for_screen`): the scans asked for
    /// by then, in order.
    held: Option<Vec<ScanJob>>,
    /// The plugins that are loaded and not in the engine yet, by the ticket of their load.
    ready: HashMap<u64, Loaded>,
    /// Which plugin a ticket stands for, from its load until the engine handed it back.
    ids: HashMap<u64, Which>,
    /// Where a plugin the engine handed back tells so (`plugins::housed`).
    gone_tx: Sender<Which>,
    gone_rx: Receiver<Which>,
}

impl PluginSide {
    /// Gives the scans held for the screen to the scanner; from now on none are held.
    fn release(&mut self) {
        for job in self.held.take().into_iter().flatten() {
            self.scanner.scan(job);
        }
    }

    /// The plugin of a ticket, wrapped for the engine. `None` when it is not waiting.
    fn take(&mut self, ticket: u64) -> Option<(meloet_engine::PluginSlot, Which, Sender<Which>)> {
        let loaded = self.ready.remove(&ticket)?;
        let which = *self.ids.get(&ticket)?;
        Some((loaded.slot, which, self.gone_tx.clone()))
    }

    /// News of one plugin, for the rules: which ticket it was loaded under, and what it
    /// said, in order. `None` for a plugin no ticket stands for any more.
    fn said(
        &self,
        news: HostNews,
        heard_at: impl Fn(u64) -> Option<Heard>,
    ) -> Option<(u64, Vec<PluginSaid>)> {
        let (slot, said) = match news {
            HostNews::Stopped { .. } => return None,
            HostNews::WindowOpened {
                slot,
                width,
                height,
                larger_than_screen,
            } => {
                let said = PluginSaid::WindowOpened {
                    width,
                    height,
                    larger_than_screen,
                };
                (slot, said)
            }
            HostNews::WindowFailed { slot, message } => {
                eprintln!("meloet: a plugin's window did not open: {message}");
                (slot, PluginSaid::WindowFailed)
            }
            HostNews::WindowResized {
                slot,
                width,
                height,
                larger_than_screen,
            } => {
                let said = PluginSaid::WindowResized {
                    width,
                    height,
                    larger_than_screen,
                };
                (slot, said)
            }
            HostNews::WindowClosed { slot } => (slot, PluginSaid::WindowClosed),
            HostNews::WindowEntered { slot } => (slot, PluginSaid::WindowEntered),
            HostNews::WindowLeft { slot, touches } => {
                let said = vec![
                    PluginSaid::WindowTouches { touches },
                    PluginSaid::WindowLeft,
                ];
                return self.ticket(slot).map(|ticket| (ticket, said));
            }
            HostNews::Notice { slot, notice } => match notice {
                Notice::ParamChanged {
                    id,
                    value,
                    text,
                    t_us,
                    ..
                } => {
                    let now = ParamNow {
                        id,
                        value: Some(value),
                        text,
                    };
                    let moved = PluginSaid::ParamMoved {
                        param: id,
                        value,
                        heard: heard_at(t_us),
                    };
                    let said = vec![PluginSaid::Param(now), moved];
                    return self.ticket(slot).map(|ticket| (ticket, said));
                }
                Notice::ParamBegin { id, t_us, .. } | Notice::ParamEnd { id, t_us, .. } => {
                    let on = matches!(notice, Notice::ParamBegin { .. });
                    let said = PluginSaid::ParamTouch {
                        param: id,
                        on,
                        t_us,
                    };
                    (slot, said)
                }
                Notice::ParamsChanged { .. } => (slot, PluginSaid::ParamsChanged),
                Notice::KeyNames { names, .. } => (slot, PluginSaid::KeyNames(names)),
                Notice::FilesDraggedOut { paths, .. } => (slot, PluginSaid::FilesDraggedOut(paths)),
                Notice::ParamAutomated {
                    id, value, text, ..
                } => {
                    let now = ParamNow {
                        id,
                        value: Some(value),
                        text,
                    };
                    (slot, PluginSaid::Param(now))
                }
                // The engine counts the delays by itself.
                _ => return None,
            },
        };
        Some((self.ticket(slot)?, vec![said]))
    }

    fn ticket(&self, slot: SlotId) -> Option<u64> {
        let mut tickets = self.ids.iter();
        tickets.find_map(|(ticket, (id, _))| (*id == slot).then_some(*ticket))
    }

    /// Lets go of the plugins the engine handed back since the last look.
    fn unload_gone(&mut self) {
        while let Ok(which) = self.gone_rx.try_recv() {
            let ticket = (self.ids.iter()).find_map(|(t, w)| (*w == which).then_some(*t));
            // A plugin that was loaded again has another number by now: it stays.
            if let Some(ticket) = ticket {
                self.ids.remove(&ticket);
                self.hosts.unload(which.0, Box::new(|_| {}));
            }
        }
    }
}

impl Worker {
    fn run(mut self, rx: Receiver<Msg>) {
        // Before the song of the recovery file asks for its plugins.
        self.handle(Input::StartupBegin);
        let names = crate::language::names(self.model.language());
        match (self.state_dir.as_deref()).and_then(|dir| recovery_start(dir, names)) {
            Some(start) => {
                if matches!(
                    &start,
                    RecoveryStart::Read {
                        vocals: Some(_),
                        ..
                    }
                ) {
                    self.input.kept_note = input::KeptNote::Waiting;
                }
                self.handle(Input::RecoveryFound(Box::new(start)));
            }
            // Nothing names what the work place holds (docs/architecture.md 22-4).
            None => self.audio_store.clear_work(),
        }
        // The rules ask for the samples of the song they start with.
        self.handle(Input::Tick);
        if let Some(start) = self.plugins.as_mut().and_then(|p| p.start.take()) {
            self.handle(start);
        }
        let began = Instant::now();
        let mut kept = Instant::now();
        let mut polled = Instant::now();
        loop {
            let wait = if self.model.is_moving() {
                MOVING_TICK
            } else {
                HOUSEKEEPING
            };
            let wake = self.model.wake_at_us();
            let wait = wake.map_or(wait, |at| {
                wait.min(Duration::from_micros(at.saturating_sub(monotonic_us())))
            });
            let wait = if self.input.click_out() {
                wait.min(input::CLICK_TICK)
            } else {
                wait
            };
            let wait = if self.audio.flush() {
                wait.min(FLUSH_TICK)
            } else {
                wait
            };
            match rx.recv_timeout(wait) {
                Ok(Msg::Input(
                    Input::Command(Command::Keys(KeysCommand::TypedKey { note, down, t_us })),
                    reply,
                )) => {
                    self.typed_key(note, down, t_us);
                    if let Some(reply) = reply {
                        let _ = reply.send(self.hub.rev());
                    }
                }
                Ok(Msg::Input(input, reply)) => {
                    if matches!(
                        input,
                        Input::Command(
                            Command::Transport(TransportCommand::KeepPlayed)
                                | Command::Transport(TransportCommand::ReplayPlayed)
                        )
                    ) {
                        // The keys the engine has said nothing of yet are kept too.
                        self.poll_engine();
                    }
                    let (waited, _) = self.model.held_counts();
                    let rev = self.handle(input);
                    let (waits, served) = self.model.held_counts();
                    match reply {
                        // Answered with the rev after the intent is served.
                        Some(reply) if waits > waited && served <= waited => {
                            self.held_replies.push_back((waits, reply));
                        }
                        Some(reply) => drop(reply.send(rev)),
                        None => {}
                    }
                }
                Ok(Msg::Frames { epoch, actual }) => {
                    if self.current(epoch) {
                        self.handle(Input::AudioFrames(actual));
                    }
                }
                Ok(Msg::StreamLost { epoch }) => {
                    if self.current(epoch) {
                        eprintln!("meloet: the output stream ended by itself");
                        self.handle(Input::AudioLost);
                    }
                }
                Ok(Msg::Xruns { epoch, count }) => {
                    if self.current(epoch) {
                        self.handle(Input::AudioXruns { count });
                    }
                }
                Ok(Msg::Fader) => {
                    let value = self.shared.fader.swap(NO_FADER, Relaxed);
                    if let Ok(value) = u8::try_from(value) {
                        self.handle(Input::KeyboardFader { value });
                    }
                }
                Ok(Msg::Knobs) => {
                    let turned = self.shared.knobs.take();
                    if let Some((channel, cc)) = turned.learned {
                        self.handle(Input::KnobLearned { channel, cc });
                    }
                    for (channel, cc, value) in turned.moved {
                        self.handle(Input::KeyboardKnob { channel, cc, value });
                    }
                }
                Ok(Msg::MidiStopped { reason }) => {
                    if let Some(midi) = &mut self.midi {
                        midi.stopped(&reason);
                    }
                    self.handle(Input::MidiStopped);
                }
                Ok(Msg::DevicesLost) => {
                    eprintln!("meloet: lost the connection to PipeWire");
                    self.devices = Some(DevicesState::Waiting {
                        attempt: 1,
                        at: Instant::now() + retry_delay(1),
                    });
                    self.handle(Input::AudioSystemLost);
                }
                Ok(Msg::LiveNotes(reply)) => {
                    let _ = reply.send(self.model.live_notes());
                }
                Ok(Msg::TakeNotes(id, reply)) => {
                    let _ = reply.send(self.model.take_notes(id));
                }
                Ok(Msg::VoicePitch(take, reply)) => {
                    let _ = reply.send(self.model.voice_pitch(take));
                }
                Ok(Msg::Voice(key, done)) => {
                    self.handle(Input::VoiceListened { key, done });
                }
                Ok(Msg::Onsets(key, done)) => {
                    self.handle(Input::OnsetsListened { key, done });
                }
                Ok(Msg::Level(key, done)) => {
                    self.handle(Input::LevelListened { key, done });
                }
                Ok(Msg::Lane(id, reply)) => {
                    let _ = reply.send(self.model.lane(id));
                }
                Ok(Msg::MadeCounts(reply)) => {
                    let audio = &self.audio;
                    let _ = reply.send(MadeCounts {
                        waiting: audio.maker.as_ref().map_or(0, |m| m.waiting()),
                        playing: audio.made.len(),
                        splices: audio.readahead.stats().splices.load(Relaxed),
                    });
                }
                Ok(Msg::PeaksPlace(audio, reply)) => {
                    let growing = self.input.growing_peaks(audio);
                    let _ = reply.send(growing.or_else(|| self.model.peaks_place(audio)));
                }
                Ok(Msg::PcmStore(store)) => {
                    self.audio.readahead.set_store(store);
                    self.audio_files_changed();
                }
                Ok(Msg::HistoryRows(from, to, reply)) => {
                    let _ = reply.send(self.model.history_rows(from, to));
                }
                Ok(Msg::PluginParams(table, reply)) => {
                    let _ = reply.send(self.model.plugin_params(table));
                }
                Ok(Msg::PcEnding(reply)) => {
                    self.ending.push(reply);
                    self.handle(Input::PcEnding);
                }
                Ok(Msg::SoundRead { instrument, read }) => {
                    let input = match read {
                        Ok(bank) => {
                            self.audio.sounds.keep(instrument, bank);
                            Input::SoundLoaded(instrument)
                        }
                        Err(e) => {
                            eprintln!(
                                "meloet: the sound of {} does not read: {e}",
                                instrument.name()
                            );
                            self.audio.sounds.unreadable(instrument);
                            Input::SoundUnreadable(instrument)
                        }
                    };
                    self.handle(input);
                }
                Ok(Msg::Scan(news)) => {
                    self.handle(Input::PluginScan(news));
                }
                Ok(Msg::Plugins(HostNews::Stopped { key, slots })) => {
                    eprintln!(
                        "meloet: the process of {key} stopped ({} plugins)",
                        slots.len()
                    );
                    let ids = self.plugins.iter().flat_map(|side| &side.ids);
                    let mut tickets: Vec<u64> = ids
                        .filter(|(_, (id, _))| slots.contains(id))
                        .map(|(ticket, _)| *ticket)
                        .collect();
                    tickets.sort_unstable();
                    for ticket in tickets {
                        self.handle(Input::PluginStopped { ticket });
                    }
                }
                Ok(Msg::Plugins(news)) => {
                    let heard_at = |t_us| self.heard_at(t_us);
                    let said = (self.plugins.as_ref()).and_then(|side| side.said(news, heard_at));
                    for (ticket, said) in said
                        .into_iter()
                        .flat_map(|(t, all)| all.into_iter().map(move |said| (t, said)))
                    {
                        self.handle(Input::PluginSaid { ticket, said });
                    }
                }
                Ok(Msg::PluginLoaded { ticket, loaded }) => {
                    let input = match (loaded, &mut self.plugins) {
                        (Ok(loaded), Some(side)) => {
                            // Loaded again, it is the same plugin under another number.
                            let which = match side.ids.get(&ticket) {
                                Some((_, times)) => (loaded.id, times + 1),
                                None => (loaded.id, 0),
                            };
                            side.ids.insert(ticket, which);
                            let window = crate::catalog::loaded_window_kind(loaded.plugin.editor);
                            let sets = PluginSaid::Outputs(loaded.plugin.outputs.clone());
                            let names = PluginSaid::KeyNames(loaded.plugin.key_names.clone());
                            side.ready.insert(ticket, loaded);
                            if let Some(window) = window {
                                let said = PluginSaid::Editor(window);
                                self.handle(Input::PluginSaid { ticket, said });
                            }
                            self.handle(Input::PluginSaid { ticket, said: sets });
                            self.handle(Input::PluginSaid {
                                ticket,
                                said: names,
                            });
                            Input::PluginLoaded { ticket }
                        }
                        (Ok(_), None) => Input::PluginUnreadable { ticket },
                        (Err(e), _) => {
                            eprintln!("meloet: a plugin did not load: {e}");
                            Input::PluginUnreadable { ticket }
                        }
                    };
                    self.handle(input);
                }
                Ok(Msg::Made(MadeNews::Ready(keys))) => {
                    self.audio.made_ready(keys);
                    self.audio.want_made();
                }
                Ok(Msg::Made(MadeNews::Work(jobs))) => {
                    self.handle(Input::AudioMaking(jobs));
                }
                Ok(Msg::Piece(key, read)) => {
                    let input = match read {
                        Ok(piece) => {
                            let facts = piece.facts();
                            if let Some(samplers) = &mut self.audio.samplers {
                                samplers.keep(key.clone(), piece);
                            }
                            Input::PieceLoaded(key, facts)
                        }
                        Err(e) => {
                            eprintln!("meloet: the audio of a sound does not read: {e}");
                            if let Some(samplers) = &mut self.audio.samplers {
                                samplers.unreadable(key.clone());
                            }
                            Input::PieceUnreadable(key)
                        }
                    };
                    self.handle(input);
                }
                Ok(Msg::Sf2(done)) => {
                    let input = match done {
                        Sf2Done::Added(Ok(info)) => {
                            self.audio.sf2.added(info.clone());
                            Input::Sf2Added(Box::new(info))
                        }
                        Sf2Done::Added(Err(file)) => Input::Sf2NotAdded { file },
                        Sf2Done::Loaded(key, Ok(bank)) => {
                            self.audio.sf2.keep(key.clone(), bank);
                            Input::Sf2Loaded(key)
                        }
                        Sf2Done::Loaded(key, Err(e)) => {
                            eprintln!(
                                "meloet: preset {}:{} of {} does not read: {e}",
                                key.bank, key.program, key.file
                            );
                            self.audio.sf2.unreadable(&key);
                            Input::Sf2Unreadable(key)
                        }
                        Sf2Done::SfzAdded(Ok(info)) => {
                            self.audio.sf2.sfz_added(info.clone());
                            Input::SfzAdded(Box::new(info))
                        }
                        Sf2Done::SfzAdded(Err((file, problem))) => {
                            Input::SfzNotAdded { file, problem }
                        }
                        Sf2Done::SfzFailed(key, problem) => {
                            eprintln!("meloet: {} does not sound: {problem:?}", key.file);
                            self.audio.sf2.unreadable(&key);
                            Input::SfzUnplayable { key, problem }
                        }
                    };
                    self.handle(input);
                }
                Ok(Msg::ScreenReady) => {
                    if let Some(plugins) = &mut self.plugins {
                        plugins.release();
                    }
                    self.handle(Input::ScreenUp);
                }
                Ok(Msg::Pack(news)) => {
                    if let PackNews::Installed {
                        instrument: Some(instrument),
                        json,
                        ..
                    } = &news
                    {
                        self.audio.sounds.add(*instrument, json.clone());
                    }
                    self.handle(Input::Pack(news));
                }
                Ok(Msg::NewVersion(version)) => {
                    self.handle(Input::NewVersion(version));
                }
                #[cfg(test)]
                Ok(Msg::Peek(look)) => look(&mut self),
                Ok(Msg::AiSong(reply)) => {
                    let _ = reply.send(self.model.ai_song());
                }
                Ok(Msg::Ai(AiAsk::Preset { place, ask }, reply)) => {
                    self.ask_preset(place, ask, reply);
                }
                Ok(Msg::Ai(ask, reply)) => {
                    let (waited, _) = self.model.held_counts();
                    self.handle_now(Input::Ai(ask));
                    let (waits, _) = self.model.held_counts();
                    match self.take_ai_answer() {
                        Some(answer) => drop(reply.send(answer)),
                        // Answered once the ask is served.
                        None if waits > waited => self.held_asks.push_back(reply),
                        None => drop(reply.send(AiAnswer::Refused(AiRefusal::Closing))),
                    }
                    self.serve_held();
                }
                Ok(Msg::AiMeasure { ask, news, reply }) => {
                    let _ = reply.send(self.ai_measure(&ask, news));
                }
                Ok(Msg::AiMeasureOutputs { ask, news, reply }) => {
                    let _ = reply.send(self.ai_measure_outputs(&ask, news));
                }
                Ok(Msg::AiRender { ask, news, reply }) => {
                    let _ = reply.send(self.ai_render(&ask, news));
                }
                Ok(Msg::AiDrop(job)) => {
                    self.export_ask(ExportAsk::Drop { job });
                }
                Ok(Msg::AiSwitch(switch)) => {
                    switch(self.model.ai_on());
                    self.ai_switch = Some(switch);
                }
                Err(RecvTimeoutError::Timeout) => {}
                Ok(Msg::Stop) | Err(RecvTimeoutError::Disconnected) => break,
            }
            if (self.model.wake_at_us()).is_some_and(|at| at <= monotonic_us()) {
                self.handle(Input::Tick);
            }
            if self.input.click_out() {
                self.poll_input();
            }
            if self.model.is_moving() && polled.elapsed() >= MOVING_TICK {
                polled = Instant::now();
                self.poll_engine();
            }
            if kept.elapsed() >= HOUSEKEEPING {
                kept = Instant::now();
                if began.elapsed() >= SCAN_WAITS_FOR_SCREEN
                    && let Some(plugins) = &mut self.plugins
                {
                    plugins.release();
                }
                self.housekeeping(false);
                self.retries(kept);
                if self.model.recovery_waiting() || self.model.sample_playing() {
                    self.handle(Input::Tick);
                }
            }
        }
        self.housekeeping(true);
        self.close_input();
        // Waits for the recovery file asked for so far.
        drop(self.recovery.take());
        drop(self.midi.take());
        self.devices = None;
        self.audio.close(&self.shared.stream);
        self.exports.end();
        drop(self.plugins.take());
        drop(self.startup.take());
        // What the AI link still waits for gets no answer now, rather than never.
        drop(rx);
        drop(self.ai_switch.take());
    }

    fn ai_measure(
        &mut self,
        ask: &AiMeasure,
        news: Sender<ExportNews>,
    ) -> Result<AiJob, AiRefusal> {
        if self.ai_jobs() > 0 {
            return Err(AiRefusal::Measuring);
        }
        self.ai_jobs += 1;
        let id = export::AI_JOBS + self.ai_jobs;
        let (job, tracks) = self.model.ai_measure_job(ask, id)?;
        let sample_rate = job.sample_rate;
        if let Some(input) = self.export_render(Box::new(job), Some(news)) {
            self.handle(input);
        }
        Ok(AiJob {
            id,
            sample_rate,
            tracks,
        })
    }

    fn ai_measure_outputs(
        &mut self,
        ask: &AiOutputsMeasure,
        news: Sender<ExportNews>,
    ) -> Result<AiJob, AiRefusal> {
        if self.ai_jobs() > 0 {
            return Err(AiRefusal::Measuring);
        }
        self.ai_jobs += 1;
        let id = export::AI_JOBS + self.ai_jobs;
        let (job, track) = self.model.ai_outputs_job(ask, id)?;
        let sample_rate = job.sample_rate;
        if let Some(input) = self.export_render(Box::new(job), Some(news)) {
            self.handle(input);
        }
        Ok(AiJob {
            id,
            sample_rate,
            tracks: vec![track],
        })
    }

    fn ai_render(&mut self, ask: &AiRender, news: Sender<ExportNews>) -> Result<AiJob, AiRefusal> {
        if self.ai_jobs() > 0 {
            return Err(AiRefusal::Measuring);
        }
        self.ai_jobs += 1;
        let id = export::AI_JOBS + self.ai_jobs;
        let (job, target) = self.model.ai_render_job(ask, id)?;
        let sample_rate = target.sample_rate;
        if let Some(input) = self.export_render(Box::new(job), Some(news)) {
            self.handle(input);
        }
        if let Some(input) = self.export_ask(ExportAsk::Finish { job: id, target }) {
            self.handle(input);
        }
        Ok(AiJob {
            id,
            sample_rate,
            tracks: Vec::new(),
        })
    }

    /// Takes in what the engine said about the recording, and what the listener hears now.
    fn poll_engine(&mut self) {
        // What was played outside a recording goes in together, in its place among the rest.
        let mut played = Vec::new();
        while let Some(r) = self.audio.handle.pop_recorded() {
            if let Some(p) = played_report(&r) {
                played.push(p);
                continue;
            }
            if !played.is_empty() {
                let items = std::mem::take(&mut played);
                let held = self.shared.held.now();
                self.handle(Input::Played { items, held });
            }
            let file_frame = self.vocal_mark(&r);
            let routes = self.audio.key_routes;
            if let Some(report) = record_report(r, &self.shared.held, &routes, file_frame) {
                self.handle(Input::Record(report));
            }
        }
        if !played.is_empty() {
            let held = self.shared.held.now();
            self.handle(Input::Played {
                items: played,
                held,
            });
        }
        if self.model.is_moving() {
            self.handle(Input::Tick);
        }
        self.poll_input();
    }

    /// What was heard at `t_us` (`monotonic_us`): for a value moved in a plugin's own window
    /// at the time the plugin process gave it (docs/architecture.md 21-9).
    fn heard_at(&self, t_us: u64) -> Option<Heard> {
        self.heard_with_run(t_us).map(|(heard, _)| heard)
    }

    fn heard_with_run(&self, t_us: u64) -> Option<(Heard, HeardRun)> {
        if !self.shared.stream.open.load(Relaxed) {
            return None;
        }
        self.audio.handle.heard_at(t_us).map(|h| {
            let heard = Heard {
                tick: h.tick,
                state: transport_state(h.state),
                lap: h.lap,
            };
            let at = (h.state == meloet_engine::TransportState::Playing).then_some(PlayedAt {
                tick: h.tick,
                lap: h.run_lap,
            });
            (heard, HeardRun { run: h.run, at })
        })
    }

    fn current(&self, epoch: u64) -> bool {
        epoch == self.shared.stream.epoch.load(Relaxed)
    }

    /// Starts again what is due to be started again.
    fn retries(&mut self, now: Instant) {
        if let Some(midi) = &mut self.midi {
            midi.tick(now);
        }
        if let Some(DevicesState::Waiting { attempt, at }) = self.devices
            && at <= now
        {
            self.devices = Some(match self.links.device_watcher() {
                Ok(watcher) => DevicesState::Running { _watcher: watcher },
                Err(e) => {
                    if attempt == 1 {
                        eprintln!("meloet: no connection to PipeWire yet: {e}");
                    }
                    DevicesState::Waiting {
                        attempt: attempt + 1,
                        at: now + retry_delay(attempt + 1),
                    }
                }
            });
        }
        if self.audio_retry_at.is_some_and(|at| at <= now) {
            self.audio_retry_at = None;
            self.handle(Input::AudioRetry);
        }
    }

    /// One input, and after it what waited (for a batch of the AI link, or for a step that
    /// waited for the states of plugins) and is let in now. Returns the last rev.
    fn handle(&mut self, input: Input) -> u64 {
        let rev = self.handle_now(input);
        self.serve_held().unwrap_or(rev)
    }

    /// What waited and is let in now: each as an input of its own, with its own rev, and
    /// an ask of the AI link with its answer. Returns the last rev, if any was served.
    fn serve_held(&mut self) -> Option<u64> {
        let mut last = None;
        while let Some(held) = self.model.take_held() {
            let rev = self.handle_now(held);
            last = Some(rev);
            let (_, served) = self.model.held_counts();
            while self.held_replies.front().is_some_and(|(n, _)| *n <= served) {
                if let Some((_, reply)) = self.held_replies.pop_front() {
                    let _ = reply.send(rev);
                }
            }
            // The asks of the AI link are served in the order they came.
            if let Some(answer) = self.take_ai_answer()
                && let Some(reply) = self.held_asks.pop_front()
            {
                let _ = reply.send(answer);
            }
        }
        last
    }

    /// The answer to the ask of the AI link that was just handled, as the link hears it.
    fn take_ai_answer(&mut self) -> Option<AiAnswer> {
        let answer = self.model.take_ai_answer()?;
        let (sounds, sf2) = (&self.audio.sounds, &self.audio.sf2);
        Some(crate::play::keynames::heard(answer, sounds, sf2))
    }

    /// [`Effect::ListenVoice`]: the pitch of a take's audio is looked for on a thread of
    /// its own, which answers with [`Msg::Voice`]. The one asked for before is given up.
    fn listen_voice(&mut self, ask: crate::voice::VoiceAsk) {
        if let Some(stop) = self.voice_stop.take() {
            stop.store(true, Relaxed);
        }
        let stop = Arc::new(AtomicBool::new(false));
        let store = self.audio_store.clone();
        let tx = self.voice_tx.clone();
        let cancel = stop.clone();
        let spawned = std::thread::Builder::new()
            .name("meloet-voice".into())
            .spawn(move || {
                let done = crate::voice::listen(&*store, &ask, &cancel);
                let _ = tx.send(Msg::Voice(ask.key, done));
            });
        match spawned {
            Ok(_) => self.voice_stop = Some(stop),
            Err(e) => {
                eprintln!("meloet: no thread to look for the pitch of a take: {e}");
                let done = crate::voice::VoiceDone::Unreadable;
                let _ = self.voice_tx.send(Msg::Voice(ask.key, done));
            }
        }
    }

    /// [`Effect::ListenOnsets`]: the onsets of a take's audio are looked for on a thread
    /// of its own, which answers with [`Msg::Onsets`]. The ones asked for before are given
    /// up.
    fn listen_onsets(&mut self, ask: crate::onsets::OnsetAsk) {
        if let Some(stop) = self.onsets_stop.take() {
            stop.store(true, Relaxed);
        }
        let stop = Arc::new(AtomicBool::new(false));
        let store = self.audio_store.clone();
        let tx = self.voice_tx.clone();
        let cancel = stop.clone();
        let spawned = std::thread::Builder::new()
            .name("meloet-onsets".into())
            .spawn(move || {
                let done = crate::onsets::listen(&*store, &ask, &cancel);
                let _ = tx.send(Msg::Onsets(ask.key, done));
            });
        match spawned {
            Ok(_) => self.onsets_stop = Some(stop),
            Err(e) => {
                eprintln!("meloet: no thread to look for the onsets of a take: {e}");
                let done = crate::onsets::OnsetsDone::Unreadable;
                let _ = self.voice_tx.send(Msg::Onsets(ask.key, done));
            }
        }
    }

    /// [`Effect::ListenLevel`]: the words of a take's audio are found on a
    /// thread of its own, which answers with [`Msg::Level`]. Nothing gives it up: it reads
    /// one take once.
    fn listen_level(&mut self, ask: crate::level::LevelFileAsk) {
        let store = self.audio_store.clone();
        let tx = self.voice_tx.clone();
        let spawned = std::thread::Builder::new()
            .name("meloet-level".into())
            .spawn(move || {
                let done = crate::level::listen(&*store, &ask, &AtomicBool::new(false));
                let _ = tx.send(Msg::Level(ask.key, done));
            });
        if let Err(e) = spawned {
            eprintln!("meloet: no thread to find the words of a take: {e}");
            let done = crate::level::LevelDone::Unreadable;
            let _ = self.voice_tx.send(Msg::Level(ask.key, done));
        }
    }

    /// One input, the effects it asks for, and the inputs those answer with. Returns the rev.
    fn handle_now(&mut self, input: Input) -> u64 {
        let mut inputs = VecDeque::from([input]);
        while let Some(input) = inputs.pop_front() {
            let now = monotonic_us();
            let (heard, run) = self.heard_with_run(now).unzip();
            self.model.set_now(now, heard);
            self.model.set_heard_run(run);
            let effects = self.model.handle(input);
            // Before anything is asked about the song's audio: where it is looked for.
            self.tell_song_dir();
            for effect in effects {
                match effect {
                    Effect::OpenOutput { node_name } => {
                        self.close_input();
                        inputs.push_back(match self.audio.open(&node_name, &self.shared.stream) {
                            Some(sample_rate) => Input::AudioOpened {
                                node_name,
                                sample_rate,
                            },
                            None => Input::AudioOpenFailed { node_name },
                        });
                        if let Some(feed) = self.audio.rebuilt.take() {
                            *lock(&self.shared.clock) = self.audio.handle.clock().clone();
                            *lock(&self.shared.tempo_map) = map_of(&self.audio.handle);
                            if let Some(midi) = &mut self.midi {
                                midi.feed(self.links.midi_sink(feed));
                            }
                            inputs.push_back(Input::PluginsLost);
                        }
                    }
                    Effect::CloseOutput => {
                        self.close_input();
                        self.audio.close(&self.shared.stream);
                    }
                    Effect::OpenInput {
                        node_name,
                        sink_monitor,
                    } => inputs.push_back(self.open_input(node_name, sink_monitor)),
                    Effect::CloseInput => self.close_input(),
                    Effect::StartVocalRecording {
                        files,
                        format,
                        x_us,
                        taken,
                    } => inputs.push_back(self.start_vocals(files, format, x_us, &taken)),
                    Effect::StopVocalRecording => inputs.push_back(self.stop_vocals()),
                    Effect::WriteRecNote(note) => {
                        // The note on the disk is another recording's from here on.
                        self.input.kept_note = input::KeptNote::None;
                        if let Some(dir) = &self.state_dir
                            && let Err(e) = crate::vocalrec::write_note(dir, &note)
                        {
                            eprintln!("meloet: the note about the recording was not written: {e}");
                        }
                    }
                    Effect::RemoveRecNote => {
                        self.input.kept_note = input::KeptNote::None;
                        if let Some(dir) = &self.state_dir {
                            crate::vocalrec::remove_note(dir);
                        }
                    }
                    Effect::DropVocalFiles(names) => self.drop_vocal_files(&names),
                    Effect::LatencyListen(on) => self.latency_listen(on),
                    Effect::LatencyClick => self.latency_click(),
                    Effect::TestTone => self.audio.command(EngineCommand::TestTone),
                    Effect::MonoListen(on) => {
                        self.audio.command(EngineCommand::SetMonoListen { on });
                    }
                    Effect::MidiOutPorts(ports) => self.audio.midi_out_ports(ports),
                    Effect::MidiClock(port) => self.audio.midi_clock(port),
                    Effect::AllNotesOff => {
                        self.shared.held.release_all();
                        self.typed.forget();
                        self.audio.command(EngineCommand::AllNotesOff);
                    }
                    Effect::RetryAudio { after } => {
                        self.audio_retry_at = Some(Instant::now() + after);
                    }
                    Effect::Engine(EngineOp::KeyRoutes { target_from, also }) => {
                        let sources = &self.shared.held.sources;
                        let routes = sources.routes(target_from.as_deref(), &also);
                        self.audio.set_key_routes(routes);
                    }
                    Effect::Engine(EngineOp::Plug { ticket, spot }) => self.plug(ticket, spot),
                    Effect::Engine(EngineOp::PlugSample { ticket, group }) => {
                        self.plug_sample(ticket, group);
                    }
                    Effect::Engine(op) => {
                        let timeline = matches!(op, EngineOp::Timeline { .. });
                        self.audio.op(op);
                        if timeline {
                            *lock(&self.shared.tempo_map) = map_of(&self.audio.handle);
                        }
                    }
                    Effect::LiveNotes(notes) => self.hub.live_notes(notes),
                    Effect::ReplayGoing(going) => self.hub.replay_going(going),
                    Effect::SaveSettings(settings) => {
                        self.audio.wish_frames = settings.sound.buffer;
                        self.audio.wish_rate = settings.sound.sample_rate;
                        if let Some(dir) = &self.config_dir
                            && let Err(e) = settings::save(dir, &settings)
                        {
                            eprintln!("meloet: settings not saved in {}: {e}", dir.display());
                        }
                    }
                    Effect::SavePresets(presets) => {
                        if let Some(dir) = &self.config_dir
                            && let Err(e) = crate::presets::save(dir, &presets)
                        {
                            eprintln!("meloet: presets not saved in {}: {e}", dir.display());
                        }
                    }
                    Effect::SavePluginFavorites(favorites) => {
                        if let Some(dir) = &self.config_dir
                            && let Err(e) = crate::plugin_favorites::save(dir, &favorites)
                        {
                            let dir = dir.display();
                            eprintln!("meloet: plugin favorites not saved in {dir}: {e}");
                        }
                    }
                    Effect::SaveTemplates(templates) => {
                        if let Some(dir) = &self.config_dir
                            && let Err(e) = crate::templates::save(dir, &templates)
                        {
                            eprintln!("meloet: templates not saved in {}: {e}", dir.display());
                        }
                    }
                    Effect::SaveMacros(macros) => {
                        if let Some(dir) = &self.config_dir
                            && let Err(e) = crate::macros::save(dir, &macros)
                        {
                            eprintln!("meloet: macros not saved in {}: {e}", dir.display());
                        }
                    }
                    Effect::SaveRecentSongs(songs) => {
                        if let Some(dir) = &self.state_dir
                            && let Err(e) = crate::recent::save(dir, &songs)
                        {
                            eprintln!("meloet: recent songs not saved in {}: {e}", dir.display());
                        }
                    }
                    Effect::SaveSong { song, to } => {
                        if let Some(saved) = self.save_song(song, to) {
                            inputs.push_back(saved);
                        }
                    }
                    Effect::ReadSong { path, previous } => {
                        inputs.push_back(read_song(path, previous));
                    }
                    Effect::PickSongFile => {
                        let folder = self.start_folder();
                        if !self.ask_shell(ShellRequest::PickSongFile { folder }) {
                            inputs.push_back(Input::SongFilePicked(None));
                        }
                    }
                    Effect::PickFolder => {
                        let folder = self.place_folder();
                        if !self.ask_shell(ShellRequest::PickFolder { folder }) {
                            inputs.push_back(Input::FolderPicked(None));
                        }
                    }
                    Effect::PickSaveAs { name, again, first } => {
                        let (folder, name) = match again {
                            Some(folder) => (Some(folder), name),
                            None => {
                                let folder = self.place_folder();
                                let name = save_as_name(folder.as_deref(), name);
                                (folder, name)
                            }
                        };
                        let pressed = (folder.as_ref()).map(|folder| folder.join(&name));
                        if !self.ask_shell(ShellRequest::PickSaveAs { folder, name }) {
                            inputs.push_back(Input::SaveAsPicked(pressed.filter(|_| first)));
                        }
                    }
                    Effect::LookAtSavePlace(picked) => {
                        let place = look_at_save_place(&picked, self.model.song_path());
                        inputs.push_back(Input::SavePlaceLooked(place));
                    }
                    Effect::Exit => {
                        self.ask_shell(ShellRequest::Exit);
                    }
                    Effect::WriteRecovery {
                        song,
                        path,
                        cause,
                        ending,
                    } => {
                        let done = if ending {
                            std::mem::take(&mut self.ending)
                        } else {
                            Vec::new()
                        };
                        let mut written = Vec::new();
                        if matches!(self.input.kept_note, input::KeptNote::Waiting) {
                            let (tx, rx) = mpsc::channel();
                            written.push(tx);
                            self.input.kept_note = input::KeptNote::Writing(rx);
                        }
                        match &self.recovery {
                            Some(writer) => writer.write(
                                song,
                                path,
                                crate::state::cause_file(cause),
                                done,
                                written,
                            ),
                            None => {
                                for d in done {
                                    let _ = d.send(());
                                }
                            }
                        }
                    }
                    Effect::SetRecoveryAside => {
                        if let Some(writer) = &self.recovery {
                            writer.set_aside();
                        }
                    }
                    Effect::SwapRecovery => {
                        if let Some(writer) = &self.recovery {
                            writer.swap();
                        }
                    }
                    Effect::RemoveRecovery | Effect::RemoveKeptRecovery => {
                        if let Some(writer) = &self.recovery {
                            if matches!(effect, Effect::RemoveRecovery) {
                                writer.remove();
                            } else {
                                writer.remove_kept();
                            }
                        }
                        // The song brought back was let go of, the kept recording with it.
                        if !matches!(self.input.kept_note, input::KeptNote::None) {
                            self.input.kept_note = input::KeptNote::None;
                            if let Some(dir) = &self.state_dir {
                                crate::vocalrec::remove_note(dir);
                            }
                        }
                    }
                    Effect::EndingReady => {
                        for d in self.ending.drain(..) {
                            let _ = d.send(());
                        }
                    }
                    Effect::ShowFile(path) => {
                        self.ask_shell(ShellRequest::ShowFile { path });
                    }
                    Effect::OpenUrl(url) => {
                        self.ask_shell(ShellRequest::OpenUrl { url });
                    }
                    Effect::OpenFile(path) => {
                        self.ask_shell(ShellRequest::OpenFile { path });
                    }
                    Effect::WriteAiNote {
                        shown,
                        several,
                        language,
                        text,
                    } => {
                        let _ = std::thread::Builder::new()
                            .name("meloet-ai-note".into())
                            .spawn(move || {
                                let path = crate::aihelp::note_path(&shown, several, language);
                                if let Err(e) = crate::aihelp::write_note(&path, &text) {
                                    eprintln!("meloet: the note on the use of AI: {e}");
                                }
                            });
                    }
                    Effect::CheckUpdates => {
                        if let Some(options) = &self.updates {
                            let tx = self.links.tx.clone();
                            let tell = move |version| {
                                let _ = tx.send(Msg::NewVersion(version));
                            };
                            crate::updates::spawn(options.clone(), Box::new(tell));
                        }
                    }
                    Effect::LoadSound(instrument) => self.audio.sounds.load(instrument),
                    Effect::DropSound(instrument) => self.audio.sounds.let_go(instrument),
                    Effect::ScanPlugins(job) => {
                        if let Some(plugins) = &mut self.plugins {
                            match &mut plugins.held {
                                Some(held) => held.push(*job),
                                None => plugins.scanner.scan(*job),
                            }
                        }
                    }
                    Effect::StartStartupCommand {
                        id,
                        run,
                        line,
                        wine,
                    } => {
                        if let Some(startup) = &mut self.startup {
                            startup.start(id, run, line, wine);
                        }
                    }
                    Effect::StopStartupCommand { id } => {
                        if let Some(startup) = &mut self.startup {
                            startup.stop(id);
                        }
                    }
                    Effect::SavePluginScan(cache) => {
                        if let Some(plugins) = &self.plugins {
                            plugins.scanner.save(*cache);
                        }
                    }
                    Effect::PickPluginPlace => {
                        let folder = meloet_os::dirs::home_dir().filter(|d| d.is_dir());
                        if !self.ask_shell(ShellRequest::PickPluginPlace { folder }) {
                            inputs.push_back(Input::PluginPlacePicked(None));
                        }
                    }
                    Effect::LoadPlugin {
                        ticket,
                        key,
                        bundle,
                        host,
                        state,
                        sample_rate,
                        outputs,
                        role,
                    } => {
                        let spec = (bundle, host, sample_rate, &outputs, role);
                        if !self.load_plugin(ticket, &key, spec, state) {
                            inputs.push_back(Input::PluginUnreadable { ticket });
                        }
                    }
                    Effect::DropPlugin { ticket } => {
                        if let Some(side) = &mut self.plugins
                            && let Some(loaded) = side.ready.remove(&ticket)
                        {
                            side.ids.remove(&ticket);
                            // The engine's end first; it never was in the engine.
                            let id = loaded.id;
                            drop(loaded);
                            side.hosts.unload(id, Box::new(|_| {}));
                        }
                    }
                    Effect::SetPluginState { ticket, state } => {
                        if let Some(side) = &self.plugins
                            && let Some((id, _)) = side.ids.get(&ticket)
                        {
                            side.hosts.set_state(*id, state.to_vec(), Box::new(|_| {}));
                        }
                    }
                    Effect::SetPluginOutputs { ticket, outputs } => {
                        if let Some(side) = &self.plugins
                            && let Some((id, _)) = side.ids.get(&ticket)
                        {
                            let outputs = output_settings(&outputs);
                            side.hosts.set_outputs(*id, outputs, Box::new(|_| {}));
                        }
                    }
                    Effect::ReloadPlugin {
                        ticket,
                        sample_rate,
                    } => {
                        let id = (self.plugins.as_ref())
                            .and_then(|side| Some((side, side.ids.get(&ticket)?.0)));
                        match id {
                            Some((side, id)) => {
                                let block = self.audio.handle.plugin_block().clone();
                                let done = self.loaded_sink(ticket);
                                side.hosts.reload(id, sample_rate, block, done);
                            }
                            None => inputs.push_back(Input::PluginUnreadable { ticket }),
                        }
                    }
                    Effect::AskPlugin { ticket, ask } => {
                        if let Some(lost) = self.ask_plugin(ticket, ask) {
                            inputs.push_back(Input::PluginSaid { ticket, said: lost });
                        }
                    }
                    Effect::ParamValues(values) => self.hub.param_values(values),
                    Effect::FileEvent(event) => self.hub.event(event),
                    Effect::LoadSf2(key) => {
                        let rate = self.audio.handle.meters().sample_rate();
                        self.audio.sf2.load(key, rate);
                    }
                    Effect::DropSf2(key) => self.audio.sf2.let_go(&key),
                    Effect::RemoveSf2(file) => self.audio.sf2.remove(&file),
                    Effect::LoadPiece(key) => match &mut self.audio.samplers {
                        Some(samplers) => samplers.load(key),
                        None => inputs.push_back(Input::PieceUnreadable(key)),
                    },
                    Effect::DropPiece(key) => {
                        if let Some(samplers) = &mut self.audio.samplers {
                            samplers.let_go(&key);
                        }
                    }
                    Effect::PickSf2 => {
                        let folder = meloet_os::dirs::home_dir().filter(|d| d.is_dir());
                        if !self.ask_shell(ShellRequest::PickSf2 { folder }) {
                            inputs.push_back(Input::Sf2Picked(None));
                        }
                    }
                    Effect::AddSf2(path) => {
                        if !self.audio.sf2.add(path.clone()) {
                            let file = path.file_name().unwrap_or_default();
                            inputs.push_back(Input::Sf2NotAdded {
                                file: file.to_string_lossy().into_owned(),
                            });
                        }
                    }
                    Effect::PickSfz => {
                        let folder = meloet_os::dirs::home_dir().filter(|d| d.is_dir());
                        if !self.ask_shell(ShellRequest::PickSfz { folder }) {
                            inputs.push_back(Input::SfzPicked(None));
                        }
                    }
                    Effect::AddSfz(path) => {
                        if !self.audio.sf2.add_sfz(path.clone()) {
                            let file = path.file_name().unwrap_or_default();
                            inputs.push_back(Input::SfzNotAdded {
                                file: file.to_string_lossy().into_owned(),
                                problem: meloet_protocol::SfzProblem::NotSfz,
                            });
                        }
                    }
                    Effect::PickAudio { many } => {
                        let folder = (meloet_os::dirs::music_dir()
                            .or_else(meloet_os::dirs::home_dir))
                        .filter(|d| d.is_dir());
                        if !self.ask_shell(ShellRequest::PickAudio { folder, many }) {
                            inputs.push_back(Input::AudioPicked(Vec::new()));
                        }
                    }
                    Effect::BringAudio {
                        ticket,
                        paths,
                        taken,
                    } => match &self.keeper {
                        Some(keeper) => keeper.bring(ticket, paths, taken),
                        None => inputs.push_back(Input::Audio(AudioNews::Brought {
                            ticket,
                            files: Vec::new(),
                        })),
                    },
                    Effect::WatchAudio {
                        serial,
                        sources,
                        sample_rate,
                    } => {
                        // First the peaks a recording made while it was written: the thread
                        // of the audio files then finds them and does not make them again.
                        self.keep_recorded_peaks();
                        if let Some(keeper) = &self.keeper {
                            keeper.watch(serial, sources, sample_rate);
                        }
                    }
                    Effect::FindAudio { source, path } => {
                        if let Some(keeper) = &self.keeper {
                            keeper.find(source, path);
                        }
                    }
                    Effect::MeasureAudio { ticket, played } => match &self.keeper {
                        Some(keeper) => keeper.measure(ticket, played),
                        None => inputs.push_back(Input::Audio(AudioNews::Measured {
                            ticket,
                            peaks: vec![None; played.len()],
                        })),
                    },
                    Effect::ReverseAudio {
                        ticket,
                        played,
                        taken,
                    } => match &self.keeper {
                        Some(keeper) => keeper.reverse(ticket, played, taken),
                        None => inputs.push_back(Input::Audio(AudioNews::Reversed {
                            ticket,
                            files: vec![None; played.len()],
                        })),
                    },
                    // Here and now: meloet may end right after.
                    Effect::ClearWorkAudio => self.audio_store.clear_work(),
                    Effect::Export(ask) => inputs.extend(self.export_ask(ask)),
                    Effect::Bounce(ask) => inputs.extend(self.bounce_ask(ask)),
                    Effect::ListenVoice(ask) => self.listen_voice(ask),
                    Effect::ListenOnsets(ask) => self.listen_onsets(ask),
                    Effect::ListenLevel(ask) => self.listen_level(ask),
                    Effect::TakeBounced {
                        ticket,
                        temp,
                        wanted,
                        taken,
                    } => match &self.keeper {
                        Some(keeper) => keeper.adopt(ticket, temp, wanted, taken),
                        None => {
                            let _ = std::fs::remove_file(&temp);
                            inputs.push_back(Input::Audio(AudioNews::Adopted {
                                ticket,
                                audio: None,
                            }));
                        }
                    },
                    Effect::AiLink(on) => {
                        if let Some(switch) = &self.ai_switch {
                            switch(on);
                        }
                    }
                    Effect::Pack(ask) => {
                        if let Some(fetcher) = &self.fetcher {
                            match ask {
                                PackAsk::Job(job) => fetcher.ask(job),
                                PackAsk::Stop { round } => fetcher.stop(round),
                            }
                        }
                    }
                    Effect::PickReference => {
                        let folder = (meloet_os::dirs::music_dir()
                            .or_else(meloet_os::dirs::home_dir))
                        .filter(|d| d.is_dir());
                        if !self.ask_shell(ShellRequest::PickReference { folder }) {
                            inputs.push_back(Input::ReferencePicked(None));
                        }
                    }
                    Effect::PrepareReference { ticket, path, rate } => {
                        let current = self.reference_ticket.clone();
                        self.prepare_reference(&current, ticket, path, rate);
                    }
                    Effect::ReferenceAudio(prepared) => self.audio.set_reference(prepared),
                    Effect::ReferenceHeard { on, gain } => {
                        self.audio.command(EngineCommand::SetReference { on, gain });
                    }
                    Effect::PickSettingsExport { again } => {
                        let (folder, name) = match again {
                            Some(path) => (
                                path.parent().map(Path::to_path_buf),
                                (path.file_name().unwrap_or_default().to_string_lossy())
                                    .into_owned(),
                            ),
                            None => (
                                meloet_os::dirs::home_dir().filter(|d| d.is_dir()),
                                crate::settings_file::FILE_NAME.to_owned(),
                            ),
                        };
                        if !self.ask_shell(ShellRequest::PickSettingsExport { folder, name }) {
                            inputs.push_back(Input::SettingsExportPicked(None));
                        }
                    }
                    Effect::PickSettingsImport => {
                        let folder = meloet_os::dirs::home_dir().filter(|d| d.is_dir());
                        if !self.ask_shell(ShellRequest::PickSettingsImport { folder }) {
                            inputs.push_back(Input::SettingsImportPicked(None));
                        }
                    }
                    Effect::WriteSettingsFile { path, text } => {
                        let written = crate::settings_file::write(&path, &text);
                        if let Err(e) = &written {
                            eprintln!("meloet: settings not written to {}: {e}", path.display());
                        }
                        inputs.push_back(Input::SettingsExportWritten(written.is_ok()));
                    }
                    Effect::ReadSettingsFile(path) => {
                        let file = crate::settings_file::read(&path).map(Box::new);
                        inputs.push_back(Input::SettingsFileRead(file));
                    }
                    Effect::PickMidi => {
                        let folder = (meloet_os::dirs::music_dir()
                            .or_else(meloet_os::dirs::home_dir))
                        .filter(|d| d.is_dir());
                        if !self.ask_shell(ShellRequest::PickMidi { folder }) {
                            inputs.push_back(Input::MidiPicked(None));
                        }
                    }
                    Effect::ReadMidi {
                        path,
                        origin,
                        goes,
                        serial,
                    } => {
                        let (file, too_many) = read_midi(&path);
                        inputs.push_back(Input::MidiRead {
                            name: meloet_smf::import::file_name(&path),
                            origin,
                            goes,
                            file,
                            too_many,
                            serial,
                        });
                    }
                    Effect::PickMaterialFolder => {
                        let folder = (meloet_os::dirs::music_dir()
                            .or_else(meloet_os::dirs::home_dir))
                        .filter(|d| d.is_dir());
                        if !self.ask_shell(ShellRequest::PickMaterialFolder { folder }) {
                            inputs.push_back(Input::MaterialFolderPicked(None));
                        }
                    }
                    Effect::ScanMaterials {
                        ticket,
                        folders,
                        room,
                    } => self.scan_materials(ticket, folders, room),
                    Effect::PrepareMaterial { ticket, ask } => self.prepare_material(ticket, ask),
                    Effect::PlayMaterial(sound) => self.audio.play_material(sound),
                    Effect::EarCopy { ticket, ask } => self.ear_copy(ticket, ask),
                    Effect::PlayEarCopy(sound) => self.audio.play_ear_copy(sound),
                }
            }
            if let Some(side) = &mut self.plugins {
                side.unload_gone();
            }
        }
        self.audio.want_made();
        self.shared
            .stream
            .wants_sound
            .store(self.model.wants_sound(), Relaxed);
        self.shared
            .stream
            .wants_loading_key
            .store(self.model.wants_loading_key(), Relaxed);
        self.shared
            .fixed_velocity
            .store(self.model.fixed_velocity().unwrap_or(0), Relaxed);
        (self.shared.step_input).store(self.model.step_input_on(), Relaxed);
        let (learning, tied) = self.model.knob_watch();
        (self.shared.knobs).publish(learning, &ties::tied_bits(tied));
        let seats = self.model.track_seats();
        let mut told = lock(&self.shared.stream.track_seats);
        if *told != seats {
            *told = seats;
        }
        drop(told);
        let seats = self.model.folder_seats();
        let mut told = lock(&self.shared.stream.folder_seats);
        if *told != seats {
            *told = seats;
        }
        drop(told);
        (self.shared.stream.returns_past_b).store(self.model.returns_past_b(), Relaxed);
        self.sync_mics();
        self.follow_typed();
        self.audio.analysis.want(self.model.analysis_wants());
        self.hub.publish(self.model.view())
    }

    /// Where the answer to a load goes: to the core thread, from the plugins' thread.
    fn loaded_sink(&self, ticket: u64) -> Box<dyn FnOnce(Result<Loaded, HostError>) + Send> {
        let tx = self.links.tx.clone();
        Box::new(move |loaded| {
            let _ = tx.send(Msg::PluginLoaded { ticket, loaded });
        })
    }

    /// [`Effect::AskPlugin`]: the answer comes from the plugins' thread, as an input. Returns
    /// the answer when there is no plugin to ask and the rules wait for one.
    fn ask_plugin(&self, ticket: u64, ask: PluginAsk) -> Option<PluginSaid> {
        let side = self.plugins.as_ref();
        let Some((side, id)) = side.and_then(|side| Some((side, side.ids.get(&ticket)?.0))) else {
            return match ask {
                PluginAsk::State(ask) => Some(PluginSaid::State { ask, state: None }),
                PluginAsk::PutState { .. } => Some(PluginSaid::StatePut(Err(HostError::Gone))),
                PluginAsk::OpenWindow { .. } => Some(PluginSaid::WindowFailed),
                _ => None,
            };
        };
        let tx = self.links.tx.clone();
        let say = move |said| {
            let _ = tx.send(Msg::Input(Input::PluginSaid { ticket, said }, None));
        };
        let hosts = &side.hosts;
        match ask {
            PluginAsk::OpenWindow { title, next } => {
                let done = move |open: Result<_, HostError>| {
                    if let Err(e) = open {
                        eprintln!("meloet: a plugin's window was not opened: {e}");
                        say(PluginSaid::WindowFailed);
                    }
                };
                match next.and_then(|next| side.ids.get(&next)) {
                    Some(&(next, _)) => hosts.open_window_before(id, title, next, Box::new(done)),
                    None => hosts.open_window(id, title, Box::new(done)),
                }
            }
            PluginAsk::CloseWindow => hosts.close_window(id, Box::new(|_| {})),
            PluginAsk::Params { ask } => {
                let done = move |params: Result<_, HostError>| match params {
                    Ok(params) => say(PluginSaid::Params { ask, params }),
                    Err(e) => eprintln!("meloet: a plugin did not list its parameters: {e}"),
                };
                hosts.params(id, Box::new(done));
            }
            PluginAsk::SetParam { param, value } => {
                let done = move |now: Result<_, HostError>| {
                    if let Ok(now) = now {
                        say(PluginSaid::Param(now));
                    }
                };
                hosts.set_param(id, param, value, Box::new(done));
            }
            PluginAsk::State(ask) => {
                let done = move |state: Result<Vec<u8>, HostError>| {
                    let state = state.ok().map(Arc::from);
                    say(PluginSaid::State { ask, state });
                };
                hosts.state(id, Box::new(done));
            }
            PluginAsk::PutState { state } => {
                // Answers come in order: the state is asked for once the plugin has taken it.
                let refused = Arc::new(AtomicBool::new(false));
                let (refusing, say) = (refused.clone(), Arc::new(say));
                let say_set = say.clone();
                let set = move |put: Result<(), HostError>| {
                    if let Err(e) = put {
                        refusing.store(true, Relaxed);
                        say_set(PluginSaid::StatePut(Err(e)));
                    }
                };
                let got = move |state: Result<Vec<u8>, HostError>| {
                    if !refused.load(Relaxed) {
                        say(PluginSaid::StatePut(state.map(Arc::from)));
                    }
                };
                hosts.try_state(id, state.to_vec(), Box::new(set));
                hosts.state(id, Box::new(got));
            }
            PluginAsk::ReadText { param, text } => {
                let done = move |read: Result<_, HostError>| {
                    if let Ok(read) = read {
                        say(PluginSaid::TextRead { param, read });
                    }
                };
                hosts.read_text(id, param, text, Box::new(done));
            }
            PluginAsk::Texts { ask, param, values } => {
                let done = move |texts: Result<_, HostError>| {
                    if let Ok(texts) = texts {
                        say(PluginSaid::Texts { ask, texts });
                    }
                };
                hosts.texts(id, param, values, Box::new(done));
            }
            PluginAsk::Watch { on } => hosts.watch(id, on),
        }
        None
    }

    /// [`AiAsk::Preset`]: the plugin's host answers the AI link from the plugins' thread. It
    /// changes nothing of the song, so the rules are not asked.
    fn ask_preset(&self, place: PluginPlace, ask: PresetAsk, reply: Sender<AiAnswer>) {
        let ticket = (self.model.plugin_tickets().into_iter()).find(|(p, _)| *p == place);
        let side = self.plugins.as_ref();
        let id = ticket.and_then(|(_, ticket)| Some(side?.ids.get(&ticket)?.0));
        let (Some(side), Some(id)) = (side, id) else {
            let _ = reply.send(AiAnswer::Refused(AiRefusal::PluginNotLoaded));
            return;
        };
        let done = move |said: Result<PresetSaid, HostError>| {
            let _ = reply.send(match said {
                Ok(said) => AiAnswer::Preset(said),
                Err(HostError::Refused(why)) => AiAnswer::Refused(AiRefusal::Cannot(why)),
                Err(_) => AiAnswer::Refused(AiRefusal::PluginNotLoaded),
            });
        };
        side.hosts.preset(id, ask, Box::new(done));
    }

    /// [`Effect::LoadPlugin`]: its bundle and what that sounds in, its sample rate, the
    /// settings of its output sets and its role in `spec`. Returns whether the load was asked
    /// for.
    fn load_plugin(
        &self,
        ticket: u64,
        key: &str,
        (bundle, host, sample_rate, outputs, role): (
            PathBuf,
            HostKind,
            u32,
            &PluginOutputs,
            PluginRole,
        ),
        state: PlugState,
    ) -> bool {
        let (Some(side), Ok(key)) = (&self.plugins, key.parse::<PluginKey>()) else {
            return false;
        };
        let start = match state {
            PlugState::Fresh => StartState::Fresh,
            PlugState::Bytes(state) => StartState::Bytes(state.to_vec()),
            PlugState::Of(other) => match side.ids.get(&other) {
                Some((id, _)) => StartState::Of(*id),
                None => StartState::Fresh,
            },
        };
        let spec = LoadSpec {
            key,
            bundle,
            sample_rate,
            outputs: output_settings(outputs),
            role,
            host,
        };
        let block = self.audio.handle.plugin_block().clone();
        (side.hosts).load_with(spec, start, block, self.loaded_sink(ticket));
        true
    }

    /// `EngineOp::Plug`: the plugin loaded under the ticket goes into the engine.
    fn plug(&mut self, ticket: u64, spot: Spot) {
        let Some((slot, which, tell)) = self.plugins.as_mut().and_then(|s| s.take(ticket)) else {
            return;
        };
        match spot {
            Spot::Seat(seat) | Spot::Trial(seat) => {
                let plugin = Box::new(HousedInstrument::new(slot, which, tell));
                (self.audio).plug_instrument(seat, matches!(spot, Spot::Trial(_)), plugin);
            }
            Spot::Insert(strip, slot_at) => {
                let plugin = Box::new(HousedEffect::new(slot, which, tell));
                self.audio.plug_effect(strip, slot_at, plugin);
            }
            // A sample comes with its phrase (`EngineOp::PlugSample`).
            Spot::Sample => {}
        }
    }

    /// `EngineOp::PlugSample`: the plugin plays the phrase of the group on the sample seat.
    fn plug_sample(&mut self, ticket: u64, group: InstrumentGroup) {
        let Some((slot, which, tell)) = self.plugins.as_mut().and_then(|s| s.take(ticket)) else {
            return;
        };
        let plugin = Box::new(HousedInstrument::new(slot, which, tell));
        if self.audio.stream.is_some() {
            let player = PhrasePlayer::new(plugin, phrases::for_group(group));
            let sent = self.audio.handle.play_sample(Box::new(player));
            self.audio.keep(sent);
        }
    }

    /// Tells the audio store where the song's file is, when that changed: another song
    /// (opened, new), or the same song in another folder (saved, saved under another name).
    fn tell_song_dir(&mut self) {
        let now = (self.model.song_serial(), self.model.song_dir());
        if self.song_told.as_ref() == Some(&now) {
            return;
        }
        let same_song = self
            .song_told
            .as_ref()
            .is_some_and(|(serial, _)| *serial == now.0);
        match (same_song, &now.1) {
            (true, Some(dir)) => self.audio_store.song_moved(dir.clone()),
            (_, dir) => self.audio_store.set_song_dir(dir.clone()),
        }
        self.song_told = Some(now);
    }

    /// [`Effect::SaveSong`]. With plugins in the song their states are asked for first, all
    /// at once, and the song is written on a thread of its own once they have answered or
    /// [`STATE_WAIT`] is over: the answer then comes later, as a message. A song with audio
    /// is written on that thread too, saying how far the files are put in place
    /// (`Input::SavingAudio`), and so is a song written over another one, whose audio files
    /// may be read to compare them. Without any of these the song is written here and the
    /// answer is returned.
    fn save_song(&mut self, song: Box<Song>, to: SaveTo) -> Option<Input> {
        let songs_dir = self.songs_dir.clone();
        let asked: Vec<(PluginPlace, SlotId)> = match &self.plugins {
            Some(side) => (self.model.plugin_tickets().into_iter())
                .filter_map(|(place, ticket)| Some((place, side.ids.get(&ticket)?.0)))
                .collect(),
            None => Vec::new(),
        };
        let store = self.audio_store.clone();
        let side = self.plugins.as_ref().filter(|_| !asked.is_empty());
        let over = matches!(to, SaveTo::Over { .. });
        if side.is_none() && !over && meloet_songfile::saved_audio(&song).is_empty() {
            return Some(save_song(
                songs_dir.as_deref(),
                &song,
                to,
                &store,
                &mut |_| {},
            ));
        }
        let (states, answers) = mpsc::channel();
        if let Some(side) = side {
            for &(place, id) in &asked {
                let states = states.clone();
                let done = move |state| {
                    let _ = states.send((place, state));
                };
                side.hosts.state(id, Box::new(done));
            }
        }
        drop(states);
        let tx = self.links.tx.clone();
        let saver = std::thread::Builder::new()
            .name("meloet-save".into())
            .spawn(move || {
                let until = Instant::now() + STATE_WAIT;
                let mut song = *song;
                // Ends early when every plugin has answered: the senders are gone then.
                while let Ok((place, state)) =
                    answers.recv_timeout(until.saturating_duration_since(Instant::now()))
                {
                    if let Ok(state) = state {
                        with_plugin_state(&mut song, place, state);
                    }
                }
                let mut tell = |p: Settling| {
                    let input = Input::SavingAudio {
                        done: p.done,
                        total: p.total,
                        done_bytes: p.done_bytes,
                        total_bytes: p.total_bytes,
                    };
                    let _ = tx.send(Msg::Input(input, None));
                };
                let saved = save_song(songs_dir.as_deref(), &song, to, &store, &mut tell);
                let _ = tx.send(Msg::Input(saved, None));
            });
        match saver {
            Ok(_) => None,
            Err(e) => {
                eprintln!("meloet: the song was not saved: {e}");
                Some(Input::SongNotSaved)
            }
        }
    }

    /// Returns whether there was a shell to ask.
    fn ask_shell(&self, request: ShellRequest) -> bool {
        match &*lock(&self.shared.shell) {
            Some(shell) => {
                shell(request);
                true
            }
            None => false,
        }
    }

    /// The folder of the song file in use, or else [`open_place`].
    fn start_folder(&self) -> Option<PathBuf> {
        let song_folder = self.model.song_path().and_then(Path::parent);
        open_place(song_folder, self.songs_dir.as_deref())
    }

    /// For a window whose save makes a new song folder in the place picked: the folder that
    /// holds the song's folder, or else [`save_place`].
    fn place_folder(&self) -> Option<PathBuf> {
        let song_folder = self.model.song_path().and_then(Path::parent);
        save_place(
            song_folder.and_then(Path::parent),
            self.songs_dir.as_deref(),
        )
    }
}

/// Where the window to open a song starts: `folder` when it is there; else the songs folder
/// when anything is in it; else the folder the songs folder is in (the music folder, where
/// the songs of a meloet before the songs folder are).
fn open_place(folder: Option<&Path>, songs_dir: Option<&Path>) -> Option<PathBuf> {
    if let Some(folder) = folder.filter(|d| d.is_dir()) {
        return Some(folder.to_path_buf());
    }
    let songs = songs_dir?;
    if std::fs::read_dir(songs).is_ok_and(|mut entries| entries.next().is_some()) {
        return Some(songs.to_path_buf());
    }
    songs.parent().filter(|d| d.is_dir()).map(Path::to_path_buf)
}

/// Where a window that saves a new song folder starts: `folder` when it is there; else the
/// songs folder, made when it is not there yet; else the folder it is in, when that is there.
pub(crate) fn save_place(folder: Option<&Path>, songs_dir: Option<&Path>) -> Option<PathBuf> {
    if let Some(folder) = folder.filter(|d| d.is_dir()) {
        return Some(folder.to_path_buf());
    }
    let songs = songs_dir?;
    if songs.is_dir() || std::fs::create_dir_all(songs).is_ok() {
        return Some(songs.to_path_buf());
    }
    songs.parent().filter(|d| d.is_dir()).map(Path::to_path_buf)
}

/// The name 「名前をつけて保存」 fills in: the one a save into `folder`, where the window starts,
/// gives the song ([`meloet_songfile::new_folder_name`]), so that no folder of that name is
/// there for the window to go into; nor the name of `folder` itself, which [`split_save_as`]
/// would read as a folder gone into (counted on from 「 2」). Without a folder, the song's name.
pub(crate) fn save_as_name(folder: Option<&Path>, song: String) -> String {
    let Some(folder) = folder else {
        return song;
    };
    let name = meloet_songfile::new_folder_name(folder, &song);
    match crate::exporting::named_folder(folder, std::ffi::OsStr::new(&name)) {
        true => meloet_songfile::new_folder_name(folder, &format!("{name} 2")),
        false => name,
    }
}

/// Where an export's save window starts: `folder` when it is there; when `folder` is the songs
/// folder (a song never saved) and it is not there yet, as [`save_place`] has it; else the
/// window's own first place.
fn export_place(folder: Option<&Path>, songs_dir: Option<&Path>) -> Option<PathBuf> {
    match folder {
        Some(folder) if folder.is_dir() => Some(folder.to_path_buf()),
        Some(folder) if Some(folder) == songs_dir => save_place(None, songs_dir),
        _ => None,
    }
}

/// Does [`Effect::SaveSong`] and gives its answer. The audio the song names is put into
/// the song's folder first, then the song's file is written (docs/architecture.md 22-4).
/// `tell` hears how far that is ([`AudioStore::settle`](crate::audiofiles::AudioStore)).
pub(crate) fn save_song(
    songs_dir: Option<&Path>,
    song: &meloet_model::Song,
    to: SaveTo,
    store: &crate::audiofiles::AudioStore,
    tell: &mut dyn FnMut(Settling),
) -> Input {
    // Only what a clip plays, and the baked sounds a save keeps: the audio of deleted
    // clips stays in the work place.
    let names: Vec<String> = (meloet_songfile::saved_audio(song).iter())
        .map(|a| a.file.clone())
        .collect();
    let saved = match to {
        SaveTo::File(path) => {
            let dir = path.parent().filter(|d| !d.as_os_str().is_empty());
            store
                .settle(dir.unwrap_or(Path::new(".")), &names, tell)
                .and_then(|()| meloet_songfile::save(&path, song))
                .map(|()| (path, song.doc.name.clone()))
        }
        SaveTo::NewFolder(folder) => match folder.as_deref().or(songs_dir) {
            Some(folder) => {
                meloet_songfile::save_new_with(folder, song, |dir| store.settle(dir, &names, tell))
            }
            None => Err(std::io::Error::other("no songs folder")),
        },
        SaveTo::Over { folder, name } => {
            let (path, name) = meloet_songfile::first_place(&folder, &name);
            let dir = path.parent().unwrap_or(&folder);
            let there = path.is_file();
            if there && !store.clashes(dir, &all_audio_names(song)) {
                let mut named = song.clone();
                named.doc.name = name.clone();
                store
                    .settle(dir, &names, tell)
                    .and_then(|()| meloet_songfile::save(&path, &named))
                    .map(|()| (path, name))
            } else {
                if there {
                    eprintln!(
                        "meloet: {} holds other audio under names this song plays: \
                         saved as a new song beside it",
                        dir.display()
                    );
                }
                meloet_songfile::save_new_with(&folder, song, |dir| store.settle(dir, &names, tell))
            }
        }
    };
    match saved {
        Ok((path, name)) => Input::SongSaved { path, name },
        Err(e) => {
            eprintln!("meloet: the song was not saved: {e}");
            Input::SongNotSaved
        }
    }
}

/// Every audio file name the song in memory can play: its audio table (which keeps what a
/// deleted clip played) and its baked sounds.
fn all_audio_names(song: &Song) -> Vec<String> {
    let table = song.doc.audio.iter().map(|a| a.file.clone());
    let baked = song.session.baked.iter().map(|b| b.source.file.clone());
    table.chain(baked).collect()
}

/// Does [`Effect::LookAtSavePlace`]: what is at the place the save window gave (`picked`).
/// `own`: the song's file.
pub(crate) fn look_at_save_place(picked: &Path, own: Option<&Path>) -> Option<SavePlace> {
    let (folder, typed) = split_save_as(picked)?;
    let (file, name) = meloet_songfile::first_place(&folder, &typed);
    let real = |p: &Path| std::fs::canonicalize(p).ok();
    if own.is_some_and(|own| real(own).is_some_and(|own| real(&file) == Some(own))) {
        return Some(SavePlace::Own);
    }
    Some(if file.is_file() {
        SavePlace::Song { folder, name }
    } else {
        SavePlace::New {
            folder,
            name: typed,
        }
    })
}

/// The folder and the song's name from the path the save window gave. A name typed with the
/// song file's extension is taken without it. The window goes into a folder whose name is
/// typed, and shows a song's folder with its file in it: a path in a folder of the name typed,
/// or in a song's folder, is read as the place of that folder, so that no song folder is made
/// inside another (the name is then taken: a song of it is asked about, anything else gets
/// " 2" as any name taken).
fn split_save_as(path: &Path) -> Option<(PathBuf, String)> {
    let folder = path.parent().filter(|d| !d.as_os_str().is_empty())?;
    let name = path.file_name()?.to_string_lossy();
    let suffix = format!(".{}", meloet_songfile::EXTENSION);
    let name = name.strip_suffix(&suffix).unwrap_or(&name).trim();
    if name.is_empty() {
        return None;
    }
    let went_in = crate::exporting::named_folder(folder, std::ffi::OsStr::new(name))
        || meloet_songfile::is_song_folder(folder);
    let folder = match folder.parent().filter(|d| !d.as_os_str().is_empty()) {
        Some(around) if went_in => around,
        _ => folder,
    };
    Some((folder.to_path_buf(), name.to_owned()))
}

/// Does [`Effect::ReadSong`] and gives its answer.
pub(crate) fn read_song(path: PathBuf, previous: bool) -> Input {
    let from = if previous {
        meloet_songfile::previous_path(&path)
    } else {
        path.clone()
    };
    match meloet_songfile::read(&from) {
        Ok(song) => Input::SongRead {
            path,
            song: Box::new(song),
            from_previous: previous,
        },
        Err(e) => {
            eprintln!("meloet: cannot read {}: {e:?}", from.display());
            let newer = match e {
                meloet_songfile::ReadError::TooNew { version } => Some(version),
                _ => None,
            };
            // A newer song is not "broken": its copy before is not offered in its place.
            let previous = !previous
                && newer.is_none()
                && meloet_songfile::read(&meloet_songfile::previous_path(&path)).is_ok();
            Input::SongUnreadable {
                path,
                previous,
                newer,
            }
        }
    }
}

/// The MIDI file at `path`, and whether it was refused for holding more notes than a read
/// takes.
pub(crate) fn read_midi(path: &Path) -> (Option<Box<meloet_smf::smf::Smf>>, bool) {
    use meloet_smf::import::ReadError;
    match meloet_smf::import::read_path(path) {
        Ok(file) => (Some(Box::new(file)), false),
        Err(why) => {
            eprintln!("meloet: {why}");
            (None, matches!(why, ReadError::TooManyNotes { .. }))
        }
    }
}

/// Reads the recovery file in `dir` and the kept one beside it, and the song's file each
/// names.
pub(crate) fn recovery_start(dir: &Path, names: meloet_model::Language) -> Option<RecoveryStart> {
    let read_saved = |path: &Path| {
        meloet_songfile::read(path)
            .inspect_err(|e| eprintln!("meloet: cannot read {}: {e:?}", path.display()))
            .ok()
            .map(Box::new)
    };
    let mut found = recovery::find(dir);
    let mut kept = recovery::find_kept(dir);
    // With no recovery file, a kept file that does not read is told of as one.
    if found.is_none() && matches!(kept, Some(recovery::Found::Unreadable { .. })) {
        found = kept.take();
    }
    // A recording of the input that was going on when meloet ended (docs/architecture.md
    // 22-7). With a recovery file that does not read, the note waits for the next start.
    let note = match found {
        Some(recovery::Found::Unreadable { .. }) => None,
        _ => crate::vocalrec::read_note(dir),
    };
    // Only the kept file was left: it is the recovery file from here on. (With a note, the
    // recording was made over the song as saved, and the kept file stays beside that.)
    if found.is_none() && note.is_none() && kept.is_some() {
        if let Err(e) = recovery::bring_kept(dir) {
            eprintln!("meloet: cannot rename the kept recovery file: {e}");
        }
        found = kept.take();
    }
    let kept_read = match kept {
        Some(recovery::Found::Read(r)) => Some(Box::new(RecoveryStart::Read {
            saved: r.path.as_deref().and_then(read_saved),
            song: Box::new(r.song),
            path: r.path,
            cause: crate::state::cause_view(r.cause),
            written_ms: r.written_ms,
            vocals: None,
            kept: None,
        })),
        _ => None,
    };
    let found = match (found, &note) {
        (Some(found), _) => found,
        (None, None) => return None,
        // Only the recording was left: as a recovery file written now, of the song as saved.
        (None, Some(note)) => {
            let path = note.song.as_ref().map(PathBuf::from);
            let song =
                (path.as_deref().and_then(read_saved)).map_or_else(|| Song::new_in(names), |s| *s);
            recovery::Found::Read(Box::new(recovery::Recovered {
                song,
                path,
                cause: recovery::Cause::Sudden,
                written_ms: recovery::now_ms(),
            }))
        }
    };
    Some(match found {
        recovery::Found::Read(r) => {
            let mut song = r.song;
            // The note stays while it is the only place that knows where the clips belong:
            // until the recovery file holds them (`input::KeptNote`).
            let vocals = note.and_then(|note| {
                let kept = input::keep_vocals(dir, &note, &mut song.doc, names);
                if kept.is_none() {
                    crate::vocalrec::remove_note(dir);
                }
                kept
            });
            RecoveryStart::Read {
                saved: r.path.as_deref().and_then(read_saved),
                song: Box::new(song),
                path: r.path,
                cause: crate::state::cause_view(r.cause),
                written_ms: r.written_ms,
                vocals,
                kept: kept_read,
            }
        }
        recovery::Found::Unreadable { kept, unread } => {
            eprintln!(
                "meloet: the recovery file did not read; kept as {}",
                kept.display()
            );
            RecoveryStart::Unreadable {
                kept,
                saved: unread
                    .path
                    .and_then(|p| read_saved(&p).map(|song| (p, song))),
                behind: kept_read,
            }
        }
    })
}

impl Worker {
    /// The place the audio files are opened from has other files now (a file was brought
    /// in or made ready, the song's folder is another one): the vocal clips are read
    /// again from where the song is.
    fn audio_files_changed(&mut self) {
        self.audio.readahead.store_changed();
        self.audio.resend_clips();
    }

    #[cfg_attr(not(feature = "dev-hooks"), allow(unused_variables))]
    fn housekeeping(&mut self, last: bool) {
        self.poll_engine();
        self.audio.handle.drop_retired();
        self.audio.sounds.give_back_freed();
        if self.audio.log_missing() {
            self.handle(Input::DiskTooSlow);
        }
        self.audio.follow_store();
        self.audio.follow_made();
        if let (Some(maker), Some(heard)) = (&self.audio.maker, self.audio.handle.heard_now()) {
            maker.set_near(heard.tick.max(0.0) as u64);
        }
        self.audio.want_made();
        if let Some(side) = &mut self.plugins {
            side.unload_gone();
        }
        if let Some(input) = self.export_tick() {
            self.handle(input);
        }
        let mut samples = Vec::new();
        while let Some(record) = self.audio.handle.pop_latency() {
            if let Some(ms) = key_to_sound_ms(record) {
                samples.push(ms);
                #[cfg(feature = "dev-hooks")]
                if let Some(log) = &mut self.key_to_sound {
                    log.add(record);
                }
            }
        }
        for ms in samples {
            self.handle(Input::LatencySample { ms });
        }
        #[cfg(feature = "dev-hooks")]
        if let Some(log) = &mut self.key_to_sound {
            let state = self.hub.snapshot().state.audio;
            log.write(
                last,
                state.sample_rate.unwrap_or(0),
                state.requested_frames,
                state.actual_frames,
            );
        }
        #[cfg(feature = "dev-hooks")]
        if let (Some(log), Some(side)) = (&mut self.plugin_log, &self.plugins) {
            log.look(last, || side.hosts.processes());
        }
        #[cfg(feature = "dev-hooks")]
        if let Some(log) = &mut self.memory_log {
            let (model, audio) = (&self.model, &self.audio);
            log.look(last, || {
                let bank = |name: String, bytes: usize, holders: usize| {
                    serde_json::json!({"name": name, "mb": bytes as f64 / 1048576.0, "holders": holders})
                };
                let sounds = audio.sounds.held().into_iter();
                let sf2 = audio.sf2.held().into_iter();
                let samplers = audio.samplers.as_ref().map(|s| s.held()).unwrap_or_default();
                serde_json::json!({
                    "sounds": sounds.map(|(i, b, h)| bank(i.name().to_owned(), b, h)).collect::<Vec<_>>(),
                    "sf2": sf2.map(|(k, b, h)| bank(k, b, h)).collect::<Vec<_>>(),
                    "samplers": samplers.into_iter().map(|(k, b, h)| bank(k, b, h)).collect::<Vec<_>>(),
                    "model": model.memory_counts(),
                    "malloc": meloet_sound::memory::malloc_counts().map(|m| serde_json::json!({
                        "inUseMb": m.in_use as f64 / 1048576.0,
                        "freeMb": m.free as f64 / 1048576.0,
                        "mappedMb": m.mapped as f64 / 1048576.0,
                    })),
                })
            });
        }
    }
}

/// The map the engine was last sent, and its number.
fn map_of(handle: &EngineHandle) -> (Arc<TempoMap>, u32) {
    let (map, map_gen) = handle.tempo_map();
    (map.clone(), map_gen)
}

fn key_to_sound_ms(record: LatencyRecord) -> Option<f32> {
    let us = record.playback_us.checked_sub(record.key_us)?;
    (us < LATENCY_SANE_US).then(|| us as f32 / 1000.0)
}

/// What the telemetry thread told the rules of the song's loudness last, and when.
#[derive(Default)]
struct LoudnessTold(Option<(i16, Instant)>);

impl LoudnessTold {
    /// The loudness to tell the rules for the reading `lufs` (`Readings::song_lufs`), if
    /// any: one that moved by a step, now and then. A reading of no value is a play that is
    /// measured anew, of this song or of one that took its place (which has no loudness
    /// yet): its first value is told however near it is to the last one told.
    fn tell(&mut self, lufs: i16, now: Instant) -> Option<f32> {
        if lufs == TELEMETRY_NO_VALUE {
            self.0 = None;
            return None;
        }
        let far = |(told, at): (i16, Instant)| {
            told.abs_diff(lufs) >= SONG_LUFS_STEP && now.duration_since(at) >= SONG_LUFS_EVERY
        };
        if !self.0.is_none_or(far) {
            return None;
        }
        self.0 = Some((lufs, now));
        Some(f32::from(lufs) / 100.0)
    }
}

/// 60 Hz: sends the readings unless they repeat what was sent last, and tells the core thread
/// what it sees of the stream.
fn telemetry_loop(
    hub: &Hub,
    shared: &Shared,
    meters: &EngineMeters,
    readings: &Readings,
    tx: &Sender<Msg>,
) {
    let mut seq = 0u32;
    let mut last: Option<Telemetry> = None;
    let mut bytes = Vec::new();
    let mut told_frames = (0u64, None);
    let mut told_lost = None;
    let mut told_xruns = (0u64, 0u64);
    let mut next = Instant::now();
    let mut seat_peaks = vec![[0.0f32; 2]; meters.track_count() + 1];
    let mut said_loud = None;
    let started = Instant::now();
    let mut too_loud = tooloud::Watch::default();
    let mut callbacks_seen = meters.callbacks();
    let mut song_lufs_told = LoudnessTold::default();
    let mut compare_told = None;
    let mut crew_log = crewlog::CrewLog::default();

    while !shared.stop.load(Relaxed) {
        let stream = &shared.stream;
        // The epoch first: if the stream changes while the rest is read, the core thread
        // sees an old epoch and drops the report.
        let epoch = stream.epoch.load(Relaxed);
        let open = stream.open.load(Relaxed);
        let frames = (open && meters.callbacks() > stream.callbacks_at_open.load(Relaxed))
            .then(|| meters.last_frames());
        if told_frames != (epoch, frames) {
            told_frames = (epoch, frames);
            let _ = tx.send(Msg::Frames {
                epoch,
                actual: frames,
            });
        }
        if open {
            if meters.streams_lost() > stream.lost_at_open.load(Relaxed) && told_lost != Some(epoch)
            {
                told_lost = Some(epoch);
                let _ = tx.send(Msg::StreamLost { epoch });
            }
            let xruns = meters
                .xruns()
                .saturating_sub(stream.xruns_at_open.load(Relaxed));
            if xruns > 0 && told_xruns != (epoch, xruns) {
                told_xruns = (epoch, xruns);
                let _ = tx.send(Msg::Xruns {
                    epoch,
                    count: xruns,
                });
            }
        }

        // Every track of the engine is read, so that a seat with no track of the song (the
        // audition, a track just deleted) leaves nothing behind for the track that gets it next.
        for (seat, peak) in seat_peaks.iter_mut().enumerate() {
            *peak = meters.take_track_peak(seat);
        }
        let track_peaks = peaks_in_song_order(&lock(&stream.track_seats), &seat_peaks);
        // Every bus is read, as every seat is.
        let bus_peaks: [[f32; 2]; meloet_engine::FOLDER_BUSES] =
            std::array::from_fn(|bus| meters.take_folder_peak(bus));
        let folder_peaks = peaks_in_song_order(&lock(&stream.folder_seats), &bus_peaks);
        // Every return is read, as every bus is.
        let return_peaks: [[f32; 2]; meloet_engine::RETURNS] =
            std::array::from_fn(|bus| meters.take_return_peak(bus));
        let past_b = usize::from(stream.returns_past_b.load(Relaxed));
        // Track peaks, not the master: the test tone is not what the keys played.
        let heard = seat_peaks.iter().flatten().any(|p| *p > SOUND_THRESHOLD);
        if open && heard && stream.wants_sound.swap(false, Relaxed) {
            let _ = tx.send(Msg::Input(Input::SoundHeard, None));
        }

        let transport = if open {
            let clock = lock(&shared.clock).clone();
            let (map, map_gen) = lock(&shared.tempo_map).clone();
            clock.heard_now(&map, map_gen).map(|h| TransportReading {
                tick: h.tick,
                ticks_per_us: h.ticks_per_us,
                state: transport_state(h.state),
                count_in_beats_left: h.count_in_beats_left.min(u32::from(u16::MAX)) as u16,
                lap: h.lap,
            })
        } else {
            None
        };
        let master_peak = meters.take_master_peak();
        let master_reduction = meters.take_master_reduction();
        let callbacks = meters.callbacks();
        let found = too_loud.read(tooloud::Reading {
            at: started.elapsed(),
            playing: (transport.as_ref()).is_some_and(|t| {
                matches!(t.state, TransportState::Playing | TransportState::Recording)
            }),
            fresh: std::mem::replace(&mut callbacks_seen, callbacks) != callbacks,
            aside: meters.take_aside(),
            limiter: meters.master_limited(),
            reduction_db: master_reduction,
            peak: master_peak[0].max(master_peak[1]),
        });
        if let Some(found) = found {
            let too_loud = Input::TooLoud {
                by_db: found.by_db,
                limiter: found.limiter,
            };
            let _ = tx.send(Msg::Input(too_loud, None));
        }
        let sent_us = monotonic_us();
        let input::MicReading {
            meters: mut mics,
            clipped: mic_clipped,
            level: input_level,
        } = input::mic_meters(shared);
        if mic_clipped && said_loud.is_none_or(|at: Instant| at.elapsed() >= MIC_LOUD_EVERY) {
            said_loud = Some(Instant::now());
            let _ = tx.send(Msg::Input(Input::MicClipped, None));
        }
        if let (Some((track, pitch)), ago) = readings.tuner_heard(sent_us)
            && let Some(mic) = mics.iter_mut().find(|m| m.track == track.0)
        {
            mic.pitch = pitch;
            mic.pitch_ago_ms = ago;
        }
        let now = Telemetry {
            seq,
            sent_ns: sent_us * 1000,
            keys_low: shared.held.keys_low.load(Relaxed),
            keys_high: shared.held.keys_high.load(Relaxed),
            last_velocity: shared.held.last_velocity.load(Relaxed),
            sustain: shared.held.sustain.load(Relaxed),
            modulation: shared.held.modulation.load(Relaxed),
            running: open,
            master_clipped: meters.take_clipped(),
            pitch_bend: shared.held.bend.load(Relaxed),
            load_permille: steady_load(open, meters.load_permille(), last.as_ref()),
            master_peak,
            transport,
            return_peaks: [return_peaks[0], return_peaks[1]],
            track_peaks,
            mics,
            master_reduction: (master_reduction * 10.0).round().clamp(0.0, 255.0) as u8,
            // The analysis thread's (`crate::analysis`).
            spectrum: readings.spectrum(),
            lufs_short: readings.lufs_short(),
            lufs_integrated: readings.lufs_integrated(),
            true_peak: readings.true_peak(),
            reference_spectrum: readings.reference_spectrum(),
            folder_peaks,
            more_return_peaks: (return_peaks.iter().skip(2).take(past_b).copied()).collect(),
            eq_spectrum: readings.eq_spectrum(),
            input_level,
        };
        // What a reference is made as loud as, now and then.
        if let Some(lufs) = song_lufs_told.tell(readings.song_lufs(), Instant::now()) {
            let _ = tx.send(Msg::Input(Input::SongLoudness(lufs), None));
        }
        // How much louder the compared insert makes the sound, as it settles.
        if let Some((serial, louder)) = readings.compare()
            && compare_told.is_none_or(|(told, by, at): (u32, i16, Instant)| {
                told != serial
                    || (by.abs_diff(louder) >= COMPARE_STEP && at.elapsed() >= COMPARE_EVERY)
            })
        {
            compare_told = Some((serial, louder, Instant::now()));
            let said = Input::CompareLoudness {
                serial,
                louder_db: f32::from(louder) / 100.0,
            };
            let _ = tx.send(Msg::Input(said, None));
        }
        if let Some(line) = crew_log.read(
            Instant::now(),
            meters.crew_backoffs(),
            meters.crew_pause_s(),
        ) {
            eprintln!("{line}");
        }
        let fresh = hub.take_telemetry_fresh();
        if fresh || !last.as_ref().is_some_and(|l| l.same_readings(&now)) {
            now.encode_into(&mut bytes);
            hub.telemetry(&bytes);
            seq = seq.wrapping_add(1);
            last = Some(now);
        }

        next += TELEMETRY_TICK;
        let wait = next.saturating_duration_since(Instant::now());
        if wait.is_zero() {
            next = Instant::now();
        }
        std::thread::sleep(wait);
    }
}

/// The meters of the song's tracks in the order of the song, from the peaks of the engine's
/// tracks. A track with no seat reads 0.
fn peaks_in_song_order(seats: &[Option<usize>], seat_peaks: &[[f32; 2]]) -> Vec<[f32; 2]> {
    seats
        .iter()
        .map(|seat| {
            seat.and_then(|s| seat_peaks.get(s))
                .copied()
                .unwrap_or_default()
        })
        .collect()
}

/// The load to send. It moves a little from block to block even in silence; a change smaller
/// than `LOAD_STEP` keeps the value sent last, so that silence sends nothing.
fn steady_load(open: bool, permille: u32, last: Option<&Telemetry>) -> u16 {
    if !open {
        return 0;
    }
    let now = permille.min(u32::from(u16::MAX)) as u16;
    match last {
        Some(last) if now.abs_diff(last.load_permille) < LOAD_STEP => last.load_permille,
        _ => now,
    }
}

mod bounce;
#[cfg(test)]
mod bounce_tests;
mod crewlog;
mod earcopy;
#[cfg(test)]
mod earcopy_tests;
mod export;
#[cfg(test)]
mod export_tests;
mod input;
mod keys;
#[cfg(test)]
mod keys_in_tests;
mod materials;
mod outside;
#[cfg(test)]
#[cfg(target_os = "linux")]
mod plug_tests;
mod reference;
#[cfg(test)]
mod reference_tests;
#[cfg(test)]
mod sampler_tests;
#[cfg(test)]
mod shell_tests;
mod sources;
#[cfg(test)]
mod step_tests;
#[cfg(test)]
mod tests;
mod ties;
#[cfg(test)]
mod ties_tests;
mod typed;
#[cfg(test)]
mod typed_tests;
#[cfg(test)]
mod updates_tests;
mod voicefx;
#[cfg(test)]
#[cfg(target_os = "linux")]
mod window_tests;
