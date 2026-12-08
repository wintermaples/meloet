//! The processes plugins sound in (docs/architecture.md 20-1, 20-2).
//!
//! One thread, alive as long as [`Hosts`], starts every `meloet-plughost` process, talks to
//! it over its socket and watches it. Plugins with the same key share a process. The thread
//! must be the one that starts the children: a child is killed when the thread that started
//! it ends (`launch::die_with_parent`), so none outlives a meloet that crashed.
//!
//! The way a plugin gets into the engine: [`Hosts::load`] makes the shared memory and the
//! process when the key has none yet, makes the engine's end of a slot, has the process load
//! the plugin into it and hands back a [`PluginSlot`]. The caller wraps that as a
//! `PluginInstrument` or a `PluginEffect` and gives it to the engine. To take a plugin out,
//! the caller first takes it out of the engine and drops what comes back, then calls
//! [`Hosts::unload`]: a slot the engine still runs after its plugin is gone would look like
//! a plugin that stopped.
//!
//! Watching: a process has stopped when it has ended (its pidfd says so) or when the engine
//! gave up on one of its slots (`PluginWatch::stopped`: two blocks without an answer). It is
//! then killed through its pidfd, so a process that hangs does not stay, its shared memory
//! is marked as stopped, so the engine waits for none of its slots again, and every slot it
//! had is told as stopped with [`HostNews::Stopped`]. [`Hosts::reload`] puts such a slot into
//! a new process, with the state remembered for it. While one process is asked something, the
//! others are watched all the same: writing a request and waiting for its answer go in steps
//! of [`WATCH_TICK`]. A process that takes nothing of a request in for [`ANSWER_WAIT`] is
//! stopped as one that does not answer is.
//!
//! Windows and parameters (20-13): a plugin's window is a window of its process, on that
//! process's main thread, which is not the thread its sound runs on. Every call here is
//! answered with a callback on the hosts' thread and none waits for a window: `open_window`
//! is answered as soon as the process has heard it, and the window itself is told later with
//! [`HostNews::WindowOpened`]. What the person does in a window comes as news. Parameter
//! values are 0..=1 everywhere here, whatever the plugin's own range.
//!
//! An export has `Hosts` of its own ([`Hosts::start_offline`], docs/architecture.md 22-11):
//! other processes, started the same way and told that they are for an export, and slots
//! that wait for every answer.
//!
//! A Windows plugin on Linux sounds in the Windows build of the host process under Wine
//! (docs/architecture.md 20-17, [`LoadSpec::host`]). Plugins with the same key share a process
//! of the same kind only. Such a process cannot ask for a real-time priority itself: its audio
//! threads are raised from here after its hello, after each load into it and once a second,
//! less often while one cannot be raised (none for an export's).

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ffi::OsString;
use std::io;
use std::path::PathBuf;
use std::process::Child;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use meloet_engine::{PluginBlock, PluginSlot, PluginWatch};
pub use meloet_plugin::EditorKind;
use meloet_plugin::ipc::{EngineEnd, Geometry, Mapping};
use meloet_plugin::launch::{self, Channel, PidFd};
pub use meloet_plugin::wire::{
    EditorOpen, KeyName, OutputSet, OutputSettings, ParamNow, ParamShape, PresetInfo, TextValue,
};
use meloet_plugin::wire::{
    FromHost, LoadedPlugin, MAX_BLOB_LEN, Notice, OutputSetting as WireSetting, ParamInfo, Reply,
    Request, ToHost, WIRE_VERSION, frame_start, read_frame,
};
use meloet_plugin::{HostKind, PluginKey, PluginRole};

use super::os::{control, wine};
use super::wine::WineOptions;

/// How often the processes are looked at. A plugin that stopped is told at most this long
/// after the engine gave up on it.
pub const WATCH_TICK: Duration = Duration::from_millis(10);
/// A process that does not answer on its socket for this long, or takes nothing of a request
/// in for this long, is taken for stopped.
const ANSWER_WAIT: Duration = Duration::from_secs(5);
/// Loading reads the plugin's files; big ones take seconds.
const LOAD_WAIT: Duration = Duration::from_secs(30);
/// The hello of a host process under Wine may wait for Wine's server to start, and for Wine to
/// bring its prefix up to date.
const WINE_HELLO_WAIT: Duration = Duration::from_secs(30);
/// How often the audio threads of a host process under Wine are looked at again: a thread it
/// started later, or one that lost its priority, is raised then.
const PROMOTE_EVERY: Duration = Duration::from_secs(1);
/// While a thread cannot be raised, the next try waits twice as long as the last, up to this:
/// rtkit refuses every request of a user, also those of other programs, after 25 in 20 s, and
/// counts the ones it refused.
const PROMOTE_EVERY_MOST: Duration = Duration::from_secs(64);
/// Presets are read from files of their own, a bundle of them the first time it is asked
/// for (ZynAddSubFX's: 1149 presets).
const PRESET_WAIT: Duration = Duration::from_secs(15);
/// How long a process that was told to end may take before it is killed.
const QUIT_WAIT: Duration = Duration::from_millis(300);

/// The shared memory of one process: 16 slots, so the 16 tracks of a song with the same
/// instrument fit one process; a 17th starts another.
pub const DEFAULT_GEOMETRY: Geometry = Geometry {
    max_frames: 1024,
    channels: 2,
    slots: 16,
    to_plugin_events: 256,
    from_plugin_events: 64,
};

#[derive(Debug, Clone)]
pub struct HostOptions {
    /// The `meloet-plughost` binary.
    pub exe: PathBuf,
    /// Set for every process, on top of meloet's own environment.
    pub env: Vec<(OsString, OsString)>,
    pub geometry: Geometry,
    /// What runs host processes under Wine; without it a Windows plugin does not load.
    pub wine: Option<WineOptions>,
}

/// One plugin, from its load to its unload, whatever process it is in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SlotId(pub u64);

#[derive(Debug, Clone, PartialEq)]
pub struct LoadSpec {
    pub key: PluginKey,
    pub bundle: PathBuf,
    pub sample_rate: u32,
    /// The settings of its output sets from the first block on (docs/architecture.md 20-15).
    pub outputs: OutputSettings,
    /// On a track or in an insert slot.
    pub role: PluginRole,
    /// What its bundle was scanned in ([`meloet_plugin::scan::BundleRecord::host`]).
    pub host: HostKind,
}

/// The settings of a plugin's output sets as the plugin host takes them: the level in dB
/// (−∞ as −60), the pan from −1 to 1.
pub fn output_settings(outputs: &meloet_model::PluginOutputs) -> OutputSettings {
    OutputSettings {
        rule: outputs.rule,
        sets: (outputs.sets.iter())
            .map(|set| WireSetting {
                id: set.id.to_string(),
                gain_db: set.gain.db().unwrap_or(meloet_model::Gain::MIN_DB) as f32,
                pan: set.pan.map(|pan| f32::from(pan.get()) / 100.0),
                on: set.on,
            })
            .collect(),
    }
}

/// Bytes of the sound `capture` keeps of one stereo frame of one set.
const CAPTURED_FRAME: u64 = 8;

/// The most frames [`Hosts::capture`] can keep of a plugin with `sets` output sets.
pub fn capture_frames_max(sets: usize) -> u64 {
    MAX_BLOB_LEN as u64 / (sets.max(1) as u64 * CAPTURED_FRAME)
}

/// The sound of one output set that [`Hosts::captured`] gives: stereo frames, left and right
/// in turn.
#[derive(Debug, Clone, PartialEq)]
pub struct CapturedSound {
    pub id: String,
    pub samples: Vec<f32>,
}

/// The state a plugin has when its load is answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartState {
    /// As the plugin starts.
    Fresh,
    Bytes(Vec<u8>),
    /// What this plugin says its state is now; when it cannot say (it stopped), what is
    /// remembered of it.
    Of(SlotId),
}

/// A plugin ready for the engine.
pub struct Loaded {
    pub id: SlotId,
    pub slot: PluginSlot,
    pub watch: Arc<PluginWatch>,
    /// Its `key_names` are those it gave last, also after the state it was loaded with.
    pub plugin: LoadedPlugin,
}

/// What is asked about the presets of an LV2 plugin.
#[derive(Debug, Clone, PartialEq)]
pub enum PresetAsk {
    /// Its presets, with those of these bundles of presets (folders).
    List { bundles: Vec<PathBuf> },
    /// The state of the preset `uri` of `List`, as [`Hosts::state`] gives a state, made
    /// without changing the plugin.
    State { uri: String, bundles: Vec<PathBuf> },
    /// Writes the plugin's state now as the preset `label`: the file `file` of the bundle
    /// folder `dir`, which is made when it is not there.
    Save {
        dir: PathBuf,
        file: String,
        label: String,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub enum PresetSaid {
    Listed(Vec<PresetInfo>),
    State(Arc<[u8]>),
    /// The preset written, as it is listed from now on.
    Saved(PresetInfo),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostError {
    /// The process could not be started, or its shared memory could not be made.
    Start(String),
    /// The process ended, or answered nothing in time.
    Gone,
    /// The process said no. The message is for the log.
    Refused(String),
    UnknownSlot,
    /// `reload` of a plugin whose process runs.
    NotStopped,
    /// `Hosts` has ended.
    Ended,
}

impl std::fmt::Display for HostError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            HostError::Start(why) => write!(f, "the plugin process did not start: {why}"),
            HostError::Gone => write!(f, "the plugin process is gone"),
            HostError::Refused(why) => write!(f, "the plugin process refused: {why}"),
            HostError::UnknownSlot => write!(f, "no such plugin"),
            HostError::NotStopped => write!(f, "the plugin has not stopped"),
            HostError::Ended => write!(f, "the plugin processes have ended"),
        }
    }
}

impl std::error::Error for HostError {}

/// What happens without being asked for. Told on the hosts' thread, at most one
/// [`WATCH_TICK`] after the process said it.
#[derive(Debug, Clone, PartialEq)]
pub enum HostNews {
    /// The process of these plugins stopped and is gone. The engine plays silence for an
    /// instrument and lets the sound through an effect until they are loaded again. Their
    /// windows went with the process, without a `WindowClosed` or a `WindowLeft`; a window
    /// that was being opened will not be told either.
    Stopped { key: PluginKey, slots: Vec<SlotId> },
    /// The window asked for with [`Hosts::open_window`] is on the screen. The size is in
    /// pixels of the screen, as the plugin made it.
    WindowOpened {
        slot: SlotId,
        width: u32,
        height: u32,
        /// It does not fit the screen it is on.
        larger_than_screen: bool,
    },
    /// The window asked for with [`Hosts::open_window`] could not be made; there is none.
    /// `message` is for the log.
    WindowFailed { slot: SlotId, message: String },
    /// The plugin gave its open window another size (also when the person resized a window
    /// whose plugin allows that).
    WindowResized {
        slot: SlotId,
        width: u32,
        height: u32,
        larger_than_screen: bool,
    },
    /// The person closed the window with its own close button, or the plugin closed it. Not
    /// told after [`Hosts::close_window`] or [`Hosts::unload`]. When the person was in the
    /// window, `WindowLeft` comes first.
    WindowClosed { slot: SlotId },
    /// The keyboard came to the plugin's window: the person is in the plugin now. A menu or
    /// a dialog the plugin opens from its window counts as the window.
    WindowEntered { slot: SlotId },
    /// The keyboard went somewhere else. Not told when the window goes away under the
    /// person by [`Hosts::close_window`], [`Hosts::unload`] or `Stopped`: the visit ends
    /// with the window then. `touches`: how often the person took hold of a parameter or
    /// loaded a program in the window meanwhile (docs/architecture.md 21-10).
    WindowLeft { slot: SlotId, touches: u32 },
    /// The rest of what a plugin does by itself:
    /// - `ParamBegin`, `ParamChanged`, `ParamEnd`: the person takes hold of a parameter in
    ///   the plugin's window, moves it, lets it go. The plugin's sound has the value
    ///   already. `ParamChanged` comes at most 30 times a second for one parameter, the last
    ///   value before `ParamEnd` always, each with the plugin's text for the value. LV2
    ///   windows often send no `ParamBegin` and `ParamEnd`, and may move parameters that are
    ///   not in [`Hosts::params`] (the plugin hides them); those are to be passed over. The
    ///   value is remembered for `reload` as with [`Hosts::set_param`].
    /// - `ParamsChanged`: any parameter may have another value (the plugin loaded a program
    ///   by itself): [`Hosts::params`] reads them again.
    /// - `LatencyChanged`: the plugin's delay changed outside a block.
    /// - `KeyNames`: the names the plugin gives its keys changed (a state was put back, or it
    ///   renamed them by itself); those it gave until then came with its `Loaded`
    ///   (`LoadedPlugin::key_names`).
    /// - `FilesDraggedOut`: the plugin dragged files out of its window, and the person let go
    ///   of them where nothing took them, outside the host (a host under Wine only).
    ///
    /// The notices about windows never come this way; they are the news above.
    Notice { slot: SlotId, notice: Notice },
}

/// Called once, on the hosts' thread, with the answer.
pub type Done<T> = Box<dyn FnOnce(Result<T, HostError>) + Send>;

/// A process as [`Hosts::processes`] tells it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcessInfo {
    pub key: PluginKey,
    pub pid: u32,
    pub slots: Vec<SlotId>,
    /// Blocks of the engine in which a plugin of this process gave no answer in time (each
    /// such block is a gap in that plugin's sound), added up over its plugins.
    pub unanswered: u64,
    /// How long the engine's threads slept waiting for the answers of these plugins in all,
    /// added up over the threads: with render workers several wait at once, so this can be
    /// more than the time that went by.
    pub waited_ns: u64,
    /// The largest delay, in frames, a plugin of this process says it has.
    pub latency: u32,
}

enum Ask {
    Load(LoadSpec, StartState, Arc<PluginBlock>, Done<Loaded>),
    Reload(SlotId, u32, Arc<PluginBlock>, Done<Loaded>),
    Unload(SlotId, Done<()>),
    State(SlotId, Done<Vec<u8>>),
    /// The `bool`: the state is remembered for `reload` once the plugin took it.
    SetState(SlotId, Vec<u8>, bool, Done<()>),
    Preset(SlotId, PresetAsk, Done<PresetSaid>),
    Params(SlotId, Done<Vec<ParamInfo>>),
    Param(SlotId, u32, Done<(f64, String)>),
    SetParam(SlotId, u32, f64, Done<ParamNow>),
    Texts(SlotId, u32, Vec<f64>, Done<Vec<Option<String>>>),
    ReadText(SlotId, u32, String, Done<Option<TextValue>>),
    /// The `Option`: the window asked for right after it ([`Hosts::open_window_before`]).
    OpenWindow(SlotId, String, Option<SlotId>, Done<EditorOpen>),
    CloseWindow(SlotId, Done<()>),
    Watch(SlotId, bool),
    SetOutputs(SlotId, OutputSettings, Done<()>),
    Capture(SlotId, u64, Done<()>),
    Captured(SlotId, Done<Vec<CapturedSound>>),
    Processes(Done<Vec<ProcessInfo>>),
}

pub struct Hosts {
    tx: Option<Sender<Ask>>,
    thread: Option<JoinHandle<()>>,
}

/// Asks and waits for the answer: `wait(|done| hosts.load(spec, block, done))`. Not for the
/// core thread, which must not wait.
pub fn wait<T: Send + 'static>(ask: impl FnOnce(Done<T>)) -> Result<T, HostError> {
    let (tx, rx) = mpsc::channel();
    ask(Box::new(move |answer| {
        let _ = tx.send(answer);
    }));
    rx.recv().unwrap_or(Err(HostError::Ended))
}

impl Hosts {
    pub fn start(options: HostOptions, news: impl Fn(HostNews) + Send + 'static) -> Hosts {
        Hosts::start_as(options, false, news)
    }

    /// For an export: processes of their own, which run their plugins as offline and take no
    /// real-time priority. The `PluginSlot` of every `Loaded` waits for each answer until it
    /// is there (`PluginSlot::for_export`); the engine it goes into is not on an audio
    /// thread.
    pub fn start_offline(options: HostOptions, news: impl Fn(HostNews) + Send + 'static) -> Hosts {
        Hosts::start_as(options, true, news)
    }

    fn start_as(
        options: HostOptions,
        offline: bool,
        news: impl Fn(HostNews) + Send + 'static,
    ) -> Hosts {
        let (tx, rx) = mpsc::channel();
        let thread = std::thread::Builder::new()
            .name("meloet-plugins".into())
            .spawn(move || {
                let mut run = Run {
                    options,
                    offline,
                    news: Box::new(news),
                    to_front: Box::new(meloet_os::process::let_to_front),
                    passed: None,
                    procs: Vec::new(),
                    slots: HashMap::new(),
                    next: 1,
                };
                run.serve(&rx);
                run.end();
            })
            .expect("failed to start the plugin thread");
        Hosts {
            tx: Some(tx),
            thread: Some(thread),
        }
    }

    fn ask(&self, ask: Ask) {
        // When the thread is gone the ask is dropped, and with it its `Done`: `wait` then
        // answers `Ended`.
        if let Some(tx) = &self.tx {
            let _ = tx.send(ask);
        }
    }

    /// Loads the plugin into a process of its key. `block` is the engine's
    /// (`EngineHandle::plugin_block`).
    pub fn load(&self, spec: LoadSpec, block: Arc<PluginBlock>, done: Done<Loaded>) {
        self.load_with(spec, StartState::Fresh, block, done);
    }

    /// As [`Hosts::load`], and the plugin has `state` before the answer comes. The state is
    /// remembered for `reload`.
    pub fn load_with(
        &self,
        spec: LoadSpec,
        state: StartState,
        block: Arc<PluginBlock>,
        done: Done<Loaded>,
    ) {
        self.ask(Ask::Load(spec, state, block, done));
    }

    /// A plugin that stopped, into a new process at `sample_rate`, with the state and the
    /// parameter values remembered for it. The `Loaded` has the same id; it takes the place
    /// of the stopped slot in the engine.
    pub fn reload(
        &self,
        id: SlotId,
        sample_rate: u32,
        block: Arc<PluginBlock>,
        done: Done<Loaded>,
    ) {
        self.ask(Ask::Reload(id, sample_rate, block, done));
    }

    /// Lets the plugin go; its id is of no more use. The engine must not run its slot any
    /// more. A process without plugins ends.
    pub fn unload(&self, id: SlotId, done: Done<()>) {
        self.ask(Ask::Unload(id, done));
    }

    /// The plugin's whole state. It is remembered for `reload`.
    pub fn state(&self, id: SlotId, done: Done<Vec<u8>>) {
        self.ask(Ask::State(id, done));
    }

    /// Puts back a state taken from the same plugin. It is remembered for `reload`. The
    /// plugin takes the state in with its next block, which costs it part of that block
    /// (20-3), so two of these for plugins of one process are kept a block apart: the second
    /// is asked for that much later, and so is everything asked after it.
    pub fn set_state(&self, id: SlotId, state: Vec<u8>, done: Done<()>) {
        self.ask(Ask::SetState(id, state, true, done));
    }

    /// As [`Hosts::set_state`], for a state that may be broken (the AI link's): it is not
    /// remembered for `reload`; what [`Hosts::state`] reads back after it is. Until then a
    /// reload puts back what was remembered before.
    pub fn try_state(&self, id: SlotId, state: Vec<u8>, done: Done<()>) {
        self.ask(Ask::SetState(id, state, false, done));
    }

    /// An ask about the presets of an LV2 plugin. A stopped plugin answers `Gone`.
    pub fn preset(&self, id: SlotId, ask: PresetAsk, done: Done<PresetSaid>) {
        self.ask(Ask::Preset(id, ask, done));
    }

    /// Every parameter a person can move, in the plugin's order: name, group (the top of a
    /// VST3 unit tree, an LV2 port group; `None` for those in no group), shape (with the
    /// texts of the steps of a stepped one), default, and the value now with the plugin's
    /// text for it. Parameters the plugin hides, only reports, or passes itself by with are
    /// not in it. A `value` of `None` is one the plugin does not tell (an LV2 `patch`
    /// parameter nobody has set yet).
    ///
    /// Answered on the hosts' thread, when the process's main thread has listed them: a few
    /// milliseconds, tens for a plugin with thousands (Surge XT). A stopped plugin answers
    /// `Gone`. The list of one loaded plugin stays as it is; its values change, and
    /// `Notice::ParamsChanged` says when all of them may have.
    pub fn params(&self, id: SlotId, done: Done<Vec<ParamInfo>>) {
        self.ask(Ask::Params(id, done));
    }

    /// One parameter's value, 0..=1, and the text the plugin shows for it. `Refused` for a
    /// parameter the plugin does not have and for a value it does not tell; [`Hosts::params`]
    /// tells those as `None`.
    pub fn param(&self, id: SlotId, param: u32, done: Done<(f64, String)>) {
        self.ask(Ask::Param(id, param, done));
    }

    /// Sets a parameter over the socket, outside a block; the plugin's sound has it with its
    /// next block and its window shows it. Answered with the value as the plugin took it
    /// (a stepped parameter lands on a step) and its text, so a dragged value can show its
    /// text. The value is remembered for `reload` until a newer state is. No news follows:
    /// `ParamChanged` is only for what the person does in the plugin's window. A stopped
    /// plugin answers `Gone` and remembers nothing.
    pub fn set_param(&self, id: SlotId, param: u32, value: f64, done: Done<ParamNow>) {
        self.ask(Ask::SetParam(id, param, value, done));
    }

    /// The plugin's texts for some values of a parameter, each 0..=1, without setting
    /// anything: `vec![0.0, 1.0]` asks for both ends of its range. One answer for each
    /// value, `None` where the plugin has no text. A stopped plugin answers `Gone`.
    pub fn texts(&self, id: SlotId, param: u32, values: Vec<f64>, done: Done<Vec<Option<String>>>) {
        self.ask(Ask::Texts(id, param, values, done));
    }

    /// What value a typed text stands for, as the plugin reads it ("440 Hz", "Hall", "on"),
    /// without setting anything. `None`: it cannot be read. Otherwise the value, 0..=1,
    /// whether the text named a value outside the range (`value` is then the nearest end),
    /// and the plugin's texts for the value and for both ends. For VST3 "outside" is told
    /// from the numbers in the texts and may be missed when a plugin's texts are not
    /// numbers. A stopped plugin answers `Gone`.
    pub fn read_text(&self, id: SlotId, param: u32, text: String, done: Done<Option<TextValue>>) {
        self.ask(Ask::ReadText(id, param, text, done));
    }

    /// Opens the plugin's window, headed `title`, or brings it to the front when it is open
    /// (or being opened). Only a plugin whose `Loaded::plugin.editor` is `EditorKind::X11`,
    /// or `EditorKind::Unknown` with a view that goes into the window, has a window to open;
    /// for the others `Opening` is followed by `WindowFailed`.
    ///
    /// Answered on the hosts' thread as soon as the process has heard it, a millisecond or
    /// so: `Opening` means the window is being made now, and
    /// [`HostNews::WindowOpened`] or [`HostNews::WindowFailed`] follows when the plugin is
    /// done (30 to 300 ms for the plugins measured; the caller counts the 0.2 s from
    /// `Opening`). `Raised` means there was a window already; nothing follows.
    ///
    /// Only for the person's press in meloet: the plugin's process is first let to take the
    /// front, which on Windows only the program in front may give (docs/architecture.md
    /// 20-14).
    ///
    /// The window is made on the main thread of the plugin's process. The plugin's sound
    /// goes on meanwhile, but that thread answers nothing until the window is up, so other
    /// asks for plugins of the same process are answered after it. A plugin that hangs in
    /// its window is found by the next ask that goes unanswered for 5 s; the process is then
    /// killed and told as `Stopped`. A stopped plugin answers `Gone`.
    pub fn open_window(&self, id: SlotId, title: String, done: Done<EditorOpen>) {
        self.ask(Ask::OpenWindow(id, title, None, done));
    }

    /// As [`Hosts::open_window`], for one of the windows a single press brings to the front
    /// one after the other (「ぜんぶ前に出す」), when `next`'s is asked for right after it.
    /// After raising its window this plugin's process is in front, and meloet's is not: on
    /// Windows only the process in front may let another take the front, so when `next` is
    /// in another process this one lets it (`Request::LetToFront`, docs/architecture.md
    /// 20-14). A window that was not open is made as with `open_window` and lets nobody; so
    /// do one whose process stopped or does not answer, and the windows after it may then
    /// stay behind meloet's.
    pub fn open_window_before(
        &self,
        id: SlotId,
        title: String,
        next: SlotId,
        done: Done<EditorOpen>,
    ) {
        self.ask(Ask::OpenWindow(id, title, Some(next), done));
    }

    /// Closes the plugin's window; `Ok` also when it has none. The window is gone when the
    /// answer comes, and no `WindowClosed` or `WindowLeft` follows. `unload` closes the
    /// window too. A stopped plugin answers `Gone` (its window went with its process).
    pub fn close_window(&self, id: SlotId, done: Done<()>) {
        self.ask(Ask::CloseWindow(id, done));
    }

    /// The parameters panel shows this plugin now (`on`), or no longer does. While it does,
    /// the values meloet's automation gives the plugin's parameters come as
    /// `Notice::ParamAutomated`, the newest of each parameter at most 30 times a second
    /// (docs/architecture.md 21-8). Remembered over `reload`; a stopped plugin tells nothing.
    pub fn watch(&self, id: SlotId, on: bool) {
        self.ask(Ask::Watch(id, on));
    }

    /// The whole table of the settings of the plugin's output sets, in place of the one
    /// before; the values move there over 20 ms. Remembered for `reload`, also while the
    /// plugin is stopped (which then answers `Gone`).
    pub fn set_outputs(&self, id: SlotId, outputs: OutputSettings, done: Done<()>) {
        self.ask(Ask::SetOutputs(id, outputs, done));
    }

    /// Only for the `Hosts` of an export: from the next block on, the plugin keeps the sound
    /// of each of its output sets alone for `frames` frames (docs/architecture.md 20-15).
    pub fn capture(&self, id: SlotId, frames: u64, done: Done<()>) {
        self.ask(Ask::Capture(id, frames, done));
    }

    /// What `capture` kept, set by set in the plugin's order. A set the plugin could not
    /// keep is not in it.
    pub fn captured(&self, id: SlotId, done: Done<Vec<CapturedSound>>) {
        self.ask(Ask::Captured(id, done));
    }

    /// The processes that run now.
    pub fn processes(&self) -> Vec<ProcessInfo> {
        wait(|done| self.ask(Ask::Processes(done))).unwrap_or_default()
    }

    /// Ends every process and the thread. Dropping does the same.
    pub fn stop(&mut self) {
        drop(self.tx.take());
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Drop for Hosts {
    fn drop(&mut self) {
        self.stop();
    }
}

struct Proc {
    id: u64,
    key: PluginKey,
    host: HostKind,
    child: Child,
    pidfd: PidFd,
    control: Channel,
    map: Arc<Mapping>,
    next_request: u64,
    /// By the slot's place in the shared memory.
    places: Vec<Option<SlotId>>,
    /// When a state was last put back into one of its plugins.
    state_put: Option<Instant>,
    /// By place: the names a plugin gave its keys while it was being loaded there, before it
    /// had its id. They go with its `Loaded`.
    loading_names: HashMap<u32, Option<Vec<KeyName>>>,
    /// meloet killed it: its socket broke, or it took too long. Nothing more is written to
    /// the socket, which may hold half a frame.
    given_up: bool,
    /// Told as stopped while another process was asked; `watch` takes it off the list
    /// without telling it again. Whether it had ended by itself before it was killed.
    told: Option<bool>,
    /// Under Wine, and not for an export: its audio threads, raised from here.
    raising: Option<Raising>,
}

struct Raising {
    /// The threads raised to a real-time priority.
    raised: BTreeSet<i32>,
    /// When they are looked at again.
    next: Instant,
    /// How long after the last time: longer while one cannot be raised.
    every: Duration,
    /// A thread that could not be raised was told in the log.
    unraised_told: bool,
}

struct Slot {
    spec: LoadSpec,
    /// The process and the place in its shared memory; `None` once it stopped.
    home: Option<(u64, u32)>,
    watch: Arc<PluginWatch>,
    /// The last state taken or put back.
    state: Option<Vec<u8>>,
    /// The parameters set since then.
    params: BTreeMap<u32, f64>,
    /// `Hosts::watch`.
    watched: bool,
}

struct Run {
    options: HostOptions,
    /// These are the processes of an export.
    offline: bool,
    news: Box<dyn Fn(HostNews) + Send>,
    /// Lets the process of this pid bring its window to the front
    /// (`meloet_os::process::let_to_front`). A window is only asked for when the person
    /// pressed for it in meloet, which is then in front; on Windows the plugin's process may
    /// take the front only when meloet lets it (docs/architecture.md 20-14).
    to_front: Box<dyn Fn(u32) -> io::Result<()> + Send>,
    /// The window asked for next and its process, which the process of the window raised
    /// before it has let take the front ([`Run::pass_front`]). Windows refuses meloet's own
    /// leave for it then, as meloet is no longer in front.
    passed: Option<(SlotId, u32)>,
    procs: Vec<Proc>,
    slots: HashMap<SlotId, Slot>,
    next: u64,
}

impl Run {
    fn serve(&mut self, rx: &Receiver<Ask>) {
        loop {
            // With no process there is nothing to watch.
            let ask = if self.procs.is_empty() {
                match rx.recv() {
                    Ok(ask) => Some(ask),
                    Err(_) => return,
                }
            } else {
                match rx.recv_timeout(WATCH_TICK) {
                    Ok(ask) => Some(ask),
                    Err(RecvTimeoutError::Timeout) => None,
                    Err(RecvTimeoutError::Disconnected) => return,
                }
            };
            if let Some(ask) = ask {
                self.answer(ask);
            }
            self.listen();
            self.watch();
        }
    }

    fn answer(&mut self, ask: Ask) {
        match ask {
            Ask::Load(spec, start, block, done) => {
                let id = SlotId(self.next);
                self.next += 1;
                let (state, params) = match start {
                    StartState::Fresh => (None, BTreeMap::new()),
                    StartState::Bytes(state) => (Some(state), BTreeMap::new()),
                    StartState::Of(other) => self.state_now(other),
                };
                done(self.place(&spec, state.as_deref(), &params, &block).map(
                    |(home, slot, watch, plugin)| {
                        self.slots.insert(
                            id,
                            Slot {
                                spec,
                                home: Some(home),
                                watch: watch.clone(),
                                state,
                                params,
                                watched: false,
                            },
                        );
                        self.seat(home, Some(id));
                        Loaded {
                            id,
                            slot,
                            watch,
                            plugin,
                        }
                    },
                ));
            }
            Ask::Reload(id, sample_rate, block, done) => {
                done(self.reload(id, sample_rate, &block));
            }
            Ask::Unload(id, done) => done(self.unload(id)),
            Ask::State(id, done) => {
                let state = self
                    .ask_slot(id, |slot| Request::GetState { slot }, &[])
                    .and_then(|answer| match answer {
                        (Reply::State, state) => Ok(state),
                        other => Err(refused(other.0)),
                    });
                if let (Ok(state), Some(slot)) = (&state, self.slots.get_mut(&id)) {
                    slot.state = Some(state.clone());
                    slot.params.clear();
                }
                done(state);
            }
            Ask::SetState(id, state, keep, done) => {
                self.space_states(id);
                let set = self
                    .ask_slot(id, |slot| Request::SetState { slot }, &state)
                    .and_then(ok);
                if let (true, Ok(()), Some(slot)) = (keep, &set, self.slots.get_mut(&id)) {
                    slot.state = Some(state);
                    slot.params.clear();
                }
                done(set);
            }
            Ask::Preset(id, ask, done) => done(self.preset(id, ask)),
            Ask::Params(id, done) => done(
                self.ask_slot(id, |slot| Request::Params { slot }, &[])
                    .and_then(|answer| match answer.0 {
                        Reply::Params { params } => Ok(params),
                        other => Err(refused(other)),
                    }),
            ),
            Ask::Param(id, param, done) => done(
                self.ask_slot(id, |slot| Request::GetParam { slot, id: param }, &[])
                    .and_then(|answer| match answer.0 {
                        Reply::Param {
                            now:
                                ParamNow {
                                    value: Some(value),
                                    text,
                                    ..
                                },
                        } => Ok((value, text.unwrap_or_default())),
                        Reply::Param { .. } => Err(HostError::Refused(
                            "the plugin does not tell this value".into(),
                        )),
                        other => Err(refused(other)),
                    }),
            ),
            Ask::SetParam(id, param, value, done) => {
                let request = |slot| Request::SetParam {
                    slot,
                    id: param,
                    value,
                };
                let set = self.ask_slot(id, request, &[]).and_then(param_now);
                if let (Ok(_), Some(slot)) = (&set, self.slots.get_mut(&id)) {
                    slot.params.insert(param, value);
                }
                done(set);
            }
            Ask::Texts(id, param, values, done) => {
                let request = |slot| Request::Texts {
                    slot,
                    id: param,
                    values,
                };
                done(
                    self.ask_slot(id, request, &[])
                        .and_then(|answer| match answer.0 {
                            Reply::Texts { texts } => Ok(texts),
                            other => Err(refused(other)),
                        }),
                );
            }
            Ask::ReadText(id, param, text, done) => {
                let request = |slot| Request::ReadText {
                    slot,
                    id: param,
                    text,
                };
                done(
                    self.ask_slot(id, request, &[])
                        .and_then(|answer| match answer.0 {
                            Reply::Read { read } => Ok(read),
                            other => Err(refused(other)),
                        }),
                );
            }
            Ask::OpenWindow(id, title, next, done) => {
                let passed = self.passed.take();
                if let Some(pid) = self.pid_of(id)
                    && let Err(e) = (self.to_front)(pid)
                    && passed != Some((id, pid))
                {
                    eprintln!(
                        "meloet: the plugin's process may not bring its window to the front: {e}"
                    );
                }
                let request = |slot| Request::OpenEditor { slot, title };
                let open = (self.ask_slot(id, request, &[])).and_then(|answer| match answer.0 {
                    Reply::Editor { open } => Ok(open),
                    other => Err(refused(other)),
                });
                let raised = matches!(open, Ok(EditorOpen::Raised));
                done(open);
                if let (true, Some(next)) = (raised, next) {
                    self.pass_front(id, next);
                }
            }
            Ask::CloseWindow(id, done) => done(
                self.ask_slot(id, |slot| Request::CloseEditor { slot }, &[])
                    .and_then(ok),
            ),
            Ask::Watch(id, on) => {
                if let Some(slot) = self.slots.get_mut(&id) {
                    slot.watched = on;
                    let _ = self.ask_slot(id, |slot| Request::Watch { slot, on }, &[]);
                }
            }
            Ask::SetOutputs(id, outputs, done) => {
                let Some(slot) = self.slots.get_mut(&id) else {
                    return done(Err(HostError::UnknownSlot));
                };
                slot.spec.outputs = outputs.clone();
                let request = |slot| Request::SetOutputs { slot, outputs };
                done(self.ask_slot(id, request, &[]).and_then(ok));
            }
            Ask::Capture(id, frames, done) => {
                let request = |slot| Request::Capture { slot, frames };
                done(self.ask_slot(id, request, &[]).and_then(ok));
            }
            Ask::Captured(id, done) => done(self.captured(id)),
            Ask::Processes(done) => done(Ok(self
                .procs
                .iter()
                .filter(|p| p.told.is_none())
                .map(|p| {
                    let slots: Vec<SlotId> = p.places.iter().flatten().copied().collect();
                    let watches = || slots.iter().filter_map(|id| self.slots.get(id));
                    ProcessInfo {
                        key: p.key.clone(),
                        pid: p.child.id(),
                        unanswered: watches().map(|s| s.watch.unanswered()).sum(),
                        waited_ns: watches().map(|s| s.watch.waited_ns()).sum(),
                        latency: watches().map(|s| s.watch.latency()).max().unwrap_or(0),
                        slots,
                    }
                })
                .collect())),
        }
    }

    /// The state of a plugin as it says it now. When it does not answer: the last state
    /// taken or put back, with the parameters set since.
    fn state_now(&mut self, id: SlotId) -> (Option<Vec<u8>>, BTreeMap<u32, f64>) {
        match self.ask_slot(id, |slot| Request::GetState { slot }, &[]) {
            Ok((Reply::State, state)) => (Some(state), BTreeMap::new()),
            _ => (self.slots.get(&id))
                .map(|slot| (slot.state.clone(), slot.params.clone()))
                .unwrap_or_default(),
        }
    }

    /// Waits until the longest block the engine may run has passed since a state was last
    /// put back into a plugin of the same process.
    fn space_states(&mut self, id: SlotId) {
        let Some(slot) = self.slots.get(&id) else {
            return;
        };
        let rate = f64::from(slot.spec.sample_rate.max(1));
        let block = Duration::from_secs_f64(f64::from(self.options.geometry.max_frames) / rate);
        let Some(at) = slot.home.and_then(|(proc, _)| self.proc_at(proc)) else {
            return;
        };
        let proc = &mut self.procs[at];
        if let Some(left) = (proc.state_put).and_then(|put| block.checked_sub(put.elapsed())) {
            std::thread::sleep(left);
        }
        proc.state_put = Some(Instant::now());
    }

    fn proc_at(&self, id: u64) -> Option<usize> {
        self.procs.iter().position(|p| p.id == id)
    }

    /// The process the slot's plugin is in, while it is there to be asked.
    fn pid_of(&self, id: SlotId) -> Option<u32> {
        let (proc, _) = self.slots.get(&id)?.home?;
        let proc = &self.procs[self.proc_at(proc)?];
        (!proc.given_up && proc.told.is_none()).then(|| proc.child.id())
    }

    /// The window of `id` has just been raised: its process, in front now, lets the process
    /// of `next`'s window take the front. meloet's process is not in front any more, and
    /// the person's press went to WebView2's process, not to meloet's; on Windows only the
    /// process in front may then let another (docs/architecture.md 20-14).
    fn pass_front(&mut self, id: SlotId, next: SlotId) {
        let (Some(from), Some(to)) = (self.pid_of(id), self.pid_of(next)) else {
            return;
        };
        let home = self.slots.get(&id).and_then(|slot| slot.home);
        let at = home.and_then(|(proc, _)| self.proc_at(proc));
        let Some(at) = at.filter(|_| from != to) else {
            return;
        };
        let pass = Request::LetToFront { pid: to };
        if let Ok((Reply::Ok, _)) = self.request(at, pass, &[], ANSWER_WAIT) {
            self.passed = Some((next, to));
        }
    }

    fn seat(&mut self, (proc, place): (u64, u32), slot: Option<SlotId>) {
        if let Some(at) = self.proc_at(proc) {
            self.procs[at].places[place as usize] = slot;
        }
    }

    /// Whether the process has ended, was given up or told as stopped, or the engine gave up
    /// on one of its plugins.
    fn has_stopped(&self, at: usize) -> bool {
        let proc = &self.procs[at];
        proc.given_up
            || proc.told.is_some()
            || proc.pidfd.exited(Duration::ZERO)
            || proc
                .places
                .iter()
                .flatten()
                .any(|id| self.slots.get(id).is_some_and(|s| s.watch.stopped()))
    }

    /// A socket that breaks is of no more use (`read_frame`, half a frame written): the
    /// process is killed, so that `watch` tells it as stopped and its plugins can be loaded
    /// again.
    fn give_up(&mut self, at: usize) {
        let proc = &mut self.procs[at];
        proc.given_up = true;
        let _ = proc.pidfd.kill();
    }

    /// One request to a process and its answer, with the frame's blob. Notices that come in
    /// between are told. Gives up when the process stops or `within` has passed; a process
    /// that does not answer in time is killed.
    fn request(
        &mut self,
        at: usize,
        request: Request,
        blob: &[u8],
        within: Duration,
    ) -> Result<(Reply, Vec<u8>), HostError> {
        let proc = &mut self.procs[at];
        if proc.given_up || proc.told.is_some() {
            return Err(HostError::Gone);
        }
        let id = proc.next_request;
        proc.next_request += 1;
        self.send(at, &ToHost { id, request }, blob)?;
        let mut until = Instant::now() + within;
        loop {
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                self.give_up(at);
                return Err(HostError::Gone);
            }
            if !launch::wait_readable(&self.procs[at].control, left.min(WATCH_TICK)) {
                if self.has_stopped(at) {
                    return Err(HostError::Gone);
                }
                let looked = Instant::now();
                self.look_at_others(at);
                // A long look (another process sent half a notice) is not this one's time.
                until += looked.elapsed().saturating_sub(WATCH_TICK);
                continue;
            }
            let proc = &mut self.procs[at];
            let _ = proc.control.set_read_timeout(Some(left));
            match read_frame::<FromHost>(&mut proc.control) {
                Ok((FromHost::Reply { id: got, reply }, blob)) if got == id => {
                    return Ok((reply, blob));
                }
                Ok((FromHost::Reply { .. }, _)) => {}
                Ok((FromHost::Notice { notice }, _)) => self.heard(at, notice),
                Err(_) => {
                    self.give_up(at);
                    return Err(HostError::Gone);
                }
            }
        }
    }

    /// Writes one frame to the process, as fast as it takes it in. While it takes nothing,
    /// the other processes are looked at every [`WATCH_TICK`]; after [`ANSWER_WAIT`] of
    /// nothing, or when it stops, it is given up.
    fn send(&mut self, at: usize, message: &ToHost, blob: &[u8]) -> Result<(), HostError> {
        let Ok(start) = frame_start(message, blob.len()) else {
            self.give_up(at);
            return Err(HostError::Gone);
        };
        let mut moved = Instant::now();
        for part in [&start[..], blob] {
            let mut done = 0;
            while done < part.len() {
                let wrote = match self.procs[at].control.write_now(&part[done..]) {
                    Ok(n) => n,
                    Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => 0,
                    Err(_) => {
                        self.give_up(at);
                        return Err(HostError::Gone);
                    }
                };
                if wrote > 0 {
                    done += wrote;
                    moved = Instant::now();
                    continue;
                }
                let left = ANSWER_WAIT.saturating_sub(moved.elapsed());
                if left.is_zero() || self.has_stopped(at) {
                    self.give_up(at);
                    return Err(HostError::Gone);
                }
                launch::wait_writable(&self.procs[at].control, left.min(WATCH_TICK));
                self.look_at_others(at);
            }
        }
        Ok(())
    }

    /// While the process at `busy` is asked: what the others said by themselves, and whether
    /// one stopped. One that stopped is told now and stays on the list, whose places are held
    /// over several requests, until `watch` takes it off.
    fn look_at_others(&mut self, busy: usize) {
        for at in 0..self.procs.len() {
            if at == busy || self.procs[at].told.is_some() {
                continue;
            }
            self.listen_to(at);
            if self.has_stopped(at) {
                self.tell_stopped(at);
            }
        }
    }

    /// Marks the process stopped and kills it, and tells its plugins as stopped.
    fn tell_stopped(&mut self, at: usize) {
        let proc = &mut self.procs[at];
        // The engine reads this at its next block and does not wait for an answer that
        // cannot come.
        proc.map.mark_stopped();
        proc.told = Some(proc.pidfd.exited(Duration::ZERO));
        let _ = proc.pidfd.kill();
        let (key, home) = (proc.key.clone(), proc.id);
        let slots: Vec<SlotId> = proc.places.iter().flatten().copied().collect();
        self.leave_homes(home, &slots);
        (self.news)(HostNews::Stopped { key, slots });
    }

    /// The plugins of `slots` are in the process `proc` no more.
    fn leave_homes(&mut self, proc: u64, slots: &[SlotId]) {
        for id in slots {
            if let Some(slot) = self.slots.get_mut(id)
                && slot.home.is_some_and(|(home, _)| home == proc)
            {
                slot.home = None;
            }
        }
    }

    /// Something a plugin of this process did by itself: remembered where `reload` needs
    /// it, and told.
    fn heard(&mut self, at: usize, notice: Notice) {
        let place = notice_slot(&notice);
        let Some(slot) = self.procs[at].places.get(place as usize).copied().flatten() else {
            if let Notice::KeyNames { names, .. } = notice {
                self.procs[at].loading_names.insert(place, names);
            }
            return;
        };
        let news = match notice {
            Notice::EditorOpened {
                width,
                height,
                larger_than_screen,
                ..
            } => HostNews::WindowOpened {
                slot,
                width,
                height,
                larger_than_screen,
            },
            Notice::EditorFailed { message, .. } => HostNews::WindowFailed { slot, message },
            Notice::EditorResized {
                width,
                height,
                larger_than_screen,
                ..
            } => HostNews::WindowResized {
                slot,
                width,
                height,
                larger_than_screen,
            },
            Notice::EditorClosed { .. } => HostNews::WindowClosed { slot },
            Notice::EditorEntered { .. } => HostNews::WindowEntered { slot },
            Notice::EditorLeft { touches, .. } => HostNews::WindowLeft { slot, touches },
            notice => {
                if let (Notice::ParamChanged { id, value, .. }, Some(kept)) =
                    (&notice, self.slots.get_mut(&slot))
                {
                    kept.params.insert(*id, *value);
                }
                HostNews::Notice { slot, notice }
            }
        };
        (self.news)(news);
    }

    /// Takes what the processes said by themselves since the last look.
    fn listen(&mut self) {
        for at in 0..self.procs.len() {
            self.listen_to(at);
        }
    }

    /// Takes what the process said by itself since the last look. A process that starts a
    /// notice and does not finish it within the answer time is given up; `watch` then finds
    /// it stopped.
    fn listen_to(&mut self, at: usize) {
        if self.procs[at].given_up || self.procs[at].told.is_some() {
            return;
        }
        while launch::wait_readable(&self.procs[at].control, Duration::ZERO) {
            let proc = &mut self.procs[at];
            let _ = proc.control.set_read_timeout(Some(ANSWER_WAIT));
            match read_frame::<FromHost>(&mut proc.control) {
                Ok((FromHost::Notice { notice }, _)) => self.heard(at, notice),
                // An answer nobody waits for any more.
                Ok((FromHost::Reply { .. }, _)) => {}
                Err(_) => {
                    self.give_up(at);
                    break;
                }
            }
        }
    }

    fn ask_slot(
        &mut self,
        id: SlotId,
        request: impl FnOnce(u32) -> Request,
        blob: &[u8],
    ) -> Result<(Reply, Vec<u8>), HostError> {
        let slot = self.slots.get(&id).ok_or(HostError::UnknownSlot)?;
        let (proc, place) = slot.home.ok_or(HostError::Gone)?;
        let at = self.proc_at(proc).ok_or(HostError::Gone)?;
        self.request(at, request(place), blob, ANSWER_WAIT)
    }

    /// `Request::Captured`, with the blob cut into the sound of each set.
    fn captured(&mut self, id: SlotId) -> Result<Vec<CapturedSound>, HostError> {
        let slot = self.slots.get(&id).ok_or(HostError::UnknownSlot)?;
        let (proc, place) = slot.home.ok_or(HostError::Gone)?;
        let at = self.proc_at(proc).ok_or(HostError::Gone)?;
        let request = Request::Captured { slot: place };
        let (sets, blob) = match self.request(at, request, &[], LOAD_WAIT)? {
            (Reply::Captured { sets }, blob) => (sets, blob),
            (other, _) => return Err(refused(other)),
        };
        let bytes: u64 = sets.iter().map(|s| s.frames * CAPTURED_FRAME).sum();
        if bytes != blob.len() as u64 {
            return Err(HostError::Refused(format!(
                "the captured sound is {} bytes, not the {bytes} its sets say",
                blob.len()
            )));
        }
        let mut rest = &blob[..];
        Ok((sets.into_iter())
            .map(|set| {
                let (this, after) = rest.split_at((set.frames * CAPTURED_FRAME) as usize);
                rest = after;
                let samples = (this.as_chunks::<4>().0.iter())
                    .map(|b| f32::from_le_bytes(*b))
                    .collect();
                CapturedSound {
                    id: set.id,
                    samples,
                }
            })
            .collect())
    }

    fn preset(&mut self, id: SlotId, ask: PresetAsk) -> Result<PresetSaid, HostError> {
        let slot = self.slots.get(&id).ok_or(HostError::UnknownSlot)?;
        let (proc, slot) = slot.home.ok_or(HostError::Gone)?;
        let at = self.proc_at(proc).ok_or(HostError::Gone)?;
        let request = match &ask {
            PresetAsk::List { bundles } => {
                let bundles = bundles.clone();
                Request::Presets { slot, bundles }
            }
            PresetAsk::State { uri, bundles } => {
                let (uri, bundles) = (uri.clone(), bundles.clone());
                Request::PresetState { slot, uri, bundles }
            }
            PresetAsk::Save { dir, file, label } => Request::SavePreset {
                slot,
                dir: dir.clone(),
                file: file.clone(),
                label: label.clone(),
            },
        };
        match (ask, self.request(at, request, &[], PRESET_WAIT)?) {
            (PresetAsk::List { .. }, (Reply::Presets { presets }, _)) => {
                Ok(PresetSaid::Listed(presets))
            }
            (PresetAsk::State { .. }, (Reply::State, state)) => Ok(PresetSaid::State(state.into())),
            (PresetAsk::Save { .. }, (Reply::Presets { mut presets }, _)) if presets.len() == 1 => {
                Ok(PresetSaid::Saved(presets.remove(0)))
            }
            (_, (other, _)) => Err(refused(other)),
        }
    }

    fn start_proc(&mut self, spec: &LoadSpec) -> Result<usize, HostError> {
        let (key, host) = (&spec.key, spec.host);
        let start = |e: &dyn std::fmt::Display| HostError::Start(e.to_string());
        let (ours, theirs) = Channel::pair().map_err(|e| start(&e))?;
        let log = host_log(self.next);
        let (map, mut command, hello_wait) = match host {
            HostKind::Native => {
                let map = Mapping::create(self.options.geometry).map_err(|e| start(&e))?;
                let exe = &self.options.exe;
                let mut command =
                    launch::host_command(exe, &theirs, &map, log.as_ref(), self.offline)
                        .map_err(|e| start(&e))?;
                command.envs(self.options.env.iter().map(|(name, value)| (name, value)));
                (map, command, ANSWER_WAIT)
            }
            HostKind::Wine => {
                let Some(options) = &self.options.wine else {
                    return Err(start(&"no Wine to run a Windows plugin under"));
                };
                // A plugin that is gone (its prefix taken away since it was scanned) neither
                // asks Wine nor makes the prefix again.
                if !spec.bundle.exists() {
                    return Err(start(&format!("{} is not there", spec.bundle.display())));
                }
                options.prepare().map_err(HostError::Start)?;
                let map = wine::mapping(self.options.geometry).map_err(|e| start(&e))?;
                let env = &self.options.env;
                let command =
                    wine::host_command(options, env, &theirs, &map, log.as_ref(), self.offline)
                        .map_err(|e| start(&e))?;
                (map, command, WINE_HELLO_WAIT)
            }
        };
        let map = Arc::new(map);
        drop(log);
        let mut child = launch::spawn(&mut command).map_err(|e| start(&e))?;
        drop((command, theirs));
        let pidfd = match PidFd::open(child.id()) {
            Ok(pidfd) => pidfd,
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(start(&e));
            }
        };
        let id = self.next;
        self.next += 1;
        self.procs.push(Proc {
            id,
            key: key.clone(),
            host,
            child,
            pidfd,
            control: ours,
            map,
            next_request: 1,
            places: vec![None; self.options.geometry.slots as usize],
            state_put: None,
            loading_names: HashMap::new(),
            given_up: false,
            told: None,
            raising: None,
        });
        let at = self.procs.len() - 1;
        let hello = Request::Hello {
            version: WIRE_VERSION,
        };
        match self.request(at, hello, &[], hello_wait) {
            Ok((Reply::Hello { version, offline }, _))
                if version == WIRE_VERSION && offline == self.offline =>
            {
                if host == HostKind::Wine {
                    wine::greeted(&self.procs[at].map);
                    if !self.offline {
                        self.procs[at].raising = Some(Raising {
                            raised: BTreeSet::new(),
                            next: Instant::now(),
                            every: PROMOTE_EVERY,
                            unraised_told: false,
                        });
                        self.promote(at);
                    }
                }
                Ok(at)
            }
            answer => {
                self.bury(at);
                Err(match answer {
                    Ok((reply, _)) => refused(reply),
                    Err(e) => e,
                })
            }
        }
    }

    /// Loads a plugin into a free place of a process of its key, starting one when there is
    /// none, and puts `state` and `params` into it. The place is not taken yet.
    #[allow(clippy::type_complexity)]
    fn place(
        &mut self,
        spec: &LoadSpec,
        state: Option<&[u8]>,
        params: &BTreeMap<u32, f64>,
        block: &Arc<PluginBlock>,
    ) -> Result<((u64, u32), PluginSlot, Arc<PluginWatch>, LoadedPlugin), HostError> {
        let free = |p: &Proc| {
            p.key == spec.key
                && p.host == spec.host
                && !p.given_up
                && p.told.is_none()
                && p.places.iter().any(Option::is_none)
        };
        let at = match self.procs.iter().position(free) {
            Some(at) => at,
            None => self.start_proc(spec)?,
        };
        let proc = &mut self.procs[at];
        let home = proc.id;
        let place = proc.places.iter().position(Option::is_none).unwrap_or(0) as u32;
        proc.loading_names.remove(&place);
        let loaded = EngineEnd::new(proc.map.clone(), place)
            .map_err(|e| HostError::Start(e.to_string()))
            .and_then(|end| {
                let load = Request::Load {
                    slot: place,
                    key: spec.key.clone(),
                    bundle: spec.bundle.clone(),
                    sample_rate: spec.sample_rate,
                    max_frames: self.options.geometry.max_frames,
                    outputs: spec.outputs.clone(),
                    role: spec.role,
                };
                match self.request(at, load, &[], LOAD_WAIT)?.0 {
                    Reply::Loaded { plugin } => Ok((end, plugin)),
                    other => Err(refused(other)),
                }
            })
            .and_then(|loaded| {
                if let Some(state) = state {
                    let set = Request::SetState { slot: place };
                    self.request(at, set, state, ANSWER_WAIT).and_then(ok)?;
                }
                for (&id, &value) in params {
                    let set = Request::SetParam {
                        slot: place,
                        id,
                        value,
                    };
                    (self.request(at, set, &[], ANSWER_WAIT)).and_then(param_now)?;
                }
                Ok(loaded)
            });
        let later_names =
            (self.proc_at(home)).and_then(|at| self.procs[at].loading_names.remove(&place));
        match loaded {
            Ok((end, mut plugin)) => {
                if let Some(names) = later_names {
                    plugin.key_names = names;
                }
                // The process may have started an audio thread for the plugin. While a thread
                // cannot be raised, only `watch` tries again.
                if let Some(at) = self.proc_at(home)
                    && (self.procs[at].raising.as_ref()).is_some_and(|r| r.every == PROMOTE_EVERY)
                {
                    self.promote(at);
                }
                let (slot, watch) = if self.offline {
                    PluginSlot::for_export(end, block.clone(), plugin.latency)
                } else {
                    PluginSlot::new(end, block.clone(), plugin.latency)
                };
                Ok(((home, place), slot, watch, plugin))
            }
            Err(e) => {
                // The process is of no use to anyone when this was to be its first plugin.
                if let Some(at) = self.proc_at(home)
                    && !self.has_stopped(at)
                {
                    let _ = self.request(at, Request::Unload { slot: place }, &[], ANSWER_WAIT);
                    self.retire_if_empty(home);
                }
                Err(e)
            }
        }
    }

    fn reload(
        &mut self,
        id: SlotId,
        sample_rate: u32,
        block: &Arc<PluginBlock>,
    ) -> Result<Loaded, HostError> {
        let slot = self.slots.get_mut(&id).ok_or(HostError::UnknownSlot)?;
        if slot.home.is_some() {
            return Err(HostError::NotStopped);
        }
        slot.spec.sample_rate = sample_rate;
        let (spec, state, params) = (slot.spec.clone(), slot.state.clone(), slot.params.clone());
        let (home, engine_slot, watch, plugin) =
            self.place(&spec, state.as_deref(), &params, block)?;
        let mut watched = false;
        if let Some(slot) = self.slots.get_mut(&id) {
            slot.home = Some(home);
            slot.watch = watch.clone();
            watched = slot.watched;
        }
        self.seat(home, Some(id));
        if watched {
            let _ = self.ask_slot(id, |slot| Request::Watch { slot, on: true }, &[]);
        }
        Ok(Loaded {
            id,
            slot: engine_slot,
            watch,
            plugin,
        })
    }

    fn unload(&mut self, id: SlotId) -> Result<(), HostError> {
        let slot = self.slots.remove(&id).ok_or(HostError::UnknownSlot)?;
        let Some((proc, place)) = slot.home else {
            return Ok(());
        };
        if let Some(at) = self.proc_at(proc) {
            let _ = self.request(at, Request::Unload { slot: place }, &[], ANSWER_WAIT);
        }
        self.seat((proc, place), None);
        self.retire_if_empty(proc);
        Ok(())
    }

    /// Ends a process that has no plugin left.
    fn retire_if_empty(&mut self, proc: u64) {
        if let Some(at) = self.proc_at(proc)
            && self.procs[at].places.iter().all(Option::is_none)
        {
            let proc = self.procs.remove(at);
            quit(proc);
        }
    }

    /// Kills the process and takes it off the list. Returns the plugins it had; they are
    /// stopped from now on.
    fn bury(&mut self, at: usize) -> Vec<SlotId> {
        let mut proc = self.procs.remove(at);
        // The engine reads this at its next block and does not wait for an answer that
        // cannot come.
        proc.map.mark_stopped();
        let ended = (proc.told).unwrap_or_else(|| proc.pidfd.exited(Duration::ZERO));
        let _ = proc.pidfd.kill();
        let status = proc.child.wait();
        // What the process died of, unless that was the SIGKILL just sent. A crash that
        // writes a core file is still going when the engine gives up on it.
        if let Ok(status) = status
            && (ended || !control::killed(&status))
        {
            eprintln!("meloet: the process of {} ended: {status}", proc.key);
        }
        let slots: Vec<SlotId> = proc.places.iter().flatten().copied().collect();
        self.leave_homes(proc.id, &slots);
        slots
    }

    fn watch(&mut self) {
        let mut at = 0;
        while at < self.procs.len() {
            if self.procs[at].told.is_some() {
                self.bury(at);
            } else if self.has_stopped(at) {
                let key = self.procs[at].key.clone();
                let slots = self.bury(at);
                (self.news)(HostNews::Stopped { key, slots });
            } else {
                if (self.procs[at].raising.as_ref()).is_some_and(|r| Instant::now() >= r.next) {
                    self.promote(at);
                }
                at += 1;
            }
        }
    }

    /// Raises the audio threads of a host process under Wine that are not real-time yet: Wine
    /// gives them no real-time priority, and they cannot ask for one (docs/architecture.md
    /// 20-17). Not the processes of an export, nor native ones, which raise their own.
    fn promote(&mut self, at: usize) {
        let proc = &mut self.procs[at];
        let Some(raising) = &mut proc.raising else {
            return;
        };
        let pid = proc.child.id();
        let promotion = wine::promote(pid, &mut raising.raised);
        raising.every = if promotion.failed.is_empty() {
            PROMOTE_EVERY
        } else {
            (raising.every * 2).min(PROMOTE_EVERY_MOST)
        };
        raising.next = Instant::now() + raising.every;
        if !promotion.raised.is_empty() {
            let raised: Vec<String> = (promotion.raised.iter())
                .map(|(tid, priority)| format!("{tid} to {priority}"))
                .collect();
            eprintln!(
                "meloet: the audio threads of the host process {pid} of {} under Wine have a \
                 real-time priority: {}",
                proc.key,
                raised.join(", ")
            );
        }
        if !promotion.failed.is_empty() && !std::mem::replace(&mut raising.unraised_told, true) {
            let failed: Vec<String> = (promotion.failed.iter())
                .map(|(tid, why)| format!("{tid}: {why}"))
                .collect();
            eprintln!(
                "meloet: audio threads of the host process {pid} of {} under Wine got no \
                 real-time priority; its sound may break up ({})",
                proc.key,
                failed.join("; ")
            );
        }
    }

    fn end(&mut self) {
        for proc in self.procs.drain(..) {
            quit(proc);
        }
    }
}

/// Development only: with `MELOET_PLUGHOST_LOG_DIR`, what a host process and its plugins print
/// goes to `<dir>/plughost-<meloet's pid>-<n>.log` instead of `/dev/null`.
#[cfg(feature = "dev-hooks")]
fn host_log(n: u64) -> Option<std::fs::File> {
    let dir = std::env::var_os("MELOET_PLUGHOST_LOG_DIR").filter(|v| !v.is_empty())?;
    let path = PathBuf::from(dir).join(format!("plughost-{}-{n}.log", std::process::id()));
    std::fs::File::create(path).ok()
}

#[cfg(not(feature = "dev-hooks"))]
fn host_log(_: u64) -> Option<std::fs::File> {
    None
}

/// Tells the process to end, and kills it when it takes too long.
fn quit(mut proc: Proc) {
    let quit = ToHost {
        id: proc.next_request,
        request: Request::Quit,
    };
    // Without waiting for room: a process that takes nothing in is killed below all the same.
    if !proc.given_up
        && proc.told.is_none()
        && let Ok(start) = frame_start(&quit, 0)
    {
        let _ = proc.control.write_now(&start);
    }
    if !proc.pidfd.exited(QUIT_WAIT) {
        let _ = proc.pidfd.kill();
    }
    let _ = proc.child.wait();
}

fn refused(reply: Reply) -> HostError {
    match reply {
        Reply::Error { message } => HostError::Refused(message),
        other => HostError::Refused(format!("an answer that does not fit: {other:?}")),
    }
}

fn ok((reply, _): (Reply, Vec<u8>)) -> Result<(), HostError> {
    match reply {
        Reply::Ok => Ok(()),
        other => Err(refused(other)),
    }
}

fn param_now((reply, _): (Reply, Vec<u8>)) -> Result<ParamNow, HostError> {
    match reply {
        Reply::Param { now } => Ok(now),
        other => Err(refused(other)),
    }
}

fn notice_slot(notice: &Notice) -> u32 {
    match *notice {
        Notice::EditorOpened { slot, .. }
        | Notice::EditorFailed { slot, .. }
        | Notice::EditorResized { slot, .. }
        | Notice::EditorClosed { slot }
        | Notice::EditorEntered { slot }
        | Notice::EditorLeft { slot, .. }
        | Notice::ParamBegin { slot, .. }
        | Notice::ParamChanged { slot, .. }
        | Notice::ParamEnd { slot, .. }
        | Notice::ParamAutomated { slot, .. }
        | Notice::ParamsChanged { slot }
        | Notice::LatencyChanged { slot, .. }
        | Notice::KeyNames { slot, .. }
        | Notice::FilesDraggedOut { slot, .. } => slot,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings(gain_db: f32) -> OutputSettings {
        OutputSettings {
            rule: 1,
            sets: vec![WireSetting {
                id: "out3".into(),
                gain_db,
                pan: Some(-0.5),
                on: Some(false),
            }],
        }
    }

    #[test]
    fn the_settings_of_a_stopped_plugin_are_kept_for_its_reload() {
        let mut run = Run {
            options: HostOptions {
                exe: "/nowhere/meloet-plughost".into(),
                env: Vec::new(),
                geometry: DEFAULT_GEOMETRY,
                wine: None,
            },
            offline: false,
            news: Box::new(|_| {}),
            to_front: Box::new(|_| Ok(())),
            passed: None,
            procs: Vec::new(),
            slots: HashMap::new(),
            next: 2,
        };
        let spec = LoadSpec {
            key: "lv2:urn:meloet:fake:sine".parse().unwrap(),
            bundle: "/nowhere/fake.lv2".into(),
            sample_rate: 48_000,
            outputs: settings(-3.0),
            role: PluginRole::Instrument,
            host: HostKind::Native,
        };
        let id = SlotId(1);
        let slot = Slot {
            spec,
            home: None,
            watch: Arc::default(),
            state: None,
            params: BTreeMap::new(),
            watched: false,
        };
        run.slots.insert(id, slot);
        let (tx, rx) = mpsc::channel();
        let done = Box::new(move |answer| {
            let _ = tx.send(answer);
        });
        run.answer(Ask::SetOutputs(id, settings(-12.0), done));
        assert_eq!(rx.recv().unwrap(), Err(HostError::Gone));
        // `reload` loads with the spec, and `place` sends its settings in `Request::Load`.
        assert_eq!(run.slots[&id].spec.outputs, settings(-12.0));
    }

    #[test]
    fn the_settings_go_to_the_plugin_host_in_its_units() {
        use meloet_model::{Gain, OutputSetting, Pan, PluginOutputs};
        let outputs = PluginOutputs::new(
            1,
            [
                OutputSetting {
                    id: "b".into(),
                    gain: Gain::from_db(-6.5),
                    pan: Some(Pan::new(-100)),
                    on: None,
                },
                OutputSetting {
                    id: "a".into(),
                    gain: Gain::SILENT,
                    pan: None,
                    on: Some(false),
                },
            ],
        );
        let wire = output_settings(&outputs);
        assert_eq!(wire.rule, 1);
        let shown: Vec<(&str, f32, Option<f32>, Option<bool>)> = (wire.sets.iter())
            .map(|s| (s.id.as_str(), s.gain_db, s.pan, s.on))
            .collect();
        assert_eq!(
            shown,
            [
                ("a", -60.0, None, Some(false)),
                ("b", -6.5, Some(-1.0), None)
            ]
        );
        assert_eq!(
            output_settings(&PluginOutputs::default()),
            OutputSettings::default()
        );
        // 256 MiB of stereo f32 frames: 4 sets for 174.76 s at 48 kHz.
        assert_eq!(capture_frames_max(4), 8_388_608);
    }

    /// A process that stays until it is killed, in place of a plugin host.
    fn stand_in() -> Child {
        #[cfg(windows)]
        let (program, args): (&str, &[&str]) = ("ping", &["-n", "60", "127.0.0.1"]);
        #[cfg(not(windows))]
        let (program, args): (&str, &[&str]) = ("sleep", &["60"]);
        (std::process::Command::new(program).args(args))
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap()
    }

    /// A Windows plugin goes into a host process under Wine, never into the native process of
    /// the same key, and without Wine it does not load (docs/architecture.md 20-17).
    #[test]
    fn a_windows_plugin_without_wine_does_not_load_and_takes_no_native_process() {
        let key: PluginKey = "vst3:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA".parse().unwrap();
        let (ours, theirs) = Channel::pair().unwrap();
        let child = stand_in();
        let pid = child.id();
        let native = Proc {
            id: 7,
            key: key.clone(),
            host: HostKind::Native,
            pidfd: PidFd::open(pid).unwrap(),
            child,
            control: ours,
            map: Arc::new(Mapping::create(DEFAULT_GEOMETRY).unwrap()),
            next_request: 1,
            places: vec![None; DEFAULT_GEOMETRY.slots as usize],
            state_put: None,
            loading_names: HashMap::new(),
            given_up: false,
            told: None,
            raising: None,
        };
        let mut run = Run {
            options: HostOptions {
                exe: "/nowhere/meloet-plughost".into(),
                env: Vec::new(),
                geometry: DEFAULT_GEOMETRY,
                wine: None,
            },
            offline: false,
            news: Box::new(|_| {}),
            to_front: Box::new(|_| Ok(())),
            passed: None,
            procs: vec![native],
            slots: HashMap::new(),
            next: 8,
        };
        let spec = LoadSpec {
            key,
            bundle: "/w/drive_c/Program Files/Common Files/VST3/Surge XT.vst3".into(),
            sample_rate: 48_000,
            outputs: OutputSettings::default(),
            role: PluginRole::Instrument,
            host: HostKind::Wine,
        };
        let (tx, rx) = mpsc::channel();
        let done = Box::new(move |answer: Result<Loaded, HostError>| {
            let _ = tx.send(answer.map(|loaded| loaded.id));
        });
        let block = Arc::new(PluginBlock::default());
        run.answer(Ask::Load(
            spec.clone(),
            StartState::Fresh,
            block.clone(),
            done,
        ));
        assert!(matches!(rx.recv().unwrap(), Err(HostError::Start(_))));
        assert_eq!(run.procs.len(), 1, "no process was started");
        assert!(run.slots.is_empty());

        // With Wine, a plugin whose bundle is gone asks Wine nothing and makes no prefix.
        let prefix = crate::settings::temp_dir("hosts-wine-gone").join("prefix");
        let wine = WineOptions::new("/nowhere/wine".into(), "/nowhere/x.exe".into(), prefix);
        run.options.wine = Some(wine.clone());
        let (tx, rx) = mpsc::channel();
        let done = Box::new(move |answer: Result<Loaded, HostError>| {
            let _ = tx.send(answer.map(|loaded| loaded.id));
        });
        run.answer(Ask::Load(spec, StartState::Fresh, block, done));
        let answer = rx.recv().unwrap();
        assert!(
            matches!(&answer, Err(HostError::Start(why)) if why.contains("is not there")),
            "{answer:?}"
        );
        assert!(!wine.prefix.exists());
        assert_eq!(run.procs.len(), 1, "no process was started");
        let mut asked = [0u8; 1];
        assert_eq!(
            theirs.read_now(&mut asked).unwrap_err().kind(),
            io::ErrorKind::WouldBlock,
            "the native process was asked nothing"
        );
        run.end();
    }

    /// The audio threads of a process under Wine that cannot be raised are tried again less
    /// and less often, and told once; ones that can are looked at every second.
    #[cfg(target_os = "linux")]
    #[test]
    fn threads_that_cannot_be_raised_are_tried_less_often() {
        let (ours, _theirs) = Channel::pair().unwrap();
        let child = stand_in();
        let pid = child.id();
        let proc = Proc {
            id: 7,
            key: "vst3:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA".parse().unwrap(),
            host: HostKind::Wine,
            pidfd: PidFd::open(pid).unwrap(),
            child,
            control: ours,
            map: Arc::new(Mapping::create(DEFAULT_GEOMETRY).unwrap()),
            next_request: 1,
            places: vec![None; DEFAULT_GEOMETRY.slots as usize],
            state_put: None,
            loading_names: HashMap::new(),
            given_up: false,
            told: None,
            raising: Some(Raising {
                raised: BTreeSet::new(),
                next: Instant::now(),
                every: PROMOTE_EVERY,
                unraised_told: false,
            }),
        };
        let mut run = Run {
            options: HostOptions {
                exe: "/nowhere/meloet-plughost".into(),
                env: Vec::new(),
                geometry: DEFAULT_GEOMETRY,
                wine: None,
            },
            offline: false,
            news: Box::new(|_| {}),
            to_front: Box::new(|_| Ok(())),
            passed: None,
            procs: vec![proc],
            slots: HashMap::new(),
            next: 8,
        };
        let raising = |run: &Run| {
            let r = run.procs[0].raising.as_ref().unwrap();
            (r.every, r.unraised_told)
        };
        // `sleep` has no audio threads: nothing to raise, nothing failed.
        let before = Instant::now();
        run.promote(0);
        assert_eq!(raising(&run), (PROMOTE_EVERY, false));
        assert!(run.procs[0].raising.as_ref().unwrap().next >= before + PROMOTE_EVERY);

        // A process whose threads cannot be read stands for one whose threads are refused.
        run.procs[0].pidfd.kill().unwrap();
        run.procs[0].child.wait().unwrap();
        let mut every = Vec::new();
        for _ in 0..8 {
            run.promote(0);
            every.push(raising(&run).0.as_secs());
        }
        assert_eq!(every, [2, 4, 8, 16, 32, 64, 64, 64]);
        assert!(raising(&run).1, "told");
        run.end();
    }

    #[test]
    fn the_process_of_a_window_asked_for_is_let_to_the_front_before_it_is_asked() {
        use meloet_plugin::wire::write_frame;
        use std::sync::Mutex;

        let (ours, mut theirs) = Channel::pair().unwrap();
        let child = stand_in();
        let pid = child.id();
        let lets = Arc::new(Mutex::new(Vec::new()));
        let mut places = vec![None; DEFAULT_GEOMETRY.slots as usize];
        places[0] = Some(SlotId(1));
        let proc = Proc {
            id: 7,
            key: "lv2:urn:meloet:fake:window".parse().unwrap(),
            pidfd: PidFd::open(pid).unwrap(),
            child,
            control: ours,
            map: Arc::new(Mapping::create(DEFAULT_GEOMETRY).unwrap()),
            next_request: 1,
            places,
            state_put: None,
            loading_names: HashMap::new(),
            given_up: false,
            told: None,
            host: HostKind::Native,
            raising: None,
        };
        let slot = Slot {
            spec: LoadSpec {
                key: "lv2:urn:meloet:fake:window".parse().unwrap(),
                bundle: "/nowhere/fake.lv2".into(),
                sample_rate: 48_000,
                outputs: OutputSettings::default(),
                role: PluginRole::Effect,
                host: HostKind::Native,
            },
            home: Some((7, 0)),
            watch: Arc::default(),
            state: None,
            params: BTreeMap::new(),
            watched: false,
        };
        let mut run = Run {
            options: HostOptions {
                exe: "/nowhere/meloet-plughost".into(),
                env: Vec::new(),
                geometry: DEFAULT_GEOMETRY,
                wine: None,
            },
            offline: false,
            news: Box::new(|_| {}),
            to_front: Box::new({
                let lets = lets.clone();
                move |pid| {
                    lets.lock().unwrap().push(pid);
                    Ok(())
                }
            }),
            passed: None,
            procs: vec![proc],
            slots: HashMap::from([(SlotId(1), slot)]),
            next: 8,
        };
        // The plugin host's end: each request, with the processes let to the front by the
        // time it came.
        let host = std::thread::spawn({
            let lets = lets.clone();
            move || {
                let mut heard = Vec::new();
                for _ in 0..3 {
                    let (ToHost { id, request }, _) = read_frame::<ToHost>(&mut theirs).unwrap();
                    heard.push((request.clone(), lets.lock().unwrap().clone()));
                    let reply = match (request, heard.len()) {
                        (Request::OpenEditor { .. }, 1) => Reply::Editor {
                            open: EditorOpen::Opening,
                        },
                        (Request::OpenEditor { .. }, _) => Reply::Editor {
                            open: EditorOpen::Raised,
                        },
                        _ => Reply::Ok,
                    };
                    write_frame(&mut theirs, &FromHost::Reply { id, reply }, &[]).unwrap();
                }
                heard
            }
        });
        let (tx, rx) = mpsc::channel();
        let opened = |tx: Sender<Result<EditorOpen, HostError>>| {
            Box::new(move |open| {
                let _ = tx.send(open);
            })
        };
        let title = || "Täst ウィンドウ".to_string();
        let ask = |tx| Ask::OpenWindow(SlotId(1), title(), None, opened(tx));
        run.answer(ask(tx.clone()));
        run.answer(Ask::CloseWindow(SlotId(1), Box::new(|_| {})));
        run.answer(ask(tx.clone()));
        let open = |slot| Request::OpenEditor {
            slot,
            title: title(),
        };
        assert_eq!(
            host.join().unwrap(),
            [
                (open(0), vec![pid]),
                (Request::CloseEditor { slot: 0 }, vec![pid]),
                (open(0), vec![pid, pid]),
            ]
        );
        assert_eq!(rx.recv().unwrap(), Ok(EditorOpen::Opening));
        assert_eq!(rx.recv().unwrap(), Ok(EditorOpen::Raised));

        // A process given up is let nothing.
        run.procs[0].given_up = true;
        run.answer(ask(tx));
        assert_eq!(rx.recv().unwrap(), Err(HostError::Gone));
        assert_eq!(*lets.lock().unwrap(), [pid, pid]);
        let _ = run.procs[0].child.kill();
        let _ = run.procs[0].child.wait();
    }

    /// What the tests of windows in turn saw, in order.
    #[derive(Debug, PartialEq)]
    enum Did {
        /// meloet let the process take the front.
        Let(u32),
        /// The plugin host of the process was asked this.
        Asked(u32, Request),
    }

    type Log = Arc<std::sync::Mutex<Vec<Did>>>;

    fn taken(log: &Log) -> Vec<Did> {
        std::mem::take(&mut *log.lock().unwrap())
    }

    fn window(pid: u32, slot: u32) -> Did {
        let title = "Täst".into();
        Did::Asked(pid, Request::OpenEditor { slot, title })
    }

    fn pass(pid: u32, to: u32) -> Did {
        Did::Asked(pid, Request::LetToFront { pid: to })
    }

    /// A `Run` with no process yet, whose leaves go into `log`.
    fn run_noting(log: &Log) -> Run {
        let log = log.clone();
        Run {
            options: HostOptions {
                exe: "/nowhere/meloet-plughost".into(),
                env: Vec::new(),
                geometry: DEFAULT_GEOMETRY,
                wine: None,
            },
            offline: false,
            news: Box::new(|_| {}),
            to_front: Box::new(move |pid| {
                log.lock().unwrap().push(Did::Let(pid));
                Ok(())
            }),
            passed: None,
            procs: Vec::new(),
            slots: HashMap::new(),
            next: 1,
        }
    }

    /// A process standing in for the plugin host of the plugins `slots` (place and id), put
    /// into `run` with them: its pid and the plugin host's end of its channel.
    fn stand_in_host(run: &mut Run, id: u64, slots: &[(u32, SlotId)]) -> (u32, Channel) {
        let (ours, theirs) = Channel::pair().unwrap();
        let child = stand_in();
        let pid = child.id();
        let key: PluginKey = "lv2:urn:meloet:fake:window".parse().unwrap();
        let mut places = vec![None; DEFAULT_GEOMETRY.slots as usize];
        for &(place, slot) in slots {
            places[place as usize] = Some(slot);
            let spec = LoadSpec {
                key: key.clone(),
                bundle: "/nowhere/fake.lv2".into(),
                sample_rate: 48_000,
                outputs: OutputSettings::default(),
                role: PluginRole::Effect,
                host: HostKind::Native,
            };
            let slot_of = Slot {
                spec,
                home: Some((id, place)),
                watch: Arc::default(),
                state: None,
                params: BTreeMap::new(),
                watched: false,
            };
            run.slots.insert(slot, slot_of);
        }
        run.procs.push(Proc {
            id,
            key,
            pidfd: PidFd::open(pid).unwrap(),
            child,
            control: ours,
            map: Arc::new(Mapping::create(DEFAULT_GEOMETRY).unwrap()),
            next_request: 1,
            places,
            state_put: None,
            loading_names: HashMap::new(),
            given_up: false,
            told: None,
            host: HostKind::Native,
            raising: None,
        });
        (pid, theirs)
    }

    /// The plugin host's end: notes each request, then answers it with the next of
    /// `replies`. At a `None` it answers nothing more and lets its channel go.
    fn answering(
        mut end: Channel,
        pid: u32,
        replies: Vec<Option<Reply>>,
        log: &Log,
    ) -> JoinHandle<()> {
        use meloet_plugin::wire::write_frame;
        let log = log.clone();
        std::thread::spawn(move || {
            for reply in replies {
                let (ToHost { id, request }, _) = read_frame::<ToHost>(&mut end).unwrap();
                log.lock().unwrap().push(Did::Asked(pid, request));
                let Some(reply) = reply else {
                    return;
                };
                write_frame(&mut end, &FromHost::Reply { id, reply }, &[]).unwrap();
            }
        })
    }

    fn raised() -> Option<Reply> {
        Some(Reply::Editor {
            open: EditorOpen::Raised,
        })
    }

    fn open(run: &mut Run, id: SlotId, next: Option<SlotId>) -> Result<EditorOpen, HostError> {
        let (tx, rx) = mpsc::channel();
        let done = Box::new(move |open| {
            let _ = tx.send(open);
        });
        run.answer(Ask::OpenWindow(id, "Täst".into(), next, done));
        rx.recv().unwrap()
    }

    /// Ends the stand-ins and their channels, and waits for the plugin hosts' ends.
    fn finish(mut run: Run, hosts: [JoinHandle<()>; 2]) {
        for proc in &mut run.procs {
            let _ = proc.child.kill();
            let _ = proc.child.wait();
        }
        drop(run);
        for host in hosts {
            host.join().unwrap();
        }
    }

    #[test]
    fn the_process_in_front_lets_the_process_of_the_next_window_take_the_front() {
        let log = Log::default();
        let mut run = run_noting(&log);
        let (a, a_end) = stand_in_host(&mut run, 7, &[(0, SlotId(1)), (1, SlotId(3))]);
        let (b, b_end) = stand_in_host(&mut run, 8, &[(0, SlotId(2))]);
        let a_says = vec![raised(), Some(Reply::Ok), raised(), raised(), raised()];
        let b_says = vec![raised(), Some(Reply::Ok)];
        let hosts = [
            answering(a_end, a, a_says, &log),
            answering(b_end, b, b_says, &log),
        ];

        // One press over the windows of A, B and A again: the process whose window has just
        // come to the front lets the next one's, before meloet asks for that window.
        assert_eq!(
            open(&mut run, SlotId(1), Some(SlotId(2))),
            Ok(EditorOpen::Raised)
        );
        assert_eq!(run.passed, Some((SlotId(2), b)));
        assert_eq!(
            open(&mut run, SlotId(2), Some(SlotId(3))),
            Ok(EditorOpen::Raised)
        );
        assert_eq!(open(&mut run, SlotId(3), None), Ok(EditorOpen::Raised));
        assert_eq!(run.passed, None);
        assert_eq!(
            taken(&log),
            [
                Did::Let(a),
                window(a, 0),
                pass(a, b),
                Did::Let(b),
                window(b, 0),
                pass(b, a),
                Did::Let(a),
                window(a, 1),
            ]
        );

        // Two windows of one process: the process in front lets nobody.
        open(&mut run, SlotId(1), Some(SlotId(3))).unwrap();
        open(&mut run, SlotId(3), None).unwrap();
        assert_eq!(run.passed, None);
        assert_eq!(
            taken(&log),
            [Did::Let(a), window(a, 0), Did::Let(a), window(a, 1)]
        );
        finish(run, hosts);
    }

    #[test]
    fn the_next_window_is_asked_for_also_when_the_one_before_lets_nobody() {
        let log = Log::default();
        let mut run = run_noting(&log);
        let (a, a_end) = stand_in_host(&mut run, 7, &[(0, SlotId(1))]);
        let (b, b_end) = stand_in_host(&mut run, 8, &[(0, SlotId(2))]);
        let refused = Some(Reply::Error {
            message: "refused".into(),
        });
        let opening = Some(Reply::Editor {
            open: EditorOpen::Opening,
        });
        let a_says = vec![opening, raised(), refused, None];
        let b_says = vec![raised(), raised(), raised()];
        let hosts = [
            answering(a_end, a, a_says, &log),
            answering(b_end, b, b_says, &log),
        ];

        // A window that was not open is being made: its process is not in front yet.
        assert_eq!(
            open(&mut run, SlotId(1), Some(SlotId(2))),
            Ok(EditorOpen::Opening)
        );
        assert_eq!(open(&mut run, SlotId(2), None), Ok(EditorOpen::Raised));
        assert_eq!(
            taken(&log),
            [Did::Let(a), window(a, 0), Did::Let(b), window(b, 0)]
        );

        // Windows refuses the leave of the process in front: meloet's own is the only one.
        open(&mut run, SlotId(1), Some(SlotId(2))).unwrap();
        assert_eq!(run.passed, None);
        open(&mut run, SlotId(2), None).unwrap();
        assert_eq!(
            taken(&log),
            [
                Did::Let(a),
                window(a, 0),
                pass(a, b),
                Did::Let(b),
                window(b, 0)
            ]
        );

        // A process that stops answering is given up, and the next window is asked for.
        assert_eq!(
            open(&mut run, SlotId(1), Some(SlotId(2))),
            Err(HostError::Gone)
        );
        assert_eq!(open(&mut run, SlotId(2), None), Ok(EditorOpen::Raised));
        assert_eq!(
            taken(&log),
            [Did::Let(a), window(a, 0), Did::Let(b), window(b, 0)]
        );
        finish(run, hosts);
    }
}
