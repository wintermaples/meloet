// The protocol types, written from crates/meloet-protocol by `cargo test -p meloet-protocol`.
export type { AiLinkView } from "./generated/AiLinkView";
export type { AiPort } from "./generated/AiPort";
export type { AppState } from "./generated/AppState";
export type { ArrangeView } from "./generated/ArrangeView";
export type { AudioView } from "./generated/AudioView";
export type { AutoSelection } from "./generated/AutoSelection";
export type { AutoTarget } from "./generated/AutoTarget";
export type { AutomationView } from "./generated/AutomationView";
export type { Availability } from "./generated/Availability";
export type { Band } from "./generated/Band";
export type { BandSize } from "./generated/BandSize";
export type { BarSpan } from "./generated/BarSpan";
export type { Change } from "./generated/Change";
export type { ChooserView } from "./generated/ChooserView";
export type { ChosenState } from "./generated/ChosenState";
export type { ClipEdge } from "./generated/ClipEdge";
export type { ClipKind } from "./generated/ClipKind";
export type { ClipSpot } from "./generated/ClipSpot";
export type { ClipView } from "./generated/ClipView";
export type { Command } from "./generated/Command";
export type { ControlKind } from "./generated/ControlKind";
export type { EffectKind } from "./generated/EffectKind";
export type { EffectName } from "./generated/EffectName";
export type { NamedInsert } from "./generated/NamedInsert";
export type { EffectRef } from "./generated/EffectRef";
export type { EndpointView } from "./generated/EndpointView";
export type { Event } from "./generated/Event";
export type { FileDropView } from "./generated/FileDropView";
export type { Friendly } from "./generated/Friendly";
export type { GmFamily } from "./generated/GmFamily";
export type { Grid } from "./generated/Grid";
export type { HelloReply } from "./generated/HelloReply";
export type { Hint } from "./generated/Hint";
export type { HistoryRow } from "./generated/HistoryRow";
export type { HistoryView } from "./generated/HistoryView";
export type { IndexRange } from "./generated/IndexRange";
export type { InputsView } from "./generated/InputsView";
export type { InsertEffectView } from "./generated/InsertEffectView";
export type { InsertRef } from "./generated/InsertRef";
export type { InsertView } from "./generated/InsertView";
export type { InstrumentGroup } from "./generated/InstrumentGroup";
export type { InstrumentKind } from "./generated/InstrumentKind";
export type { KeyCount } from "./generated/KeyCount";
export type { KeyboardView } from "./generated/KeyboardView";
export type { KeyboardsView } from "./generated/KeyboardsView";
export type { LaneName } from "./generated/LaneName";
export type { LaneRef } from "./generated/LaneRef";
export type { LaneView } from "./generated/LaneView";
export type { LayoutView } from "./generated/LayoutView";
export type { LibraryView } from "./generated/LibraryView";
export type { LinkKind } from "./generated/LinkKind";
export type { LiveNote } from "./generated/LiveNote";
export type { LiveNotes } from "./generated/LiveNotes";
export type { LiveNotesSnapshot } from "./generated/LiveNotesSnapshot";
export type { LowerBandView } from "./generated/LowerBandView";
export type { MarkerView } from "./generated/MarkerView";
export type { MasterView } from "./generated/MasterView";
export type { MeterChangeView } from "./generated/MeterChangeView";
export type { MeterSize } from "./generated/MeterSize";
export type { MeterValue } from "./generated/MeterValue";
export type { MissingRef } from "./generated/MissingRef";
export type { MissingView } from "./generated/MissingView";
export type { MusicalScale } from "./generated/MusicalScale";
export type { NoteField } from "./generated/NoteField";
export type { NoteSelection } from "./generated/NoteSelection";
export type { OutputsView } from "./generated/OutputsView";
export type { ParamEnd } from "./generated/ParamEnd";
export type { ParamGroup } from "./generated/ParamGroup";
export type { ParamKind } from "./generated/ParamKind";
export type { ParamRef } from "./generated/ParamRef";
export type { ParamRow } from "./generated/ParamRow";
export type { ParamTable } from "./generated/ParamTable";
export type { ParamValue } from "./generated/ParamValue";
export type { ParamValues } from "./generated/ParamValues";
export type { ParamsView } from "./generated/ParamsView";
export type { Patch } from "./generated/Patch";
export type { PianoRollView } from "./generated/PianoRollView";
export type { PluginEffectCategory } from "./generated/PluginEffectCategory";
export type { PluginFormat } from "./generated/PluginFormat";
export type { PluginFormatView } from "./generated/PluginFormatView";
export type { PluginInstrumentCategory } from "./generated/PluginInstrumentCategory";
export type { PluginKeyName } from "./generated/PluginKeyName";
export type { PluginKindView } from "./generated/PluginKindView";
export type { PluginPlaceView } from "./generated/PluginPlaceView";
export type { PluginRole } from "./generated/PluginRole";
export type { PluginRowView } from "./generated/PluginRowView";
export type { PluginSlotRef } from "./generated/PluginSlotRef";
export type { PluginState } from "./generated/PluginState";
export type { PluginView } from "./generated/PluginView";
export type { PluginWindowKind } from "./generated/PluginWindowKind";
export type { PluginWindowView } from "./generated/PluginWindowView";
export type { PluginsView } from "./generated/PluginsView";
export type { QuantizeAlign } from "./generated/QuantizeAlign";
export type { QuantizeSettings } from "./generated/QuantizeSettings";
export type { RecordingView } from "./generated/RecordingView";
export type { ReferenceState } from "./generated/ReferenceState";
export type { ReferenceView } from "./generated/ReferenceView";
export type { ReturnView } from "./generated/ReturnView";
export type { SamplePlaying } from "./generated/SamplePlaying";
export type { ScaleMode } from "./generated/ScaleMode";
export type { ScanStopReason } from "./generated/ScanStopReason";
export type { ScanView } from "./generated/ScanView";
export type { SelectMode } from "./generated/SelectMode";
export type { SelectedInsert } from "./generated/SelectedInsert";
// round 13 P2: the rows of 「何の音で下げるか」 (SelectedInsert.keyChoices).
export type { KeyChoice } from "./generated/KeyChoice";
// round 13 P1: folders (SongView.folders) and their names in the history band.
export type { FolderView } from "./generated/FolderView";
export type { FolderRef } from "./generated/FolderRef";
/** At most this many folders in a song (`meloet_protocol::MAX_FOLDERS`). */
export const MAX_FOLDERS = 16;
// round 14 M1: where a track or a folder's bus goes, and how many returns a song can have (`meloet_protocol::MAX_RETURNS`).
export type { OutputRef } from "./generated/OutputRef";
export type { OutputName } from "./generated/OutputName";
export const MAX_RETURNS = 8;
export type { SelectedParams } from "./generated/SelectedParams";
export type { SelectedPlugin } from "./generated/SelectedPlugin";
export type { SendBus } from "./generated/SendBus";
export type { SendReply } from "./generated/SendReply";
export type { ServerMessage } from "./generated/ServerMessage";
export type { SettingsDialogView } from "./generated/SettingsDialogView";
export type { Sf2FileView } from "./generated/Sf2FileView";
export type { Sf2PresetView } from "./generated/Sf2PresetView";
export type { ShelfMode } from "./generated/ShelfMode";
export type { ShelfView } from "./generated/ShelfView";
export type { Snapshot } from "./generated/Snapshot";
export type { SongAnswer } from "./generated/SongAnswer";
export type { SongDialogKind } from "./generated/SongDialogKind";
export type { SongDialogView } from "./generated/SongDialogView";
export type { SongFile } from "./generated/SongFile";
export type { SongView } from "./generated/SongView";
export type { SoundName } from "./generated/SoundName";
export type { SoundRef } from "./generated/SoundRef";
export type { SoundSampleView } from "./generated/SoundSampleView";
export type { SoundView } from "./generated/SoundView";
export type { StandIn } from "./generated/StandIn";
export type { StatusMessage } from "./generated/StatusMessage";
export type { StatusView } from "./generated/StatusView";
export type { StepName } from "./generated/StepName";
export type { StepPlace } from "./generated/StepPlace";
export type { StepWhat } from "./generated/StepWhat";
export type { StoppedPluginView } from "./generated/StoppedPluginView";
export type { StripName } from "./generated/StripName";
export type { StripRef } from "./generated/StripRef";
export type { TempoPointView } from "./generated/TempoPointView";
export type { Theme } from "./generated/Theme";
export type { TickSpan } from "./generated/TickSpan";
export type { TimelineRef } from "./generated/TimelineRef";
export type { TimelineView } from "./generated/TimelineView";
export type { TrackRef } from "./generated/TrackRef";
export type { TrackView } from "./generated/TrackView";
export type { TransportState } from "./generated/TransportState";
export type { TransportView } from "./generated/TransportView";
export type { Unusable } from "./generated/Unusable";
export type { ValueField } from "./generated/ValueField";
export type { VelocityFixed } from "./generated/VelocityFixed";
export type { WindowsView } from "./generated/WindowsView";
export type { WorkspaceView } from "./generated/WorkspaceView";
export type { WritingLane } from "./generated/WritingLane";
export { GM_FAMILIES, PLUGIN_EFFECT_CATEGORIES, PLUGIN_FORMATS, PLUGIN_INSTRUMENT_CATEGORIES, SF2_DRUM_BANK } from "./generated/added";
export { DRUM_ROWS, type DrumPieceId } from "./generated/drums";
export { EFFECT_KINDS, EFFECT_PARAMS, INSERT_SLOTS, type EffectParam } from "./generated/effects";
export { INSTRUMENT_GROUPS } from "./generated/instruments";
export { PROTOCOL_VERSION } from "./generated/protocolVersion";
export { STEP_NAME_KINDS } from "./generated/stepNames";
// Protocol 23: vocal tracks, the input and the latency.
export type { KeptVocals } from "./generated/KeptVocals";
export type { LatencyDialogView } from "./generated/LatencyDialogView";
export type { LatencyFailure } from "./generated/LatencyFailure";
export type { LatencyMeasure } from "./generated/LatencyMeasure";
export type { LatencySource } from "./generated/LatencySource";
export type { LatencyView } from "./generated/LatencyView";
export type { RecordFormat } from "./generated/RecordFormat";
export type { SelectedSound } from "./generated/SelectedSound";
export type { TrackKindView } from "./generated/TrackKindView";
export type { VocalInput } from "./generated/VocalInput";
export type { VocalRecordingView } from "./generated/VocalRecordingView";
// Round 14 R1: several tracks recorded at once.
export type { KeysInView } from "./generated/KeysInView";
export type { KeysRecordingView } from "./generated/KeysRecordingView";
export type { VocalRef } from "./generated/VocalRef";
export { LATENCY_CLICKS, RECORD_FORMATS, VOCAL_INPUTS } from "./generated/vocal";
// Protocol 24: vocal clips, audio files, the peaks.
export type { AudioClipState } from "./generated/AudioClipState";
export type { AudioClipView } from "./generated/AudioClipView";
export type { AudioJob } from "./generated/AudioJob";
export type { AudioJobKind } from "./generated/AudioJobKind";
export type { AudioWorkView } from "./generated/AudioWorkView";
export type { ClipField } from "./generated/ClipField";
export type { DropMode } from "./generated/DropMode";
export type { MissingAudioView } from "./generated/MissingAudioView";
export type { RecordingFaults } from "./generated/RecordingFaults";
export type { SelectedClip } from "./generated/SelectedClip";
export type { StretchView } from "./generated/StretchView";
export { AUDIO_EXTENSIONS, CLIP_GAIN_MAX_DB, CLIP_GAIN_MIN_DB, PEAK_LEVELS, PEAKS_MAX_COUNT } from "./generated/audio";
// Protocol 25: following the song's tempo, the tempo of the audio, the pitch of a vocal clip.
export type { SourceTempoView } from "./generated/SourceTempoView";
export type { StretchChange } from "./generated/StretchChange";
export { CLIP_CENTS_MAX, CLIP_SEMITONES_MAX, SOURCE_BPM_MAX, SOURCE_BPM_MIN } from "./generated/audio";
// Protocol 26: writing the song out as an audio file.
export type { ExportChange } from "./generated/ExportChange";
export type { ExportCheck } from "./generated/ExportCheck";
export type { ExportDialogView } from "./generated/ExportDialogView";
export type { ExportFailure } from "./generated/ExportFailure";
export type { ExportFormat } from "./generated/ExportFormat";
export type { ExportRange } from "./generated/ExportRange";
export type { ExportRunView } from "./generated/ExportRunView";
export type { ExportStoppedPlugin } from "./generated/ExportStoppedPlugin";
export type { ExportTail } from "./generated/ExportTail";
export type { ExportView } from "./generated/ExportView";
export type { ExportPackView } from "./generated/ExportPackView";
export { EXPORT_FORMATS, EXPORT_TAIL_MAX_S } from "./generated/export";
// Protocol 27: several vocal clips, the check before an export, the sound pack.
export type { ExportSolo } from "./generated/ExportSolo";
export type { PackFailure } from "./generated/PackFailure";
export type { PackFetchView } from "./generated/PackFetchView";
export type { SelectedClips } from "./generated/SelectedClips";
export type { SoundsView } from "./generated/SoundsView";
// Protocol 31 (round 12, wave 1): the metronome's settings, scales, notes of several starts, the loudness of an export, recent songs, new versions.
export type { ClickSound } from "./generated/ClickSound";
export type { ClickWhen } from "./generated/ClickWhen";
export type { ExportLoudness } from "./generated/ExportLoudness";
export type { ExportLoudnessResult } from "./generated/ExportLoudnessResult";
export type { NoteAt } from "./generated/NoteAt";
export type { RecentSong } from "./generated/RecentSong";
export type { UpdatesView } from "./generated/UpdatesView";
export {
  CLICK_SOUNDS,
  CLICK_VOLUME_MAX_DB,
  CLICK_VOLUME_MIN_DB,
  CLICK_WHENS,
  EXPORT_MATCH_LUFS,
  EXPORT_MATCH_QUIETEST_LUFS,
  EXPORT_MATCH_TRUE_PEAK_DB,
  EXPORT_WAVE_BARS,
  RECENT_SHOWN,
  SCALE_MODES,
} from "./generated/round12";
// Protocol 32 (round 12, wave 2): patterns, presets, playing with the PC keyboard, repeating clips, mp3.
export type { PatternGroup } from "./generated/PatternGroup";
export type { PatternSampleView } from "./generated/PatternSampleView";
export type { PatternView } from "./generated/PatternView";
export type { PresetRef } from "./generated/PresetRef";
export type { PresetsView } from "./generated/PresetsView";
export type { UserPresets } from "./generated/UserPresets";
export {
  EXPORT_MP3_DEFAULT_KBPS,
  EXPORT_MP3_KBPS,
  EXPORT_PICTURE_MAX_BYTES,
  PATTERN_GROUPS,
  PRESET_NAME_MAX,
  PRESETS_PER_EFFECT,
  REPEAT_COUNT_DEFAULT,
  REPEAT_COUNT_MAX,
  TYPED_KEYBOARD_ID,
} from "./generated/round12wave2";
export { FACTORY_PRESETS, type FactoryPreset } from "./generated/presets";
// Protocol 33 (round 12, waves 3 and 4): the arpeggio, the knobs of a built-in sound, sections, keys made audio, the master's
// lane, 「いいとこ取り」, 「音程を寄せる」, the language.
export type { Arp } from "./generated/Arp";
export type { ArpRate } from "./generated/ArpRate";
export type { ArpShape } from "./generated/ArpShape";
export type { AudioTakeView } from "./generated/AudioTakeView";
export type { BounceView } from "./generated/BounceView";
export type { CompPiece } from "./generated/CompPiece";
export type { LaneHome } from "./generated/LaneHome";
export type { Language } from "./generated/Language";
export type { SectionUse } from "./generated/SectionUse";
export type { SoundKnob } from "./generated/SoundKnob";
export type { SoundKnobsView } from "./generated/SoundKnobsView";
export type { TuneView } from "./generated/TuneView";
export type { PitchFix } from "./generated/PitchFix";
export type { PitchMethod } from "./generated/PitchMethod";
// round 14 E2
export type { AutoCurve } from "./generated/AutoCurve";
export type { AutoShape } from "./generated/AutoShape";
export type { CurveKind } from "./generated/CurveKind";
// round 14 E3
export type { OnsetsState } from "./generated/OnsetsState";
export type { WarpMarkerView } from "./generated/WarpMarkerView";
export type { WarpView } from "./generated/WarpView";
export type { VoiceState } from "./generated/VoiceState";
export type { VoiceView } from "./generated/VoiceView";
export type { BlobPart } from "./generated/BlobPart";
export type { HarmonyKind } from "./generated/HarmonyKind";
export type { TakeCompareView } from "./generated/TakeCompareView";
export type { TakePairView } from "./generated/TakePairView";
export type { VoiceLeadView } from "./generated/VoiceLeadView";
export { ALIGN_REACH_MS } from "./generated/r14r4";
export { FIX_CENTS_MAX, FIX_FINE_CENTS, FIX_STEP_CENTS } from "./generated/r13v5";
export {
  ARP_KEYS_MAX,
  ARP_OCTAVES_MAX,
  ARP_RATES,
  ARP_SHAPES,
  COMP_ROWS_MAX,
  FADE_OUT_BARS_DEFAULT,
  FADE_OUT_BARS_MAX,
  INSERT_SPACE_BARS_DEFAULT,
  INSERT_SPACE_BARS_MAX,
  LANGUAGES,
  SOUND_KNOB_DEFAULTS,
  SOUND_KNOBS,
  TUNE_STRENGTH_MAX,
} from "./generated/round12wave3";
// Protocol 34 (round 12, the owner's answers of 2026-11-24): mute sets on the screen, and the step names of mute sets and
// of a batch of the AI link.
export type { MuteSetView } from "./generated/MuteSetView";
export { MUTE_SET_NAME_MAX, MUTE_SETS_MAX } from "./generated/muteSets";
// Round 13 V1: the lyrics lane.
export type { LyricView } from "./generated/LyricView";
export { LYRIC_CHARS_MAX, LYRIC_LAST_BARS } from "./generated/lyrics";
// Round 13 V2: 「効果 ▾」 of a vocal track (what is heard through 「モニター」).
export type { MonitorEffects } from "./generated/MonitorEffects";
export { MONITOR_BRIGHTNESS_MAX_DB, MONITOR_REVERB_MAX } from "./generated/r13V2";
// Protocol 36 (the owner, 2026-11-24): MIDI export from the dialog 「書き出し」.
export type { ExportMidiProblem } from "./generated/ExportMidiProblem";
export type { ExportMidiTrack } from "./generated/ExportMidiTrack";
export type { ExportMidiTracks } from "./generated/ExportMidiTracks";
// Protocol 39 (the owner, 2026-11-25): the export dialog asks before it writes over files that are there already.
export type { ExportReplace } from "./generated/ExportReplace";
// Round 13 P4: 「マスター」 of a 「トラックごと」 export.
export type { ExportMaster } from "./generated/ExportMaster";
// round 13 W5: 「ノートを加工する」 of the piano roll's right panel.
export type { NoteShape } from "./generated/NoteShape";
export type { StrumFrom } from "./generated/StrumFrom";
// Round 13 P11: plugins kept with their settings as favorites.
export type { PluginFavoriteView } from "./generated/PluginFavoriteView";
export type { PluginFavoritesView } from "./generated/PluginFavoritesView";
export { PLUGIN_FAVORITE_CATEGORY_MAX, PLUGIN_FAVORITE_NAME_MAX } from "./generated/pluginFavorites";
// Round 13 P5: keyboard knobs.
export type { KnobTarget } from "./generated/KnobTarget";
export type { KnobTieName } from "./generated/KnobTieName";
export type { KnobTieView } from "./generated/KnobTieView";
// Round 13 V3: 「声の音 ▾」 of a vocal track's strip.
export type { VoicePresetId } from "./generated/VoicePresetId";
export type { VoicePresetView } from "./generated/VoicePresetView";
export { VOICE_PRESETS, VOICE_STRENGTH_DEFAULT, VOICE_STRENGTH_MAX } from "./generated/voice";
// Round 14 X1: the question about a MIDI file's tempo and time signature.
export type { MidiAskView } from "./generated/MidiAskView";
// Round 14 M11: the box 「聞きくらべ」.
export type { CompareView } from "./generated/CompareView";
// round 14 M7
export type { FreezeBlocked } from "./generated/FreezeBlocked";
export type { FreezeState } from "./generated/FreezeState";
export type { FreezeView } from "./generated/FreezeView";
export type { StandInWhy } from "./generated/StandInWhy";
// Round 14 K1: the section lane.
export type { HeardPieceView } from "./generated/HeardPieceView";
export type { SectionBoxView } from "./generated/SectionBoxView";
export type { SectionJumpView } from "./generated/SectionJumpView";
export type { SectionLaneView } from "./generated/SectionLaneView";
export type { SectionsHeardView } from "./generated/SectionsHeardView";
export { SECTION_ORDER_MAX } from "./generated/r14k1";
// Round 14 X2: outside devices.
export type { MidiClockView } from "./generated/MidiClockView";
export type { OutPortView } from "./generated/OutPortView";
export type { OutsideView } from "./generated/OutsideView";
export { OUTSIDE_EARLY_MAX_MS } from "./generated/r14x2";
// Round 14 E7: the chord lane.
export type { ChordAt } from "./generated/ChordAt";
export type { ChordLaneView } from "./generated/ChordLaneView";
export type { ChordName } from "./generated/ChordName";
export type { ChordQuality } from "./generated/ChordQuality";
export type { ChordView } from "./generated/ChordView";
export type { KeyChangeView } from "./generated/KeyChangeView";
export type { KeyName } from "./generated/KeyName";
// Round 14 F2: the keys the person set in 「キーの一覧」.
export type { Shortcut } from "./generated/Shortcut";
// Round 14 X3: the materials of the shelf.
export type { MaterialFolderView } from "./generated/MaterialFolderView";
export type { MaterialKey } from "./generated/MaterialKey";
export type { MaterialPickView } from "./generated/MaterialPickView";
export type { MaterialPlace } from "./generated/MaterialPlace";
export type { MaterialTrial } from "./generated/MaterialTrial";
export type { MaterialView } from "./generated/MaterialView";
export type { MaterialsView } from "./generated/MaterialsView";
export { MATERIAL_FOLDERS_MAX, MATERIAL_TRIAL_MAX_S, MATERIALS_MAX } from "./generated/materials";
// Round 14 R5: the volume line inside a vocal clip and 「大きさをそろえる」.
export type { EvenLevelAsk } from "./generated/EvenLevelAsk";
export type { LevelInto } from "./generated/LevelInto";
export type { LevelPointView } from "./generated/LevelPointView";
export type { LevelingView } from "./generated/LevelingView";
export { LEVEL_MOST_DB_DEFAULT, LEVEL_MOST_DB_MAX, LEVEL_MOST_DB_MIN, LEVEL_STRENGTH_DEFAULT } from "./generated/r14r5";
// Round 14 E4: sounds of the song's own audio.
export type { SamplerFormView } from "./generated/SamplerFormView";
export type { SamplerKeysView } from "./generated/SamplerKeysView";
export type { SamplerLayout } from "./generated/SamplerLayout";
export type { SamplerView } from "./generated/SamplerView";
export { FIRST_SLICE_KEY, MAX_ENVELOPE_MS, MAX_SLICES, SAMPLER_MAX_SECONDS } from "./generated/sampler";
// Round 14 M10
export type { MixFrom } from "./generated/MixFrom";
export type { MixListenView } from "./generated/MixListenView";
export type { MixSnapshotView } from "./generated/MixSnapshotView";
// Round 14: removing sounds added later.
export type { AddedFileRef } from "./generated/AddedFileRef";
export type { UnaddAskView } from "./generated/UnaddAskView";
export type { UnaddView } from "./generated/UnaddView";
// Round 14 F3: templates of tracks, effect chains and songs.
export type { TemplateFrom } from "./generated/TemplateFrom";
export type { TemplateKind } from "./generated/TemplateKind";
export type { TemplateView } from "./generated/TemplateView";
export type { TemplatesView } from "./generated/TemplatesView";
export { TEMPLATE_NAME_MAX } from "./generated/templates";
// Round 14 E1
export type { GrooveChoice } from "./generated/GrooveChoice";
export type { GrooveRefused } from "./generated/GrooveRefused";
export type { GrooveView } from "./generated/GrooveView";
export type { GroovesView } from "./generated/GroovesView";
/** The same number as `GROOVES_MAX` in crates/meloet-protocol/src/r14_e1.rs. */
export const GROOVES_MAX = 32;
// Round 14 E11
export type { HabitCellView } from "./generated/HabitCellView";
export type { HabitChartView } from "./generated/HabitChartView";
export type { HabitView } from "./generated/HabitView";
// Round 14 O2
export type { PedalFixView } from "./generated/PedalFixView";
export type { PedalMoveView } from "./generated/PedalMoveView";
export type { PedalSpotKind } from "./generated/PedalSpotKind";
export type { PedalSpotView } from "./generated/PedalSpotView";
export type { MixLevelState } from "./generated/MixLevelState";
export type { MixLevelView } from "./generated/MixLevelView";
export type { MixMatchOver } from "./generated/MixMatchOver";
// Round 14 AI3
export type { ProposalHeardView } from "./generated/ProposalHeardView";
export type { ProposalPartKind } from "./generated/ProposalPartKind";
export type { ProposalPartView } from "./generated/ProposalPartView";
export type { ProposalView } from "./generated/ProposalView";
export type { ProposalsView } from "./generated/ProposalsView";
export { PROPOSALS_MAX } from "./generated/r14ai3";
// Round 14 M12: the clash map.
export type { ClashFix } from "./generated/ClashFix";
export type { ClashPartnerView } from "./generated/ClashPartnerView";
export type { ClashState } from "./generated/ClashState";
export type { ClashView } from "./generated/ClashView";
export {
  CLASH_ABSENT,
  CLASH_BANDS,
  CLASH_CUT_DB,
  CLASH_DUCK_DB,
  CLASH_EDGES_HZ,
  CLASH_NOBODY,
  CLASH_PARTNERS_MAX,
  CLASH_SOME,
  CLASH_STRONG,
} from "./generated/r14m12";
// Round 14 N7: the AI help record.
export type { AiCounts } from "./generated/AiCounts";
export type { AiHelpView } from "./generated/AiHelpView";
export type { AiRecordTrack } from "./generated/AiRecordTrack";
export type { AiRecordView } from "./generated/AiRecordView";
export type { AiValueGroup } from "./generated/AiValueGroup";
export type { AiValueKind } from "./generated/AiValueKind";
export { MADE_AI, MADE_AI_EDITED, MADE_PERSON, MADE_PERSON_AI_EDITED } from "./generated/r14n7";
// Round 14 R9: the guide for singing and 「歌い直しリスト」.
export type { GuideChoice } from "./generated/GuideChoice";
export type { RetakeLate } from "./generated/RetakeLate";
export type { RetakeOff } from "./generated/RetakeOff";
export type { RetakeRow } from "./generated/RetakeRow";
export type { RetakeState } from "./generated/RetakeState";
export type { RetakeView } from "./generated/RetakeView";
export type { SingGuideView } from "./generated/SingGuideView";
export { RETAKE_LATE_MS, RETAKE_OFF_CENTS } from "./generated/r14r9";
// Round 14 N1: the take table.
export type { TakeCell } from "./generated/TakeCell";
export type { TakeColumn } from "./generated/TakeColumn";
export type { TakeHeard } from "./generated/TakeHeard";
export type { TakeRow } from "./generated/TakeRow";
export type { TakeTableState } from "./generated/TakeTableState";
export type { TakeTableView } from "./generated/TakeTableView";
// Round 14 X6: SFZ files.
export type { SfzProblem } from "./generated/SfzProblem";
export type { SfzView } from "./generated/SfzView";
// Round 14 F5: macros made from the history.
export type { MacroNo } from "./generated/MacroNo";
export type { MacroOn } from "./generated/MacroOn";
export type { MacroView } from "./generated/MacroView";
export type { MacrosView } from "./generated/MacrosView";
export { MACRO_NAME_MAX, MACRO_STEPS_MAX } from "./generated/macros";
export type { ReplayGoing } from "./generated/ReplayGoing";
export type { ReplayModeView } from "./generated/ReplayModeView";
export type { ReplayNote } from "./generated/ReplayNote";
export type { ReplayView } from "./generated/ReplayView";
// Round 14 E12
export type { EarCopyView } from "./generated/EarCopyView";
export type { EarFocus } from "./generated/EarFocus";
export type { EarNoteView } from "./generated/EarNoteView";
export type { EarSource } from "./generated/EarSource";
export type { EarSourceView } from "./generated/EarSourceView";
export type { EarState } from "./generated/EarState";
/** The same numbers as in crates/meloet-protocol/src/r14_e12.rs. */
export const EAR_SPEED_LEAST = 50;
export const EAR_SPEED_MOST = 100;
export const EAR_SPEED_START = 75;
export const EAR_MOST_S = 30;
// Round 14 AI4
export type { AiPointView } from "./generated/AiPointView";
/** The same number as `AI_NOTE_MAX` in crates/meloet-protocol/src/r14_ai4.rs. */
export const AI_NOTE_MAX = 200;
