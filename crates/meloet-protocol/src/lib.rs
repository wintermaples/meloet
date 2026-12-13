//! The contract between Rust and the screen (docs/architecture.md 3).
//!
//! JSON shapes are camelCase. The TypeScript types in `ui/src/bridge/generated/` are written
//! from these types by `cargo test -p meloet-protocol`.
//! All times are CLOCK_MONOTONIC. JSON carries microseconds (`tUs`); the telemetry binary
//! carries nanoseconds. Song positions are ticks, 1920 to a quarter note, and a tempo is quarter
//! notes a minute whatever the meter (docs/architecture.md 11, 22-1, 22-2).

mod added;
mod ai;
mod ai_help;
mod ai_point;
mod app;
mod arp;
mod audio;
mod automation;
mod bounce;
mod chords;
mod clash;
mod click;
mod command;
mod comp;
mod compare;
mod curves;
mod earcopy;
mod eq;
mod export;
mod export_pack;
mod folders;
mod freeze;
mod grooves;
mod habit;
mod handoff;
mod harmony;
mod history;
mod keys_in;
mod knob_ties;
mod knobs;
mod language;
mod level;
mod lyrics;
mod macros;
mod materials;
mod midi_import;
mod mix_match;
mod mix_snapshots;
mod monitor_effects;
mod mute_sets;
mod note_shape;
mod outside;
mod pack;
mod panes;
mod params;
mod patterns;
mod pedal;
mod pitch_fix;
mod pitch_method;
mod plugin_favorites;
mod presets;
mod proposals;
mod reference;
mod replay;
mod retake;
mod routing;
mod sampler;
mod sections;
#[cfg(test)]
mod settings_file;
mod sfz;
mod shortcuts;
mod sidechain;
mod startup_commands;
mod take;
mod take_compare;
mod taketable;
mod telemetry;
mod templates;
mod theme;
mod timeline;
mod unadd;
mod vocal;
mod voice_preset;
mod voice_time;
mod warp;

use serde::{Deserialize, Serialize};

pub use added::{
    EffectRef, FileDropView, GmFamily, InsertEffectView, InsertView, KeyCount, LibraryView,
    MissingRef, MissingView, PluginEffectCategory, PluginFormatView, PluginInstrumentCategory,
    PluginKindView, PluginRole, PluginRowView, PluginState, PluginView, SamplePlaying, Sf2FileView,
    Sf2PresetView, SoundName, SoundRef, SoundSampleView, SoundView, StandIn,
};
pub use ai::{AiLinkView, AiPort};
pub use ai_help::{
    AiCounts, AiHelpView, AiRecordTrack, AiRecordView, AiValueGroup, AiValueKind, MADE_AI,
    MADE_AI_EDITED, MADE_PERSON, MADE_PERSON_AI_EDITED,
};
pub use ai_point::{AI_NOTE_MAX, AiPointView};
pub use app::{RECENT_SHOWN, RecentSong, UpdatesView};
pub use arp::{ARP_KEYS_MAX, ARP_OCTAVES_MAX, Arp, ArpRate, ArpShape};
pub use audio::{
    AUDIO_EXTENSIONS, AudioClipState, AudioClipView, AudioJob, AudioJobKind, AudioWorkView,
    CLIP_CENTS_MAX, CLIP_GAIN_MAX_DB, CLIP_GAIN_MIN_DB, CLIP_SEMITONES_MAX, ClipField, DropMode,
    MissingAudioView, PEAK_LEVELS, PEAKS_HEADER_LEN, PEAKS_KIND, PEAKS_MAX_COUNT, PEAKS_VERSION,
    Peaks, PeaksError, RecordingFaults, SOURCE_BPM_MAX, SOURCE_BPM_MIN, SelectedClip,
    SelectedClips, SourceTempoView, StretchChange, StretchView,
};
pub use automation::{
    AutoSelection, AutoTarget, AutomationView, FADE_OUT_BARS_DEFAULT, FADE_OUT_BARS_MAX,
    LANE_HEADER_LEN, LANE_KIND, LANE_POINT_LEN, LANE_VERSION, LANE_VERSION_STRAIGHT, LaneError,
    LaneHome, LaneName, LanePoint, LanePoints, LaneRef, LaneView, WritingLane,
};
pub use bounce::BounceView;
pub use chords::{
    ChordAt, ChordLaneView, ChordName, ChordQuality, ChordView, KeyChangeView, KeyName,
};
pub use clash::{
    CLASH_ABSENT, CLASH_BANDS, CLASH_CUT_DB, CLASH_DUCK_DB, CLASH_EDGES_HZ, CLASH_NOBODY,
    CLASH_PARTNERS_MAX, CLASH_SOME, CLASH_STRONG, ClashFix, ClashPartnerView, ClashState,
    ClashView,
};
pub use click::{CLICK_VOLUME_MAX_DB, CLICK_VOLUME_MIN_DB, ClickSound, ClickWhen};
pub use command::{
    AiCommand, ArrangeCommand, AudioCommand, AutomationCommand, Command, EffectsCommand,
    ExportCommand, KeysCommand, MixerCommand, NotesCommand, PluginsCommand, ShelfCommand,
    SongCommand, TimelineCommand, TracksCommand, TransportCommand, WorkspaceCommand,
};
pub use comp::{AudioTakeView, COMP_ROWS_MAX, CompPiece, TUNE_STRENGTH_MAX, TuneView};
pub use compare::{COMPARE_MATCH_MOST_DB, COMPARE_MEASURE_S, CompareView};
pub use curves::{
    AutoCurve, AutoShape, CURVE_AMOUNT_STEPS, CURVE_BEND_MOST, CurveKind, LaneCurve,
    SHAPE_RATE_MIN, SHAPE_TURNS_MAX,
};
pub use earcopy::{
    EAR_MOST_S, EAR_SPEED_LEAST, EAR_SPEED_MOST, EAR_SPEED_START, EarCopyView, EarFocus,
    EarNoteView, EarSource, EarSourceView, EarState,
};
pub use eq::{EQ_BANDS, EQ_SPECTRUM_BANDS, EQ_SPECTRUM_HIGHEST_HZ, EQ_SPECTRUM_LOWEST_HZ};
pub use export::{
    EXPORT_MATCH_LUFS, EXPORT_MATCH_QUIETEST_LUFS, EXPORT_MATCH_TRUE_PEAK_DB,
    EXPORT_MP3_DEFAULT_KBPS, EXPORT_MP3_KBPS, EXPORT_MP3_SAMPLE_RATES, EXPORT_PICTURE_MAX_BYTES,
    EXPORT_TAIL_MAX_S, EXPORT_WAVE_BARS, ExportChange, ExportCheck, ExportDialogView,
    ExportFailure, ExportFormat, ExportLoudness, ExportLoudnessResult, ExportMaster,
    ExportMidiProblem, ExportMidiTrack, ExportMidiTracks, ExportRange, ExportReplace,
    ExportRunView, ExportSolo, ExportStoppedPlugin, ExportTail, ExportView,
};
pub use export_pack::ExportPackView;
pub use folders::{FolderRef, FolderView, MAX_FOLDERS};
pub use freeze::{FreezeBlocked, FreezeState, FreezeView, StandInWhy};
pub use grooves::{GROOVES_MAX, GrooveChoice, GrooveRefused, GrooveView, GroovesView};
pub use habit::{HabitCellView, HabitChartView, HabitView};
pub use harmony::HarmonyKind;
pub use history::{HistoryRow, HistoryView, MeterValue, StepName, StepPlace, StepWhat, StripName};
pub use keys_in::{KeysInView, KeysRecordingView, MAX_ARMED_KEYS};
pub use knob_ties::{
    KNOB_CC_MAX, KNOB_CHANNELS, KNOB_REST_MS, KnobTarget, KnobTieName, KnobTieView,
};
pub use knobs::{SOUND_KNOB_DEFAULTS, SoundKnob, SoundKnobsView};
pub use language::Language;
pub use level::{
    EvenLevelAsk, LEVEL_MOST_DB_DEFAULT, LEVEL_MOST_DB_MAX, LEVEL_MOST_DB_MIN,
    LEVEL_STRENGTH_DEFAULT, LevelInto, LevelPointView, LevelingView,
};
pub use lyrics::{LYRIC_CHARS_MAX, LYRIC_LAST_BARS, LyricView};
pub use macros::{MACRO_NAME_MAX, MACRO_STEPS_MAX, MacroNo, MacroOn, MacroView, MacrosView};
pub use materials::{
    MATERIAL_FOLDERS_MAX, MATERIAL_TRIAL_MAX_S, MATERIALS_MAX, MaterialFolderView, MaterialKey,
    MaterialPickView, MaterialPlace, MaterialTrial, MaterialView, MaterialsView,
};
pub use midi_import::MidiAskView;
pub use mix_match::{MIX_MATCH_HERE_BARS, MixLevelState, MixLevelView, MixMatchOver};
pub use mix_snapshots::{
    MIX_SNAPSHOT_NAME_MAX, MIX_SNAPSHOTS_MAX, MixFrom, MixListenView, MixSnapshotView,
};
pub use monitor_effects::{MONITOR_BRIGHTNESS_MAX_DB, MONITOR_REVERB_MAX, MonitorEffects};
pub use mute_sets::{MUTE_SET_NAME_MAX, MUTE_SETS_MAX, MuteSetView};
pub use note_shape::{
    JITTER_MS_MAX, JITTER_MS_MIN, NoteShape, STRUM_MS_MAX, STRUM_MS_MIN, StrumFrom,
};
pub use outside::{MidiClockView, OUTSIDE_EARLY_MAX_MS, OutPortView, OutsideView};
pub use pack::{PackFailure, PackFetchView, SoundsView};
pub use panes::BandSize;
pub use params::{
    EffectName, NamedInsert, ParamEnd, ParamGroup, ParamKind, ParamRef, ParamRow, ParamTable,
    ParamValue, ParamValues, PluginWindowKind, PluginWindowView, SelectedParams, SelectedPlugin,
    WindowsView,
};
pub use patterns::{PatternGroup, PatternSampleView, PatternView};
pub use pedal::{PedalFixView, PedalMoveView, PedalSpotKind, PedalSpotView};
pub use pitch_fix::{
    FIX_CENTS_MAX, FIX_FINE_CENTS, FIX_STEP_CENTS, PitchFix, VOICE_BLOB_LEN, VOICE_HEADER_LEN,
    VOICE_KIND, VOICE_VERSION, VoiceBlob, VoiceError, VoicePitch, VoiceState, VoiceView,
};
pub use pitch_method::PitchMethod;
pub use plugin_favorites::{
    PLUGIN_FAVORITE_CATEGORY_MAX, PLUGIN_FAVORITE_NAME_MAX, PluginFavoriteView, PluginFavoritesView,
};
pub use presets::{PRESET_NAME_MAX, PRESETS_PER_EFFECT, PresetRef, PresetsView, UserPresets};
pub use proposals::{
    PROPOSALS_MAX, ProposalHeardView, ProposalPartKind, ProposalPartView, ProposalView,
    ProposalsView,
};
pub use reference::{ReferenceState, ReferenceView};
pub use replay::{ReplayGoing, ReplayModeView, ReplayNote, ReplayView};
pub use retake::{
    GuideChoice, RETAKE_LATE_MS, RETAKE_OFF_CENTS, RetakeLate, RetakeOff, RetakeRow, RetakeState,
    RetakeView, SingGuideView,
};
pub use routing::{MAX_RETURNS, OutputName, OutputRef};
pub use sampler::{
    FIRST_SLICE_KEY, MAX_ENVELOPE_MS, MAX_SLICES, SAMPLER_MAX_SECONDS, SamplerFormView,
    SamplerKeysView, SamplerLayout, SamplerView,
};
pub use sections::{
    HeardPieceView, SECTION_ORDER_MAX, SectionBoxView, SectionJumpView, SectionLaneView,
    SectionsHeardView,
};
pub use sfz::{SFZ_SKIPPED_SHOWN, SfzProblem, SfzView};
pub use shortcuts::{SHORTCUT_ID_MAX, SHORTCUT_KEY_MAX, SHORTCUTS_MAX, Shortcut};
pub use sidechain::KeyChoice;
pub use startup_commands::{STARTUP_WAIT_MAX_S, StartupCommandState, StartupCommandView};
pub use take::{
    TAKE_CONTROL_LEN, TAKE_HEADER_LEN, TAKE_KIND, TAKE_NO_FROM, TAKE_NOTE_LEN, TAKE_VERSION,
    TakeControl, TakeControlValue, TakeError, TakeNote, TakeNotes,
};
pub use take_compare::{TakeCompareView, TakePairView};
pub use taketable::{TakeCell, TakeColumn, TakeHeard, TakeRow, TakeTableState, TakeTableView};
pub use telemetry::{
    InputLevel, MicMeter, MicPitch, SPECTRUM_BANDS, TELEMETRY_HEADER_LEN,
    TELEMETRY_INPUT_LEVEL_LEN, TELEMETRY_KIND, TELEMETRY_MIC_LEN, TELEMETRY_NO_VALUE,
    TELEMETRY_VERSION, Telemetry, TelemetryError, TransportReading,
};
pub use templates::{TEMPLATE_NAME_MAX, TemplateFrom, TemplateKind, TemplateView, TemplatesView};
pub use unadd::{AddedFileRef, UnaddAskView, UnaddView};
pub use voice_preset::{
    VOICE_STRENGTH_DEFAULT, VOICE_STRENGTH_MAX, VoicePresetId, VoicePresetView,
};
pub use voice_time::{ALIGN_REACH_MS, BlobPart, VoiceLeadView};
pub use warp::{OnsetsState, WARP_SPEED_MOST, WarpMarkerView, WarpView};

pub use theme::Theme;
pub use timeline::{
    INSERT_SPACE_BARS_DEFAULT, INSERT_SPACE_BARS_MAX, MarkerView, MeterChangeView, SectionUse,
    TempoPointView, TimelineRef, TimelineView,
};
pub use vocal::{
    ClipKind, DiskStop, KeptVocals, LATENCY_CLICKS, LatencyDialogView, LatencyFailure,
    LatencyMeasure, LatencySource, LatencyView, RecordFormat, SelectedSound, TrackKindView,
    VocalInput, VocalRecordingView, VocalRef,
};

pub const PROTOCOL_VERSION: u32 = 51;

/// A note of `NotesCommand::AddNotesAt`. `start` is a song position.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct NoteAt {
    pub start: u64,
    pub length: u64,
    pub key: u8,
    pub velocity: u8,
}

/// The id of 「パソコンのキーボード」 in `KeyboardsView::list` (and `active`) while
/// `KeyboardsView::typed_keys`; its name is the screen's.
pub const TYPED_KEYBOARD_ID: &str = "typedKeys";
/// The velocity of `KeysCommand::TypedKey` when the velocity is not fixed.
pub const TYPED_KEY_VELOCITY: u8 = 100;
/// `ArrangeCommand::RepeatClips` makes at most this many copies; the box of 「くり返す…」
/// starts at `REPEAT_COUNT_DEFAULT`.
pub const REPEAT_COUNT_MAX: u32 = 99;
pub const REPEAT_COUNT_DEFAULT: u32 = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum SelectMode {
    /// The selection becomes these.
    Replace,
    /// These are added to the selection.
    Add,
    /// Each of these flips between selected and not.
    Toggle,
}

/// The kinds of scale, in the order of the list (spec 3 「スケール」).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum ScaleMode {
    /// 「メジャー」 0 2 4 5 7 9 11.
    Major,
    /// 「マイナー」 0 2 3 5 7 8 10.
    Minor,
    /// 「ハーモニックマイナー」 0 2 3 5 7 8 11.
    HarmonicMinor,
    /// 「メロディックマイナー」 0 2 3 5 7 9 11.
    MelodicMinor,
    /// 「メジャーペンタトニック」 0 2 4 7 9.
    MajorPentatonic,
    /// 「マイナーペンタトニック」 0 3 5 7 10.
    MinorPentatonic,
    /// 「ブルース」 0 3 5 6 7 10.
    Blues,
    /// 「ドリアン」 0 2 3 5 7 9 10.
    Dorian,
    /// 「ミクソリディアン」 0 2 4 5 7 9 10.
    Mixolydian,
}

impl ScaleMode {
    pub const ALL: [ScaleMode; 9] = [
        ScaleMode::Major,
        ScaleMode::Minor,
        ScaleMode::HarmonicMinor,
        ScaleMode::MelodicMinor,
        ScaleMode::MajorPentatonic,
        ScaleMode::MinorPentatonic,
        ScaleMode::Blues,
        ScaleMode::Dorian,
        ScaleMode::Mixolydian,
    ];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum QuantizeAlign {
    /// "はじまり".
    Start,
    /// Both the start and the end of each note.
    StartAndEnd,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum NoteField {
    Start,
    Key,
    Length,
    Velocity,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ControlKind {
    Cc { number: u8 },
    PitchBend,
}

/// Where pasted clips go: `track` is `TrackView::id`, `tick` a song position.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ClipSpot {
    pub track: u32,
    pub tick: u64,
}

/// An edge of a clip (`TrimClip`) or of notes (`ResizeNotes`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum ClipEdge {
    Start,
    End,
}

/// The number fields whose range the status line names (spec 6 「使えない値を打った」).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum ValueField {
    Tempo,
    MeterNum,
    MeterDen,
    Velocity,
    /// The note list and the "選んだノート" panel: where a note starts, its key, its length.
    Position,
    Key,
    Length,
    /// "1. 1. 000" of the transport.
    PlayPosition,
    /// One part of a position ("1. 1. 000" of the transport, the position of a note), for
    /// `ClampValue`: when the bar, the beat or the tick was put in its range, the screen
    /// sends one `ClampValue` naming the part that was (the first of bar, beat, tick when more
    /// than one was), with `value` the whole position as set ("3. 4. 000"). `Bar` has no
    /// `range` ("小節は 1 からなので、1. 1. 000 にしました。"); `Beat` and `Tick` send theirs, as
    /// they depend on the meter ("1〜4", "0〜479"). A note's position out of its clip is
    /// `Position` with the clip's range, as before.
    Bar,
    Beat,
    Tick,
    /// The value of a point in the CC list, with its `range`
    /// ("0〜127", "−8192〜+8191").
    ControlValue,
    /// 「割合」 of 「ベロシティをまとめて変える」, 10..=300 %
    /// (`NotesCommand::ScaleVelocity::percent`).
    Percent,
    /// 「ばらつき」, ±1..=32 (`NotesCommand::RandomVelocity::amount`).
    Amount,
    /// A count of bars typed into a box, with its `range` ("1〜64"):
    /// 「この前に空きを入れる…」 (1..=`INSERT_SPACE_BARS_MAX`) and 「フェードアウト」
    /// (1..=`FADE_OUT_BARS_MAX`).
    Bars,
    /// 「ストラム」 of 「ノートを加工する」, 5..=200 ms (`NoteShape::Strum::ms`).
    Strum,
    /// 「ゆれ」, ±1..=50 ms (`NoteShape::Jitter::ms`).
    Jitter,
}

/// A strip of the mixer. The returns are those of `SongView::returns`, and there is one
/// master.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum StripRef {
    /// `id` is `TrackView::id`.
    Track {
        id: u32,
    },
    Return {
        bus: SendBus,
    },
    Master,
    /// `id` is `FolderView::id`.
    Folder {
        id: u32,
    },
}

/// The sends and the returns they go to. A and B are always there; C to H once added
/// (`MixerCommand::AddReturn`), each keeping its letter until taken away.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum SendBus {
    A,
    B,
    C,
    D,
    E,
    F,
    G,
    H,
}

/// An insert slot of a strip. `slot` counts from 0, top first ("インサート 1" is 0).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct InsertRef {
    pub strip: StripRef,
    pub slot: u8,
}

/// The insert slots of every strip.
pub const INSERT_SLOTS: usize = 4;

/// Where a plugin sits: as the instrument of a track (`track` is `TrackView::id`) or in an
/// insert slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum PluginSlotRef {
    Instrument { track: u32 },
    Insert { insert: InsertRef },
}

/// The formats of plugins meloet reads; the mark on a row ("VST3", "LV2").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum PluginFormat {
    Vst3,
    Lv2,
}

/// Why the scan of a bundle stopped (spec 3, Y13).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum ScanStopReason {
    /// "読みこむと止まりました"
    Crashed,
    /// "30 秒たっても終わりませんでした"
    TimedOut,
    /// "作りがこわれています"
    Broken,
}

/// The scan for plugins, what it could not read, and where it looks. A section of its own:
/// while a scan runs its count changes with every bundle, and neither the shelf nor the
/// workspace should be sent again for that.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct PluginsView {
    pub scan: ScanView,
    /// The bundles whose scan stopped, in the order of `places`. They are not in the shelf,
    /// and a scan passes them over until `RetryStoppedPlugin` or `RescanPlugins`.
    pub stopped: Vec<StoppedPluginView>,
    /// The usual places first, then the ones the person added, each in the order it has in
    /// the settings.
    pub places: Vec<PluginPlaceView>,
    /// The dialog 「スキャンで止まったプラグイン」 is up (`OpenScanStopped`).
    pub stopped_open: bool,
    /// 「プラグインの場所」 in the advanced part of the sound settings is unfolded.
    pub places_open: bool,
    /// The startup commands of the settings, in the order they were added.
    pub startup_commands: Vec<StartupCommandView>,
    /// meloet has a Wine it can run Windows programs with, so a startup command may be
    /// `StartupCommandView::wine`. False on Windows.
    pub wine_usable: bool,
    /// The scan at start and loading the song's plugins at start wait for the startup
    /// commands until this time (CLOCK_MONOTONIC µs; the screen counts on its own clock from
    /// `HelloReply::mono_us`, with no message per second). `None`: nothing waits for them.
    pub startup_wait_until_us: Option<u64>,
}

/// The strip under the shelf.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(
    tag = "state",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum ScanView {
    /// Nothing to say.
    Idle,
    /// "スキャン中 37 / 112 ・ 調べ終えた分から、もう使えます". Bundles looked at, and bundles
    /// this scan looks at in all.
    Running { done: u32, total: u32 },
    /// "スキャンが終わりました ・ 667 個を棚に入れました。4 個は…": the last scan that showed
    /// its count (the first one, and `RescanPlugins`) is over. `added` plugins are in the
    /// shelf; `stopped` is the length of `PluginsView::stopped` at that time.
    Finished { added: u32, stopped: u32 },
}

/// A row of the dialog 「スキャンで止まったプラグイン」.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct StoppedPluginView {
    /// The plugin's name as the scan that stopped read it, or where a scan before this one
    /// read it; else the bundle's file name without its ending.
    pub name: String,
    pub format: PluginFormat,
    pub reason: ScanStopReason,
    /// The bundle; with `id`, what `RetryStoppedPlugin` names.
    pub path: String,
    /// The plugin in the bundle (an LV2 URI, a VST3 class id); `None` is the whole bundle
    /// (it could not be read at all).
    pub id: Option<String>,
    /// `path` as shown, the home folder written as "~".
    pub shown_path: String,
    /// `RetryStoppedPlugin` is at work on it: the button says "ためしています…".
    pub retrying: bool,
}

/// A row of 「プラグインの場所」.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct PluginPlaceView {
    /// What `RemovePluginPlace` names.
    pub path: String,
    /// `path` as shown, the home folder written as "~".
    pub shown_path: String,
    /// The person added it ("外す"). False: a usual place of Linux ("ふつうの場所"), which
    /// cannot be removed.
    pub added: bool,
}

/// The effects that come with meloet (spec 3 Y8), in the order of the shelf. Their
/// parameters (number, range, unit, steps) are the table `EFFECT_PARAMS`
/// (`ui/src/bridge/generated/effects.ts`), written from `meloet_model::effects`; the names
/// shown are the screen's (`ja.ts`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum EffectKind {
    Eq4,
    Compressor,
    Reverb,
    Delay,
    Chorus,
    Limiter,
    /// 「ゲート」.
    Gate,
    /// 「ディエッサー」.
    DeEsser,
    /// 「サチュレーション」.
    Saturation,
    /// 「マルチバンドコンプ」.
    Multiband,
    /// 「ダイナミック EQ」.
    DynamicEq,
}

impl EffectKind {
    pub const ALL: [EffectKind; 11] = [
        EffectKind::Eq4,
        EffectKind::Compressor,
        EffectKind::Reverb,
        EffectKind::Delay,
        EffectKind::Chorus,
        EffectKind::Limiter,
        EffectKind::Gate,
        EffectKind::DeEsser,
        EffectKind::Saturation,
        EffectKind::Multiband,
        EffectKind::DynamicEq,
    ];
}

/// What each insert slot of a strip holds, top first; `None` is "空き ＋".
pub type SlotsView = [Option<InsertView>; INSERT_SLOTS];

/// The buttons of the song dialogs, one for one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum SongAnswer {
    /// "保存する" (`Unsaved`).
    Save,
    /// "保存しない" (`Unsaved`).
    DontSave,
    /// "場所をえらぶ" (`CannotSave`): Rust shows the PC's folder window.
    ChooseLocation,
    /// "1 つ前を開く" (`Broken` with `previous`).
    OpenPrevious,
    /// "消す" (`DeleteRecovery`): the recovery file goes.
    Delete,
    /// "残す" (`DeleteRecovery`): the recovery file stays, as with Esc.
    Keep,
    /// "上書きする" (`Overwrite`): the song is written into the folder of the song there.
    Overwrite,
    /// "やめる" (every dialog). For `Overwrite` the PC's save window comes again.
    Cancel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum Band {
    PianoRoll,
    Mixer,
    History,
    Shelf,
    Params,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub rev: u64,
    pub state: AppState,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct AppState {
    pub song: SongView,
    pub timeline: TimelineView,
    pub automation: AutomationView,
    pub history: HistoryView,
    pub transport: TransportView,
    pub arrange: ArrangeView,
    pub piano_roll: PianoRollView,
    pub workspace: WorkspaceView,
    pub shelf: ShelfView,
    pub library: LibraryView,
    pub params: ParamsView,
    pub plugins: PluginsView,
    pub windows: WindowsView,
    pub keyboards: KeyboardsView,
    pub outputs: OutputsView,
    pub inputs: InputsView,
    pub audio: AudioView,
    pub audio_work: AudioWorkView,
    pub export: ExportView,
    pub sounds: SoundsView,
    pub ai_link: AiLinkView,
    /// 「最近ひらいた曲 ▸」, newest first, at most `RECENT_SHOWN`. Not part of the song.
    pub recent: Vec<RecentSong>,
    /// 「新しい版をたしかめる」 and the version it found.
    pub updates: UpdatesView,
    /// 「自分で残したもの」 of the presets. Not part of the song.
    pub presets: PresetsView,
    pub status: StatusView,
    /// The materials of the shelf. Not part of the song.
    pub materials: MaterialsView,
    /// The clash map of one track. Not part of the song.
    pub clash: Option<ClashView>,
    /// 「AI の手伝いの記録」 and the note beside an export. Not part of the song.
    pub ai_help: AiHelpView,
}

impl AppState {
    /// The sections that differ between `old` and `new`, each one whole.
    pub fn changes_from(old: &AppState, new: &AppState) -> Vec<Change> {
        let mut out = Vec::new();
        if old.song != new.song {
            out.push(Change::Song(Box::new(new.song.clone())));
        }
        if old.timeline != new.timeline {
            out.push(Change::Timeline(new.timeline.clone()));
        }
        if old.automation != new.automation {
            out.push(Change::Automation(new.automation.clone()));
        }
        if old.history != new.history {
            out.push(Change::History(new.history));
        }
        if old.transport != new.transport {
            out.push(Change::Transport(new.transport.clone()));
        }
        if old.arrange != new.arrange {
            out.push(Change::Arrange(new.arrange.clone()));
        }
        if old.piano_roll != new.piano_roll {
            out.push(Change::PianoRoll(new.piano_roll.clone()));
        }
        if old.workspace != new.workspace {
            out.push(Change::Workspace(new.workspace.clone()));
        }
        if old.shelf != new.shelf {
            out.push(Change::Shelf(new.shelf.clone()));
        }
        if old.library != new.library {
            out.push(Change::Library(new.library.clone()));
        }
        if old.params != new.params {
            out.push(Change::Params(new.params.clone()));
        }
        if old.plugins != new.plugins {
            out.push(Change::Plugins(new.plugins.clone()));
        }
        if old.windows != new.windows {
            out.push(Change::Windows(new.windows.clone()));
        }
        if old.keyboards != new.keyboards {
            out.push(Change::Keyboards(new.keyboards.clone()));
        }
        if old.outputs != new.outputs {
            out.push(Change::Outputs(new.outputs.clone()));
        }
        if old.inputs != new.inputs {
            out.push(Change::Inputs(new.inputs.clone()));
        }
        if old.audio != new.audio {
            out.push(Change::Audio(new.audio.clone()));
        }
        if old.audio_work != new.audio_work {
            out.push(Change::AudioWork(new.audio_work.clone()));
        }
        if old.export != new.export {
            out.push(Change::Export(Box::new(new.export.clone())));
        }
        if old.sounds != new.sounds {
            out.push(Change::Sounds(new.sounds.clone()));
        }
        if old.ai_link != new.ai_link {
            out.push(Change::AiLink(new.ai_link));
        }
        if old.recent != new.recent {
            out.push(Change::Recent(new.recent.clone()));
        }
        if old.updates != new.updates {
            out.push(Change::Updates(new.updates.clone()));
        }
        if old.presets != new.presets {
            out.push(Change::Presets(new.presets.clone()));
        }
        if old.status != new.status {
            out.push(Change::Status(new.status.clone()));
        }
        if old.materials != new.materials {
            out.push(Change::Materials(new.materials.clone()));
        }
        if old.clash != new.clash {
            out.push(Change::Clash(new.clash.clone()));
        }
        if old.ai_help != new.ai_help {
            out.push(Change::AiHelp(new.ai_help.clone()));
        }
        out
    }

    /// Replaces the section a change names.
    pub fn apply(&mut self, change: Change) {
        match change {
            Change::Song(v) => self.song = *v,
            Change::Timeline(v) => self.timeline = v,
            Change::Automation(v) => self.automation = v,
            Change::History(v) => self.history = v,
            Change::Transport(v) => self.transport = v,
            Change::Arrange(v) => self.arrange = v,
            Change::PianoRoll(v) => self.piano_roll = v,
            Change::Workspace(v) => self.workspace = v,
            Change::Shelf(v) => self.shelf = v,
            Change::Library(v) => self.library = v,
            Change::Params(v) => self.params = v,
            Change::Plugins(v) => self.plugins = v,
            Change::Windows(v) => self.windows = v,
            Change::Keyboards(v) => self.keyboards = v,
            Change::Outputs(v) => self.outputs = v,
            Change::Inputs(v) => self.inputs = v,
            Change::Audio(v) => self.audio = v,
            Change::AudioWork(v) => self.audio_work = v,
            Change::Export(v) => self.export = *v,
            Change::Sounds(v) => self.sounds = v,
            Change::AiLink(v) => self.ai_link = v,
            Change::Recent(v) => self.recent = v,
            Change::Updates(v) => self.updates = v,
            Change::Presets(v) => self.presets = v,
            Change::Status(v) => self.status = v,
            Change::Materials(v) => self.materials = v,
            Change::Clash(v) => self.clash = v,
            Change::AiHelp(v) => self.ai_help = v,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct SongView {
    /// Goes up each time core puts another song in place (new, open, recovery, "戻さない"),
    /// not on undo or redo. Take ids are per song: keep takes by (serial, id).
    pub serial: u32,
    pub name: String,
    pub undo_count: u32,
    pub redo_count: u32,
    /// The notes of the shown take of `ArrangeView::piano_roll_clip` (the piano roll band label no
    /// longer shows it; it shows the track name).
    pub note_count: u32,
    pub tracks: Vec<TrackView>,
    /// The returns the song has, in the order of their letters: A and B always, then those
    /// of C to H that were added (at most `MAX_RETURNS` in all).
    pub returns: Vec<ReturnView>,
    pub master: MasterView,
    /// The selected track, by `TrackView::id` (its header is gray.4). `SelectTrack`,
    /// and a click on a clip, change it. `None` only when the song has no tracks.
    pub play_target: Option<u32>,
    /// The keys track the keys play and R records the keys to, so the keys track whose ● is
    /// lit, and 「弾くと鳴る先」: `play_target` when that is a keys track, else the keys track
    /// that was selected last. `None` when that leaves none: the keys are silent and
    /// 「弾くと鳴る先」 is 「—」.
    pub keys_target: Option<u32>,
    /// Kept while the loop is off.
    pub loop_range: Option<TickSpan>,
    pub loop_on: bool,
    pub file: SongFile,
    /// The song's mute sets, in the order the song keeps them (a new one goes last).
    pub mute_sets: Vec<MuteSetView>,
    /// 「録音の範囲」. Kept while 「パンチ」 is off.
    pub punch_range: Option<TickSpan>,
    /// 「パンチ」.
    pub punch_on: bool,
    /// The keyboard knobs (「つまみ：3 つ ▾」), in the order they were tied.
    pub knob_ties: Vec<KnobTieView>,
    /// The folders, in the order of their rows (that of their first tracks).
    pub folders: Vec<FolderView>,
    /// The song's mix snapshots, in the order the song keeps them (a new one goes last).
    pub mix_snapshots: Vec<MixSnapshotView>,
}

/// The song against its file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum SongFile {
    /// Never saved, and nothing to save: a new song as it was made.
    NeverSaved,
    /// The file holds the song as it is.
    Saved,
    /// There are unsaved changes (also a new song with steps, and a song opened from the copy
    /// kept before the last save).
    Changed,
}

/// `[start, end)` in ticks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct TickSpan {
    pub start: u64,
    pub end: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct TrackView {
    /// Stays with the track for as long as the song is open, and is never given to another
    /// track. Commands name tracks by it.
    pub id: u32,
    /// What is shown: the track's place in `SongView::tracks`, from 1. Not part of the name.
    pub number: u32,
    pub name: String,
    /// 1..=5. Belongs to the track, not to its place: moving a track keeps it.
    pub color: u8,
    pub kind: TrackKindView,
    /// What the track sounds with, as the song has it. Of a vocal track the sine wave, which
    /// nothing shows or plays.
    pub sound: SoundView,
    /// The track sounds as the sine wave for now: its header, the mixer and the input meter
    /// say 「サイン波で代わり」 in place of the sound's name (spec 3, 85). The song keeps
    /// `sound`.
    pub stand_in: Option<StandIn>,
    /// A drum kit of an SF2 file (`GmFamily::DrumKit`): the keys the kit has a sound on, as
    /// the rows of the drum piano roll, top row first (spec 3 「SF2 のドラムのキット」). The
    /// screen names a row by its key. A plugin instrument that names keys (`key_names`): those
    /// keys, as rows in the same order. `None` for every other sound, and while the kit is not
    /// read or the plugin has named no key.
    pub drum_keys: Option<Vec<u8>>,
    /// The keys the plugin instrument names (LV2 midnam), lowest key first, each with the
    /// plugin's name for it; it may rename them while it runs. `None` for every other sound,
    /// and while the plugin is not loaded or names no key.
    pub key_names: Option<Vec<PluginKeyName>>,
    /// The fader: `None` is −∞, otherwise −60.0..=6.0.
    pub gain_db: Option<f32>,
    /// -100 (all left) to 100 (all right), 0 the middle.
    pub pan: i8,
    /// How much goes to each return, as `gain_db`: A first, by the place of the letter
    /// (`None` for a return the song does not have).
    pub sends: [Option<f32>; MAX_RETURNS],
    /// What Home puts the sends at (spec 3, 86-7): the amounts a new track with this sound
    /// starts with.
    pub send_defaults: [Option<f32>; MAX_RETURNS],
    /// The sends taken before the fader and pan (`MixerCommand::SetSendPre`), as `sends`.
    pub sends_pre: [bool; MAX_RETURNS],
    /// Where the sound goes after the fader: the bus of its folder or the master, unless
    /// the person chose (`MixerCommand::SetTrackOutput`).
    pub output: OutputRef,
    pub slots: SlotsView,
    /// Saved with the song (`ToggleMute`).
    pub muted: bool,
    /// Not saved (`ToggleSolo`).
    pub soloed: bool,
    /// The automation lanes, in the order they were added. The points are not in here
    /// (`LaneView::lane_id`). The fader, the pan, the sends, the mute and the values of the
    /// inserts above are where the hand put them: what sounds while a lane with points
    /// does not rest is the lane's value at the play line, which the screen works out from
    /// the points (docs/architecture.md 21-8).
    pub lanes: Vec<LaneView>,
    /// In order of start, never overlapping.
    pub clips: Vec<ClipView>,
    /// 「アルペジオ」 (`KeysCommand::SetArp`). Off for a vocal track.
    pub arp: Arp,
    /// 「効果 ▾」 of a vocal track as the song keeps it (`TracksCommand::SetMonitorEffects`; the
    /// values of a drag are not in here). `None` for a keys track.
    pub monitor_effects: Option<MonitorEffects>,
    /// 「声の音 ▾」 of a vocal track; `None` for a keys track.
    pub voice: Option<VoicePresetView>,
    /// The ● and the keyboard of a keys track; `None` for a vocal track.
    pub keys_in: Option<KeysInView>,
    /// The ❄ of a keys track; `None` for a vocal track.
    pub freeze: Option<FreezeView>,
}

/// A key a plugin instrument names: a drum kit's "Kick Drum" on 36.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct PluginKeyName {
    /// 0..=127.
    pub key: u8,
    pub name: String,
}

/// A return strip. It has no sends, no instrument and no clips; its S and ● are unusable.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ReturnView {
    /// Its letter: what `StripRef::Return` and the sends name it by.
    pub bus: SendBus,
    pub gain_db: Option<f32>,
    pub pan: i8,
    /// Saved with the song (`ToggleReturnMute`).
    pub muted: bool,
    pub slots: SlotsView,
}

/// The master strip: a fader, a pan and inserts. Its M, S and ● are unusable.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct MasterView {
    pub gain_db: Option<f32>,
    /// −100 to 100, as a track's.
    pub pan: i8,
    pub slots: SlotsView,
    /// The master's lanes, of its volume only (`LaneHome::Master`). While there
    /// is one, the arrange has the row 「マスター」 at the foot of the tracks.
    pub lanes: Vec<LaneView>,
}

/// The parameters panel: the selected insert or instrument, and for an effect that comes
/// with meloet its values. A section of its own because selecting an insert or a row is no
/// step: `song` is not sent again for it, as with the selection of the piano roll. The
/// mixer's own values (fader, pan, sends, which effect sits where, what is passed by) are in
/// `song`: they change only by steps, and every step sends `song` anyway (`undo_count`).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ParamsView {
    /// `None`: nothing is selected (also after the effect is taken out, its track deleted,
    /// or an undo took it away): the panel says "ミキサーでインサートの枠をえらぶと、ここに
    /// パラメータが出ます。" (spec 3, 86-5), which needs nothing from Rust. The selection stays
    /// with its effect when inserts are moved (`EffectsCommand::MoveInsert`).
    pub selected: Option<SelectedParams>,
    /// 「まとめて変える」 (spec 3, 40-A): two or more clips are selected and every one is a
    /// vocal clip. `selected` is `None` then. An insert or an instrument selected afterwards
    /// takes its place in the panel as `selected` does; selecting clips again brings it back.
    pub clips: Option<SelectedClips>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct SelectedInsert {
    pub insert: InsertRef,
    pub effect: EffectKind,
    /// One for each parameter of the effect's table (`EFFECT_PARAMS`), in its order, as the
    /// song has them. A preview (`commit: false`) is not in here.
    pub values: Vec<f32>,
    /// The chosen row (`EffectsCommand::SelectParam`).
    pub row: Option<u32>,
    /// The preset whose values the insert has now: 「プリセット ▾」 shows its name.
    pub preset: Option<PresetRef>,
    /// 「何の音で下げるか」 at the head of the list, for a compressor or a gate on a track:
    /// every other track, in the order of the tracks. `None`: the effect has no such row.
    /// What it hears now is `InsertView::key`.
    pub key_choices: Option<Vec<KeyChoice>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ClipView {
    pub id: u32,
    pub name: String,
    pub start: u64,
    pub end: u64,
    /// The take shown and played, counting from 1 ("2/3").
    pub take: u32,
    pub takes: u32,
    /// Fetch its notes with `take_notes`; they never change, so keep them by this id.
    pub take_id: u32,
    /// The take's tick 0 is at `start + take_offset` in the song; below 0 when the start of
    /// the clip has been trimmed.
    pub take_offset: i64,
    pub note_count: u32,
    /// A clip of a vocal track: `take_id` names a take of audio, which `take_notes` does not
    /// have, and `note_count` is 0. `None` for a clip of notes.
    pub audio: Option<AudioClipView>,
    /// 「いいとこ取り」 of a vocal clip, every piece; empty when it has none (and
    /// always for a clip of notes). While it is not empty the pieces sound, not `take` alone,
    /// and 「テイクを消す」 is disabled.
    pub comp: Vec<CompPiece>,
}

/// The sounds that come with meloet (spec 3 「最初から入っている音色をふやす」（84）), in the
/// order of the shelf. `Sine` is the plain sine wave; `Organ` is the pipe
/// organ, which songs from before 84 call 「オルガン」.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum InstrumentKind {
    GrandPiano,
    ElectricPiano,
    OrganDrawbar,
    OrganPercussive,
    OrganRock,
    Organ,
    OrganQuiet,
    OrganChurch,
    OrganReed,
    Vibraphone,
    Marimba,
    GuitarNylon,
    GuitarSteel,
    GuitarElectric,
    GuitarDistortion,
    FingerBass,
    PickBass,
    WoodBass,
    SynthBass,
    StudioKit,
    ElectroKit,
    BrushKit,
    Strings,
    Pizzicato,
    WarmPad,
    Trumpet,
    BrassSection,
    AltoSax,
    Flute,
    SynthLead,
    Sine,
}

/// The headings of the shelf, in its order. `Drums`: the piano roll shows the kit's
/// instruments and the scale lock cannot be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum InstrumentGroup {
    PianoKeys,
    Guitar,
    Bass,
    Drums,
    PadStrings,
    Wind,
    Synth,
}

/// The sounds of a drum kit (the studio kit, the electro kit and the brush kit), top row of the drum piano roll
/// first, with the General MIDI key each sits on (spec 3 「ドラムのピアノロール」). The screen has
/// the same table as `DRUM_ROWS` (`ui/src/bridge/generated/drums.ts`); the names shown are the
/// screen's (`ja.ts`). A note on any other key stays in the song but does not sound, and the
/// drum piano roll does not show it (it is in the note list, by its note name).
pub const DRUM_ROWS: [(&str, u8); 12] = [
    ("crash", 49),
    ("ride", 51),
    ("openHiHat", 46),
    ("pedalHiHat", 44),
    ("closedHiHat", 42),
    ("highTom", 50),
    ("midTom", 47),
    ("lowTom", 45),
    ("clap", 39),
    ("snare", 38),
    ("sideStick", 37),
    ("kick", 36),
];

impl InstrumentKind {
    /// In the order of the shelf. The screen has the same list, with the groups, as
    /// `INSTRUMENT_GROUPS` (`ui/src/bridge/generated/instruments.ts`).
    pub const ALL: [InstrumentKind; 31] = [
        InstrumentKind::GrandPiano,
        InstrumentKind::ElectricPiano,
        InstrumentKind::OrganDrawbar,
        InstrumentKind::OrganPercussive,
        InstrumentKind::OrganRock,
        InstrumentKind::Organ,
        InstrumentKind::OrganQuiet,
        InstrumentKind::OrganChurch,
        InstrumentKind::OrganReed,
        InstrumentKind::Vibraphone,
        InstrumentKind::Marimba,
        InstrumentKind::GuitarNylon,
        InstrumentKind::GuitarSteel,
        InstrumentKind::GuitarElectric,
        InstrumentKind::GuitarDistortion,
        InstrumentKind::FingerBass,
        InstrumentKind::PickBass,
        InstrumentKind::WoodBass,
        InstrumentKind::SynthBass,
        InstrumentKind::StudioKit,
        InstrumentKind::ElectroKit,
        InstrumentKind::BrushKit,
        InstrumentKind::Strings,
        InstrumentKind::Pizzicato,
        InstrumentKind::WarmPad,
        InstrumentKind::Trumpet,
        InstrumentKind::BrassSection,
        InstrumentKind::AltoSax,
        InstrumentKind::Flute,
        InstrumentKind::SynthLead,
        InstrumentKind::Sine,
    ];

    pub fn group(self) -> InstrumentGroup {
        use InstrumentKind as I;
        match self {
            I::GrandPiano
            | I::ElectricPiano
            | I::OrganDrawbar
            | I::OrganPercussive
            | I::OrganRock
            | I::Organ
            | I::OrganQuiet
            | I::OrganChurch
            | I::OrganReed
            | I::Vibraphone
            | I::Marimba => InstrumentGroup::PianoKeys,
            I::GuitarNylon | I::GuitarSteel | I::GuitarElectric | I::GuitarDistortion => {
                InstrumentGroup::Guitar
            }
            I::FingerBass | I::PickBass | I::WoodBass | I::SynthBass => InstrumentGroup::Bass,
            I::StudioKit | I::ElectroKit | I::BrushKit => InstrumentGroup::Drums,
            I::Strings | I::Pizzicato | I::WarmPad => InstrumentGroup::PadStrings,
            I::Trumpet | I::BrassSection | I::AltoSax | I::Flute => InstrumentGroup::Wind,
            I::SynthLead | I::Sine => InstrumentGroup::Synth,
        }
    }
}

impl InstrumentGroup {
    pub const ALL: [InstrumentGroup; 7] = [
        InstrumentGroup::PianoKeys,
        InstrumentGroup::Guitar,
        InstrumentGroup::Bass,
        InstrumentGroup::Drums,
        InstrumentGroup::PadStrings,
        InstrumentGroup::Wind,
        InstrumentGroup::Synth,
    ];
}

/// The shelf of instruments. A section of its own: `workspace` is sent again at every step
/// of a window resize, and the song at every edit; the shelf changes only with what the
/// user does in it.
///
/// Whether the shelf is open is `LayoutView::right_open`. When it is closed, `mode` is
/// `NewTrack` and `selected_sound`, `current_sound`, `loading_sound`, `sound_sample`,
/// `chosen_effect` and `current_effect` are `None`.
///
/// The shelf shows its instruments in `NewTrack` and `Replace` mode and its effects
/// (`EffectKind::ALL`, all of them always there, and the plugins of `LibraryView`) in
/// `InsertEffect` and `ReplaceEffect` mode.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ShelfView {
    pub mode: ShelfMode,
    /// The rows of the shelf, in its order: the instruments whose sounds are installed. One
    /// that is not here is not shown at all, not even as unusable.
    pub available: Vec<InstrumentKind>,
    /// The row that is auditioned: the keys sound with it (`ShelfCommand::ShelfSelectSound`).
    pub selected_sound: Option<SoundRef>,
    /// `Replace` mode: the sound the track has now ("いまの音源").
    pub current_sound: Option<SoundRef>,
    /// The selected sound is still being read: the keys do not sound with it yet
    /// ("（名前）を読みこんでいます…", for a plugin with "やめる", `ShelfCancel`). `None` again
    /// once it sounds.
    pub loading_sound: Option<SoundRef>,
    /// The sample that is playing, or is about to once its sound is read
    /// (`ShelfCommand::PlaySampleOf`). `None` again when it ends.
    pub sound_sample: Option<SoundSampleView>,
    /// `InsertEffect` and `ReplaceEffect` mode: the chosen row
    /// (`ShelfCommand::ShelfChooseEffect`).
    pub chosen_effect: Option<EffectRef>,
    /// `ReplaceEffect` mode: the effect the slot holds now ("いまのエフェクト"). With
    /// `chosen_effect` the screen writes under the chosen row "（トラック）のインサート（番号）
    /// の（いま）を、（新しい物）に入れかえます。…" (spec 6) and 「入れかえる（Enter）」.
    pub current_effect: Option<EffectRef>,
    /// The plugin selected last did not load: under its row "Surge XT を読みこめません
    /// でした。" (spec 3 Y14). Nothing is selected then. Until another row is selected or the
    /// shelf is closed.
    pub unreadable: Option<SoundRef>,
    /// Every starred sound, in the order of the shelf. A plugin is named by the key its row
    /// uses now. May hold sounds the shelf does not have; the screen shows only the ones it
    /// has.
    pub favorite_sounds: Vec<SoundRef>,
    /// The starred effects (spec 3, 86-4).
    pub favorite_effects: Vec<EffectRef>,
    /// What the song uses and this PC does not have, SF2 files first, each once. Also while
    /// the shelf is closed.
    pub missing: Vec<MissingView>,
    /// Instruments that come with meloet whose sound is not fetched yet (spec 3, 45-A), in
    /// the order of the shelf: a row with the name in gray.8 and 「まだ」, or
    /// 「取ってきています」 for `PackFetchView::Fetching::instrument`; no star, no ▶, no
    /// audition. They are not in `available`; the shelf shows both in its order. Empty when
    /// the pack is all there.
    pub not_yet: Vec<InstrumentKind>,
    /// The chosen row is the favorite of this id (`PluginFavoriteView::id`): the plugin of
    /// `selected_sound`, `loading_sound`, `unreadable` or `chosen_effect` is its plugin with
    /// the kept state, not the plugin's own row.
    pub picked_favorite: Option<u32>,
    /// The material chosen (`ShelfCommand::SelectMaterial`) and its trial; `None` also while the
    /// shelf is closed.
    pub material: Option<MaterialPickView>,
    /// 「この曲の音色」: the sounds of the song's own audio, each once, in the order of the
    /// tracks. Picked by `SoundRef::Sampler`.
    #[serde(default)]
    pub samplers: Vec<SamplerView>,
    // Removing sounds added later
    /// 「（名前）を外す」 of the added files.
    #[serde(default)]
    pub unadd: UnaddView,
}

/// What Enter does in the shelf.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum ShelfMode {
    /// "新しいトラックの音源をえらぶ".
    NewTrack,
    /// "（トラック）の音源を入れかえる". `track` is `TrackView::id`.
    Replace { track: u32 },
    /// From "空き ＋": Enter puts the chosen effect into this slot. When the slot is no longer
    /// empty or its strip is gone (undo, a deleted track), the mode is `NewTrack` again.
    InsertEffect { strip: StripRef, slot: u8 },
    /// "（トラック）のインサート（番号）を入れかえる" (spec 3, 86-3), from 「入れかえる…」: Enter
    /// puts the chosen effect in place of the one this slot holds. When the slot is empty by
    /// now or its strip is gone, the mode is `NewTrack` again; when its effect is moved
    /// (`EffectsCommand::MoveInsert`), `slot` follows it.
    ReplaceEffect { strip: StripRef, slot: u8 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum TransportState {
    #[default]
    Stopped,
    CountIn,
    Playing,
    Recording,
}

/// Where it moves between patches comes from the telemetry (position, count-in beats left, lap).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct TransportView {
    pub state: TransportState,
    /// Where play and record start from; while moving, where it started.
    pub position: u64,
    pub metronome: bool,
    /// 0, 1 or 2.
    pub count_in_bars: u8,
    /// Clicks of the metronome in the count-in (6/8 has 2 to a bar): of the one running, or
    /// else of the next one.
    pub count_in_beats: u32,
    /// False while the output is not playing.
    pub can_play: bool,
    /// Also false with nothing to record to: no keys target and no vocal track with its ● on
    /// (the record button still takes a click then, to say why), while the shelf auditions,
    /// and while the latency is measured.
    pub can_record: bool,
    /// The keys of the recording going on, from the record command until the take is in the
    /// song (also during the count-in). `None` also while only vocal tracks are recorded.
    pub recording: Option<RecordingView>,
    /// The vocal tracks of the recording going on, in the order of the tracks, for as long
    /// as `recording` would be there. Each draws a clip in `color.rec` from `from` to the
    /// play line (mocks F7-VocalRec, F7-TwoRec).
    pub recording_vocals: Vec<VocalRecordingView>,
    /// `None`: every block of the vocal recording going on, or of the last one, is what
    /// came in.
    pub recording_faults: Option<RecordingFaults>,
    /// 「重ねる」 (`TransportCommand::SetOverdub`).
    pub overdub: bool,
    /// 「音量」 of the metronome, as kept with the PC's settings
    /// (`CLICK_VOLUME_MIN_DB..=CLICK_VOLUME_MAX_DB`; 0 is the click as it always was). The
    /// value heard during a drag (`TransportCommand::SetClick` with `commit: false`) is not in
    /// here.
    pub click_volume_db: f32,
    /// 「音」.
    pub click_sound: ClickSound,
    /// 「鳴らすとき」. The count-in clicks either way.
    pub click_when: ClickWhen,
    /// 「さっきのを残す」 can be pressed: something was played on the keys target track
    /// since the last time it was let go (`TransportCommand::KeepPlayed`). Changes only when that
    /// turns, not with every key.
    pub can_keep_played: bool,
    /// 「参考曲」.
    pub reference: ReferenceView,
    /// The keys tracks recorded to beside the one of `recording`, in the order of the
    /// tracks. Their notes come with the take when the recording stops.
    pub recording_keys: Vec<KeysRecordingView>,
    /// 「弾き直し」.
    pub replay: ReplayModeView,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct RecordingView {
    /// Counts up with each recording; `LiveNotes::recording` names it.
    pub id: u32,
    /// `TrackView::id`.
    pub track: u32,
    /// Where recording starts in the song.
    pub from: u64,
    /// The number the take of the current lap gets in its clip, counting from 1. A loop lap
    /// with no notes makes no take, so it goes up only after a lap with notes.
    pub take: u32,
    /// The clip the takes go into, when the recording overlaps one already.
    pub clip: Option<u32>,
    /// Pass of the loop, 0 for the first; 0 without a loop.
    pub lap: u32,
    /// 「重ねる」 for the pass going on (`TransportView::overdub` as it was when the recording
    /// started, and at the start of each pass of a loop): its notes go into the shown take of
    /// `clip`, whose number `take` is then, and no take is made. `clip` is `None` while the
    /// notes are to make a new clip; after the first pass of a loop that made it, it is that
    /// clip.
    pub overdub: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ArrangeView {
    /// Every selected clip, in the order of the tracks, then of start.
    pub selected_clips: Vec<u32>,
    /// The clip clicked last (`SelectClip`, Shift + click), while it is still selected: the one
    /// the take buttons (`StepTake`) and the take label act on. `None` after a box or Mod A
    /// unless that leaves exactly one clip selected, which is then this one.
    pub selected_clip: Option<u32>,
    /// The clip the piano roll shows: the one clicked last, kept after it is unselected, or
    /// the vocal clip `WorkspaceCommand::ToggleBand` picked when it opened the piano roll.
    pub piano_roll_clip: Option<u32>,
    /// How many clips `PasteClips` would put in; 0 when there is nothing to paste.
    pub clipboard_clips: u32,
    /// The kind of the first clip kept, the one `PasteClips` puts on the track it is given (or
    /// the selected one): a track of the other kind takes none. `None` with nothing to paste.
    pub clipboard_kind: Option<ClipKind>,
    /// The vocal track whose row is 160 high (`ArrangeCommand::SetTallTrack`; spec 3 「歌のトラックで
    /// ピアノロールをひらこうとしたとき」), by `TrackView::id`. `None` again when the track is
    /// deleted or another song comes. Not saved, and no step.
    pub tall_track: Option<u32>,
}

/// The piano roll's own state, kept apart from `song` so that a new selection does not send
/// the song again.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct PianoRollView {
    /// The shown take of `ArrangeView::piano_roll_clip`. The selections are indexes into it.
    pub take: Option<u32>,
    /// Indexes of the take's notes, in order, ranges that touch joined into one.
    pub selected_notes: Vec<IndexRange>,
    /// Indexes of the take's controls, the same way.
    pub selected_controls: Vec<IndexRange>,
    pub grid: Grid,
    pub scale: MusicalScale,
    /// What the quantize panel shows: the settings the next `Quantize` uses.
    pub quantize: QuantizeSettings,
    /// How many notes `PasteNotes` would put in; 0 when there is nothing to paste.
    pub clipboard_notes: u32,
    /// The rows of 「パターン ▾」, in their order.
    pub patterns: Vec<PatternView>,
    /// The pattern the ▶ plays (`NotesCommand::PlayPattern`); `None` again when it ends.
    pub pattern_sample: Option<PatternSampleView>,
    /// `Some` when `ArrangeView::piano_roll_clip` is a vocal clip: its voice as blobs.
    pub voice: Option<VoiceView>,
    /// 「1 音ずつ」 is on (`NotesCommand::SetStepInput`).
    pub step_input: bool,
    /// The take the shown take is compared with (`NotesCommand::CompareTake`), and what differs.
    pub compare: Option<TakeCompareView>,
    /// 「型」 of the quantize panel, the grooves to choose from, and 「ノリの親」.
    pub grooves: GroovesView,
    /// 「クセを残す」 of the quantize panel and 「タイミングのクセ」.
    pub habit: HabitView,
    /// What 「さっきのを、弾き直しとして入れる」 would do to the shown take; `None` when
    /// nothing waits or it would not touch the clip shown.
    pub replay: Option<ReplayView>,
    /// 「ペダルのにごり取り」: where the pedal makes the shown take muddy.
    pub pedal: PedalFixView,
    /// The ear-copy desk (`NotesCommand::SetEarCopy`), while it is open.
    pub ear: Option<EarCopyView>,
}

/// `[start, end)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct IndexRange {
    pub start: u32,
    pub end: u32,
}

/// `division`: how many to a whole note (16 is "1/16"); 0 is one bar ("1 小節", as long as the
/// meter makes it). `triplet` makes each step 2/3 as long.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct Grid {
    pub division: u16,
    pub triplet: bool,
}

/// `root` 0..=11 is C..B. `lock`: "スケール固定 ・ オン", only keys of the scale can be written, and
/// the rows outside the scale are `color.row.out`. `highlight`: on in a new song and in a song from
/// before it; kept in the song and the promise, but not shown or changed by the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct MusicalScale {
    pub root: u8,
    pub mode: ScaleMode,
    pub lock: bool,
    pub highlight: bool,
}

/// `strength` and `swing` are percent, 0..=100.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct QuantizeSettings {
    pub division: u16,
    pub triplet: bool,
    pub strength: u8,
    pub swing: u8,
    pub align: QuantizeAlign,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceView {
    pub scale: u16,
    /// The colors the screen paints with (`WorkspaceCommand::SetTheme`).
    pub theme: Theme,
    pub viewport_width: f32,
    pub viewport_height: f32,
    /// Zooms whose smallest window does not fit the screen the window is on. Empty until the
    /// screen is known; never holds 100.
    pub unfit_scales: Vec<u16>,
    pub layout: LayoutView,
    pub settings: Option<SettingsDialogView>,
    pub chooser: Option<ChooserView>,
    pub hint: Option<Hint>,
    pub song_dialog: Option<SongDialogView>,
    /// The hint about the recovery file. While it is up, `hint` is `None`. It stays until the
    /// song is saved, "戻さない" or "閉じる" (`DismissHint`), or the song is let go.
    pub recovery: Option<RecoveryView>,
    /// Files are held over the window. `None` again when they are let go, taken out of the
    /// window, or Esc (`WorkspaceCommand::CancelFileDrop`).
    pub file_drop: Option<FileDropView>,
    /// The dialog 「遅れを測る」, over the sound settings.
    pub latency_dialog: Option<LatencyDialogView>,
    /// 「表示 ▸ 鳴っている音を光らせる」 (`WorkspaceCommand::SetNoteGlow`): while playing, the notes
    /// the play line is on light up in the piano roll.
    pub note_glow: bool,
    /// 「表示 ▸ 音の動きを見せる」 (`WorkspaceCommand::SetSpectrum`): the 24 bars left of 「マスター」
    /// in the top band (the telemetry's `spectrum`).
    pub spectrum: bool,
    /// 「モノで聞く」 is on (`WorkspaceCommand::SetMonoListen`). Not saved; off at start.
    pub mono_listen: bool,
    /// The language the settings name (`WorkspaceCommand::SetLanguage`). The screen loads itself
    /// again when it differs from `HelloReply::language`.
    pub language: Language,
    /// 「表示 ▸ 歌詞の帯」 (`WorkspaceCommand::SetLyricsLane`): the lane is shown even when the song has
    /// no lines (`LayoutView::lyrics_lane`).
    pub lyrics_lane: bool,
    /// 「表示 ▸ 再生中に歌詞を大きく出す」 (`WorkspaceCommand::SetLyricsBig`).
    pub lyrics_big: bool,
    /// 「チューナー」 is on (`WorkspaceCommand::SetTuner`). Off at first.
    pub tuner: bool,
    /// The question of a MIDI file being brought in whose tempo or meter differ from the
    /// song's where it goes (`SongCommand::AnswerMidiImport`, `CancelMidiImport`).
    pub midi_ask: Option<MidiAskView>,
    /// 「表示 ▸ コードの帯」 (`WorkspaceCommand::SetChordsLane`): the lane is shown even when the song
    /// has no chords (`LayoutView::chords_lane`).
    pub chords_lane: bool,
    /// The keys the person set (`WorkspaceCommand::SetShortcut`), by id; ids this meloet's screen
    /// does not know (a newer meloet's) are among them.
    pub shortcuts: Vec<Shortcut>,
    /// The box 「聞きくらべ」, while it is open (`EffectsCommand::CompareInsert`).
    pub compare: Option<CompareView>,
    /// A mix is heard in place of the song's (`MixerCommand::ListenMix`).
    pub mix_listen: Option<MixListenView>,
    /// 「スペクトル」 of the drawn EQ: the sound that comes out of the EQ is drawn behind its
    /// line (`Telemetry::eq_spectrum`).
    pub eq_spectrum: bool,
    /// 「お手本」, the guide melody for singing.
    pub sing_guide: SingGuideView,
    /// 「歌い直しリスト」, while it is open.
    pub retake: Option<RetakeView>,
    /// The take table, while it is open.
    pub take_table: Option<TakeTableView>,
    /// What `AiCommand::PointForAi` kept, while it is kept.
    pub ai_point: Option<AiPointView>,
    /// The proposals of an AI that wait (`crate::proposals`); `None`: none. Boxed: it is
    /// large and mostly not there.
    pub proposals: Option<Box<ProposalsView>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum RecoveryView {
    /// The song was brought back: "保存する / 戻さない".
    Recovered {
        /// When the recovery file was written, Unix ms. The screen shows it in local time.
        written_ms: u64,
        cause: RecoveryCause,
        /// The song's name; `None` for a song never saved.
        song: Option<String>,
        /// The takes of every clip, all together.
        takes: u32,
        /// Vocals that were being recorded when meloet ended, kept as far as they were
        /// written: one line more in the hint. When only they were kept (the song had no
        /// other unsaved change), the rest is as for a recovery file written then.
        vocals: Option<KeptVocals>,
    },
    /// The recovery file did not read and was kept: "ファイルの場所をひらく / 閉じる".
    Unreadable {
        /// The last saved song, opened instead; `None`: a new song.
        song: Option<String>,
    },
}

/// When the recovery file was written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum RecoveryCause {
    /// The PC was ending (a signal, or logind's PrepareForShutdown).
    PcEnding,
    /// Every now and then, a little after the song changed: meloet ended without warning.
    Sudden,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct SongDialogView {
    /// New for every dialog put up; `SongCommand::AnswerSongDialog` names it.
    pub id: u32,
    pub kind: SongDialogKind,
    /// The heading: the song's name, or for `Broken` the name of the file that could not be
    /// read, or for `Overwrite` the name of the song that is there. `Unsaved` and `Overwrite`
    /// put the same name in their sentence ("{song}").
    pub title: String,
    /// `Broken` only: the copy kept before the last save can be read. Without it the dialog
    /// has only the first sentence and "やめる".
    pub previous: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum SongDialogKind {
    /// "保存する / 保存しない / やめる". Before closing, a new song, or opening another.
    Unsaved,
    /// "場所をえらぶ / やめる".
    CannotSave,
    /// "1 つ前を開く / やめる", or "やめる" alone.
    Broken,
    /// "やめる" alone: the file is a song of a newer meloet.
    TooNew,
    /// "残す / 消す", right after "戻さない": whether the recovery file goes too.
    DeleteRecovery,
    /// "やめる / 上書きする": the place 「名前をつけて保存」 (or the first 「保存する」) was given
    /// holds a song of that name.
    Overwrite,
}

/// Heights are px at 100 %; the screen multiplies by the scale. `lower` is top to bottom.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct LayoutView {
    pub meter: MeterSize,
    pub arrange_height: f32,
    pub arrange_overview: bool,
    pub lower: Vec<LowerBandView>,
    pub right_open: Vec<Band>,
    pub right_front: Option<Band>,
    pub show_back_hint: bool,
    /// The arrange has the 「歌詞」 lane under the ruler (`size.row`, counted in
    /// `arrange_overview`): the song has lines, or `WorkspaceView::lyrics_lane`.
    pub lyrics_lane: bool,
    /// The strip under the input meter (`size.meter.slim`) that shows the line being sung:
    /// while playing, counting in or recording, when the song has lines and
    /// `WorkspaceView::lyrics_big` is on, and only where its height comes out of the arrange
    /// and the open lower bands without the arrange's track rows turning into the overview
    /// and without any band below its smallest. Its height is taken out of `arrange_height`
    /// and the heights in `lower`.
    pub lyrics_strip: bool,
    /// The smallest height of each band of `lower`, in its order: a dragged border keeps each
    /// band at it (or at its height, when it is lower already) and the arrange at
    /// `size.overview`.
    pub lower_smallest: Vec<f32>,
    /// The width of the right panel in front (`size.shelf` until one is chosen). The shelf and
    /// the params panel share it.
    pub right_width: f32,
    /// The widest a drag makes the right panel in this window: the arrange keeps 680 (spec 7
    /// A-34). Never under `size.shelf`.
    pub right_width_max: f32,
    /// The arrange has the 「コード」 lane (`size.row`, right under the ruler, above the
    /// 「歌詞」 lane; counted in `arrange_overview`): the song has chords or key changes, or
    /// `WorkspaceView::chords_lane`.
    pub chords_lane: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum MeterSize {
    Full,
    Slim,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct LowerBandView {
    pub band: Band,
    pub height: f32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct SettingsDialogView {
    pub draft_output: Option<String>,
    pub advanced_open: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ChooserView {
    pub highlighted: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum Hint {
    SoundCameOut,
    EmptyArrange,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct KeyboardsView {
    pub list: Vec<KeyboardView>,
    /// The keyboard that was played last; before any key, the one plugged in last.
    pub active: Option<String>,
    pub lost: Option<String>,
    /// The keyboard input itself stopped (the PC's MIDI system, not one keyboard), and meloet
    /// is starting it again. The list is empty meanwhile.
    pub input_stopped: bool,
    /// "ベロシティ固定", next to the velocity reading of the input meter.
    pub velocity_fixed: VelocityFixed,
    /// 「キーで弾く」 is on (`KeysCommand::TypedKeys`): `list` then has 「パソコンのキーボード」
    /// with the id `TYPED_KEYBOARD_ID`.
    pub typed_keys: bool,
    /// `KeysCommand::LearnKnob` waits for a knob to be turned for this target; Esc sends
    /// `KeysCommand::CancelKnobLearn`.
    pub knob_learning: Option<KnobTarget>,
    /// Why a keyboard that is plugged in may not be heard, all the reasons seen now, the most
    /// likely first. Only Windows tells any; empty elsewhere.
    pub trouble: Vec<KeyboardTroubleView>,
}

/// One reason a keyboard may not be heard.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum KeyboardTroubleView {
    /// The port of `keyboard` (its name) is there, but it could not be opened. `one_program`:
    /// the PC lets one program at a time open a port, so another program may hold it.
    CannotOpen { keyboard: String, one_program: bool },
    /// A device of the sound and MIDI kind (`device`, its name) is plugged in, but the PC says
    /// it does not work.
    NotWorking {
        device: String,
        driver: Option<DriverView>,
    },
    /// A MIDI driver of the old kind is installed: meloet cannot hear the keyboards that use
    /// it, and it can keep others from showing.
    OldDriver { driver: DriverView },
}

/// A driver as the PC names it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct DriverView {
    pub name: String,
    /// Who made it, when the PC says.
    pub maker: Option<String>,
}

/// `value` 1..=127, kept while off; 100 until the user changes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct VelocityFixed {
    pub on: bool,
    pub value: u8,
}

/// The fixed velocity before the user sets one.
pub const DEFAULT_FIXED_VELOCITY: u8 = 100;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct KeyboardView {
    pub id: String,
    pub name: String,
    pub port_name: String,
    pub address: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct OutputsView {
    pub list: Vec<EndpointView>,
    pub chosen: Option<String>,
    pub chosen_state: Option<ChosenState>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct InputsView {
    pub list: Vec<EndpointView>,
    /// The input the vocal tracks record from, by `EndpointView::id`: the one of
    /// `WorkspaceCommand::SettingsSelectInput`, else (none chosen yet, or the chosen one gone)
    /// the one the PC uses. `None`: 「使わない」 was chosen, or the PC has no input meloet can
    /// use; every vocal track says 「入口なし ▾」.
    pub chosen: Option<String>,
    /// The input is open: a vocal track is selected or has its ● on, or the latency dialog or
    /// the sound settings dialog is open, so the mic meter of the telemetry runs (and the PC
    /// shows that the microphone is in use). With the dialog open, the telemetry carries
    /// the input's level too (`Telemetry::input_level`, 「いまの大きさ」).
    pub open: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct EndpointView {
    pub id: String,
    pub name: String,
    pub friendly: Option<Friendly>,
    pub availability: Availability,
    pub link: LinkKind,
    pub node_name: Option<String>,
    /// The PC's name of the device this endpoint is on, as it is.
    pub device: Option<String>,
    /// `None`: meloet can play through it without changing any PC-wide setting. Others are
    /// listed but cannot be chosen.
    pub unusable: Option<Unusable>,
    /// Of an input: how many channels it has ("入口 1 ・ 2（USB マイク）" has 2). `None` for
    /// an output, and for an input whose channels are not known.
    pub channels: Option<u16>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum Unusable {
    /// A hole on a device that plays, but the PC has the device on another hole now.
    SwitchedByPc,
    /// Nothing plays through it: a PC setting has it off.
    StoppedByPc,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum Friendly {
    Headphones,
    Hdmi,
    LineOut,
    RearMic,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum Availability {
    Yes,
    No,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum LinkKind {
    Jack,
    Plug,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum ChosenState {
    Ready,
    NotPlugged,
    Missing,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct AudioView {
    pub running: bool,
    pub system: String,
    pub sample_rate: Option<u32>,
    pub requested_frames: u32,
    pub actual_frames: Option<u32>,
    pub forced_quantum: Option<u32>,
    pub latency_ms: Option<f32>,
    pub latency_ms_at_requested: Option<f32>,
    pub output_device: Option<String>,
    pub midi_input: Option<String>,
    // The advanced sound settings (spec 3, 33-A; mock F7-SettingsAdv). 「頼む数」 are
    // `requested_frames` and `requested_sample_rate`, 「動いている」 `actual_frames` and
    // `sample_rate`; where they differ the dialog says "頼んだ 128 ではなく、256 で動いて
    // います…".
    /// What 「バッファ ▾」 lists.
    pub buffer_choices: Vec<u32>,
    pub requested_sample_rate: u32,
    /// What 「サンプルレート ▾」 lists.
    pub sample_rate_choices: Vec<u32>,
    pub record_format: RecordFormat,
    pub latency: LatencyView,
    /// The ports of the PC's MIDI that meloet can send to, now.
    pub midi_outs: Vec<OutPortView>,
    /// Where the MIDI clock goes; `None`: nowhere.
    pub midi_clock: Option<MidiClockView>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct StatusView {
    pub message: Option<StatusMessage>,
}

/// Which sentence, and the values to put in it. The wording lives in the screen.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(tag = "id", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum StatusMessage {
    SearchingKeyboard,
    /// No keyboard is heard, and the keyboard input sees why one that is plugged in may not
    /// be: the first of `KeyboardsView::trouble`.
    KeyboardTrouble {
        trouble: KeyboardTroubleView,
    },
    KeyboardFound {
        keyboard: String,
    },
    KeyboardLost {
        keyboard: String,
    },
    /// "出口を{output}にしました。{track} が録音待機になっています。" `track` is the selected one.
    OutputChosen {
        output: String,
        track: Option<TrackRef>,
    },
    OutputNotPlugged {
        output: String,
    },
    OutputMissing {
        output: String,
    },
    BufferFixed {
        actual: u32,
        requested: u32,
        latency_ms: f32,
        latency_ms_at_requested: f32,
    },
    SettingsOpen,
    /// "新しい曲 ・ テンポ {tempo} ・ {signature} ・ {track} が録音待機"
    NewSong {
        tempo_bpm: f64,
        meter_num: u8,
        meter_den: u8,
        track: Option<TrackRef>,
    },
    BandFoldedWindowLow {
        band: Band,
    },
    BandFoldedToOpen {
        opened: Band,
        folded: Band,
    },
    /// A third bottom band was opened; the one opened first was folded (two at most).
    BandFoldedThird {
        opened: Band,
        folded: Band,
    },
    /// The zoom went up to `scale` and the window, in px at 100 %, got too low for `band`.
    BandFoldedScale {
        scale: u16,
        band: Band,
    },
    ScaleDoesNotFit {
        requested: u16,
        kept: u16,
    },
    ScaleWindowGrown {
        scale: u16,
    },
    ScaleLoweredForScreen {
        from: u16,
        to: u16,
    },
    /// PipeWire cannot be reached. meloet connects again by itself when it is back.
    AudioSystemStopped,
    /// A recording was stopped because PipeWire stopped; what was played is in `take`.
    RecordingStoppedAudioSystem {
        take: u32,
    },
    /// A recording was stopped because the chosen output went away.
    RecordingStoppedOutputMissing {
        output: String,
        take: u32,
    },
    /// The keyboard input stopped; meloet is starting it again.
    KeyboardInputStopped,
    /// `beats` is the whole count-in, in clicks of the metronome; how many are left comes
    /// from the telemetry (`countInBeatsLeft`), in step with the clicks heard.
    CountingIn {
        beats: u32,
    },
    Recording {
        track: TrackRef,
        take: u32,
    },
    /// `lap` counts from 1 ("2 周目").
    LoopRecording {
        track: TrackRef,
        from_bar: u32,
        to_bar: u32,
        lap: u32,
    },
    TakeSwitched {
        track: TrackRef,
        clip: String,
        take: u32,
        takes: u32,
    },
    /// The record button was pressed in a song with no tracks.
    NoArmedTrack,
    /// `SelectTrack` with `from_arm` selected another track: "R を押すと 2 ベース に録ります"
    /// (mock R7-Arrange6).
    ArmMoved {
        track: TrackRef,
    },
    /// `ShelfConfirm` made a track: "5 シンセ を足しました。"
    TrackAdded {
        track: TrackRef,
    },
    /// `DeleteTrack`: "3 ドラム を消しました。取り消せます（Mod Z）". The number it had.
    TrackDeleted {
        track: TrackRef,
    },
    /// `ShelfConfirm` in `Replace` mode: "1 ピアノ の音源を エレクトリックピアノ にしました。
    /// 取り消せます（Mod Z）".
    /// `lanes_removed`: the automation lanes of the old instrument's parameters, which went
    /// with it; above 0 the sentence ends "（そのパラメータの帯 2 本も消えました）" (spec 6
    /// 「帯もいっしょに消えた」, 92-19). The same in `InstrumentReplacedSound`, `EffectRemoved`
    /// and `InsertReplaced`.
    InstrumentReplaced {
        track: TrackRef,
        instrument: InstrumentKind,
        lanes_removed: u32,
    },
    /// While a row is auditioned in `NewTrack` mode, in place of the summary: "シンセベース ・
    /// まだトラックには入っていません ・ 入れるには Enter" (mock F4-ShelfAudition).
    AuditionNewTrack {
        instrument: InstrumentKind,
    },
    /// The same in `Replace` mode: "エレクトリックピアノ ・ 1 ピアノ の音源は、まだグランドピアノ
    /// です ・ 入れかえるには Enter". `current`: the instrument the track still has.
    AuditionReplace {
        instrument: InstrumentKind,
        track: TrackRef,
        current: InstrumentKind,
    },
    /// While a sample plays and no row is auditioned: "サンプルを再生中 ・ グランドピアノ。行を
    /// えらぶと、鍵盤でためし弾きできます。"
    SamplePlaying {
        instrument: InstrumentKind,
    },
    /// A key was played on a track whose instrument is still being read, and so was silent:
    /// "グランドピアノを読みこんでいます… 少しだけ待つと、鍵盤で鳴らせます。" Until it is read.
    InstrumentLoading {
        instrument: InstrumentKind,
    },
    UndoPending {
        count: u32,
    },
    /// A number field refused what was typed: "{field}は {range} です。もとの {kept} のままです。"
    ValueRejected {
        field: ValueField,
        kept: String,
        range: Option<String>,
    },
    /// A number out of range was put at the nearest end (`WorkspaceCommand::ClampValue`):
    /// "ベロシティは 1〜127 なので、127 にしました。" `value` as shown.
    ValueClamped {
        field: ValueField,
        value: String,
        range: Option<String>,
    },
    /// `NotesCommand::MatchVelocity`: "3 ノートのベロシティを 100 にそろえました。"
    VelocityMatched {
        count: u32,
        value: u8,
    },
    /// `NotesCommand::MatchLength`: "3 ノートの長さを 0.240 にそろえました。" `value` in ticks; the
    /// screen writes it as the note list does.
    LengthMatched {
        count: u32,
        value: u64,
    },
    /// `MoveClips` without `copy` did nothing, as a clip would overlap one outside the group
    /// "ほかのクリップと重なるので、動かしませんでした。"
    ClipsNotMoved,
    /// `PasteClips` did nothing for the same reason: "ほかのクリップと重なるので、貼りつけませんでした。"
    ClipsNotPasted,
    /// `DuplicateClips`, or `MoveClips` with `copy` (Alt + drag), did nothing for the same
    /// reason: "ほかのクリップと重なるので、複製できませんでした。"
    ClipsNotDuplicated,
    /// The write tool outside the clip, where the clip cannot grow as it would overlap the clip
    /// next to it: "ほかのクリップと重なるので、書けませんでした。"
    NotesNotWritten,
    /// A note's edge dragged outside the clip, where the clip cannot grow for the same reason:
    /// "ほかのクリップと重なるので、長さを変えられませんでした。"
    NotesNotResized,
    /// A row of the parameters panel is chosen (`SelectedInsert::row`), in place of the
    /// summary and also while playing: "ループ 5–9 ・ A リバーブの「響きの長さ」をえらんでいます"
    /// The screen names the strip, the effect and the parameter.
    ParamSelected {
        loop_bars: Option<BarSpan>,
        insert: InsertRef,
        effect: EffectKind,
        param: u32,
    },
    /// The same for a row of a plugin (`SelectedPlugin::row`): "1 ピアノ ・ Surge XT の
    /// 「Macro 1」をえらんでいます". `plugin` and `param` are the names the plugin gives; the
    /// screen names the strip from `slot`.
    PluginParamSelected {
        loop_bars: Option<BarSpan>,
        slot: PluginSlotRef,
        plugin: String,
        param: String,
    },
    /// `EffectsCommand::TypeParam` put the value at an end of its range (spec 6 「打ちこんだ値が
    /// はみ出した」): "レシオは 1〜20 なので、20 : 1 にしました。"
    ParamClamped {
        to: ParamEnd,
    },
    // The inserts (spec 6, 86-9). The screen names the strip from `insert.strip` or `strip`
    // ("2 ベース", "A リバーブ", "マスター") and writes "インサート 2" from `insert.slot` + 1.
    /// `ShelfConfirm` in `InsertEffect` mode: "2 ベース のインサート 2 に リバーブ を入れました。"
    EffectInserted {
        insert: InsertRef,
        effect: EffectName,
    },
    /// `RemoveEffect`: "2 ベース のインサート 1 の コンプレッサー を外しました。取り消せます
    /// （Mod Z）". The slot and the effect it held.
    EffectRemoved {
        insert: InsertRef,
        effect: EffectName,
        lanes_removed: u32,
    },
    /// `MoveInsert`: "2 ベース のインサートを並べかえました（EQ 4 バンド → コンプレッサー）。"
    /// `order`: the effects of the strip as they are now, top first, empty slots left out.
    InsertsReordered {
        strip: StripRef,
        order: Vec<EffectName>,
    },
    /// `ShelfConfirm` in `ReplaceEffect` mode: "2 ベース のインサート 1 を EQ 4 バンド に入れかえ
    /// ました。取り消せます（Mod Z）". `effect`: the new one.
    InsertReplaced {
        insert: InsertRef,
        effect: EffectName,
        lanes_removed: u32,
    },
    /// `ToggleBypass`: "2 ベース の コンプレッサー をとばしました。", with `bypassed` false
    /// "…をもどしました。"
    EffectBypassed {
        insert: InsertRef,
        effect: EffectName,
        bypassed: bool,
    },
    // The plugin windows (spec 6). In the two sentences about one window 「（名前）」 is the
    // place and the plugin, "1 ピアノ ・ Surge XT" (mock F-ParamMany): the screen names the
    // strip from `slot`, and writes `name` alone for the plugin the shelf auditions (`None`).
    /// A window was asked for (`OpenPluginWindow`, `SelectInsert`, `SelectInstrument`) and is
    /// not up after 0.2 s: "1 ピアノ ・ Surge XT の窓をひらいています…". Until it is up, or the
    /// plugin gives up.
    PluginWindowOpening {
        name: String,
        slot: Option<PluginSlotRef>,
    },
    /// A window came up that does not fit the screen: "1 ピアノ ・ Surge XT の窓がひらいて
    /// います（1597×995 ・ この画面より大きい窓です）。パラメータは右でも動かせます。"
    PluginWindowLarge {
        name: String,
        slot: Option<PluginSlotRef>,
        width: u32,
        height: u32,
    },
    /// A plugin window came up and is the only one open (spec 6, 91-2): "Surge XT の窓が
    /// ひらいています". `name` is the plugin's alone.
    PluginWindowOpen {
        name: String,
    },
    /// A plugin window came up and others are open too (user): "プラグインの窓が
    /// 2 つひらいています". `count`: the windows open now, this one with them; 2 or more.
    PluginWindowsOpen {
        count: u32,
    },
    /// A window was asked for and the plugin could not put it up (spec 6, 91-1): "Surge XT
    /// の窓をひらけませんでした。パラメータの欄では動かせます。" `name` is the plugin's alone.
    PluginWindowFailed {
        name: String,
    },
    /// The mixer was opened while insert slots are passed by (user):
    /// "4 パッド の MVerb をとばしています ・ 3 ドラム の Brick EQ は止まって
    /// います（音は、その枠をとばして流しています）". Said once as the mixer opens, and only when
    /// one of the two lists is not empty. The slots in the mixer's order (tracks, returns,
    /// master; top first), the bypassed ones first.
    MixerPassesBy {
        bypassed: Vec<NamedInsert>,
        stopped: Vec<NamedInsert>,
    },
    /// `EffectsCommand::TypeParam` with a text that does not read as a value (spec 6 「数字として
    /// 読めない」): "しきい値は数字で打ちます。もとの −24.0 dB のままです。" The screen names the
    /// parameter from `param` (its table for an effect that comes with meloet, the plugin's
    /// `ParamTable` row otherwise). `kept`: for an effect that comes with meloet the value
    /// as a plain number in the parameter's own unit, which the screen writes as the row
    /// does; for a plugin the plugin's own text of the value (`ParamRow::text`; the number
    /// with two decimals when the plugin gives no text, empty when it tells no value).
    ParamRejected {
        param: ParamRef,
        kept: String,
    },
    /// A plugin whose window meloet cannot open yet was selected (`PluginWindowKind::NotYet`):
    /// "ループ 5–9 ・ Mossy Verb の窓はまだひらけません。パラメータは右で動かせます"
    /// `name` is the plugin's alone.
    PluginWindowNotYet {
        loop_bars: Option<BarSpan>,
        name: String,
    },
    /// The left of the status line when nothing else is to be said: "ループ 5–9" when the loop
    /// is on, "選択なし" when nothing is selected, joined by " ・ ". `notes` while notes of the
    /// piano roll are selected ("選択 3 ノート ・ D4 E4 F4 ・ クオンタイズ済み…");
    /// `nothing_selected` is false then.
    Summary {
        loop_bars: Option<BarSpan>,
        nothing_selected: bool,
        notes: Option<NoteSelection>,
    },
    /// The write tool on a key outside the scale while the scale is locked: "D# は C メジャー
    /// の外の音です（スケール固定 ・ オン）" (spec 6). The screen names the key without its
    /// octave.
    OutOfScale {
        key: u8,
        root: u8,
        mode: ScaleMode,
    },
    /// Spec 6 「クオンタイズをかけた」: "クオンタイズ 1/16（75 %）を 3 ノートに。うすい枠が、そろえる前の位置。"
    /// `division` and `triplet` as in `Grid`.
    Quantized {
        division: u16,
        triplet: bool,
        strength: u8,
        count: u32,
    },
    /// "なおすためのファイルから戻しました ・ まだ保存していません".
    Recovered,
    /// "戻した変更をすてて、最後に保存した形にしました。取り消せます（Mod Z）".
    RecoveryDiscarded,
    /// "なおすためのファイルが読めませんでした ・ 最後に保存した曲をひらいています", or with
    /// `saved_song` false "… ・ 新しい曲をひらいています".
    RecoveryUnreadable {
        saved_song: bool,
    },
    /// A scan that shows no count (from the second start on, a place added) found new
    /// plugins: "新しいプラグインが 3 個見つかりました。棚の「あとから入れたもの」に入れました。"
    PluginsFound {
        count: u32,
    },
    /// The first scan, or `RescanPlugins`, is over: "スキャンが終わりました ・ 667 個を棚に入れ
    /// ました。4 個は調べている途中で止まったので、入れていません。meloet と曲は無事です。" with
    /// the button "止まった 4 個を見る" (`PluginsCommand::OpenScanStopped`). The numbers of
    /// `ScanView::Finished`.
    ScanFinished {
        added: u32,
        stopped: u32,
    },
    /// `RetryStoppedPlugin` and the bundle read: "Granular Fog を、もう一度ためしました。今度は
    /// 入りました。" `name` is `StoppedPluginView::name`.
    ScanRetryAdded {
        name: String,
    },
    /// `RetryStoppedPlugin` and it stopped again: "Granular Fog は、また止まりました。棚には
    /// 入れません。"
    ScanRetryStopped {
        name: String,
    },
    /// The dialog is up (mock F5-ScanStopped): "スキャンで止まったプラグイン をひらいています".
    ScanStoppedOpen,
    /// A plugin's host process answered no more (spec 6 「プラグインが止まった」): "（名前）が
    /// 止まりました ・ （トラック）。曲のほかの部分は動いています。音はこの枠をとばして流して
    /// います。パラメータの値は残っています。" with "もう一度読みこむ" (`PluginsCommand::ReloadPlugin`)
    /// and "外す" (`PluginsCommand::RemovePlugin`). The screen names the strip from `slot`.
    PluginStopped {
        name: String,
        slot: PluginSlotRef,
    },
    // 「あとから入れたもの」. The five below say for an SF2 preset or a plugin what
    // `AuditionNewTrack`, `AuditionReplace`, `SamplePlaying`, `InstrumentReplaced` and
    // `InstrumentLoading` say for a sound that comes with meloet; with `SoundName::Builtin`
    // they are the same sentence.
    /// "Surge XT ・ まだトラックには入っていません ・ 入れるには Enter" (mock
    /// F5-PluginAudition), "Clean Guitar ・ FluidR3_GM.sf2 ・ まだトラックには…" (mock
    /// F5-SF2Shelf).
    AuditionNewTrackSound {
        sound: SoundName,
    },
    AuditionReplaceSound {
        sound: SoundName,
        track: TrackRef,
        current: SoundName,
    },
    SamplePlayingSound {
        sound: SoundName,
    },
    InstrumentReplacedSound {
        track: TrackRef,
        sound: SoundName,
        lanes_removed: u32,
    },
    /// A key was played on a track whose sound is still being read.
    SoundLoading {
        sound: SoundName,
    },
    /// The selected plugin is being read (`ShelfView::loading_sound`): "Surge XT を読みこんで
    /// います… ・ やめるには Esc" (mock F5-PluginLoading).
    PluginLoading {
        name: String,
    },
    /// Files are held over the window (`WorkspaceView::file_drop`): "SF2 のファイルを持って
    /// きています".
    Sf2Dragging,
    /// Files are held over the window and none of them is an SF2 file (spec 6): "SF2 では
    /// ないファイルを持ってきています（足せません）".
    NotSf2Dragging,
    /// "FluidR3_GM.sf2 を足しました。音色 128 ・ ドラムのキット 9": the presets of the file that
    /// are no drum kits, and its drum kits. `skipped`: of the files let go of with it, those
    /// not added (no SF2 file, or one that did not read): "1 つは SF2 ではないので、足して
    /// いません。" follows when it is not 0 (spec 6 「SF2 をいくつも足した」).
    Sf2Added {
        file: String,
        presets: u32,
        kits: u32,
        skipped: u32,
    },
    /// More than one SF2 file of the files let go of over the window were added, in the order
    /// they were held (spec 3, 89-10): "SF2 を 2 つ足しました（FluidR3_GM.sf2 ほか 1 つ）。1 つ
    /// は SF2 ではないので、足していません。" `first`: the first one added. `skipped` as for
    /// `Sf2Added`.
    Sf2AddedMany {
        added: u32,
        first: String,
        skipped: u32,
    },
    /// "FluidR3_GM.sf2 は読めませんでした。ファイルがこわれているか、SF2 ではないかもしれません。"
    Sf2Unreadable {
        file: String,
    },
    /// A Kontakt instrument (.nki) was let go of over the window, or picked in the window of
    /// 「SF2 を足す…」 or 「SFZ を足す…」; it is not read: "Kontakt の音色（.nki）は、meloet では
    /// 読めません。…" (user).
    KontaktInstrument,
    /// A song was opened that uses an SF2 file this PC does not have: "曲で使っている
    /// FluidR3_GM.sf2 が見つかりません。2 本のトラックはサイン波で鳴らしています。" The first
    /// such file; the shelf has a notice for each (`ShelfView::missing`).
    Sf2Missing {
        file: String,
        tracks: u32,
    },
    /// A song was opened whose tracks use sounds of the pack this PC does not have: "音の素材
    /// が見つからないので、4 本のトラックをサイン波で鳴らしています。"
    SoundsMissing {
        tracks: u32,
    },
    /// A song was opened that uses a plugin this PC does not have as the instrument of
    /// `tracks` tracks: "曲で使っている Surge XT が見つかりません。1 本のトラックはサイン波で
    /// 鳴らしています。" The first such plugin.
    PluginMissing {
        name: String,
        tracks: u32,
    },
    /// A plugin this PC has did not load as the instrument of `tracks` tracks of the song,
    /// which sound as the sine wave (spec 3, 89-12): "曲で使っている Surge XT を読みこめません
    /// でした。1 本のトラックはサイン波で鳴らしています。"
    PluginUnreadable {
        name: String,
        tracks: u32,
    },
    /// 「外す」 on the stopped plugin that was a track's instrument (spec 3, 89-5): "5 Surge XT
    /// の音源を外しました。サイン波で鳴らします。取り消せます（Mod Z）".
    InstrumentPluginRemoved {
        track: TrackRef,
    },
    // In the six below, `bar` and `beat` are as shown (from 1), and bar 1 beat 1 is the
    // song's head.
    /// A tempo point with a ramp to the next point is selected (spec 6): "5 小節目の変更をえら
    /// んでいます ・ 104.00 から 9 小節目の 120.00 へ、だんだん速く". On the last point, whose
    /// ramp does nothing, `TempoPointSelected` is said.
    TempoRampSelected {
        bar: u32,
        beat: u32,
        tempo_bpm: f64,
        to_bar: u32,
        to_beat: u32,
        to_tempo_bpm: f64,
    },
    /// A tempo point without a ramp is selected: "5 小節目の変更をえらんでいます ・
    /// 120.00".
    TempoPointSelected {
        bar: u32,
        beat: u32,
        tempo_bpm: f64,
    },
    /// A meter change is selected: "9 小節目の変更をえらんでいます ・ 3/4".
    MeterChangeSelected {
        bar: u32,
        meter_num: u8,
        meter_den: u8,
    },
    /// `AddMarker` (spec 6): "マーカー 4 を足しました。名前を打って Enter".
    MarkerAdded {
        name: String,
    },
    /// `SetTempo` in a song with tempo points changed this one: "5 小節目の変更を
    /// 120.00 にしました。"
    TempoPointSet {
        bar: u32,
        beat: u32,
        tempo_bpm: f64,
    },
    /// `SetMeter` in a song with meter changes changed this one: "9 小節目の変更を 3/4
    /// にしました。"
    MeterChangeSet {
        bar: u32,
        meter_num: u8,
        meter_den: u8,
    },
    /// Mod Z (spec 6): "「ノートを動かす」を取り消しました（3 ノート）。やりなおすには Mod
    /// Shift Z". With `StepWhat::None` the brackets are left out.
    Undone {
        name: StepName,
        what: StepWhat,
    },
    /// Mod Shift Z (spec 6): "「ノートを動かす」をやりなおしました（3 ノート）。"
    Redone {
        name: StepName,
        what: StepWhat,
    },
    /// `HistoryJump` (spec 6): "11 手目「マーカーを足す」まで戻しました（5 手）。" `index` and
    /// `name`: the row that is 「いまここ」 now; `steps`: how many steps were undone, or
    /// with `forward` redone.
    HistoryJumped {
        index: u32,
        name: StepName,
        steps: u32,
        forward: bool,
    },
    /// Mod Z with no step to undo (spec 6): "取り消せる手がありません。"
    NothingToUndo,
    /// 「● 書く」 is on and the song plays (spec 6): "1 ピアノ ・ 音量を書いています（● 書く ・
    /// 止めるとオフに戻ります）".
    AutomationWriting {
        track: TrackRef,
        target: LaneName,
    },
    /// A hand moved what a lane moves (spec 6): "4 パッド の音量を手で動かしたので、オート
    /// メーションを休ませました。「もどす」で線のとおりに戻ります".
    AutomationRested {
        track: TrackRef,
        target: LaneName,
    },
    /// 「もどす」 (spec 6): "4 パッド の音量を、オートメーションのとおりに戻しました。"
    AutomationRestored {
        track: TrackRef,
        target: LaneName,
    },
    /// The mixer was opened and the faders of these tracks are moved by lanes that do not
    /// rest: "1 ピアノ と 4 パッド の音量は、オートメーションで動いて
    /// います". Not said when `MixerPassesBy` is.
    AutomationMoving {
        tracks: Vec<TrackRef>,
        /// The master's fader too (named after the tracks).
        master: bool,
    },
    /// Mod Shift Z with no step to redo (not in spec 6; after `NothingToUndo`):
    /// "やりなおせる手がありません。"
    NothingToRedo,
    // Protocol 23 (spec 6, the sentences of the tenth edition).
    /// `SelectInstrument` on a sound with no parameters: "グランドピアノには、動かせる
    /// パラメータがありません" (spec 6 「動かせるパラメータがない」, 19-A).
    NoParams {
        sound: SoundName,
    },
    /// `AddVocalTrack`: "6 歌 を足しました ・ 入口 1 から録ります ・ 歌のトラックの ● は、
    /// 選んでいなくても自分でつけます".
    VocalTrackAdded {
        track: TrackRef,
        input: VocalInput,
    },
    /// "音の入口がありません。マイクをつなぐか、音の設定で入口をえらんでください。" with
    /// 「音の設定…」: a vocal track was added, selected or armed, or R was pressed with one
    /// armed, and there is no input.
    NoInput,
    /// "自分の声が少し遅れて聞こえます（いまは 13 ms）。スピーカーだと…": the first time a
    /// monitor is turned on. `latency_ms`: how late the voice comes out, `None` while the
    /// audio is not running (the screen leaves the bracket out).
    MonitorFirstOn {
        latency_ms: Option<f32>,
    },
    /// "マイクの音が大きすぎます（0 dB に届きました）。…": the input of an armed or selected
    /// vocal track reached 0 dB.
    MicTooLoud,
    /// Not sent: the piano roll opens on vocal tracks too. Kept so that the
    /// shape of `StatusMessage` stays as it is.
    VocalHasNoPianoRoll,
    /// Recording with vocal tracks, in place of `Recording` and `LoopRecording`. With `keys`
    /// "● 録音中 ・ 1 ピアノ（鍵盤）と 6 歌（入口 1）に録っています ・ 止めるには Space",
    /// without "● 録音中 ・ 6 歌（入口 1）・ モニター オン ・ 止めるには Space". `vocals` is
    /// never empty, in the order of the tracks. `monitor`: one of them is heard through
    /// meloet.
    RecordingVocals {
        keys: Option<TrackRef>,
        vocals: Vec<VocalRef>,
        monitor: bool,
    },
    /// While the dialog 「遅れを測る」 is up: "「遅れを測る」のダイアログをひらいています"
    /// (mock F7-Latency).
    LatencyMeasureOpen,
    /// A song was opened and `count` of its audio files are not found: "曲で使っている音の
    /// ファイルが 2 つ見つかりません。そのクリップは鳴りません。" (spec 6).
    AudioMissing {
        count: u32,
    },
    /// `ArrangeCommand::SplitClips`: "歌 テイク 1 を 7. 1. 0000 で切りました。" `name`: the clip, the
    /// first in the order of the tracks when `count` clips were cut.
    ClipSplit {
        name: String,
        tick: u64,
        count: u32,
    },
    /// Audio files were brought in: "ドラム.wav を入れました（6 歌 ・ 5. 1. 0000）。" `file`,
    /// `track` and `tick`: the first of the `count` clips made. `skipped`: files that were
    /// with them and are not audio that reads.
    AudioImported {
        file: String,
        track: TrackRef,
        tick: u64,
        count: u32,
        skipped: u32,
    },
    /// "「声.aac」は読めません（読めるのは wav ・ mp3 ・ flac ・ ogg）。": nothing was brought in.
    /// `file`: the first that did not read.
    AudioUnreadable {
        file: String,
    },
    /// Files with audio among them are held over the window: "音のファイルを 8 つ持ってきて
    /// います ・ 左に落とすと別々のトラック、右に落とすと 1 本にならべる" (spec 6); the second
    /// half only for two or more. `sf2`: SF2 files among them, which go to the shelf.
    AudioDragging {
        audio: u32,
        sf2: u32,
    },
    /// `AudioCommand::FindSourceTempo` found a tempo and set it (spec 6 「この音のテンポを
    /// さがした」): "この音のテンポは 120.00 くらいです（さがした数を入れました）。", with
    /// `same` "…くらいです（いまの数と同じです）。": the audio had that tempo already. `name`:
    /// the clip. `bars`: how many bars the audio was taken to be (1, 2, 4 or 8).
    SourceTempoFound {
        name: String,
        bpm: f64,
        bars: u8,
        same: bool,
    },
    /// `AudioCommand::FindSourceTempo` found none: the audio is no 1, 2, 4 or 8 bars at a tempo
    /// from 60 to 180. "この音のテンポは見つかりませんでした。数を打ちこんでください。"
    SourceTempoNotFound {
        name: String,
    },
    /// The dialog is up (mock F7-Export): "「書き出し」のダイアログをひらいています".
    ExportDialogOpen,
    // Protocol 27 (spec 6, the sentences of the twelfth edition).
    /// The input of the vocal recording went away (spec 6 「入口が抜けた」): "入口 1（USB マイク）
    /// が抜けました。録音を止めました。録れた所までは残しています。" `input`: the channels the
    /// first vocal track that was recording took; `device`: the PC's name of the input.
    InputLost {
        input: VocalInput,
        device: String,
    },
    /// Said as the recording stops, when the input skipped (spec 6 「録っている間に音が
    /// とぎれた」): "録っている間に音が 3 回とぎれました（PC がいそがしかったため）。…"
    /// `count`: `RecordingFaults::gaps` + `dropped` of the recording.
    RecordingGaps {
        count: u32,
    },
    /// `AudioCommand::FindAudio` took the chosen file (spec 6 「さがして見つけた」): "歌 テイク
    /// 1.wav を見つけました。2 つのクリップがまた鳴ります。" `file`: the name the song looks
    /// for; `clips`: the clips that play it.
    AudioFound {
        file: String,
        clips: u32,
    },
    /// `AudioCommand::FindAudio` and the chosen file has another sample rate or count of channels
    /// (spec 6 「さがしたファイルが合わない」): "えらんだファイルは使えません（サンプルレートか
    /// チャンネルの数がちがいます）。" Nothing was copied.
    AudioFoundMismatch,
    /// A file brought in is audio of a kind meloet reads and does not read (spec 6 「こわれた
    /// ファイル ・ 3 チャンネル以上」): "「声.wav」はこわれているので読めません。" In place of
    /// `AudioUnreadable` for such a file.
    AudioBroken {
        file: String,
    },
    /// The same for a file of three channels or more: "「8ch.wav」は 3 チャンネル以上なので
    /// 読めません（読めるのはモノとステレオ）。"
    AudioTooManyChannels {
        file: String,
    },
    /// While saving copies audio files into the song's folder (spec 6 「保存で音を写して
    /// いる」): "保存しています ・ 音のファイルを写しています 3 / 12（80 / 240 MB）". `done` of
    /// `total` files, `done_bytes` of `total_bytes`. Sent at most 4 times a second; the next
    /// message takes its place when the save is over.
    SavingAudio {
        done: u32,
        total: u32,
        done_bytes: u64,
        total_bytes: u64,
    },
    /// Audio of a vocal clip did not come from the disk in time and was not heard (spec 6
    /// 「ディスクが間に合わない」): "音のファイルを読むのが間に合わず、歌が少し切れました
    /// （ディスクがいそがしかったため）。" Said once as it happens, then not again until the song
    /// has stopped.
    DiskTooSlow,
    /// The band asks for the pack (mock F8-PackAsk): "音の素材がまだありません ・ いまはサイン波
    /// で鳴ります". While `SoundsView::ask`.
    PackAsking,
    /// An instrument's sound came and sounds now, and more are coming (spec 3, 45-A):
    /// "グランドピアノ が鳴るようになりました ・ のこりの音色を取っています".
    SoundReady {
        instrument: InstrumentKind,
    },
    /// The last file came (spec 6 「音の素材が取れた」): "音の素材をぜんぶ取りました。31 の
    /// 音色が鳴ります。" `count`: `SoundsView::have`.
    PackFetched {
        count: u32,
    },
    /// The fetch stopped (spec 6 「音の素材 ・ つながっていない」 「… ・ とちゅうで切れた」
    /// 「… ・ ディスクがいっぱい」 「… ・ こわれていた」), with the button of the row (「もう一度」
    /// or 「続きから」, `ShelfCommand::FetchPack`). The numbers of `PackFetchView::Failed`.
    PackFailed {
        failure: PackFailure,
        done_bytes: u64,
        total_bytes: u64,
    },
    /// Once, at the start that found it (spec 6 「音の素材 ・ 新しい包み」): "音の素材の新しい
    /// 包みがあります（12 MB）。" with 「取りにいく」 (`ShelfCommand::FetchPack`).
    NewPack {
        bytes: u64,
    },
    // Protocol 31. The sentences not in the spec follow the words of the
    // ones above (docs/spec/7-readings.md).
    /// `NotesCommand::ScaleVelocity`.
    VelocityScaled {
        count: u32,
        percent: u16,
    },
    /// `NotesCommand::RampVelocity`.
    VelocityRamped {
        count: u32,
        from: u8,
        to: u8,
    },
    /// `NotesCommand::RandomVelocity`.
    VelocityRandomized {
        count: u32,
        amount: u8,
    },
    /// `NotesCommand::Legato`.
    NotesLegato {
        count: u32,
    },
    /// 「トラックを複製」 (and every other way of adding a track): the song has as many tracks as meloet can
    /// hold (1024), so nothing was added.
    TooManyTracks,
    /// `AudioCommand::NormalizeClips`: the volume of `count` clips stopped at an end of
    /// `CLIP_GAIN_MIN_DB..=CLIP_GAIN_MAX_DB` short of −1.0 dBFS.
    NormalizeLimited {
        count: u32,
    },
    /// `AudioCommand::NormalizeClips`: `count` clips are silent, and nothing was done to them.
    NormalizeSilent {
        count: u32,
    },
    /// `AudioCommand::ReverseClips`: the tempo of the audio of `count` clips changes along it,
    /// so they were put in not following the song's tempo.
    ReverseFollowOff {
        count: u32,
    },
    /// Once a run, while stopped: "新しい版 0.3.0 があります" with 「ページをひらく」
    /// (`WorkspaceCommand::OpenReleasePage`) and 「あとで」 (`WorkspaceCommand::DismissNewVersion`).
    NewVersion {
        version: String,
    },
    // Protocol 32.
    /// `TransportCommand::KeepPlayed` with no note to keep: 「残せる演奏がありません」.
    NothingToKeep,
    /// While 「キーで弾く」 is on: 「キーで弾く：オン。1文字のショートカットは止まっています。
    /// Z ／ X でオクターブ、Esc でやめる」 (and that keys do not sound while the input method
    /// is on).
    TypedKeysOn,
    /// `NotesCommand::AddPattern` where a bar is not 4/4: 「4/4 のところにだけ置けます」.
    PatternNeedsFourFour,
    /// `EffectsCommand::SavePreset` wrote over the preset of that name.
    PresetOverwritten {
        name: String,
    },
    /// `EffectsCommand::ApplyPreset` left `count` parameters as they were: lanes move them.
    PresetLanesKept {
        count: u32,
    },
    /// `EffectsCommand::SavePreset` with `PRESETS_PER_EFFECT` presets of that effect already:
    /// nothing was kept.
    TooManyPresets {
        effect: EffectKind,
    },
    /// Once a play, after it was found while playing (after the recording when
    /// recording): with `limiter`, 「音が大きすぎます。リミッターがずっと 6 dB おさえています」
    /// (`by_db`: the mean reduction of the master's limiter over the last 4 s); without,
    /// 「音が大きすぎます。マスターが 2.1 dB 越えています」 (`by_db`: the largest overshoot of
    /// 0 dBFS). `lower_db` is `by_db` rounded up into 1..=12, for the button
    /// 「全部のトラックを 6 dB 下げる」 (`MixerCommand::LowerAllTracks`); and 「閉じる」
    /// (`MixerCommand::DismissTooLoud`).
    TooLoud {
        by_db: f32,
        lower_db: u8,
        limiter: bool,
    },
    /// The picture chosen for 「曲の情報」 is more than `EXPORT_PICTURE_MAX_BYTES`; it was
    /// not taken. `file`: its name, without its folder.
    ExportPictureTooLarge {
        file: String,
    },
    /// The picture chosen is not a png or a jpg that reads; it was not taken.
    ExportPictureUnreadable {
        file: String,
    },
    /// `AudioCommand::NormalizeClips` / `ReverseClips`: the audio of `count` clips could not be
    /// read or written, and nothing was done to them.
    ClipWorkFailed {
        count: u32,
    },
    // Protocol 33.
    /// A row of the knobs is chosen (`SoundKnobsView::row`), as `ParamSelected`: "1 ピアノ ・
    /// 「明るさ」をえらんでいます".
    SoundKnobSelected {
        loop_bars: Option<BarSpan>,
        track: TrackRef,
        knob: SoundKnob,
    },
    /// While 「モノで聞く」 is on: 「モノで聞いています」. Said when it is turned on and
    /// again in place of the summary while it stays on.
    MonoListening,
    /// The song would pass its limit (`MAX_TICK`): nothing was done.
    SongTooLong,
    /// The audio was put on its new track (`track`).
    Bounced {
        track: TrackRef,
    },
    /// `AudioCommand::CancelBounce`: nothing was made.
    BounceCancelled,
    /// The job could not make the audio: nothing was made.
    BounceFailed {
        reason: ExportFailure,
    },
    /// The track the audio was made from was deleted meanwhile: the audio was thrown
    /// away.
    BounceGone,
    /// Not now: an export, the AI link's export or another bounce runs, or the export
    /// dialog is open (one background job at a time).
    BounceBusy,
    /// `AudioCommand::BounceTrack` on a track with no clip.
    NothingToBounce,
    /// `ExportCommand::OpenExport` while a bounce runs: the dialog does not open.
    ExportWaitsForBounce,
    /// 「● 書く」 of the master's lane is on and the song plays, as `AutomationWriting`.
    MasterAutomationWriting,
    /// The master's fader was moved by hand, as `AutomationRested`.
    MasterAutomationRested,
    /// 「もどす」 of the master's lane, as `AutomationRestored`.
    MasterAutomationRestored,
    /// `AutomationCommand::AddFadeOut` in a song with no clip: there is no end to fade to.
    FadeOutNoClips,
    // Protocol 38.
    /// The files of the vocal tracks could not be made as a recording started: "歌を録れません。
    /// 作業の場所に書けません。" With `keys`, the keys are recorded all the same: "…鍵盤はこのまま
    /// 録ります。" A recording of vocal tracks alone was stopped.
    VocalsNotRecorded {
        keys: bool,
    },
    /// A recording was stopped because its files could not be written on; what was recorded
    /// is kept. "ディスクに書けなくなったので、録音を止めました。録れた所までは残しています。",
    /// "音のファイルがいちばん大きい所まで来たので、…"
    RecordingStoppedDisk {
        reason: DiskStop,
    },
    /// A file brought in, or found by 「さがす…」, reads and could not be copied into the work
    /// place: "「声.wav」を入れられませんでした。作業の場所に書けません。" Nothing was brought in.
    AudioNotCopied {
        file: String,
    },
    // Protocol 40.
    /// `NotesCommand::AddPattern` left out `count` notes on keys the kit does not have:
    /// 「{count} つの音は、この音源にないキーなので書きませんでした。」
    PatternKeysMissing {
        count: u32,
    },
    /// `PluginsCommand::KeepPluginFavorite` kept the plugin: 「「（名前）」をお気に入りに残しました」.
    PluginFavoriteKept {
        name: String,
    },
    /// 「鍵盤のつまみを回してください（Esc でやめる）」, while `KeyboardsView::knob_learning`.
    KnobLearning,
    /// The knob that was turned is tied: 「つまみを割り当てました：CC 21 → 2 歌 の音量」.
    KnobTied {
        tie: KnobTieName,
    },
    /// While the 「参考曲」 toggle is on: 「大きさをそろえて聞いています（−3.1 dB）」 with
    /// `gain_db`; `None` while the song's loudness is not measured yet. In place of the
    /// summary while it stays on.
    ReferenceMatched {
        gain_db: Option<f32>,
    },
    /// 「参考曲が見つかりません」: the file the song names is not there.
    ReferenceMissing {
        file: String,
    },
    /// The file is there and does not read as audio.
    ReferenceUnreadable {
        file: String,
    },
    /// `MixerCommand::SetVoicePreset`: the chain and the person's inserts do not fit in the slots;
    /// `free` more slots are to be emptied. Nothing changed.
    VoiceNoRoom {
        free: u8,
    },
    /// `WorkspaceCommand::ExportSettings` wrote the file: 「設定を書き出しました」.
    SettingsExported,
    /// It could not write it: 「設定を書き出せませんでした」.
    SettingsNotExported,
    /// `WorkspaceCommand::ImportSettings` took the file in: 「設定を読み込みました」.
    SettingsImported,
    /// The file does not read, or is not a meloet settings file: 「設定のファイルを読めません
    /// でした」. Nothing changed.
    SettingsUnreadable,
    /// A MIDI file went in: `tracks` keys tracks with `notes` notes (`SongCommand::ImportMidi`).
    MidiImported {
        file: String,
        tracks: u32,
        notes: u32,
    },
    /// The file is not a standard MIDI file meloet reads (format 2, SMPTE time, broken,
    /// larger than 8 MiB). Nothing changed.
    MidiUnreadable {
        file: String,
    },
    /// The file has no notes. Nothing changed.
    MidiNoNotes {
        file: String,
    },
    /// The file has more than `max` notes. Nothing changed.
    MidiTooManyNotes {
        file: String,
        max: u32,
    },
    /// MIDI files and no audio files are held over the window (`FileDropView::midi`).
    MidiDragging,
    /// `TimelineCommand::ReadChords` found no chord in the track's notes.
    NoChordsRead,
    /// Two or more MIDI files and no audio or SF2 files are held over the
    /// window; letting go puts nothing in (user).
    MidiManyDragging,
    /// `KeysCommand::ToggleKeysArm` on one track more than `max`.
    TooManyArmedKeys {
        max: u8,
    },
    /// Recording to `count` tracks (two or more), one of them a keys track that is not the
    /// keys target, in place of `Recording`, `LoopRecording` and `RecordingVocals`:
    /// "● 録音中 ・ 3 本に録っています ・ 止めるには Space".
    RecordingTracks {
        count: u32,
    },
    /// `MixerCommand::SetFolderOutput`: the bus would get its own sound back, so its output stays
    /// as it was.
    OutputLoop,
    /// `MixerCommand::AddReturn`: the song has `MAX_RETURNS` returns already.
    TooManyReturns,
    /// `TracksCommand::SetFrozen` with `on` on a track that cannot be frozen.
    FreezeBlocked {
        why: FreezeBlocked,
    },
    /// An intent would have changed what a frozen track sounds like (its notes, its sound,
    /// its inserts or their lanes): nothing changed.
    FrozenTrack {
        track: TrackRef,
    },
    /// The baked sound of a frozen track could not be made: the track stays frozen in the
    /// song and goes on sounding through its instrument and its inserts.
    FreezeFailed {
        track: TrackRef,
    },
    /// A song was opened whose baked sounds were not found for `count` frozen tracks: those
    /// are not frozen any more (the song has unsaved changes).
    FrozenLost {
        count: u32,
    },
    /// The baked sounds of `count` tracks that are not frozen stand in from now on.
    StoodIn {
        count: u32,
        why: StandInWhy,
    },
    /// The trial of a material did not sound: the file does not read (any more).
    MaterialUnreadable {
        file: String,
    },
    /// `ShelfCommand::AddMaterialFolder`: the shelf has `max` folders already.
    TooManyMaterialFolders {
        max: u32,
    },
    /// A material whose bytes are not on this PC (`MaterialView::online_only`) is tried or
    /// placed: Windows fetches it as it is read.
    MaterialOnlineOnly,
    /// `AudioCommand::EvenLevel` found no sung words in the clip (silence, or too short).
    /// Nothing changed.
    LevelNoWords {
        clip: String,
    },
    /// `AudioCommand::EvenLevel` could not read the clip's audio, or could not render the
    /// accompaniment. Nothing changed.
    LevelFailed {
        clip: String,
    },
    /// `AudioCommand::EvenLevel` wrote its line: `words` words were evened.
    LevelEvened {
        clip: String,
        words: u32,
    },
    /// The audio of `ShelfCommand::MakeSampler` (the clip's or the file's name) did not read, or
    /// is not there: no sound was made.
    SamplerUnreadable {
        name: String,
    },
    /// 「拍で切る」 found no beat in the audio: it was cut at its onsets.
    SamplerNoBeat,
    // Removing sounds added later
    /// `ShelfCommand::RemoveAddedFile` removed the file of this name; `tracks` tracks of the open
    /// song used it and sound as the sine wave now.
    AddedFileRemoved {
        name: String,
        tracks: u32,
    },
    /// `TracksCommand::KeepTemplate` kept it.
    TemplateKept {
        name: String,
    },
    /// `TracksCommand::PutEffectChain`: the strip has fewer free slots than the chain's `effects`.
    /// Nothing changed.
    ChainDoesNotFit {
        effects: u32,
    },
    /// `NotesCommand::ExtractGroove` kept the groove `name`.
    GrooveTaken {
        name: String,
    },
    /// `NotesCommand::ExtractGroove` kept nothing.
    GrooveNotTaken {
        why: GrooveRefused,
    },
    /// `MixerCommand::FixClash` made its step on `track`, at `hz`.
    ClashFixed {
        track: String,
        fix: ClashFix,
        hz: u32,
    },
    /// `MixerCommand::FixClash`: `track` has no empty insert slot (and for a cut no built-in EQ
    /// with a band to spare). Nothing changed.
    ClashNoSlot {
        track: String,
    },
    /// `MixerCommand::FixClash` with `ClashFix::Duck`: `track` cannot listen to the chosen track
    /// (the chosen one listens to it already, or through others). Nothing changed.
    ClashCannotDuck {
        track: String,
    },
    /// An SFZ file was added. `regions`: those that sound; `skipped`: how many different
    /// opcodes and headers it has that this meloet does not follow (`SfzView::skipped`).
    SfzAdded {
        file: String,
        regions: u32,
        skipped: u32,
    },
    /// An SFZ file was not added.
    SfzNotAdded {
        file: String,
        problem: crate::SfzProblem,
    },
    /// A song was opened that uses an SFZ file this PC does not have, as for `Sf2Missing`.
    SfzMissing {
        file: String,
        tracks: u32,
    },
    /// An added SFZ file did not sound when its samples were read (`NoSamples`, `TooBig`):
    /// its tracks sound as the sine wave.
    SfzUnplayable {
        file: String,
        problem: crate::SfzProblem,
    },
    /// Files are held over the window, SFZ files among them and no SF2 file.
    SfzDragging,
    /// `SongCommand::KeepMacro` kept it, with `steps` steps.
    MacroKept {
        name: String,
        steps: u32,
    },
    /// `SongCommand::KeepMacro` kept nothing: a picked step cannot be part of a macro
    /// (`reason`), or (`None`) a step is gone, or there are none or too many.
    MacroNotKept {
        reason: Option<MacroNo>,
    },
    /// `SongCommand::KeepMacro`: a macro has that name already. Nothing changed.
    MacroNameTaken {
        name: String,
    },
    /// `SongCommand::RunMacro` ran: `done` of its `steps` steps changed something (at least
    /// one). The others changed nothing where they were done.
    MacroRan {
        name: String,
        steps: u32,
        done: u32,
    },
    /// `SongCommand::RunMacro`: none of its `steps` steps changed anything. No step was made.
    MacroDidNothing {
        name: String,
        steps: u32,
    },
    /// `SongCommand::RunMacro`: nothing of this kind is selected. Nothing changed.
    MacroNeeds {
        name: String,
        on: MacroOn,
    },
    /// `SongCommand::RunMacro`: step `at` (from 1) of `steps` could not make what the next ones
    /// are done to, so the steps before it were taken back. Nothing changed.
    MacroStopped {
        name: String,
        at: u32,
        steps: u32,
    },
    /// `KeysCommand::PrepareOutsideRecording` made `track`, armed: R records the outside device.
    OutsideRecordingReady {
        track: TrackRef,
    },
    /// `AiCommand::PointForAi` kept what is selected for the AI.
    PointedForAi,
}

/// The selected notes of the piano roll, for the status line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct NoteSelection {
    pub count: u32,
    /// The keys of the first `NOTE_SELECTION_KEYS` selected notes, in the order of the take.
    /// The mocks show at most 4 note names in the status line ("D4 E4 F4",
    /// "C3 E3 G3 C4"); none shows more selected notes than names.
    pub keys: Vec<u8>,
    /// The take is quantized (it has an origin take), so it can go back ("もとの位置へ戻せます").
    pub quantized: bool,
    /// The keys of all the selected notes, each once with how many notes are on it, lowest
    /// first ("キック ×4 スネア ×2", spec 3, 85). At most `NOTE_SELECTION_KEYS` + 1: a fifth
    /// only says that there are more ("…").
    pub names: Vec<KeyCount>,
}

/// How many keys `NoteSelection::keys` holds at most.
pub const NOTE_SELECTION_KEYS: usize = 4;

/// "{number} {name}" (`track.label`). `number` is `TrackView::number` at the time of the
/// message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct TrackRef {
    pub number: u32,
    pub name: String,
}

/// Bar lines counting from 1: `{from: 5, to: 9}` is "5–9".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct BarSpan {
    pub from: u32,
    pub to: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct Patch {
    pub rev: u64,
    pub changes: Vec<Change>,
}

/// One whole section. `section` is the key of that section in `AppState`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(tag = "section", content = "value", rename_all = "camelCase")]
pub enum Change {
    /// Boxed: with its strips it is far larger than the other sections.
    Song(Box<SongView>),
    Timeline(TimelineView),
    Automation(AutomationView),
    History(HistoryView),
    Transport(TransportView),
    Arrange(ArrangeView),
    PianoRoll(PianoRollView),
    Workspace(WorkspaceView),
    Shelf(ShelfView),
    Library(LibraryView),
    Params(ParamsView),
    Plugins(PluginsView),
    Windows(WindowsView),
    Keyboards(KeyboardsView),
    Outputs(OutputsView),
    Inputs(InputsView),
    Audio(AudioView),
    AudioWork(AudioWorkView),
    /// Boxed as `Song`: its dialog makes it far larger than most sections.
    Export(Box<ExportView>),
    Sounds(SoundsView),
    AiLink(AiLinkView),
    Recent(Vec<RecentSong>),
    Updates(UpdatesView),
    Presets(PresetsView),
    Status(StatusView),
    Materials(MaterialsView),
    Clash(Option<ClashView>),
    AiHelp(AiHelpView),
}

/// Things sent the moment they arrive.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Event {
    Note {
        on: bool,
        note: u8,
        velocity: u8,
        t_us: u64,
    },
    Control {
        controller: u8,
        value: u8,
        t_us: u64,
    },
    Bend {
        value: i16,
        t_us: u64,
    },
    /// Files with audio among them are held over the window (`WorkspaceView::file_drop`
    /// with `audio` above 0) and the pointer came in or moved: where it is, in px of the
    /// page from the top left corner of the window's inside. The screen works out the track
    /// and the tick under it and draws the gray.7 frame there. Not sent for files with no
    /// audio among them.
    FileDrag {
        x: i32,
        y: i32,
    },
    /// The files of `FileDrag` were let go of at (`x`, `y`). Rust keeps their paths and
    /// waits for `AudioCommand::DropAudio` with this `drop`, which says where that is in the
    /// song; SF2 files among them are added at once, as before. A drop that gets no answer
    /// is let go when the next files come over the window.
    FileDrop {
        drop: u32,
        x: i32,
        y: i32,
    },
    /// A plugin dragged a MIDI file out of its window and the person let go of it outside the
    /// plugin's host, where nothing took it: over meloet's window, it may be (a plugin under
    /// Wine, which cannot say where over meloet that was). Rust keeps the file for a while
    /// and waits for `PluginsCommand::PlacePluginDrop` with this `drop`. The window gets the
    /// pointer back right after the button went up over it, so the screen takes the place
    /// of a pointer event that came just before or comes soon after, and answers nothing
    /// when none comes (it was let go of elsewhere).
    PluginDrop {
        drop: u32,
    },
}

/// What the messages Channel carries, in arrival order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ServerMessage {
    Patch(Patch),
    Event(Event),
    LiveNotes(LiveNotes),
    ParamValues(ParamValues),
    ReplayGoing(ReplayGoing),
}

/// Notes of the recording going on, added a little at a time. `seq` goes up by one with every
/// message for the whole run of the app; the screen fetches `live_notes` when it skips one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct LiveNotes {
    pub seq: u64,
    /// `RecordingView::id`.
    pub recording: u32,
    /// New notes, and notes seen before that now have their length. The same `(lap, index)`
    /// replaces what the screen holds.
    pub notes: Vec<LiveNote>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct LiveNote {
    /// Pass of the loop, 0 for the first.
    pub lap: u32,
    /// Order of the key press within the lap, from 0.
    pub index: u32,
    pub key: u8,
    pub velocity: u8,
    /// Song position.
    pub start: u64,
    /// `None` while the key is down: draw it up to the play line.
    pub length: Option<u64>,
}

/// The reply of `live_notes`: every note of the recording going on, as of message `seq`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct LiveNotesSnapshot {
    /// The last `LiveNotes::seq` already in `notes` (0 before any).
    pub seq: u64,
    /// `None` when nothing is being recorded.
    pub recording: Option<u32>,
    pub notes: Vec<LiveNote>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct HelloReply {
    pub protocol_version: u32,
    pub ok: bool,
    pub mono_us: u64,
    /// The language of the screen, decided before its first paint (with the
    /// page's `lang`).
    pub language: Language,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct SendReply {
    pub rev: u64,
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_ai_link;
#[cfg(test)]
mod tests_arp_knobs_comps;
#[cfg(test)]
mod tests_audio_clips;
#[cfg(test)]
mod tests_audio_export;
#[cfg(test)]
mod tests_audio_join;
#[cfg(test)]
mod tests_audio_tempo;
#[cfg(test)]
mod tests_click_scales_tools;
#[cfg(test)]
mod tests_clip_edits;
#[cfg(test)]
mod tests_command_wire;
#[cfg(test)]
mod tests_dialog_questions;
#[cfg(test)]
mod tests_drum_patterns;
#[cfg(test)]
mod tests_export_check;
#[cfg(test)]
mod tests_export_master;
#[cfg(test)]
mod tests_input_level;
#[cfg(test)]
mod tests_key_names;
#[cfg(test)]
mod tests_keys_presets_effects;
#[cfg(test)]
mod tests_midi_export;
#[cfg(test)]
mod tests_mute_sets;
#[cfg(test)]
mod tests_other_takes;
#[cfg(test)]
mod tests_step_input;
#[cfg(test)]
mod tests_theme;
#[cfg(test)]
mod tests_tuner;
#[cfg(test)]
mod tests_vocal_input;
#[cfg(test)]
mod tests_write_failures;
