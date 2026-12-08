//! Everything between meloet and a plugin host process that is not sound: messages on a Unix
//! socket. The host's standard output and standard error are never used for this (plugins
//! write there as they please).
//!
//! A frame is `[u32 text length][u32 blob length][text][blob]`, lengths little endian. The
//! text is one JSON value ([`ToHost`] or [`FromHost`]); the blob carries bytes that would be
//! wasteful as JSON (a plugin's state) and is empty otherwise.
//!
//! meloet sends requests, each with an `id`; the host answers each one with a reply of the
//! same `id`, in any order, and sends notices in between whenever something happens in a
//! plugin.

use std::io::{Read, Write};
use std::path::PathBuf;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::category::PluginRole;
use crate::key::PluginKey;
use crate::scan::{EditorKind, PluginInfo};

pub const WIRE_VERSION: u32 = 14;

/// No message's text is longer than this.
pub const MAX_TEXT_LEN: usize = 16 << 20;
/// No blob is longer than this. A plugin's state is tens of kilobytes; samplers that keep
/// their sounds in the state may come to megabytes.
pub const MAX_BLOB_LEN: usize = 256 << 20;

/// meloet to the host process.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToHost {
    pub id: u64,
    pub request: Request,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Request {
    /// First on every connection. The host answers with its own version; when they differ
    /// meloet lets the process go.
    Hello { version: u32 },
    /// Loads a plugin into a slot of the shared memory and makes it ready to run. The engine's
    /// end of the slot exists already. Answered by `Loaded` once the audio thread runs it.
    /// `outputs` holds from the first block on, with no ramp. `role` is where it is put (on a
    /// track or in an insert slot), whatever the plugin says it is.
    Load {
        slot: u32,
        key: PluginKey,
        bundle: PathBuf,
        sample_rate: u32,
        max_frames: u32,
        outputs: OutputSettings,
        role: PluginRole,
    },
    /// Takes the plugin out of the slot (closing its window). After the `Ok` the host does not
    /// touch the slot any more.
    Unload { slot: u32 },
    /// The plugin's whole state. The reply `State` carries it in the frame's blob.
    GetState { slot: u32 },
    /// Puts back a state taken with `GetState` from the same plugin; it is this frame's blob.
    SetState { slot: u32 },
    /// The presets of an LV2 plugin: those its own bundle and the preset bundles `bundles`
    /// (folders; each is read once for the process) say apply to it. Answered by `Presets`.
    Presets { slot: u32, bundles: Vec<PathBuf> },
    /// The state of the preset `uri` of `Presets`, in the form `GetState` gives, made
    /// without changing the plugin. Answered by `State`.
    PresetState {
        slot: u32,
        uri: String,
        bundles: Vec<PathBuf>,
    },
    /// Writes the plugin's state now as a preset named `label` into the bundle folder `dir`
    /// (made when not there), described in its file `file`. Answered by `Presets` with the
    /// preset written.
    SavePreset {
        slot: u32,
        dir: PathBuf,
        file: String,
        label: String,
    },
    /// The list of parameters, in the plugin's order, each with its value now.
    Params { slot: u32 },
    /// One parameter's value now, with the text the plugin shows for it.
    GetParam { slot: u32, id: u32 },
    /// Sets a parameter outside a block (the audio path uses the slot's ring). `value` 0..=1.
    /// Answered by `Param`: the value as the plugin took it, with its text.
    SetParam { slot: u32, id: u32, value: f64 },
    /// The texts the plugin shows for these values of a parameter (each 0..=1), without
    /// setting anything. Answered by `Texts`.
    Texts {
        slot: u32,
        id: u32,
        values: Vec<f64>,
    },
    /// What value a typed text stands for, without setting anything. Answered by `Read`.
    ReadText { slot: u32, id: u32, text: String },
    /// Opens the plugin's window, or brings it to the front when it is open. Answered at
    /// once by `Editor`; a window that is being opened is told later, by `EditorOpened` or
    /// `EditorFailed`. `title` is what the window is headed with.
    OpenEditor { slot: u32, title: String },
    /// Lets the process `pid` take the front, as far as this process may: on Windows
    /// (`AllowSetForegroundWindow`) only the process in front may, which this one is once
    /// `OpenEditor` has raised its window. Asked of that process for the process of the next
    /// window that one press brings up (docs/architecture.md 20-14). Answered by `Ok`, or
    /// `Error` when Windows refuses; on Linux by `Ok`, and nothing is done.
    LetToFront { pid: u32 },
    /// Closes the plugin's window; `Ok` also when there was none. No `EditorClosed` follows.
    CloseEditor { slot: u32 },
    /// meloet shows this plugin's parameters now (`on`), or no longer does. While it does,
    /// what meloet's automation does to the plugin's parameters is told with
    /// `ParamAutomated`. Answered by `Ok`.
    Watch { slot: u32, on: bool },
    /// The whole table of the output sets' settings, in place of the one before. The values
    /// move there over 20 ms. Answered by `Ok`.
    SetOutputs { slot: u32, outputs: OutputSettings },
    /// Only in a host for an export (`Reply::Hello::offline`): from the next block on, the host
    /// keeps the sound of each output set of the plugin for `frames` frames. Answered by `Ok`.
    Capture { slot: u32, frames: u64 },
    /// What `Capture` kept. Answered by `Captured`.
    Captured { slot: u32 },
    /// Unloads everything and ends the process.
    Quit,
}

/// The host process to meloet.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum FromHost {
    Reply { id: u64, reply: Reply },
    Notice { notice: Notice },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Reply {
    Hello {
        version: u32,
        /// The process runs for an export (`launch::host_command`): its plugins are made
        /// ready and run as offline, and its audio threads take no real-time priority.
        offline: bool,
    },
    Ok,
    /// The request could not be done. `message` is for the log, not for the screen.
    Error {
        message: String,
    },
    Loaded {
        plugin: LoadedPlugin,
    },
    /// The state is the frame's blob.
    State,
    Presets {
        presets: Vec<PresetInfo>,
    },
    Params {
        params: Vec<ParamInfo>,
    },
    Param {
        now: ParamNow,
    },
    /// One for each value asked for; `None` where the plugin has no text.
    Texts {
        texts: Vec<Option<String>>,
    },
    /// `None`: the plugin cannot read the text as a value of this parameter.
    Read {
        read: Option<TextValue>,
    },
    Editor {
        open: EditorOpen,
    },
    /// The blob holds, for each set in this order, its `frames` frames as `f32` little
    /// endian, left and right in turn: the set alone as heard at 0 dB where the rule puts it,
    /// before its own level, pan and on/off.
    Captured {
        sets: Vec<CapturedSet>,
    },
}

/// One output set's part of `Reply::Captured`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CapturedSet {
    pub id: String,
    pub frames: u64,
}

/// A parameter's value now.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ParamNow {
    pub id: u32,
    /// 0..=1. `None`: the plugin does not tell (an LV2 `patch` parameter nobody has set and
    /// the plugin has not spoken of).
    pub value: Option<f64>,
    /// As the plugin writes the value, with its unit. `None` with no value, or when the
    /// plugin has no text for it.
    pub text: Option<String>,
}

/// A key the plugin names (a drum kit's "Kick Drum" on 36).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyName {
    /// 0..=127.
    pub key: u8,
    pub name: String,
}

/// A preset of a plugin, as its plugin format describes it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PresetInfo {
    pub uri: String,
    pub label: String,
    /// The label of its bank, when it is in one.
    pub bank: Option<String>,
    /// The file that describes it, when that is a file of this PC.
    pub file: Option<PathBuf>,
}

/// What a typed text stands for.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TextValue {
    /// 0..=1.
    pub value: f64,
    /// The text named a value outside the parameter's range; `value` is the end nearest to
    /// it.
    pub clamped: bool,
    /// The plugin's text for `value`.
    pub text: Option<String>,
    /// The plugin's texts for 0 and for 1.
    pub low: Option<String>,
    pub high: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EditorOpen {
    /// The window is being made now.
    Opening,
    /// The window was open (or already being made) and was brought to the front.
    Raised,
}

/// What meloet needs to know about a plugin it just loaded.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LoadedPlugin {
    /// Its delay in frames at the sample rate it was loaded for (20-8).
    pub latency: u32,
    pub audio_inputs: u32,
    pub audio_outputs: u32,
    /// Whether it has a window, and whether meloet can open it; `Unknown` for a VST3 plugin
    /// with a controller (found when the window is opened).
    pub editor: EditorKind,
    /// It says it cannot run faster than it plays (LV2 `lv2:isLive`).
    pub live: bool,
    #[serde(default)]
    pub outputs: Vec<OutputSet>,
    /// The names it gives its keys now, lowest key first; `None` when it has no way to name
    /// them. A change later is told with `Notice::KeyNames`.
    #[serde(default)]
    pub key_names: Option<Vec<KeyName>>,
}

/// One output set of a loaded plugin, as the plugin's description gives it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OutputSet {
    pub id: String,
    pub name: String,
    /// 1 or 2.
    pub channels: u8,
    /// Heard by the default rule.
    pub on: bool,
    /// Where the default rule puts it: -1 all left ..= 1 all right.
    pub pan: f32,
}

/// What the person set for one output set. `None`: what the rule says.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OutputSetting {
    pub id: String,
    pub gain_db: f32,
    pub pan: Option<f32>,
    pub on: Option<bool>,
}

/// The settings of a plugin's output sets. A set not in `sets` is at 0 dB, where the rule
/// puts it, and on or off as the rule says.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OutputSettings {
    /// The default rule; 1 is the only one so far.
    pub rule: u32,
    pub sets: Vec<OutputSetting>,
}

impl Default for OutputSettings {
    fn default() -> OutputSettings {
        OutputSettings {
            rule: 1,
            sets: Vec::new(),
        }
    }
}

/// One parameter (spec 3: 「パラメータの行」). Values are 0..=1 at this boundary.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ParamInfo {
    pub id: u32,
    /// As the plugin says it.
    pub name: String,
    /// The group the plugin puts it in, if it names one.
    pub group: Option<String>,
    pub default: f64,
    pub shape: ParamShape,
    /// The text of each step of a `Stepped` parameter, in order. Empty for the other shapes,
    /// when the plugin names no steps, and for more than 128 steps.
    pub labels: Vec<String>,
    /// It may be written by automation.
    pub automatable: bool,
    /// It is there only to take a keyboard's knobs (MIDI CC): a VST3 parameter the plugin
    /// maps a controller to (`IMidiMapping`), or named so ("MIDI CC 0|0"). Spec 3, 91-3.
    #[serde(default)]
    pub midi_cc: bool,
    /// As `ParamNow`.
    pub value: Option<f64>,
    pub text: Option<String>,
}

/// Which of the three kinds of row the parameter is shown as.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum ParamShape {
    Continuous,
    /// `steps` values, 3 or more, evenly spread over 0..=1.
    Stepped {
        steps: u32,
    },
    Toggle,
}

/// Things that happen in a plugin without being asked for. Entering and leaving the window
/// are what meloet folds a visit to the plugin's window into one step with (spec 3, 15-C).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Notice {
    /// The window asked for with `OpenEditor` is on the screen, with this size in pixels.
    EditorOpened {
        slot: u32,
        width: u32,
        height: u32,
        /// It does not fit the screen it is on.
        larger_than_screen: bool,
    },
    /// The window asked for with `OpenEditor` could not be made. `message` is for the log.
    EditorFailed { slot: u32, message: String },
    /// The plugin gave its window another size.
    EditorResized {
        slot: u32,
        width: u32,
        height: u32,
        larger_than_screen: bool,
    },
    /// Closed by the person (the window's own close button) or by the plugin. Not sent
    /// after `CloseEditor` or `Unload`.
    EditorClosed { slot: u32 },
    /// The window got the keyboard: the person is in the plugin now.
    EditorEntered { slot: u32 },
    /// The window lost the keyboard: the person went somewhere else. `touches`: how many
    /// times the person took hold of a parameter (every `ParamBegin` since `EditorEntered`)
    /// or loaded a program in the window while in it (docs/architecture.md 21-10).
    EditorLeft { slot: u32, touches: u32 },
    /// The person took hold of a parameter in the plugin's window … (VST3 `beginEdit`, LV2
    /// `ui:touch`; told also before the first change of a parameter that came without one,
    /// which then is let go 0.5 s after its last change.) While held, the automation of the
    /// parameter is not given to the plugin.
    ///
    /// `t_us` here and below: when the plugin said it, CLOCK_MONOTONIC in microseconds.
    ParamBegin { slot: u32, id: u32, t_us: u64 },
    /// … moved it … At most 30 of these a second for one parameter; the last value before
    /// `ParamEnd` is always told, with the time of that value. `text` as `ParamNow::text`.
    ParamChanged {
        slot: u32,
        id: u32,
        value: f64,
        text: Option<String>,
        t_us: u64,
    },
    /// … and let it go.
    ParamEnd { slot: u32, id: u32, t_us: u64 },
    /// meloet's automation gave a parameter this value in a block (the last one, when it
    /// gave several). Only for a plugin under `Watch`, at most 30 a second for one
    /// parameter, and not for a parameter the person holds in the window. `text` as
    /// `ParamNow::text`.
    ParamAutomated {
        slot: u32,
        id: u32,
        value: f64,
        text: Option<String>,
    },
    /// The plugin says its delay changed, outside a block (VST3 `kLatencyChanged`).
    LatencyChanged { slot: u32, frames: u32 },
    /// The plugin says that any of its parameters may have another value now (it loaded a
    /// program by itself; VST3 `kParamValuesChanged`). The values are to be read again.
    ParamsChanged { slot: u32 },
    /// The names the plugin gives its keys are these from now on, in place of those of
    /// `LoadedPlugin::key_names` or of the last `KeyNames` (a state was put back, or the
    /// plugin renamed them by itself, LV2 midnam's update).
    KeyNames {
        slot: u32,
        names: Option<Vec<KeyName>>,
    },
    /// The plugin dragged these files out of its window, and the person let go of them
    /// where no window took them and no window of the host is: over meloet, it may be.
    /// Paths of meloet's file system. Only a host under Wine tells it (docs/architecture.md
    /// 20-17).
    FilesDraggedOut { slot: u32, paths: Vec<PathBuf> },
}

/// One of the frames the host's `scan` mode writes, in order, until `Done` or `Broken`. A
/// plugin's `Probing` comes before its `Found` or `PluginBroken`, so a `Probing` with neither
/// after it names the plugin the child died or went quiet at.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "result",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum ScanOutput {
    /// The first frame, written before the bundle is looked at: the program is a plugin host
    /// that speaks this `version`. A child that ends or says anything else first is not one
    /// of this meloet (another build's, or one that cannot run here), whatever the bundle
    /// holds.
    Hello {
        version: u32,
    },
    /// This plugin is being read. If the child dies or goes quiet after this, this plugin
    /// stopped it.
    Probing {
        id: String,
        name: Option<String>,
    },
    Found {
        plugin: PluginInfo,
    },
    /// This plugin cannot be read (「作りがこわれています」); the others go on. `message` is for
    /// the log.
    PluginBroken {
        id: String,
        message: String,
    },
    /// The bundle itself cannot be read, not even the list of what is in it. The last frame.
    Broken {
        message: String,
    },
    /// The end.
    Done,
}

#[derive(Debug)]
pub enum WireError {
    /// The other side closed the socket between two frames.
    Closed,
    Io(std::io::Error),
    /// A length over the limit, or text that is not the message expected.
    Malformed(String),
}

impl std::fmt::Display for WireError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            WireError::Closed => write!(f, "the socket was closed"),
            WireError::Io(e) => write!(f, "socket: {e}"),
            WireError::Malformed(what) => write!(f, "malformed frame: {what}"),
        }
    }
}

impl std::error::Error for WireError {}

impl From<std::io::Error> for WireError {
    fn from(e: std::io::Error) -> WireError {
        WireError::Io(e)
    }
}

/// Writes one frame. A partly written frame cannot be told from a good one by the reader, so
/// the socket is of no more use after an error of the kind `Io`; a `Malformed` one wrote
/// nothing.
pub fn write_frame<T: Serialize>(
    to: &mut impl Write,
    message: &T,
    blob: &[u8],
) -> Result<(), WireError> {
    let start = frame_start(message, blob.len())?;
    to.write_all(&start)?;
    to.write_all(blob)?;
    to.flush()?;
    Ok(())
}

/// The bytes of a frame that come before its blob of `blob_len` bytes: the head and the text.
pub fn frame_start<T: Serialize>(message: &T, blob_len: usize) -> Result<Vec<u8>, WireError> {
    let text = serde_json::to_vec(message).map_err(|e| WireError::Malformed(e.to_string()))?;
    if text.len() > MAX_TEXT_LEN || blob_len > MAX_BLOB_LEN {
        return Err(WireError::Malformed("too long".into()));
    }
    let mut start = Vec::with_capacity(8 + text.len());
    start.extend_from_slice(&(text.len() as u32).to_le_bytes());
    start.extend_from_slice(&(blob_len as u32).to_le_bytes());
    start.extend_from_slice(&text);
    Ok(start)
}

/// Reads one frame: the message and its blob.
pub fn read_frame<T: DeserializeOwned>(from: &mut impl Read) -> Result<(T, Vec<u8>), WireError> {
    let mut head = [0u8; 8];
    let mut got = 0;
    while got < head.len() {
        match from.read(&mut head[got..]) {
            Ok(0) if got == 0 => return Err(WireError::Closed),
            Ok(0) => return Err(WireError::Io(std::io::ErrorKind::UnexpectedEof.into())),
            Ok(n) => got += n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(e) => return Err(WireError::Io(e)),
        }
    }
    let text_len = u32::from_le_bytes([head[0], head[1], head[2], head[3]]) as usize;
    let blob_len = u32::from_le_bytes([head[4], head[5], head[6], head[7]]) as usize;
    if text_len > MAX_TEXT_LEN || blob_len > MAX_BLOB_LEN {
        return Err(WireError::Malformed(format!(
            "lengths {text_len} and {blob_len}"
        )));
    }
    let mut text = vec![0u8; text_len];
    from.read_exact(&mut text)?;
    let mut blob = vec![0u8; blob_len];
    from.read_exact(&mut blob)?;
    let message = serde_json::from_slice(&text).map_err(|e| WireError::Malformed(e.to_string()))?;
    Ok((message, blob))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::io::Cursor;

    #[test]
    fn frames_round_trip_with_their_blobs() {
        let mut bytes = Vec::new();
        let load = ToHost {
            id: 7,
            request: Request::Load {
                slot: 3,
                key: "lv2:urn:zamaudio:ZamComp".parse().unwrap(),
                bundle: "/usr/lib/lv2/ZamComp.lv2".into(),
                sample_rate: 48_000,
                max_frames: 1024,
                outputs: OutputSettings::default(),
                role: PluginRole::Effect,
            },
        };
        let set = ToHost {
            id: 8,
            request: Request::SetState { slot: 3 },
        };
        let state: Vec<u8> = (0..=255u8).cycle().take(70_000).collect();
        write_frame(&mut bytes, &load, &[]).unwrap();
        write_frame(&mut bytes, &set, &state).unwrap();
        let mut from = Cursor::new(bytes);
        assert_eq!(read_frame::<ToHost>(&mut from).unwrap(), (load, vec![]));
        assert_eq!(read_frame::<ToHost>(&mut from).unwrap(), (set, state));
        assert!(matches!(
            read_frame::<ToHost>(&mut from),
            Err(WireError::Closed)
        ));
    }

    #[test]
    fn bad_frames_are_errors_not_panics() {
        // Cut off inside the head, and inside the text.
        assert!(matches!(
            read_frame::<ToHost>(&mut Cursor::new(vec![1, 0, 0])),
            Err(WireError::Io(_))
        ));
        let mut bytes = Vec::new();
        write_frame(
            &mut bytes,
            &ToHost {
                id: 1,
                request: Request::Quit,
            },
            &[],
        )
        .unwrap();
        bytes.truncate(bytes.len() - 2);
        assert!(matches!(
            read_frame::<ToHost>(&mut Cursor::new(bytes)),
            Err(WireError::Io(_))
        ));
        // Lengths over the limit are refused before anything is allocated for them.
        let mut head = Vec::new();
        head.extend_from_slice(&u32::MAX.to_le_bytes());
        head.extend_from_slice(&0u32.to_le_bytes());
        assert!(matches!(
            read_frame::<ToHost>(&mut Cursor::new(head)),
            Err(WireError::Malformed(_))
        ));
        let mut head = Vec::new();
        head.extend_from_slice(&2u32.to_le_bytes());
        head.extend_from_slice(&u32::MAX.to_le_bytes());
        assert!(matches!(
            read_frame::<ToHost>(&mut Cursor::new(head)),
            Err(WireError::Malformed(_))
        ));
        // Text that is not the message.
        let mut bytes = Vec::new();
        write_frame(
            &mut bytes,
            &json!({ "id": 1, "request": { "type": "dance" } }),
            &[],
        )
        .unwrap();
        assert!(matches!(
            read_frame::<ToHost>(&mut Cursor::new(bytes)),
            Err(WireError::Malformed(_))
        ));
    }

    #[test]
    fn message_json_shape() {
        let to = |request: Request| serde_json::to_value(ToHost { id: 1, request }).unwrap();
        assert_eq!(
            to(Request::Hello { version: 1 }),
            json!({ "id": 1, "request": { "type": "hello", "version": 1 } })
        );
        assert_eq!(
            to(Request::Load {
                slot: 0,
                key: PluginKey::vst3("647370206B31732020202020756E7363").unwrap(),
                bundle: "/usr/lib/vst3/lsp-plugins.vst3".into(),
                sample_rate: 48_000,
                max_frames: 256,
                outputs: OutputSettings::default(),
                role: PluginRole::Instrument,
            }),
            json!({ "id": 1, "request": { "type": "load", "slot": 0, "key": "vst3:647370206B31732020202020756E7363",
                "bundle": "/usr/lib/vst3/lsp-plugins.vst3", "sampleRate": 48000, "maxFrames": 256,
                "outputs": { "rule": 1, "sets": [] }, "role": "instrument" } })
        );
        assert_eq!(
            to(Request::SetOutputs {
                slot: 2,
                outputs: OutputSettings {
                    rule: 1,
                    sets: vec![
                        OutputSetting {
                            id: "out3".into(),
                            gain_db: -3.0,
                            pan: Some(-0.5),
                            on: Some(false),
                        },
                        OutputSetting {
                            id: "out4".into(),
                            gain_db: 1.5,
                            pan: None,
                            on: None,
                        },
                    ],
                },
            }),
            json!({ "id": 1, "request": { "type": "setOutputs", "slot": 2, "outputs": { "rule": 1, "sets": [
                { "id": "out3", "gainDb": -3.0, "pan": -0.5, "on": false },
                { "id": "out4", "gainDb": 1.5, "pan": null, "on": null } ] } } })
        );
        assert_eq!(
            to(Request::Capture {
                slot: 2,
                frames: 48_000
            }),
            json!({ "id": 1, "request": { "type": "capture", "slot": 2, "frames": 48000 } })
        );
        assert_eq!(
            to(Request::Captured { slot: 2 }),
            json!({ "id": 1, "request": { "type": "captured", "slot": 2 } })
        );
        assert_eq!(
            to(Request::SetParam {
                slot: 2,
                id: 9,
                value: 0.5
            }),
            json!({ "id": 1, "request": { "type": "setParam", "slot": 2, "id": 9, "value": 0.5 } })
        );
        assert_eq!(
            to(Request::LetToFront { pid: 4242 }),
            json!({ "id": 1, "request": { "type": "letToFront", "pid": 4242 } })
        );
        assert_eq!(
            to(Request::Quit),
            json!({ "id": 1, "request": { "type": "quit" } })
        );

        let from = |message: FromHost| serde_json::to_value(message).unwrap();
        assert_eq!(
            from(FromHost::Reply {
                id: 4,
                reply: Reply::Loaded {
                    plugin: LoadedPlugin {
                        latency: 64,
                        audio_inputs: 0,
                        audio_outputs: 2,
                        editor: EditorKind::X11,
                        live: false,
                        outputs: vec![OutputSet {
                            id: "main".into(),
                            name: "Main".into(),
                            channels: 2,
                            on: true,
                            pan: 0.0,
                        }],
                        key_names: Some(vec![KeyName {
                            key: 36,
                            name: "Kick".into(),
                        }]),
                    }
                }
            }),
            json!({ "kind": "reply", "id": 4, "reply": { "type": "loaded", "plugin": { "latency": 64, "audioInputs": 0, "audioOutputs": 2, "editor": "x11", "live": false,
                "outputs": [{ "id": "main", "name": "Main", "channels": 2, "on": true, "pan": 0.0 }],
                "keyNames": [{ "key": 36, "name": "Kick" }] } } })
        );
        // From a host that tells no output sets and no names.
        let plugin: LoadedPlugin = serde_json::from_value(
            json!({ "latency": 0, "audioInputs": 2, "audioOutputs": 2, "editor": "none", "live": false }),
        )
        .unwrap();
        assert!(plugin.outputs.is_empty());
        assert_eq!(plugin.key_names, None);
        assert_eq!(
            from(FromHost::Notice {
                notice: Notice::KeyNames {
                    slot: 2,
                    names: Some(Vec::new()),
                }
            }),
            json!({ "kind": "notice", "notice": { "type": "keyNames", "slot": 2, "names": [] } })
        );
        assert_eq!(
            from(FromHost::Notice {
                notice: Notice::FilesDraggedOut {
                    slot: 3,
                    paths: vec!["/home/me/.wine/drive_c/users/me/Temp/VOGUE 125 bpm.mid".into()],
                }
            }),
            json!({ "kind": "notice", "notice": { "type": "filesDraggedOut", "slot": 3,
                "paths": ["/home/me/.wine/drive_c/users/me/Temp/VOGUE 125 bpm.mid"] } })
        );
        assert_eq!(
            from(FromHost::Reply {
                id: 7,
                reply: Reply::Captured {
                    sets: vec![CapturedSet {
                        id: "out3".into(),
                        frames: 256
                    }]
                }
            }),
            json!({ "kind": "reply", "id": 7, "reply": { "type": "captured", "sets": [{ "id": "out3", "frames": 256 }] } })
        );
        assert_eq!(
            from(FromHost::Reply {
                id: 5,
                reply: Reply::Ok
            }),
            json!({ "kind": "reply", "id": 5, "reply": { "type": "ok" } })
        );
        assert_eq!(
            from(FromHost::Notice {
                notice: Notice::ParamChanged {
                    slot: 1,
                    id: 2,
                    value: 0.25,
                    text: Some("25 %".into()),
                    t_us: 7,
                }
            }),
            json!({ "kind": "notice", "notice": { "type": "paramChanged", "slot": 1, "id": 2, "value": 0.25, "text": "25 %", "tUs": 7 } })
        );
        assert_eq!(
            from(FromHost::Notice {
                notice: Notice::EditorLeft {
                    slot: 1,
                    touches: 2
                }
            }),
            json!({ "kind": "notice", "notice": { "type": "editorLeft", "slot": 1, "touches": 2 } })
        );
        let param = ParamInfo {
            id: 3,
            name: "Attack".into(),
            group: Some("Envelope".into()),
            default: 0.1,
            shape: ParamShape::Stepped { steps: 5 },
            labels: vec!["a".into(), "b".into()],
            automatable: true,
            midi_cc: false,
            value: None,
            text: None,
        };
        assert_eq!(
            from(FromHost::Reply {
                id: 6,
                reply: Reply::Params {
                    params: vec![param]
                }
            }),
            json!({ "kind": "reply", "id": 6, "reply": { "type": "params", "params": [
                { "id": 3, "name": "Attack", "group": "Envelope", "default": 0.1, "shape": { "kind": "stepped", "steps": 5 }, "labels": ["a", "b"], "automatable": true, "midiCc": false, "value": null, "text": null } ] } })
        );
        assert_eq!(
            serde_json::to_value(ScanOutput::Broken {
                message: "no factory".into()
            })
            .unwrap(),
            json!({ "result": "broken", "message": "no factory" })
        );
        assert_eq!(
            serde_json::to_value(ScanOutput::Probing {
                id: "urn:x".into(),
                name: None
            })
            .unwrap(),
            json!({ "result": "probing", "id": "urn:x", "name": null })
        );
        assert_eq!(
            serde_json::to_value(ScanOutput::PluginBroken {
                id: "urn:x".into(),
                message: "no ports".into()
            })
            .unwrap(),
            json!({ "result": "pluginBroken", "id": "urn:x", "message": "no ports" })
        );
        assert_eq!(
            serde_json::to_value(ScanOutput::Done).unwrap(),
            json!({ "result": "done" })
        );
        assert_eq!(
            serde_json::to_value(ScanOutput::Hello { version: 12 }).unwrap(),
            json!({ "result": "hello", "version": 12 })
        );
    }

    #[test]
    fn every_message_reads_back() {
        let requests = [
            Request::Hello {
                version: WIRE_VERSION,
            },
            Request::Load {
                slot: 1,
                key: "lv2:urn:x".parse().unwrap(),
                bundle: "/usr/lib/lv2/x.lv2".into(),
                sample_rate: 44_100,
                max_frames: 512,
                outputs: OutputSettings {
                    rule: 1,
                    sets: vec![OutputSetting {
                        id: "out3".into(),
                        gain_db: 0.0,
                        pan: None,
                        on: Some(true),
                    }],
                },
                role: PluginRole::Instrument,
            },
            Request::Unload { slot: 1 },
            Request::GetState { slot: 1 },
            Request::SetState { slot: 1 },
            Request::Presets {
                slot: 1,
                bundles: vec!["/usr/lib/lv2/x.lv2presets".into()],
            },
            Request::PresetState {
                slot: 1,
                uri: "urn:x#preset1".into(),
                bundles: Vec::new(),
            },
            Request::SavePreset {
                slot: 1,
                dir: "/home/me/.lv2/X_Soft.preset.lv2".into(),
                file: "Soft.ttl".into(),
                label: "Soft".into(),
            },
            Request::Params { slot: 1 },
            Request::GetParam { slot: 1, id: 2 },
            Request::Texts {
                slot: 1,
                id: 2,
                values: vec![0.0, 1.0],
            },
            Request::ReadText {
                slot: 1,
                id: 2,
                text: "440 Hz".into(),
            },
            Request::OpenEditor {
                slot: 1,
                title: "Surge XT".into(),
            },
            Request::LetToFront { pid: 4242 },
            Request::CloseEditor { slot: 1 },
            Request::Watch { slot: 1, on: true },
            Request::SetOutputs {
                slot: 1,
                outputs: OutputSettings {
                    rule: 2,
                    sets: vec![OutputSetting {
                        id: "out3".into(),
                        gain_db: -60.0,
                        pan: Some(1.0),
                        on: None,
                    }],
                },
            },
            Request::Capture {
                slot: 1,
                frames: 1 << 20,
            },
            Request::Captured { slot: 1 },
            Request::Quit,
        ];
        for request in requests {
            let text = serde_json::to_string(&ToHost {
                id: 9,
                request: request.clone(),
            })
            .unwrap();
            assert_eq!(
                serde_json::from_str::<ToHost>(&text).unwrap().request,
                request
            );
        }
        let notices = [
            Notice::EditorOpened {
                slot: 1,
                width: 904,
                height: 569,
                larger_than_screen: false,
            },
            Notice::EditorFailed {
                slot: 1,
                message: "x".into(),
            },
            Notice::EditorResized {
                slot: 1,
                width: 1808,
                height: 1138,
                larger_than_screen: true,
            },
            Notice::EditorClosed { slot: 1 },
            Notice::EditorEntered { slot: 1 },
            Notice::EditorLeft {
                slot: 1,
                touches: 0,
            },
            Notice::ParamBegin {
                slot: 1,
                id: 2,
                t_us: 1,
            },
            Notice::ParamChanged {
                slot: 1,
                id: 2,
                value: 1.0,
                text: None,
                t_us: 2,
            },
            Notice::ParamEnd {
                slot: 1,
                id: 2,
                t_us: 3,
            },
            Notice::ParamAutomated {
                slot: 1,
                id: 2,
                value: 0.25,
                text: Some("-12.0 dB".into()),
            },
            Notice::LatencyChanged {
                slot: 1,
                frames: 128,
            },
            Notice::ParamsChanged { slot: 1 },
            Notice::KeyNames {
                slot: 1,
                names: Some(vec![KeyName {
                    key: 36,
                    name: "Kick Drum".into(),
                }]),
            },
            Notice::KeyNames {
                slot: 1,
                names: None,
            },
            Notice::FilesDraggedOut {
                slot: 1,
                paths: vec!["/tmp/a.mid".into(), "/tmp/ü b.midi".into()],
            },
            Notice::FilesDraggedOut {
                slot: 1,
                paths: Vec::new(),
            },
        ];
        for notice in notices {
            let message = FromHost::Notice { notice };
            let text = serde_json::to_string(&message).unwrap();
            assert_eq!(serde_json::from_str::<FromHost>(&text).unwrap(), message);
        }
        let replies = [
            Reply::Hello {
                version: WIRE_VERSION,
                offline: true,
            },
            Reply::Error {
                message: "x".into(),
            },
            Reply::State,
            Reply::Presets {
                presets: vec![PresetInfo {
                    uri: "urn:x#preset1".into(),
                    label: "Zero".into(),
                    bank: Some("Basics".into()),
                    file: Some("/usr/lib/lv2/x.lv2/presets.ttl".into()),
                }],
            },
            Reply::Param {
                now: ParamNow {
                    id: 2,
                    value: Some(0.5),
                    text: Some("-6.0 dB".into()),
                },
            },
            Reply::Texts {
                texts: vec![Some("0 %".into()), None],
            },
            Reply::Read {
                read: Some(TextValue {
                    value: 1.0,
                    clamped: true,
                    text: Some("100 %".into()),
                    low: Some("0 %".into()),
                    high: Some("100 %".into()),
                }),
            },
            Reply::Read { read: None },
            Reply::Editor {
                open: EditorOpen::Opening,
            },
            Reply::Captured {
                sets: vec![
                    CapturedSet {
                        id: "out1".into(),
                        frames: 4096,
                    },
                    CapturedSet {
                        id: "out3".into(),
                        frames: 4096,
                    },
                ],
            },
        ];
        for reply in replies {
            let message = FromHost::Reply { id: 2, reply };
            let text = serde_json::to_string(&message).unwrap();
            assert_eq!(serde_json::from_str::<FromHost>(&text).unwrap(), message);
        }
    }
}
