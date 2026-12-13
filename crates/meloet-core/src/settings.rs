//! What is kept between runs: `settings.json` in the config directory.

use std::path::{Path, PathBuf};

use meloet_model::BuiltinInstrument;
use meloet_model::effects::EffectKind as ModelEffect;
use meloet_protocol::{
    CLICK_VOLUME_MAX_DB, CLICK_VOLUME_MIN_DB, ClickSound, ClickWhen, DEFAULT_FIXED_VELOCITY,
    EffectKind, EffectRef, Language, RecordFormat, STARTUP_WAIT_MAX_S, SoundRef, Theme,
};
use serde::{Deserialize, Serialize};

const FILE_NAME: &str = "settings.json";
pub(crate) const VERSION: u32 = 1;
pub const SCALES: [u16; 2] = [100, 125];
pub const DEFAULT_SCALE: u16 = 100;

#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    /// The id of the chosen output.
    pub output: Option<String>,
    /// Its name as last seen, for the status line when the output is not in the list at all.
    pub output_name: Option<String>,
    pub scale: u16,
    /// 「表示 ▸ テーマ ▸」 (`WorkspaceCommand::SetTheme`).
    pub theme: Theme,
    /// 「表示 ▸ 鳴っている音を光らせる」 (`WorkspaceCommand::SetNoteGlow`).
    pub note_glow: bool,
    /// 「作者」 of 「曲の情報」 of the export.
    pub export_artist: String,
    /// 「表示 ▸ 音の動きを見せる」 (`WorkspaceCommand::SetSpectrum`).
    pub spectrum: bool,
    /// 「表示 ▸ 歌詞の帯」 and 「表示 ▸ 再生中に歌詞を大きく出す」.
    pub lyrics: LyricsSettings,
    /// 「ことば / Language」 (`WorkspaceCommand::SetLanguage`). `None`: not chosen yet, the
    /// PC's language decides.
    pub language: Option<Language>,
    pub metronome: bool,
    /// 「メトロノーム ▾」 (`TransportCommand::SetClick`).
    pub click: ClickSettings,
    /// 0, 1 or 2.
    pub count_in_bars: u8,
    /// "ベロシティ固定": every key played sounds and is recorded at `fixed_velocity`.
    pub velocity_fixed: bool,
    /// 1..=127, kept while off.
    pub fixed_velocity: u8,
    /// 「重ねる」 of the transport band (`TransportCommand::SetOverdub`).
    pub overdub: bool,
    /// 「AI とつなぐ」 of the advanced settings (`AiCommand::SetAiLink`).
    pub ai_link: bool,
    /// 「新しい版をたしかめる」 (`WorkspaceCommand::SetCheckUpdates`).
    pub check_updates: bool,
    /// The starred instruments of the shelf.
    pub favorites: Vec<BuiltinInstrument>,
    /// The places the person added to look for plugins in, in the order they were added.
    pub plugin_places: Vec<PathBuf>,
    pub shelf: ShelfSettings,
    pub sound: SoundSettings,
    /// 「取りにいく」 was answered for the sound pack and its fetch is not over: the next start
    /// goes on with it. 「あとで」 and 「やめる」 take it back, so the next start asks again.
    pub pack_fetch: bool,
    /// 「チューナー」 of the input meter (`WorkspaceCommand::SetTuner`).
    pub tuner: bool,
    /// The sizes chosen by dragging borders (user; `WorkspaceCommand::SetBandSizes`).
    pub panes: crate::layout::PaneSizes,
    /// 「表示 ▸ コードの帯」 (`WorkspaceCommand::SetChordsLane`).
    pub chords_lane: bool,
    /// The keys set in 「キーの一覧」 (`WorkspaceCommand::SetShortcut`).
    pub shortcuts: crate::shortcuts::Shortcuts,
    /// The materials of the shelf.
    pub materials: MaterialSettings,
    /// 「スペクトル」 of the drawn EQ (`WorkspaceCommand::SetEqSpectrum`).
    pub eq_spectrum: bool,
    /// Where the MIDI clock goes (`KeysCommand::SetMidiClock`).
    pub midi_clock: Option<MidiClockSetting>,
    /// The threads that render the tracks (only in the file, not on the screen).
    pub render_threads: crate::render_threads::RenderThreads,
    /// The programs meloet starts when it starts, in the order they were added
    /// (docs/architecture.md 20-18).
    pub startup_commands: Vec<StartupCommand>,
}

/// A startup command as the settings keep it (`meloet_protocol::StartupCommandView` without
/// its id and state).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StartupCommand {
    /// Not empty, without white space at its ends.
    pub line: String,
    /// A Windows command line, run under Wine.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub wine: bool,
    /// 0..=`STARTUP_WAIT_MAX_S`.
    #[serde(default)]
    pub wait_s: u32,
}

impl StartupCommand {
    /// `None` for a line that is empty once the white space at its ends is taken away;
    /// a wait longer than `STARTUP_WAIT_MAX_S` is that.
    pub fn new(line: &str, wine: bool, wait_s: u32) -> Option<StartupCommand> {
        let line = line.trim();
        (!line.is_empty()).then(|| StartupCommand {
            line: line.to_owned(),
            wine,
            wait_s: wait_s.min(STARTUP_WAIT_MAX_S),
        })
    }
}

/// The port of the PC's MIDI the clock goes to, by its id, and its name when it was chosen
/// (shown while it is not plugged in).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MidiClockSetting {
    pub port: String,
    pub name: String,
}

/// The folders of the shelf's materials, in the order they were added, and the starred
/// files, each by its place on this PC. Both go into the settings file, as
/// the places to look for plugins in do.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MaterialSettings {
    pub folders: Vec<PathBuf>,
    pub stars: Vec<PathBuf>,
}

/// The metronome's settings. They belong to the PC, not to a song.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClickSettings {
    /// `CLICK_VOLUME_MIN_DB..=CLICK_VOLUME_MAX_DB`; 0 is the click as it always was.
    pub volume_db: f32,
    pub sound: ClickSound,
    pub when: ClickWhen,
}

impl Default for ClickSettings {
    fn default() -> Self {
        ClickSettings {
            volume_db: 0.0,
            sound: ClickSound::default(),
            when: ClickWhen::default(),
        }
    }
}

/// The advanced sound settings (spec 3, 33-A). They belong to the PC, not to a song.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SoundSettings {
    /// The input the vocal tracks record from.
    pub input: InputChoice,
    /// The frames and the rate meloet asks for; what runs is the PC's to decide.
    pub buffer: u32,
    pub sample_rate: u32,
    pub record_format: RecordFormat,
    /// 「手で決める…」: the round trip typed, in microseconds.
    pub manual_latency_us: Option<u32>,
    /// 「測った数」, one for each output, input and sample rate measured.
    pub measured: Vec<MeasuredLatency>,
}

/// Which input the vocal tracks record from (spec 3: inputs are handled as outputs).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum InputChoice {
    /// The person has chosen none: the one the PC uses (the first that is plugged in).
    #[default]
    Pc,
    /// 「使わない」: no input, even when one is plugged in.
    Off,
    /// The id of the input chosen.
    Chosen(String),
}

impl InputChoice {
    /// What `WorkspaceCommand::SettingsSelectInput` says: `None` is 「使わない」.
    pub fn from_command(input: Option<String>) -> InputChoice {
        input.map_or(InputChoice::Off, InputChoice::Chosen)
    }

    pub fn chosen(&self) -> Option<&str> {
        match self {
            InputChoice::Chosen(id) => Some(id),
            InputChoice::Pc | InputChoice::Off => None,
        }
    }
}

/// What 「遅れを測る」 found: `x_us` is what the round trip takes more than the PC says
/// (docs/architecture.md 22-5, `X`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MeasuredLatency {
    /// The ids of the output and the input, as the settings name them.
    pub output: String,
    pub input: String,
    pub sample_rate: u32,
    pub x_us: i32,
    /// When it was measured, Unix ms.
    pub at_ms: u64,
}

pub const BUFFER_CHOICES: [u32; 5] = [64, 128, 256, 512, 1024];
pub const SAMPLE_RATE_CHOICES: [u32; 4] = [44_100, 48_000, 88_200, 96_000];
pub const DEFAULT_BUFFER: u32 = 256;
pub const DEFAULT_SAMPLE_RATE: u32 = 48_000;
/// 「手で決める…」 takes 0 to 500 ms.
pub const MANUAL_LATENCY_MAX_US: u32 = 500_000;

impl Default for SoundSettings {
    fn default() -> Self {
        SoundSettings {
            input: InputChoice::Pc,
            buffer: DEFAULT_BUFFER,
            sample_rate: DEFAULT_SAMPLE_RATE,
            record_format: RecordFormat::default(),
            manual_latency_us: None,
            measured: Vec::new(),
        }
    }
}

impl SoundSettings {
    pub fn measured_for(&self, output: &str, input: &str, sample_rate: u32) -> Option<i32> {
        (self.measured.iter())
            .find(|m| m.output == output && m.input == input && m.sample_rate == sample_rate)
            .map(|m| m.x_us)
    }

    /// Keeps `new` in place of what was measured for the same three before.
    pub fn keep_measured(&mut self, new: MeasuredLatency) {
        self.measured.retain(|m| {
            (m.output.as_str(), m.input.as_str(), m.sample_rate)
                != (new.output.as_str(), new.input.as_str(), new.sample_rate)
        });
        self.measured.push(new);
    }
}

/// What the shelf keeps of 「あとから入れたもの」 and of its effects.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShelfSettings {
    /// The starred SF2 presets, then the starred plugin instruments (each by a key of its
    /// row). The starred sounds of meloet are `Settings::favorites`.
    pub favorite_sounds: Vec<SoundRef>,
    /// The starred effects of meloet, then the starred plugin effects.
    pub favorite_effects: Vec<EffectRef>,
    /// The format the person chose for a plugin's row, as the exact key of that format.
    pub plugin_formats: Vec<String>,
}

/// Spec 3 (86-4): 「はじめはリバーブとディレイに印」.
pub const DEFAULT_FAVORITE_EFFECTS: [EffectKind; 2] = [EffectKind::Reverb, EffectKind::Delay];

impl Default for ShelfSettings {
    fn default() -> Self {
        ShelfSettings {
            favorite_sounds: Vec::new(),
            favorite_effects: (DEFAULT_FAVORITE_EFFECTS.into_iter())
                .map(|effect| EffectRef::Builtin { effect })
                .collect(),
            plugin_formats: Vec::new(),
        }
    }
}

pub const COUNT_IN_BARS: [u8; 3] = [0, 1, 2];
pub const DEFAULT_COUNT_IN_BARS: u8 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LyricsSettings {
    /// 「表示 ▸ 歌詞の帯」 (`WorkspaceCommand::SetLyricsLane`): the lane even in a song with no lines.
    pub lane: bool,
    /// 「表示 ▸ 再生中に歌詞を大きく出す」 (`WorkspaceCommand::SetLyricsBig`).
    pub big: bool,
}

impl Default for LyricsSettings {
    fn default() -> Self {
        LyricsSettings {
            lane: false,
            big: true,
        }
    }
}
/// Spec 3: 「お気に入りの印は、はじめはグランドピアノとスタジオキットについている」.
pub const DEFAULT_FAVORITES: [BuiltinInstrument; 2] =
    [BuiltinInstrument::GrandPiano, BuiltinInstrument::StudioKit];

impl Default for Settings {
    fn default() -> Self {
        Settings {
            output: None,
            output_name: None,
            scale: DEFAULT_SCALE,
            theme: Theme::default(),
            note_glow: true,
            export_artist: String::new(),
            spectrum: true,
            lyrics: LyricsSettings::default(),
            language: None,
            metronome: false,
            click: ClickSettings::default(),
            count_in_bars: DEFAULT_COUNT_IN_BARS,
            velocity_fixed: false,
            fixed_velocity: DEFAULT_FIXED_VELOCITY,
            overdub: false,
            ai_link: false,
            check_updates: true,
            favorites: DEFAULT_FAVORITES.to_vec(),
            plugin_places: Vec::new(),
            shelf: ShelfSettings::default(),
            sound: SoundSettings::default(),
            pack_fetch: false,
            tuner: false,
            panes: crate::layout::PaneSizes::default(),
            chords_lane: false,
            shortcuts: crate::shortcuts::Shortcuts::default(),
            materials: MaterialSettings::default(),
            eq_spectrum: true,
            midi_clock: None,
            render_threads: Default::default(),
            startup_commands: Vec::new(),
        }
    }
}

#[derive(Serialize, Deserialize)]
struct OnDisk {
    version: u32,
    output: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    output_name: Option<String>,
    /// Missing: 0, which reads as the default.
    #[serde(default)]
    scale: u16,
    /// The JSON name of the protocol (`"pinkDark"`). A name this meloet does not know (one a
    /// newer meloet wrote) gives the default, and the rest of the file is still read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    theme: Option<String>,
    #[serde(default = "yes")]
    note_glow: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    export_artist: String,
    #[serde(default = "yes")]
    spectrum: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    lyrics_lane: bool,
    #[serde(default = "yes")]
    lyrics_big: bool,
    /// `"ja"` or `"en"`; missing, or a name this meloet does not know: not chosen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    language: Option<String>,
    #[serde(default)]
    metronome: bool,
    /// dB. Missing: 0; out of range: put at the nearer end.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    click_volume_db: Option<f32>,
    /// The JSON names of the protocol (`"cowbell"`, `"recordingOnly"`). A name this meloet
    /// does not know gives the default, as for `theme`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    click_sound: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    click_when: Option<String>,
    #[serde(default = "default_count_in_bars")]
    count_in_bars: u8,
    #[serde(default)]
    velocity_fixed: bool,
    #[serde(default = "default_fixed_velocity")]
    fixed_velocity: u8,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    overdub: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    ai_link: bool,
    #[serde(default = "yes")]
    check_updates: bool,
    /// The names the song file uses. Missing (a file from before the shelf): the defaults.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    favorites: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    plugin_places: Vec<PathBuf>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    favorite_sf2: Vec<DiskSf2>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    favorite_plugins: Vec<String>,
    /// The names the song file uses. Missing (a file from before the star): the defaults.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    favorite_effects: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    favorite_plugin_effects: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    plugin_formats: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    input: Option<String>,
    /// 「使わない」 was chosen for the input. Missing (a file from before it was kept): an
    /// `input` chosen, else the one the PC uses.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    input_off: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    buffer: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    sample_rate: Option<u32>,
    /// 16, 24 or 32.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    record_bits: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    manual_latency_us: Option<u32>,
    /// What was kept as `measured_latency` was measured with a source's frames taken to be
    /// a block earlier than they were (docs/architecture.md 22-26): it is let go of.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    measured_latency_2: Vec<MeasuredLatency>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pack_fetch: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    tuner: bool,
    #[serde(default, skip_serializing_if = "crate::layout::PaneSizes::is_empty")]
    pane_sizes: crate::layout::PaneSizes,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    chords_lane: bool,
    #[serde(default, skip_serializing_if = "serde_json::Map::is_empty")]
    shortcuts: serde_json::Map<String, serde_json::Value>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    material_folders: Vec<PathBuf>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    material_stars: Vec<PathBuf>,
    /// Missing: on. Written only when off.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    eq_spectrum: bool,
    /// The starred SFZ files, by their file names.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    favorite_sfz: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    midi_clock_port: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    midi_clock_name: Option<String>,
    /// `"off"` or a number of threads; missing, or something else: auto.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    render_threads: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    startup_commands: Vec<StartupCommand>,
}

fn is_true(on: &bool) -> bool {
    *on
}

/// Each place once, only those written out from the root.
fn places_once(places: Vec<PathBuf>) -> Vec<PathBuf> {
    once(places.into_iter().filter(|p| p.is_absolute()))
}

fn sound_from_disk(disk: &mut OnDisk) -> SoundSettings {
    let default = SoundSettings::default();
    SoundSettings {
        input: match disk.input.take() {
            _ if disk.input_off => InputChoice::Off,
            id => id.map_or(InputChoice::Pc, InputChoice::Chosen),
        },
        buffer: (disk.buffer.filter(|b| BUFFER_CHOICES.contains(b))).unwrap_or(default.buffer),
        sample_rate: (disk.sample_rate.filter(|r| SAMPLE_RATE_CHOICES.contains(r)))
            .unwrap_or(default.sample_rate),
        record_format: (RecordFormat::ALL.into_iter())
            .find(|f| Some(f.bits()) == disk.record_bits)
            .unwrap_or_default(),
        manual_latency_us: disk
            .manual_latency_us
            .map(|us| us.min(MANUAL_LATENCY_MAX_US)),
        measured: std::mem::take(&mut disk.measured_latency_2),
    }
}

#[derive(Serialize, Deserialize)]
struct DiskSf2 {
    file: String,
    bank: u16,
    program: u8,
}

fn once<T: PartialEq>(items: impl IntoIterator<Item = T>) -> Vec<T> {
    let mut kept = Vec::new();
    for item in items {
        if !kept.contains(&item) {
            kept.push(item);
        }
    }
    kept
}

fn shelf_from_disk(disk: &mut OnDisk) -> ShelfSettings {
    let sf2 = std::mem::take(&mut disk.favorite_sf2).into_iter();
    let sf2 = sf2.map(|s| SoundRef::Sf2 {
        file: s.file,
        bank: s.bank,
        program: s.program,
    });
    let plugins = std::mem::take(&mut disk.favorite_plugins).into_iter();
    let sfz = std::mem::take(&mut disk.favorite_sfz).into_iter();
    let effects = match disk.favorite_effects.take() {
        // Names this meloet does not know are left out.
        Some(names) => (names.iter())
            .filter_map(|n| ModelEffect::from_name(n))
            .map(crate::convert::effect_kind)
            .collect(),
        None => DEFAULT_FAVORITE_EFFECTS.to_vec(),
    };
    let plugin_effects = std::mem::take(&mut disk.favorite_plugin_effects).into_iter();
    ShelfSettings {
        favorite_sounds: once(
            (sf2.chain(plugins.map(|key| SoundRef::Plugin { key })))
                .chain(sfz.map(|file| SoundRef::Sfz { file })),
        ),
        favorite_effects: once(
            (effects
                .into_iter()
                .map(|effect| EffectRef::Builtin { effect }))
            .chain(plugin_effects.map(|key| EffectRef::Plugin { key })),
        ),
        plugin_formats: once(std::mem::take(&mut disk.plugin_formats)),
    }
}

fn default_fixed_velocity() -> u8 {
    DEFAULT_FIXED_VELOCITY
}

fn default_count_in_bars() -> u8 {
    DEFAULT_COUNT_IN_BARS
}

fn yes() -> bool {
    true
}

fn click_from_disk(disk: &OnDisk) -> ClickSettings {
    let default = ClickSettings::default();
    ClickSettings {
        volume_db: (disk.click_volume_db.filter(|db| db.is_finite()))
            .map_or(default.volume_db, |db| {
                db.clamp(CLICK_VOLUME_MIN_DB, CLICK_VOLUME_MAX_DB)
            }),
        sound: (disk.click_sound.as_deref())
            .and_then(ClickSound::from_name)
            .unwrap_or(default.sound),
        when: (disk.click_when.as_deref())
            .and_then(ClickWhen::from_name)
            .unwrap_or(default.when),
    }
}

/// A file from meloet 0.3.x may hold 150 %: it is read as the largest scale.
fn scale_from_disk(scale: u16) -> u16 {
    match scale {
        _ if SCALES.contains(&scale) => scale,
        150 => SCALES[SCALES.len() - 1],
        _ => DEFAULT_SCALE,
    }
}

/// `$MELOET_CONFIG_DIR`, else meloet's config folder ([`meloet_os::dirs::config_dir`]).
pub fn config_dir() -> Option<PathBuf> {
    #[cfg(feature = "dev-hooks")]
    if let Some(dir) = std::env::var_os("MELOET_CONFIG_DIR").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(dir));
    }
    meloet_os::dirs::config_dir()
}

/// The fields of the file. One that does not read (another type) is left out, so that it
/// takes its default and the others are kept.
fn read_fields(text: &str) -> Result<OnDisk, serde_json::Error> {
    read_map(serde_json::from_str(text)?)
}

fn read_map(
    fields: serde_json::Map<String, serde_json::Value>,
) -> Result<OnDisk, serde_json::Error> {
    let version = fields.get("version").cloned().unwrap_or_default();
    let reads = |key: &str, value: &serde_json::Value| {
        let alone = serde_json::json!({ "version": version, key: value });
        serde_json::from_value::<OnDisk>(alone).is_ok()
    };
    let fields = (fields.iter())
        .filter(|(key, value)| reads(key, value))
        .map(|(key, value)| (key.clone(), value.clone()))
        .collect();
    serde_json::from_value(serde_json::Value::Object(fields))
}

/// A missing, unreadable or broken file, or one of another version, gives the defaults. A file
/// there that does not read is copied beside it first ([`meloet_os::fs::read_or_keep`]).
pub fn load(dir: &Path) -> Settings {
    meloet_os::fs::read_or_keep(&dir.join(FILE_NAME), |text| {
        (read_fields(text).ok())
            .filter(|disk| disk.version == VERSION)
            .map(from_disk)
    })
    .unwrap_or_default()
}

/// The fields as the file has them, `version` among them. `None` for another version.
pub(crate) fn from_map(fields: serde_json::Map<String, serde_json::Value>) -> Option<Settings> {
    read_map(fields)
        .ok()
        .filter(|disk| disk.version == VERSION)
        .map(from_disk)
}

fn from_disk(mut disk: OnDisk) -> Settings {
    Settings {
        click: click_from_disk(&disk),
        shelf: shelf_from_disk(&mut disk),
        sound: sound_from_disk(&mut disk),
        output_name: disk.output_name.filter(|_| disk.output.is_some()),
        output: disk.output,
        scale: scale_from_disk(disk.scale),
        theme: (disk.theme.as_deref())
            .and_then(Theme::from_name)
            .unwrap_or_default(),
        note_glow: disk.note_glow,
        export_artist: disk.export_artist,
        spectrum: disk.spectrum,
        lyrics: LyricsSettings {
            lane: disk.lyrics_lane,
            big: disk.lyrics_big,
        },
        language: disk.language.as_deref().and_then(Language::from_name),
        metronome: disk.metronome,
        count_in_bars: if COUNT_IN_BARS.contains(&disk.count_in_bars) {
            disk.count_in_bars
        } else {
            DEFAULT_COUNT_IN_BARS
        },
        velocity_fixed: disk.velocity_fixed,
        overdub: disk.overdub,
        ai_link: disk.ai_link,
        check_updates: disk.check_updates,
        pack_fetch: disk.pack_fetch,
        tuner: disk.tuner,
        panes: disk.pane_sizes.usable(),
        chords_lane: disk.chords_lane,
        shortcuts: crate::shortcuts::Shortcuts::from_disk(std::mem::take(&mut disk.shortcuts)),
        materials: MaterialSettings {
            folders: places_once(std::mem::take(&mut disk.material_folders)),
            stars: places_once(std::mem::take(&mut disk.material_stars)),
        },
        eq_spectrum: disk.eq_spectrum,
        render_threads: (disk.render_threads.as_ref())
            .map(crate::render_threads::RenderThreads::from_disk)
            .unwrap_or_default(),
        midi_clock: (disk.midi_clock_port)
            .filter(|port| !port.is_empty())
            .map(|port| MidiClockSetting {
                name: disk.midi_clock_name.unwrap_or_else(|| port.clone()),
                port,
            }),
        fixed_velocity: if (1..=127).contains(&disk.fixed_velocity) {
            disk.fixed_velocity
        } else {
            DEFAULT_FIXED_VELOCITY
        },
        favorites: match disk.favorites {
            // Names this meloet does not know are left out; each instrument once.
            Some(names) => {
                let mut favorites = Vec::new();
                for b in names.iter().filter_map(|n| BuiltinInstrument::from_name(n)) {
                    if !favorites.contains(&b) {
                        favorites.push(b);
                    }
                }
                favorites
            }
            None => DEFAULT_FAVORITES.to_vec(),
        },
        plugin_places: {
            let mut places: Vec<PathBuf> = Vec::new();
            for place in disk.plugin_places {
                if place.is_absolute() && !places.contains(&place) {
                    places.push(place);
                }
            }
            places
        },
        startup_commands: (disk.startup_commands.iter())
            .filter_map(|c| StartupCommand::new(&c.line, c.wine, c.wait_s))
            .collect(),
    }
}

/// Writes a temporary file next to the real one, renames it over it and syncs the folder.
pub fn save(dir: &Path, settings: &Settings) -> std::io::Result<()> {
    let mut text =
        serde_json::to_string_pretty(&to_disk(settings)).map_err(std::io::Error::other)?;
    text.push('\n');
    std::fs::create_dir_all(dir)?;
    meloet_os::fs::write_back(&dir.join(FILE_NAME), text.as_bytes())
}

/// The fields as the file has them, `version` among them.
pub(crate) fn to_map(
    settings: &Settings,
) -> serde_json::Result<serde_json::Map<String, serde_json::Value>> {
    match serde_json::to_value(to_disk(settings))? {
        serde_json::Value::Object(fields) => Ok(fields),
        _ => Ok(serde_json::Map::new()),
    }
}

/// The paths JSON can hold (UTF-8): one that is not would fail the whole file.
fn json_paths(paths: &[PathBuf]) -> Vec<PathBuf> {
    paths
        .iter()
        .filter(|p| p.to_str().is_some())
        .cloned()
        .collect()
}

fn to_disk(settings: &Settings) -> OnDisk {
    let shelf = &settings.shelf;
    OnDisk {
        version: VERSION,
        output: settings.output.clone(),
        output_name: settings.output_name.clone(),
        scale: settings.scale,
        theme: Some(settings.theme.name().to_owned()),
        note_glow: settings.note_glow,
        export_artist: settings.export_artist.clone(),
        spectrum: settings.spectrum,
        lyrics_lane: settings.lyrics.lane,
        lyrics_big: settings.lyrics.big,
        language: settings.language.map(|l| l.name().to_owned()),
        metronome: settings.metronome,
        click_volume_db: Some(settings.click.volume_db),
        click_sound: Some(settings.click.sound.name().to_owned()),
        click_when: Some(settings.click.when.name().to_owned()),
        count_in_bars: settings.count_in_bars,
        velocity_fixed: settings.velocity_fixed,
        fixed_velocity: settings.fixed_velocity,
        overdub: settings.overdub,
        ai_link: settings.ai_link,
        check_updates: settings.check_updates,
        favorites: Some(
            settings
                .favorites
                .iter()
                .map(|b| b.name().to_owned())
                .collect(),
        ),
        plugin_places: json_paths(&settings.plugin_places),
        favorite_sf2: (shelf.favorite_sounds.iter())
            .filter_map(|s| match s {
                SoundRef::Sf2 {
                    file,
                    bank,
                    program,
                } => Some(DiskSf2 {
                    file: file.clone(),
                    bank: *bank,
                    program: *program,
                }),
                _ => None,
            })
            .collect(),
        favorite_plugins: (shelf.favorite_sounds.iter())
            .filter_map(|s| match s {
                SoundRef::Plugin { key } => Some(key.clone()),
                _ => None,
            })
            .collect(),
        favorite_effects: Some(
            (shelf.favorite_effects.iter())
                .filter_map(|e| match e {
                    EffectRef::Builtin { effect } => {
                        Some(crate::convert::model_effect(*effect).name().to_owned())
                    }
                    EffectRef::Plugin { .. } => None,
                })
                .collect(),
        ),
        favorite_plugin_effects: (shelf.favorite_effects.iter())
            .filter_map(|e| match e {
                EffectRef::Plugin { key } => Some(key.clone()),
                EffectRef::Builtin { .. } => None,
            })
            .collect(),
        plugin_formats: shelf.plugin_formats.clone(),
        input: settings.sound.input.chosen().map(str::to_owned),
        input_off: settings.sound.input == InputChoice::Off,
        buffer: Some(settings.sound.buffer),
        sample_rate: Some(settings.sound.sample_rate),
        record_bits: Some(settings.sound.record_format.bits()),
        manual_latency_us: settings.sound.manual_latency_us,
        measured_latency_2: settings.sound.measured.clone(),
        pack_fetch: settings.pack_fetch,
        tuner: settings.tuner,
        pane_sizes: settings.panes,
        chords_lane: settings.chords_lane,
        shortcuts: settings.shortcuts.to_disk(),
        material_folders: json_paths(&settings.materials.folders),
        material_stars: json_paths(&settings.materials.stars),
        eq_spectrum: settings.eq_spectrum,
        favorite_sfz: (shelf.favorite_sounds.iter())
            .filter_map(|s| match s {
                SoundRef::Sfz { file } => Some(file.clone()),
                _ => None,
            })
            .collect(),
        midi_clock_port: settings.midi_clock.as_ref().map(|c| c.port.clone()),
        midi_clock_name: settings.midi_clock.as_ref().map(|c| c.name.clone()),
        render_threads: settings.render_threads.to_disk(),
        startup_commands: settings.startup_commands.clone(),
    }
}

#[cfg(test)]
mod panes_tests;

#[cfg(test)]
pub(crate) use meloet_testkit::temp_dir;

/// The names in `dir` of files written whole ([`meloet_os::fs::NewFile`]) not put in place.
#[cfg(test)]
pub(crate) fn new_files_in(dir: &Path) -> Vec<String> {
    (std::fs::read_dir(dir).unwrap().flatten())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|name| meloet_os::fs::is_left_new_file(name).is_some())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use meloet_testkit::absolute;

    #[cfg(target_os = "linux")]
    #[test]
    fn a_path_json_cannot_hold_is_left_out_and_the_rest_is_saved() {
        use std::os::unix::ffi::OsStringExt;
        let dir = temp_dir("settings-bytes");
        let bytes = |b: &[u8]| PathBuf::from(std::ffi::OsString::from_vec(b.to_vec()));
        let mut s = Settings {
            metronome: true,
            ..Settings::default()
        };
        save(&dir, &s).unwrap();
        s.materials.stars = vec![
            bytes(b"/home/u/\x83T\x83E\x83\x93\x83h.wav"),
            "/home/u/kick.wav".into(),
        ];
        s.materials.folders = vec![bytes(b"/home/u/\x83T"), "/home/u/loops".into()];
        s.plugin_places = vec![bytes(b"/opt/\xff"), "/opt/plugins".into()];
        s.metronome = false;
        save(&dir, &s).unwrap();
        let read = load(&dir);
        assert!(!read.metronome);
        assert_eq!(read.materials.stars, [PathBuf::from("/home/u/kick.wav")]);
        assert_eq!(read.materials.folders, [PathBuf::from("/home/u/loops")]);
        assert_eq!(read.plugin_places, [PathBuf::from("/opt/plugins")]);
        assert!(to_map(&s).is_ok());
    }

    /// A Windows path may hold half of a UTF-16 pair, which no JSON string holds.
    #[cfg(windows)]
    #[test]
    fn a_path_of_half_a_pair_is_left_out_and_the_rest_is_saved() {
        use std::os::windows::ffi::OsStringExt;
        let dir = temp_dir("settings-wide");
        let half = |head: &str| {
            let mut wide: Vec<u16> = head.encode_utf16().collect();
            wide.extend([0xD83C, u16::from(b'x')]);
            PathBuf::from(std::ffi::OsString::from_wide(&wide))
        };
        let mut s = Settings::default();
        s.materials.stars = vec![half("C:\\曲\\"), absolute("/曲/kick.wav")];
        s.materials.folders = vec![half("C:\\"), absolute("/曲")];
        s.plugin_places = vec![half("D:\\"), absolute("/opt/plugins")];
        save(&dir, &s).unwrap();
        let read = load(&dir);
        assert_eq!(read.materials.stars, [absolute("/曲/kick.wav")]);
        assert_eq!(read.materials.folders, [absolute("/曲")]);
        assert_eq!(read.plugin_places, [absolute("/opt/plugins")]);
    }

    #[test]
    fn written_settings_read_back() {
        let dir = temp_dir("settings");
        let settings = Settings {
            output: Some("alsa_card.pci-0000_0c_00.6:analog-output-headphones".into()),
            output_name: Some("アナログヘッドフォン".into()),
            scale: 125,
            theme: Theme::MintLight,
            note_glow: false,
            export_artist: "わたし".into(),
            spectrum: false,
            lyrics: LyricsSettings {
                lane: true,
                big: false,
            },
            language: Some(Language::En),
            metronome: true,
            click: ClickSettings {
                volume_db: -12.5,
                sound: ClickSound::Cowbell,
                when: ClickWhen::RecordingOnly,
            },
            count_in_bars: 2,
            velocity_fixed: true,
            fixed_velocity: 64,
            overdub: true,
            ai_link: true,
            check_updates: false,
            favorites: vec![BuiltinInstrument::Sine, BuiltinInstrument::Organ],
            plugin_places: vec![absolute("/home/me/Plugins"), absolute("/opt/vst3")],
            shelf: ShelfSettings {
                favorite_sounds: vec![
                    SoundRef::Sf2 {
                        file: "FluidR3_GM.sf2".into(),
                        bank: 128,
                        program: 8,
                    },
                    SoundRef::Plugin {
                        key: "lv2:urn:x:synth".into(),
                    },
                ],
                favorite_effects: vec![
                    EffectRef::Builtin {
                        effect: EffectKind::Chorus,
                    },
                    EffectRef::Plugin {
                        key: "vst3:ABCDEF0123456789ABCDEF0123456789".into(),
                    },
                ],
                plugin_formats: vec!["lv2:urn:x:synth".into()],
            },
            sound: SoundSettings {
                input: InputChoice::Chosen("alsa_card.usb-mic:analog-input-mic".into()),
                buffer: 128,
                sample_rate: 44_100,
                record_format: RecordFormat::Bits32,
                manual_latency_us: Some(12_400),
                measured: vec![MeasuredLatency {
                    output: "card:analog-output-headphones".into(),
                    input: "alsa_card.usb-mic:analog-input-mic".into(),
                    sample_rate: 48_000,
                    x_us: 4_417,
                    at_ms: 1_794_750_060_000,
                }],
            },
            pack_fetch: true,
            tuner: true,
            panes: crate::layout::PaneSizes {
                piano_roll: Some(400.0),
                mixer: None,
                history: Some(300.5),
                right: Some(480.0),
            },
            chords_lane: true,
            shortcuts: {
                let mut keys = crate::shortcuts::Shortcuts::default();
                keys.set("menu.mixer", Some("Shift+M"));
                keys.set("menu.importMidi", Some("Mod+Shift+I"));
                keys
            },
            materials: MaterialSettings {
                folders: vec![absolute("/home/me/音の素材"), absolute("/media/loops")],
                stars: vec![absolute("/media/loops/kick 120bpm.wav")],
            },
            eq_spectrum: false,
            midi_clock: Some(MidiClockSetting {
                port: "TR-8S:TR-8S MIDI 1".into(),
                name: "TR-8S".into(),
            }),
            render_threads: crate::render_threads::RenderThreads::Count(3),
            startup_commands: vec![
                StartupCommand {
                    line: "license-helper --quiet".into(),
                    wine: false,
                    wait_s: 0,
                },
                StartupCommand {
                    line: r#""C:\Program Files\UJAM\UJAM\UJAM.exe" --disable-gpu"#.into(),
                    wine: true,
                    wait_s: 10,
                },
            ],
        };
        let mut again = settings.sound.clone();
        again.keep_measured(MeasuredLatency {
            x_us: -20,
            ..settings.sound.measured[0].clone()
        });
        assert_eq!(
            again.measured.len(),
            1,
            "one number for one output, input and rate"
        );
        let (output, input) = (
            "card:analog-output-headphones",
            "alsa_card.usb-mic:analog-input-mic",
        );
        assert_eq!(again.measured_for(output, input, 48_000), Some(-20));
        assert_eq!(again.measured_for(output, input, 44_100), None);
        save(&dir, &settings).unwrap();
        assert_eq!(load(&dir), settings);
        assert_eq!(new_files_in(&dir), Vec::<String>::new());

        let json: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(dir.join("settings.json")).unwrap())
                .unwrap();
        assert_eq!(json["version"], 1);
        assert_eq!(json["scale"], 125);
        assert_eq!(json["theme"], "mintLight");
        assert_eq!(json["metronome"], true);
        assert_eq!(json["count_in_bars"], 2);
        assert_eq!(json["velocity_fixed"], true);
        assert_eq!(json["fixed_velocity"], 64);
        assert_eq!(json["overdub"], true);
        assert_eq!(json["ai_link"], true);
        assert_eq!(json["click_volume_db"], -12.5);
        assert_eq!(json["click_sound"], "cowbell");
        assert_eq!(json["click_when"], "recordingOnly");
        assert_eq!(json["check_updates"], false);
        assert_eq!(json["favorites"], serde_json::json!(["sine", "organ"]));
        assert_eq!(
            json["output"],
            "alsa_card.pci-0000_0c_00.6:analog-output-headphones"
        );
        assert_eq!(
            json["startup_commands"],
            serde_json::json!([
                {"line": "license-helper --quiet", "wait_s": 0},
                {"line": r#""C:\Program Files\UJAM\UJAM\UJAM.exe" --disable-gpu"#, "wine": true, "wait_s": 10},
            ])
        );

        save(&dir, &Settings::default()).unwrap();
        let text = std::fs::read_to_string(dir.join("settings.json")).unwrap();
        assert!(text.contains("\"output\": null"), "{text}");
        assert!(!text.contains("startup_commands"), "{text}");
        assert_eq!(load(&dir), Settings::default());
    }

    /// A file from before the startup commands has none; lines that are empty are left out,
    /// and a wait is at most `STARTUP_WAIT_MAX_S`.
    #[test]
    fn startup_commands_read_as_far_as_they_make_sense() {
        let dir = temp_dir("settings-startup");
        std::fs::write(
            dir.join("settings.json"),
            r#"{"version": 1, "output": null, "metronome": true}"#,
        )
        .unwrap();
        let read = load(&dir);
        assert!(read.metronome);
        assert!(read.startup_commands.is_empty());

        std::fs::write(
            dir.join("settings.json"),
            r#"{"version": 1, "output": null, "startup_commands": [
                {"line": "  a  ", "wait_s": 500},
                {"line": "   "},
                {"line": "b", "wine": true}
            ]}"#,
        )
        .unwrap();
        assert_eq!(
            load(&dir).startup_commands,
            [
                StartupCommand {
                    line: "a".into(),
                    wine: false,
                    wait_s: STARTUP_WAIT_MAX_S,
                },
                StartupCommand {
                    line: "b".into(),
                    wine: true,
                    wait_s: 0,
                },
            ]
        );

        // A list that does not read takes its default alone.
        std::fs::write(
            dir.join("settings.json"),
            r#"{"version": 1, "output": null, "metronome": true, "startup_commands": [{"wine": true}]}"#,
        )
        .unwrap();
        let read = load(&dir);
        assert!(read.metronome);
        assert!(read.startup_commands.is_empty());
    }

    #[test]
    fn no_input_is_kept_apart_from_an_input_never_chosen() {
        let dir = temp_dir("input-off");
        let off = Settings {
            sound: SoundSettings {
                input: InputChoice::Off,
                ..SoundSettings::default()
            },
            ..Settings::default()
        };
        save(&dir, &off).unwrap();
        assert_eq!(load(&dir), off);
        let json: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(dir.join("settings.json")).unwrap())
                .unwrap();
        assert_eq!(json["input_off"], true);
        assert!(json.get("input").is_none());

        save(&dir, &Settings::default()).unwrap();
        let text = std::fs::read_to_string(dir.join("settings.json")).unwrap();
        assert!(!text.contains("input"), "{text}");

        // Files from before 「使わない」 was kept.
        std::fs::write(
            dir.join("settings.json"),
            r#"{ "version": 1, "output": null, "input": "usb:mic" }"#,
        )
        .unwrap();
        assert_eq!(
            load(&dir).sound.input,
            InputChoice::Chosen("usb:mic".into())
        );
        std::fs::write(
            dir.join("settings.json"),
            r#"{ "version": 1, "output": null }"#,
        )
        .unwrap();
        assert_eq!(load(&dir).sound.input, InputChoice::Pc);
    }

    #[test]
    fn the_plain_file_of_the_spec_is_read() {
        let dir = temp_dir("plain");
        std::fs::write(
            dir.join("settings.json"),
            r#"{ "version": 1, "output": "x:y", "scale": 125 }"#,
        )
        .unwrap();
        assert_eq!(
            load(&dir),
            Settings {
                output: Some("x:y".into()),
                output_name: None,
                scale: 125,
                theme: Theme::Dark,
                note_glow: true,
                export_artist: String::new(),
                spectrum: true,
                lyrics: LyricsSettings::default(),
                language: None,
                metronome: false,
                click: ClickSettings {
                    volume_db: 0.0,
                    sound: ClickSound::Beep,
                    when: ClickWhen::Always,
                },
                count_in_bars: 1,
                velocity_fixed: false,
                fixed_velocity: 100,
                overdub: false,
                ai_link: false,
                check_updates: true,
                favorites: vec![BuiltinInstrument::GrandPiano, BuiltinInstrument::StudioKit],
                plugin_places: vec![],
                shelf: ShelfSettings::default(),
                sound: SoundSettings::default(),
                pack_fetch: false,
                tuner: false,
                panes: crate::layout::PaneSizes::default(),
                chords_lane: false,
                shortcuts: crate::shortcuts::Shortcuts::default(),
                materials: MaterialSettings::default(),
                eq_spectrum: true,
                midi_clock: None,
                render_threads: crate::render_threads::RenderThreads::Auto,
                startup_commands: Vec::new(),
            }
        );
    }

    #[test]
    fn the_click_and_the_update_check_read_back_into_range() {
        let dir = temp_dir("click");
        let write = |rest: &str| {
            std::fs::write(
                dir.join("settings.json"),
                format!(r#"{{"version":1,"output":null,"scale":100{rest}}}"#),
            )
            .unwrap();
        };
        write("");
        let loaded = load(&dir);
        assert_eq!(loaded.click, ClickSettings::default());
        assert!(loaded.check_updates, "on until the person turns it off");
        write(
            r#","click_volume_db":-40.0,"click_sound":"gong","click_when":"recordingOnly","check_updates":false"#,
        );
        let loaded = load(&dir);
        assert_eq!(
            loaded.click,
            ClickSettings {
                volume_db: -24.0,
                sound: ClickSound::Beep,
                when: ClickWhen::RecordingOnly,
            }
        );
        assert!(!loaded.check_updates);
        write(r#","click_volume_db":9.5,"click_sound":"tick""#);
        let loaded = load(&dir);
        assert_eq!(
            (loaded.click.volume_db, loaded.click.sound),
            (6.0, ClickSound::Tick)
        );
        write(r#","click_sound":3,"click_when":"recordingOnly""#);
        let loaded = load(&dir);
        assert_eq!(loaded.click.sound, ClickSound::default(), "not a name");
        assert_eq!(loaded.click.when, ClickWhen::RecordingOnly);
        for click in [
            ClickSettings::default(),
            ClickSettings {
                volume_db: CLICK_VOLUME_MIN_DB,
                sound: ClickSound::Tick,
                when: ClickWhen::Always,
            },
        ] {
            let settings = Settings {
                click,
                check_updates: false,
                ..Settings::default()
            };
            save(&dir, &settings).unwrap();
            assert_eq!(load(&dir), settings);
        }
    }

    /// Missing, the spectrum is on and no language is chosen; a language
    /// this meloet does not know is not chosen either.
    #[test]
    fn the_spectrum_and_the_language_read_back() {
        let dir = temp_dir("language");
        let write = |rest: &str| {
            std::fs::write(
                dir.join("settings.json"),
                format!(r#"{{"version":1,"output":null,"scale":100{rest}}}"#),
            )
            .unwrap();
        };
        write("");
        let loaded = load(&dir);
        assert_eq!((loaded.spectrum, loaded.language), (true, None));
        write(r#","spectrum":false,"language":"en""#);
        let loaded = load(&dir);
        assert_eq!(
            (loaded.spectrum, loaded.language),
            (false, Some(Language::En))
        );
        write(r#","language":"fr""#);
        assert_eq!(load(&dir).language, None);
        for language in [None, Some(Language::Ja), Some(Language::En)] {
            let settings = Settings {
                language,
                spectrum: false,
                ..Settings::default()
            };
            save(&dir, &settings).unwrap();
            assert_eq!(load(&dir), settings);
        }
    }

    /// Missing, the lane is off and the big lyrics on.
    #[test]
    fn the_lyrics_settings_read_back() {
        let dir = temp_dir("lyrics");
        std::fs::write(
            dir.join("settings.json"),
            r#"{"version":1,"output":null,"scale":100}"#,
        )
        .unwrap();
        let loaded = load(&dir).lyrics;
        assert_eq!((loaded.lane, loaded.big), (false, true));
        for (lane, big) in [(true, true), (false, false), (true, false)] {
            let settings = Settings {
                lyrics: LyricsSettings { lane, big },
                ..Settings::default()
            };
            save(&dir, &settings).unwrap();
            assert_eq!(load(&dir), settings);
        }
    }

    /// Missing is auto and auto is not written; `"off"` and numbers read back.
    #[test]
    fn the_render_threads_read_back() {
        use crate::render_threads::RenderThreads;
        let dir = temp_dir("threads");
        std::fs::write(
            dir.join("settings.json"),
            r#"{"version":1,"output":null,"scale":125}"#,
        )
        .unwrap();
        assert_eq!(load(&dir).render_threads, RenderThreads::Auto);
        for (setting, written) in [
            (RenderThreads::Auto, None),
            (RenderThreads::Off, Some(serde_json::json!("off"))),
            (RenderThreads::Count(4), Some(serde_json::json!(4))),
        ] {
            let settings = Settings {
                render_threads: setting,
                ..Settings::default()
            };
            save(&dir, &settings).unwrap();
            assert_eq!(load(&dir), settings);
            let json: serde_json::Value =
                serde_json::from_str(&std::fs::read_to_string(dir.join("settings.json")).unwrap())
                    .unwrap();
            assert_eq!(json.get("render_threads").cloned(), written);
        }
        for (text, setting) in [
            (r#""auto""#, RenderThreads::Auto),
            (r#""many""#, RenderThreads::Auto),
            ("12", RenderThreads::Count(8)),
            ("0", RenderThreads::Count(1)),
            ("[2]", RenderThreads::Auto),
        ] {
            std::fs::write(
                dir.join("settings.json"),
                format!(r#"{{"version":1,"output":null,"scale":125,"render_threads":{text}}}"#),
            )
            .unwrap();
            let read = load(&dir);
            assert_eq!(read.render_threads, setting, "{text}");
            assert_eq!(read.scale, 125, "the other fields are kept");
        }
    }

    /// Missing, the lane is off.
    #[test]
    fn the_chords_lane_setting_reads_back() {
        let dir = temp_dir("chords");
        std::fs::write(
            dir.join("settings.json"),
            r#"{"version":1,"output":null,"scale":100}"#,
        )
        .unwrap();
        assert!(!load(&dir).chords_lane);
        let settings = Settings {
            chords_lane: true,
            ..Settings::default()
        };
        save(&dir, &settings).unwrap();
        assert_eq!(load(&dir), settings);
    }

    #[test]
    fn favorites_may_be_empty_and_unknown_names_are_left_out() {
        let dir = temp_dir("favorites");
        let write = |favorites: &str| {
            std::fs::write(
                dir.join("settings.json"),
                format!(r#"{{"version":1,"output":null,"scale":100,"favorites":{favorites}}}"#),
            )
            .unwrap();
        };
        write("[]");
        assert_eq!(load(&dir).favorites, []);
        write(r#"["warmPad", "theremin", "sine", "warmPad"]"#);
        assert_eq!(
            load(&dir).favorites,
            [BuiltinInstrument::WarmPad, BuiltinInstrument::Sine]
        );
    }

    #[test]
    fn missing_or_broken_files_give_the_defaults() {
        let dir = temp_dir("broken");
        assert_eq!(load(&dir), Settings::default());
        assert_eq!(load(&dir.join("not-there")), Settings::default());
        for broken in [
            "",
            "{",
            "[]",
            r#"{"version":2,"output":"x","scale":100}"#,
            r#"{"version":"1","output":"x","scale":100}"#,
            r#"{"output":"x","scale":100}"#,
        ] {
            std::fs::write(dir.join("settings.json"), broken).unwrap();
            assert_eq!(load(&dir), Settings::default(), "{broken:?}");
        }
        std::fs::write(
            dir.join("settings.json"),
            r#"{"version":1,"output":"x","scale":110}"#,
        )
        .unwrap();
        assert_eq!(load(&dir).scale, 100);
        assert_eq!(load(&dir).output.as_deref(), Some("x"));
        std::fs::write(
            dir.join("settings.json"),
            r#"{"version":1,"output":"x","scale":150}"#,
        )
        .unwrap();
        assert_eq!(
            load(&dir).scale,
            125,
            "150 % is gone; the largest scale there is now"
        );

        std::fs::write(
            dir.join("settings.json"),
            r#"{"version":1,"output":null,"scale":100,"metronome":true,"count_in_bars":3}"#,
        )
        .unwrap();
        assert!(load(&dir).metronome);
        assert_eq!(load(&dir).count_in_bars, 1, "out of range: the default");

        for (theme, read) in [("pinkDark", Theme::PinkDark), ("sepia", Theme::Dark)] {
            std::fs::write(
                dir.join("settings.json"),
                format!(r#"{{"version":1,"output":"x","scale":125,"theme":"{theme}"}}"#),
            )
            .unwrap();
            let loaded = load(&dir);
            assert_eq!((loaded.theme, loaded.scale), (read, 125), "{theme}");
        }
        std::fs::write(
            dir.join("settings.json"),
            r#"{"version":1,"output":"x","scale":125,"theme":7}"#,
        )
        .unwrap();
        let loaded = load(&dir);
        assert_eq!(
            (loaded.theme, loaded.output.as_deref(), loaded.scale),
            (Theme::Dark, Some("x"), 125),
            "not a name: that field alone"
        );

        std::fs::write(
            dir.join("settings.json"),
            r#"{"version":1,"output":null,"scale":100,"velocity_fixed":true,"fixed_velocity":0}"#,
        )
        .unwrap();
        assert!(load(&dir).velocity_fixed);
        assert_eq!(load(&dir).fixed_velocity, 100, "out of range: the default");

        // Measured before the input's frames were placed right (architecture 22-26).
        let measured = r#"[{"output":"o","input":"i","sample_rate":48000,"x_us":-3000,"at_ms":1}]"#;
        let file =
            |key: &str| format!(r#"{{"version":1,"output":null,"scale":100,"{key}":{measured}}}"#);
        std::fs::write(dir.join("settings.json"), file("measured_latency")).unwrap();
        assert!(load(&dir).sound.measured.is_empty());
        std::fs::write(dir.join("settings.json"), file("measured_latency_2")).unwrap();
        assert_eq!(load(&dir).sound.measured_for("o", "i", 48_000), Some(-3000));
    }

    /// A field of another type takes its default, the others stay,
    /// and the next save keeps them.
    #[test]
    fn a_field_that_does_not_read_takes_its_default_alone() {
        let dir = temp_dir("one-field");
        let place = absolute("/opt/plugins");
        std::fs::write(
            dir.join("settings.json"),
            format!(
                r#"{{"version":1,"output":"out","scale":"x","favorites":["sine"],
                "plugin_places":["{}"],"count_in_bars":"two","buffer":512,
                "favorite_sf2":[{{"file":"a.sf2","bank":0}}],"newer_field":true}}"#,
                place.display()
            ),
        )
        .unwrap();
        let want = Settings {
            output: Some("out".into()),
            favorites: vec![BuiltinInstrument::Sine],
            plugin_places: vec![place],
            sound: SoundSettings {
                buffer: 512,
                ..SoundSettings::default()
            },
            ..Settings::default()
        };
        assert_eq!(load(&dir), want);
        save(&dir, &load(&dir)).unwrap();
        assert_eq!(load(&dir), want);

        std::fs::write(dir.join("settings.json"), r#"{"version":1,"output":7}"#).unwrap();
        assert_eq!(load(&dir), Settings::default());
    }
}
