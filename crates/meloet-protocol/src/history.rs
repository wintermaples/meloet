//! The history band (protocol 21; docs/architecture.md 21-12, 21-15).
//!
//! The section `history` has the counts only. The rows are the reply of the `history_rows`
//! invoke, fetched for what the band shows: a song may have thousands of steps, and a held
//! arrow key makes thirty a second.
//!
//! A row is "「（手の名前）」・ （何を）" and where (spec 3, Y19). Rust sends which name and
//! the values; the wording is the screen's (`ui/src/text/ja.ts`).

use serde::{Deserialize, Serialize};

use crate::{
    BarSpan, ControlKind, EffectKind, EffectName, FolderRef, KnobTieName, LaneName, SendBus,
    SoundKnob, SoundName, TrackRef, VocalInput, VoicePresetId,
};

/// The section `history`.
///
/// What the screen keeps of the rows: a row is fixed by its `index` and `step`. Rows below
/// `total` never change except the last, which is another row when `newest` is not its
/// `step`; rows above `total` are gone. A snapshot fetched again and another
/// `SongView::serial` let go of every row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct HistoryView {
    /// How many steps there are, those that can be redone too ("14 手").
    pub total: u32,
    /// How many of them are undone and can be redone: the rows `current + 1 ..= total`.
    pub redo: u32,
    /// The row that is 「いまここ」: `total - redo`; 0 when every step is undone, or there is
    /// none.
    pub current: u32,
    /// `HistoryRow::step` of row `total`; 0 with no steps.
    pub newest: u64,
}

/// A row of the band: the reply of `history_rows(from, to)` is the rows `from ..= to` that
/// there are, oldest first.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct HistoryRow {
    /// From 1, the oldest step ("11 手目").
    pub index: u32,
    /// Names the step for as long as the history holds it as it is; `Command::HistoryJump`
    /// takes it. Never 0.
    pub step: u64,
    pub name: StepName,
    pub what: StepWhat,
    /// `None`: the row names no place (the steps of the recovery file, mock F-Recover2).
    pub place: Option<StepPlace>,
    // round 14 F5
    /// Why the step cannot be part of a macro; `None` (left out) when it can.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub no_macro: Option<crate::MacroNo>,
}

/// 「（手の名前）」: which name, and for the names that are made of others the values.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum StepName {
    WriteNote,
    DeleteNotes,
    CutNotes,
    MoveNotes,
    DuplicateNotes,
    ResizeNotes,
    ChangeVelocity,
    PasteNotes,
    Quantize,
    Unquantize,
    AddControl,
    MoveControls,
    DeleteControls,
    Record,
    SwitchTake,
    DeleteTake,
    DeleteOtherTakes,
    MoveClips,
    DuplicateClips,
    CutClips,
    PasteClips,
    TrimClip,
    DeleteClips,
    AddTrack,
    DeleteTrack,
    RenameTrack,
    MoveTrack,
    SetTrackColor,
    SetInstrument,
    RemoveInstrument,
    RemoveMissing,
    AddEffect,
    RemoveEffect,
    MoveInsert,
    ReplaceEffect,
    BypassEffect,
    RestoreEffect,
    /// "コンプレッサーの「しきい値」を変える": the screen has both names.
    SetParam {
        effect: EffectKind,
        param: u32,
    },
    /// "Surge XT の「A Filter 1 Cutoff」を変える". `param`: the parameter's name as the plugin
    /// said it when the step was made; `None` when Rust does not have it.
    SetPluginParam {
        plugin: String,
        param: Option<String>,
    },
    SetGain,
    SetPan,
    SetSend,
    Mute,
    Unmute,
    /// "Surge XT の窓で変えた所" (spec 6).
    PluginWindow {
        plugin: String,
    },
    AddLane,
    DeleteLane,
    AddAutoPoint,
    MoveAutoPoints,
    DeleteAutoPoints,
    WriteAutomation,
    RestLane,
    RestoreLane,
    /// The tempo of the head or of a point.
    SetTempo,
    /// The meter of the head or of a change.
    SetMeter,
    /// A tempo point or a meter change added.
    AddTimelineChange,
    MoveTimelineChange,
    DeleteTimelineChange,
    SetTempoRamp,
    ClearTempoRamp,
    AddMarker,
    RenameMarker,
    MoveMarker,
    DeleteMarker,
    SetLoop,
    Recovered,
    DiscardRecovered,
    /// `Command::SetVocalInput`.
    SetVocalInput,
    /// S (`Command::SplitClips`).
    SplitClips,
    /// Audio files brought in (`Command::ImportAudio`, `Command::DropAudio`).
    ImportAudio,
    /// The volume of a vocal clip.
    SetClipGain,
    /// A fade of a vocal clip.
    SetClipFade,
    /// 「曲のテンポについていく」 of a vocal clip (`StretchChange::Follow`).
    SetClipFollow,
    /// 「この音のテンポ」 of a vocal clip, typed (`StretchChange::SourceBpm`) or found
    /// (`Command::FindSourceTempo`).
    SetSourceTempo,
    /// 「音の高さ」 of a vocal clip: semitones, cents, 「声の感じを保つ」.
    SetClipPitch,
    // Protocol 28.
    /// `Command::RenameClip`.
    RenameClip,
    /// `Command::JoinClips`.
    JoinClips,
    /// An empty clip made (`Command::CreateClip`); 「（何を）」 the clip's name.
    WriteClip,
    // Protocol 31 (round 12).
    /// P3 `Command::ScaleVelocity`.
    ScaleVelocity,
    /// P3 `Command::RampVelocity`.
    RampVelocity,
    /// P3 `Command::RandomVelocity`.
    RandomVelocity,
    /// P3 `Command::Legato`.
    Legato,
    /// A3 `Command::DuplicateTrack`.
    DuplicateTrack,
    /// A9 `Command::NormalizeClips`.
    NormalizeClips,
    /// A9 `Command::ReverseClips`.
    ReverseClips,
    // Protocol 32 (round 12, wave 2).
    /// R1 `Command::KeepPlayed`.
    KeepPlayed,
    /// P4 `Command::AddPattern`.
    PlacePattern,
    /// A1 `Command::RepeatClips`.
    RepeatClips,
    /// M1 `Command::ApplyPreset`.
    ApplyPreset,
    /// M2 `Command::LowerAllTracks`.
    LowerAll,
    // Protocol 33 (round 12, waves 3 and 4).
    /// E2 `Command::SetArp`.
    SetArp,
    /// E3 `Command::SetSoundKnob`.
    SetSoundKnob,
    /// A2 `Command::DuplicateSection`.
    DuplicateSection,
    /// A2 `Command::DeleteSection`.
    DeleteSection,
    /// A2 `Command::InsertSpace`.
    InsertSpace,
    /// A7 `Command::BounceToAudio` and `Command::BounceTrack`.
    Bounce,
    /// M5 `Command::AddFadeOut`.
    AddFadeOut,
    /// A8 `Command::SetComp`.
    SetComp,
    /// A8 `Command::ClearComp`.
    ClearComp,
    /// M7 `StretchChange::TuneStrength` and `StretchChange::TuneScale`.
    SetClipTune,
    // Protocol 34 (round 12, the owner's answers of 2026-11-24).
    /// `Command::SaveMuteSet` and the AI link's `save_mute_set`; 「（何を）」 the set's name.
    SaveMuteSet,
    /// `Command::RecallMuteSet`; 「（何を）」 the set's name.
    RecallMuteSet,
    /// `Command::DeleteMuteSet`; 「（何を）」 the set's name.
    DeleteMuteSet,
    /// `Command::RenameMuteSet`; 「（何を）」 the names before and after.
    RenameMuteSet,
    /// The AI link's `batch`: `count` steps made one (「まとめて変える（N 個）」), at least 2.
    /// Nothing follows the name, and the row names no place.
    Batch {
        count: u32,
    },
    // round 13 W5
    /// `NoteShape::Strum`.
    Strum,
    /// `NoteShape::Jitter`.
    JitterStarts,
    /// `NoteShape::Transpose`.
    Transpose,
    /// `NoteShape::Mirror`.
    MirrorKeys,
    /// `NoteShape::Reverse`.
    ReverseStarts,
    // round 13 V1: the 「歌詞」 lane. 「（何を）」 the line's text (`StepWhat::Name`, and
    // `Renamed` for `EditLyric`); for `PasteLyrics` how many lines (`StepWhat::Lines`).
    /// `Command::AddLyric`.
    WriteLyric,
    /// `Command::SetLyric`.
    EditLyric,
    /// `Command::MoveLyric`.
    MoveLyric,
    /// `Command::DeleteTimeline` of a line.
    DeleteLyric,
    /// `Command::PasteLyrics`.
    PasteLyrics,
    // round 13 V5
    /// `Command::FixPitch`, 「音程を直す」; 「（何を）」 the clip's name.
    FixPitch,
    // round 13 「作り方」 (user:2026-11-29)
    /// `Command::SetPitchMethod`, 「音程の作り方を変える」; 「（何を）」 the clip's name.
    SetPitchMethod,
    // round 13 P5
    /// `Command::LearnKnob` when a knob was turned; 「（何を）」 the tie (`StepWhat::Knob`).
    AssignKnob,
    // round 13 P5
    /// `Command::RemoveKnobTie`; 「（何を）」 the tie.
    RemoveKnob,
    // round 13 P2
    /// `Command::SetKey`: 「下げる音を変える」, at the insert's track.
    SetKey,
    // round 13 V3
    /// `Command::SetVoicePreset`.
    SetVoicePreset,
    /// `Command::SetVoiceStrength`.
    SetVoiceStrength,
    // round 13 P1
    /// `Command::GroupTracks`: 「フォルダにまとめる」; 「（何を）」 the folder and how many
    /// tracks (`StepWhat::Folder`).
    GroupTracks,
    /// `Command::UngroupFolder`: 「フォルダをほどく」; 「（何を）」 the folder.
    UngroupFolder,
    /// `Command::PlaceTrack` into a folder: 「フォルダに入れる」; 「（何を）」 the track and the
    /// folder (`StepWhat::TrackFolder`).
    IntoFolder,
    /// `Command::PlaceTrack` out of a folder: 「フォルダから出す」, as `IntoFolder`.
    OutOfFolder,
    /// `Command::RenameFolder`: 「フォルダの名前を変える」; 「（何を）」 the names before and
    /// after.
    RenameFolder,
    // round 14 X1
    /// `Command::ImportMidi`, a MIDI file dropped: 「MIDI を読みこむ」; 「（何を）」 the notes.
    ImportMidi,
    // round 14 E2
    /// `Command::SetAutoCurve`: 「（何を）」 the lane.
    SetAutoCurve,
    /// `Command::InsertAutoShape`: 「（何を）」 the lane.
    InsertAutoShape,
    /// `Command::ScaleAutoPoints`: 「（何を）」 the lane and how many points.
    ScaleAutoPoints,
    // round 14 E7: the 「コード」 lane. 「（何を）」 the chord (`StepWhat::Chord`, and
    // `ChordChange` for `ChangeChord`), the key (`Key`, `KeyChange`), how many chords
    // (`Chords`) or the track.
    /// `Command::AddChord`.
    WriteChord,
    /// `Command::SetChord`.
    ChangeChord,
    /// `Command::MoveChord`.
    MoveChord,
    /// `Command::DeleteTimeline` of a chord.
    DeleteChord,
    /// `Command::ReadChords`.
    ReadChords,
    /// `Command::PlaceProgression`.
    PlaceProgression,
    /// `Command::AddKeyChange`.
    WriteKeyChange,
    /// `Command::SetKeyChange`.
    ChangeKeyChange,
    /// `Command::MoveKeyChange`.
    MoveKeyChange,
    /// `Command::DeleteTimeline` of a key change.
    DeleteKeyChange,
    /// `Command::SetFollowChords` on.
    FollowChords,
    /// `Command::SetFollowChords` off.
    UnfollowChords,
    // round 14 E3: 「（何を）」 the clip's name.
    /// `Command::MoveWarpMarker`, 「音の頭を動かす」.
    WarpAudio,
    /// `Command::SnapOnsets`, 「頭を拍に寄せる」.
    SnapOnsets,
    /// `Command::ClearWarp`, 「ワープを消す」.
    ClearWarp,
    // round 14 M1
    /// `Command::AddReturn`: 「（何を）」 the return (`StepWhat::Strip`).
    AddReturn,
    /// `Command::RemoveReturn`, as `AddReturn`.
    RemoveReturn,
    /// `Command::SetSendPre` with `pre`: 「（何を）」 the track and the send
    /// (`StepWhat::SendOf`).
    SendBeforeFader,
    /// `Command::SetSendPre` without `pre`, as `SendBeforeFader`.
    SendAfterFader,
    /// `Command::SetTrackOutput`, `Command::SetFolderOutput`: 「（何を）」 the strip and where
    /// it goes now (`StepWhat::Output`).
    SetOutput,
    // round 14 R4: 「（何を）」 the clip's name.
    /// `Command::MoveVoiceBlobs`, 「歌のタイミングを動かす」.
    MoveVoiceTime,
    /// `Command::SnapVoiceBlobs`, 「歌の頭を拍に寄せる」.
    SnapVoice,
    /// `Command::AlignVoiceBlobs`, 「主旋律にそろえる」.
    AlignVoice,
    // round 14 M7
    /// `Command::SetFrozen` with `on`: 「（何を）」 the track (`StepWhat::Track`).
    Freeze,
    /// `Command::SetFrozen` without `on`, as `Freeze`.
    Unfreeze,
    // round 14 R5: 「（何を）」 the clip's name; for `EvenLevel` into the lane, the track.
    /// `Command::AddLevelPoint`.
    AddLevelPoint,
    /// `Command::MoveLevelPoint`.
    MoveLevelPoint,
    /// `Command::DeleteLevelPoint`.
    DeleteLevelPoint,
    /// `Command::ClearLevel`.
    ClearLevel,
    /// `Command::EvenLevel`, 「大きさをそろえる」.
    EvenLevel,
    // round 14 E4: 「（何を）」 the track (`StepWhat::Track`).
    /// `Command::MakeSampler`, `Command::MakeSamplerFromFile`, 「音色にする」.
    MakeSampler,
    /// `Command::SetSamplerLayout`, `Command::SetSamplerKeys`, 「音色を変える」.
    SetSampler,
    // round 14 R2: 「（何を）」 the new track (`StepWhat::Track`).
    /// `Command::MakeHarmony`, 「ハモリを作る」.
    MakeHarmony,
    // round 14 M10
    /// `Command::SaveMixSnapshot`; 「（何を）」 the snapshot's name.
    SaveMixSnapshot,
    /// `Command::DeleteMixSnapshot`; 「（何を）」 the snapshot's name.
    DeleteMixSnapshot,
    /// `Command::RenameMixSnapshot`; 「（何を）」 the names before and after.
    RenameMixSnapshot,
    /// `Command::ApplyMix`, 「この時のミックスにする」; 「（何を）」 the snapshot's name, or the
    /// strip when it was only one, or nothing.
    ApplyMix,
    // round 14 K1: 「（何を）」 the section (`StepWhat::Section`), but for `ReorderSections`.
    /// `Command::MoveSection`.
    MoveSection,
    /// `Command::MoveSection` with `copy`.
    CopySection,
    /// `Command::ReorderSections`.
    ReorderSections,
    /// `Command::SetSectionColor`.
    SetSectionColor,
    // round 14 M5: a band of the built-in EQ, 0 to 7 (「帯域 1」 to 「帯域 8」); at the insert's
    // strip.
    /// `Command::SetEqBand`, 「EQ の帯域を動かす」.
    MoveEqBand {
        band: u8,
    },
    /// `Command::AddEqBand`, 「EQ の帯域を足す」.
    AddEqBand {
        band: u8,
    },
    /// `Command::RemoveEqBand`, 「EQ の帯域を外す」.
    RemoveEqBand {
        band: u8,
    },
    // round 14 F3
    /// `Command::AddTrackFromTemplate`, 「雛形からトラックを足す」; 「（何を）」 the track.
    AddTrackFromTemplate,
    /// `Command::PutEffectChain`, 「エフェクトの並びを入れる」; 「（何を）」 the strip.
    PutEffectChain,
    // round 14 R8: 「（何を）」 for the first the count of notes (`StepWhat::Notes`), for the
    // second the new take's number (`StepWhat::Take`).
    /// `Command::TakeFromTake`, 「ほかのテイクからもらう」.
    TakeFromTake,
    /// `Command::MedianTake`, 「テイクの真ん中をとる」.
    MedianTake,
    // round 14 E1
    /// `Command::ExtractGroove`; 「（何を）」 the groove's name.
    ExtractGroove,
    /// `Command::DeleteGroove`; 「（何を）」 the groove's name.
    DeleteGroove,
    /// `Command::SetGrooveParent`: the track got the mark (`on`) or lost it; 「（何を）」
    /// the track.
    SetGrooveParent {
        on: bool,
    },
    // round 14 F5
    /// `Command::RunMacro`: the macro `name` made `count` steps, which are this one.
    /// Nothing follows the name, and the row names no place.
    RunMacro {
        name: String,
        count: u32,
    },
    // round 14 N2
    /// 「弾き直し」: a recording with 「弾き直し」 on, or `Command::ReplayPlayed`; 「（何を）」
    /// the take's number.
    Replay,
    // round 14 O2
    /// `Command::FixPedal`, 「ペダルのにごり取り」.
    FixPedal,
    // round 14 X2
    /// `Command::SetOutside`, 「外の機械の設定を変える」.
    SetOutside,
    // round 14 AI3
    /// `Command::AcceptProposal`, 「AI の案をもらう（N 個）」: `count` parts of a proposal went
    /// into the song.
    AcceptProposal {
        count: u32,
    },
}

impl StepName {
    /// One of every kind, with sample values where a kind has any: what `ui/src/text/ja.ts`
    /// must have a name for.
    pub fn every_kind() -> Vec<StepName> {
        use StepName::*;
        let all = vec![
            WriteNote,
            DeleteNotes,
            CutNotes,
            MoveNotes,
            DuplicateNotes,
            ResizeNotes,
            ChangeVelocity,
            PasteNotes,
            Quantize,
            Unquantize,
            AddControl,
            MoveControls,
            DeleteControls,
            Record,
            SwitchTake,
            DeleteTake,
            DeleteOtherTakes,
            MoveClips,
            DuplicateClips,
            CutClips,
            PasteClips,
            TrimClip,
            DeleteClips,
            AddTrack,
            DeleteTrack,
            RenameTrack,
            MoveTrack,
            SetTrackColor,
            SetInstrument,
            RemoveInstrument,
            RemoveMissing,
            AddEffect,
            RemoveEffect,
            MoveInsert,
            ReplaceEffect,
            BypassEffect,
            RestoreEffect,
            SetParam {
                effect: EffectKind::Compressor,
                param: 0,
            },
            SetPluginParam {
                plugin: "Surge XT".to_owned(),
                param: Some("A Filter 1 Cutoff".to_owned()),
            },
            SetGain,
            SetPan,
            SetSend,
            Mute,
            Unmute,
            PluginWindow {
                plugin: "Surge XT".to_owned(),
            },
            AddLane,
            DeleteLane,
            AddAutoPoint,
            MoveAutoPoints,
            DeleteAutoPoints,
            WriteAutomation,
            RestLane,
            RestoreLane,
            SetTempo,
            SetMeter,
            AddTimelineChange,
            MoveTimelineChange,
            DeleteTimelineChange,
            SetTempoRamp,
            ClearTempoRamp,
            AddMarker,
            RenameMarker,
            MoveMarker,
            DeleteMarker,
            SetLoop,
            Recovered,
            DiscardRecovered,
            SetVocalInput,
            SplitClips,
            ImportAudio,
            SetClipGain,
            SetClipFade,
            SetClipFollow,
            SetSourceTempo,
            SetClipPitch,
            RenameClip,
            JoinClips,
            WriteClip,
            ScaleVelocity,
            RampVelocity,
            RandomVelocity,
            Legato,
            DuplicateTrack,
            NormalizeClips,
            ReverseClips,
            KeepPlayed,
            PlacePattern,
            RepeatClips,
            ApplyPreset,
            LowerAll,
            SetArp,
            SetSoundKnob,
            DuplicateSection,
            DeleteSection,
            InsertSpace,
            Bounce,
            AddFadeOut,
            SetComp,
            ClearComp,
            SetClipTune,
            SaveMuteSet,
            RecallMuteSet,
            DeleteMuteSet,
            RenameMuteSet,
            AssignKnob,
            RemoveKnob,
            Batch { count: 15 },
            Strum,
            JitterStarts,
            Transpose,
            MirrorKeys,
            ReverseStarts,
            WriteLyric,
            EditLyric,
            MoveLyric,
            DeleteLyric,
            PasteLyrics,
            FixPitch,
            SetPitchMethod,
            SetKey,
            SetVoicePreset,
            SetVoiceStrength,
            GroupTracks,
            UngroupFolder,
            IntoFolder,
            OutOfFolder,
            RenameFolder,
            ImportMidi,
            SetAutoCurve,
            InsertAutoShape,
            ScaleAutoPoints,
            WriteChord,
            ChangeChord,
            MoveChord,
            DeleteChord,
            ReadChords,
            PlaceProgression,
            WriteKeyChange,
            ChangeKeyChange,
            MoveKeyChange,
            DeleteKeyChange,
            FollowChords,
            UnfollowChords,
            WarpAudio,
            SnapOnsets,
            ClearWarp,
            AddReturn,
            RemoveReturn,
            SendBeforeFader,
            SendAfterFader,
            SetOutput,
            MoveVoiceTime,
            SnapVoice,
            AlignVoice,
            Freeze,
            Unfreeze,
            AddLevelPoint,
            MoveLevelPoint,
            DeleteLevelPoint,
            ClearLevel,
            EvenLevel,
            MakeSampler,
            SetSampler,
            MakeHarmony,
            SaveMixSnapshot,
            DeleteMixSnapshot,
            RenameMixSnapshot,
            ApplyMix,
            MoveSection,
            CopySection,
            ReorderSections,
            SetSectionColor,
            MoveEqBand { band: 2 },
            AddEqBand { band: 4 },
            RemoveEqBand { band: 4 },
            AddTrackFromTemplate,
            PutEffectChain,
            TakeFromTake,
            MedianTake,
            ExtractGroove,
            DeleteGroove,
            SetGrooveParent { on: true },
            RunMacro {
                name: "歌の下ごしらえ".to_owned(),
                count: 3,
            },
            Replay,
            FixPedal,
            SetOutside,
            AcceptProposal { count: 2 },
        ];
        // A kind added to the enum and not to the list above does not build.
        for name in &all {
            match name {
                WriteNote
                | DeleteNotes
                | CutNotes
                | MoveNotes
                | DuplicateNotes
                | ResizeNotes
                | ChangeVelocity
                | PasteNotes
                | Quantize
                | Unquantize
                | AddControl
                | MoveControls
                | DeleteControls
                | Record
                | SwitchTake
                | DeleteTake
                | DeleteOtherTakes
                | MoveClips
                | DuplicateClips
                | CutClips
                | PasteClips
                | TrimClip
                | DeleteClips
                | AddTrack
                | DeleteTrack
                | RenameTrack
                | MoveTrack
                | SetTrackColor
                | SetInstrument
                | RemoveInstrument
                | RemoveMissing
                | AddEffect
                | RemoveEffect
                | MoveInsert
                | ReplaceEffect
                | BypassEffect
                | RestoreEffect
                | SetParam { .. }
                | SetPluginParam { .. }
                | SetGain
                | SetPan
                | SetSend
                | Mute
                | Unmute
                | PluginWindow { .. }
                | AddLane
                | DeleteLane
                | AddAutoPoint
                | MoveAutoPoints
                | DeleteAutoPoints
                | WriteAutomation
                | RestLane
                | RestoreLane
                | SetTempo
                | SetMeter
                | AddTimelineChange
                | MoveTimelineChange
                | DeleteTimelineChange
                | SetTempoRamp
                | ClearTempoRamp
                | AddMarker
                | RenameMarker
                | MoveMarker
                | DeleteMarker
                | SetLoop
                | Recovered
                | DiscardRecovered
                | SetVocalInput
                | SplitClips
                | ImportAudio
                | SetClipGain
                | SetClipFade
                | SetClipFollow
                | SetSourceTempo
                | SetClipPitch
                | RenameClip
                | JoinClips
                | WriteClip
                | ScaleVelocity
                | RampVelocity
                | RandomVelocity
                | Legato
                | DuplicateTrack
                | NormalizeClips
                | ReverseClips
                | KeepPlayed
                | PlacePattern
                | RepeatClips
                | ApplyPreset
                | LowerAll
                | SetArp
                | SetSoundKnob
                | DuplicateSection
                | DeleteSection
                | InsertSpace
                | Bounce
                | AddFadeOut
                | SetComp
                | ClearComp
                | SetClipTune
                | SaveMuteSet
                | RecallMuteSet
                | DeleteMuteSet
                | RenameMuteSet
                | Batch { .. }
                | Strum
                | JitterStarts
                | Transpose
                | MirrorKeys
                | ReverseStarts
                | WriteLyric
                | EditLyric
                | MoveLyric
                | DeleteLyric
                | PasteLyrics
                | FixPitch
                | SetPitchMethod
                | AssignKnob
                | RemoveKnob
                | SetKey
                | SetVoicePreset
                | SetVoiceStrength
                | GroupTracks
                | UngroupFolder
                | IntoFolder
                | OutOfFolder
                | RenameFolder
                | ImportMidi
                | SetAutoCurve
                | InsertAutoShape
                | ScaleAutoPoints
                | WriteChord
                | ChangeChord
                | MoveChord
                | DeleteChord
                | ReadChords
                | PlaceProgression
                | WriteKeyChange
                | ChangeKeyChange
                | MoveKeyChange
                | DeleteKeyChange
                | FollowChords
                | UnfollowChords
                | WarpAudio
                | SnapOnsets
                | ClearWarp
                | AddReturn
                | RemoveReturn
                | SendBeforeFader
                | SendAfterFader
                | SetOutput
                | MoveVoiceTime
                | SnapVoice
                | AlignVoice
                | Freeze
                | Unfreeze
                | AddLevelPoint
                | MoveLevelPoint
                | DeleteLevelPoint
                | ClearLevel
                | EvenLevel
                | MakeSampler
                | SetSampler
                | MakeHarmony
                | SaveMixSnapshot
                | DeleteMixSnapshot
                | RenameMixSnapshot
                | ApplyMix
                | MoveSection
                | CopySection
                | ReorderSections
                | SetSectionColor
                | MoveEqBand { .. }
                | AddEqBand { .. }
                | RemoveEqBand { .. }
                | AddTrackFromTemplate
                | PutEffectChain
                | TakeFromTake
                | MedianTake
                | ExtractGroove
                | DeleteGroove
                | SetGrooveParent { .. }
                | RunMacro { .. }
                | Replay
                | FixPedal
                | SetOutside
                | AcceptProposal { .. } => {}
            }
        }
        all
    }
}

/// 「（何を）」: the values the screen writes after the name ("3 ノート", "サビ", "4 パッド
/// −10.5 → −12.0 dB", "5 小節目 96 → 120"; mock R10-History).
///
/// `bar` and `beat` are as shown (from 1). A level in dB is `None` for −∞.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum StepWhat {
    /// Nothing follows the name.
    None,
    Notes {
        count: u32,
    },
    /// Points of a CC lane of the piano roll.
    Points {
        count: u32,
    },
    Clips {
        count: u32,
    },
    /// "テイク 1".
    Take {
        number: u32,
    },
    TakeSwitch {
        from: u32,
        to: u32,
    },
    Track {
        track: TrackRef,
    },
    /// A strip of the mixer (the M of a track or of a return).
    Strip {
        strip: StripName,
    },
    /// A place on the timeline, with nothing else to say of it (a ramp set or taken away).
    Place {
        bar: u32,
        beat: u32,
    },
    /// The name of a marker or of a clip.
    Name {
        name: String,
    },
    Renamed {
        from: String,
        to: String,
    },
    /// A tempo at a place: both for a changed value, `to_bpm` only for a point added,
    /// `from_bpm` only for one deleted.
    Tempo {
        bar: u32,
        beat: u32,
        from_bpm: Option<f64>,
        to_bpm: Option<f64>,
    },
    /// As `Tempo`, a meter at the head of a bar.
    Meter {
        bar: u32,
        from: Option<MeterValue>,
        to: Option<MeterValue>,
    },
    /// A tempo point or a meter change moved (`beat` and `to_beat` 1 for a meter change).
    Moved {
        bar: u32,
        beat: u32,
        to_bar: u32,
        to_beat: u32,
    },
    /// The loop's range, "5–9".
    Bars {
        span: BarSpan,
    },
    Gain {
        strip: StripName,
        from_db: Option<f32>,
        to_db: Option<f32>,
    },
    /// −100..=100.
    Pan {
        strip: StripName,
        from: i8,
        to: i8,
    },
    Send {
        track: TrackRef,
        bus: SendBus,
        from_db: Option<f32>,
        to_db: Option<f32>,
    },
    /// The values of `StepName::SetParam`, in the parameter's own unit.
    Param {
        from: f32,
        to: f32,
    },
    Effect {
        effect: EffectName,
    },
    Replaced {
        from: EffectName,
        to: EffectName,
    },
    /// The sound the track has after the step.
    Sound {
        sound: SoundName,
    },
    /// A lane, and for the steps on points how many.
    Lane {
        target: LaneName,
        points: Option<u32>,
    },
    /// 「曲から外す」: how many tracks got the sine wave and how many insert slots were
    /// emptied.
    Missing {
        tracks: u32,
        inserts: u32,
    },
    // Protocol 23 (spec 3 「履歴の行の「（何を）」」, 92-3).
    /// One note: "C4".
    Note {
        key: u8,
    },
    /// "1/16 ・ 12 ノート": the grid of the quantize, `division` steps to a whole note.
    Quantized {
        division: u16,
        triplet: bool,
        count: u32,
    },
    /// "3 ノート ・ 96 → 110" when every note had `from` before and has `to` now; "3 ノート"
    /// when they differ (`None`).
    Velocity {
        count: u32,
        from: Option<u8>,
        to: Option<u8>,
    },
    /// "サステイン ・ 4 点": points of one control. `control` is `None` when the step touched
    /// points of more than one.
    ControlPoints {
        control: Option<ControlKind>,
        count: u32,
    },
    /// "4 パッド ・ 色 3".
    Color {
        track: TrackRef,
        color: u8,
    },
    /// "1 ピアノ ・ グランドピアノ → オルガン".
    SoundReplaced {
        track: TrackRef,
        from: SoundName,
        to: SoundName,
    },
    /// "6 歌 ・ 入口 1 ・ モノ → 入口 2 ・ モノ" (`StepName::SetVocalInput`).
    VocalInput {
        track: TrackRef,
        from: VocalInput,
        to: VocalInput,
    },
    /// "歌 テイク 1 ・ −3.0 → 0.0 dB" (`StepName::SetClipGain`): the clip's name.
    ClipGain {
        name: String,
        from_db: f32,
        to_db: f32,
    },
    // Protocol 33 (round 12).
    /// E3 `StepName::SetSoundKnob`: a knob of `track`, percent before and after.
    SoundKnob {
        track: TrackRef,
        knob: SoundKnob,
        from: f32,
        to: f32,
    },
    /// A2 the steps on a section: the name of its marker, and how many bars (the section's
    /// length; for `StepName::InsertSpace` the bars put in).
    Section {
        name: String,
        bars: u32,
    },
    // round 13 V1
    /// `StepName::PasteLyrics`: how many lines were put in.
    Lines {
        count: u32,
    },
    // round 13 P5
    /// 「CC 21 → 2 歌 の音量」 (`StepName::AssignKnob`, `StepName::RemoveKnob`).
    Knob {
        tie: KnobTieName,
    },
    // round 13 V3
    /// `StepName::SetVoicePreset`: "6 歌 ・ くっきり"; `None` is 「なし」.
    Voice {
        track: TrackRef,
        preset: Option<VoicePresetId>,
    },
    /// `StepName::SetVoiceStrength`: "6 歌 ・ 60 → 85 %".
    VoiceStrength {
        track: TrackRef,
        from: u8,
        to: u8,
    },
    // round 13 P1
    /// "ドラム ・ 3 トラック": a folder and how many tracks it got (`StepName::GroupTracks`);
    /// `count` 0 for `StepName::UngroupFolder`, which says only the folder.
    Folder {
        folder: FolderRef,
        count: u32,
    },
    /// "3 ベース ・ ドラム": a track and the folder it went into or out of.
    TrackFolder {
        track: TrackRef,
        folder: FolderRef,
    },
    // round 14 E7
    /// "Am7".
    Chord {
        chord: crate::ChordName,
    },
    /// "C → Am7" (`StepName::ChangeChord`).
    ChordChange {
        from: crate::ChordName,
        to: crate::ChordName,
    },
    /// "G メジャー".
    Key {
        key: crate::KeyName,
    },
    /// "G メジャー → A メジャー" (`StepName::ChangeKeyChange`).
    KeyChange {
        from: crate::KeyName,
        to: crate::KeyName,
    },
    /// "4 コード": how many chords went into the lane.
    Chords {
        count: u32,
    },
    // round 14 M1
    /// "3 ベース ・ センド C": a send of a track (`StepName::SendBeforeFader`,
    /// `SendAfterFader`).
    SendOf {
        track: TrackRef,
        bus: SendBus,
    },
    /// "3 ベース → ドラム": a track or a folder's bus, and where its sound goes now.
    Output {
        strip: StripName,
        to: crate::OutputName,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct MeterValue {
    pub num: u8,
    pub den: u8,
}

/// A strip as a row names it. A track by its number and name when the step was made: it may
/// be gone by now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum StripName {
    Track { track: TrackRef },
    Return { bus: SendBus },
    Master,
    // round 13 P1
    Folder { folder: FolderRef },
}

/// Where the step was made, the right column of a row ("ピアノロール", "ミキサー", "アレンジ",
/// "4 パッド"; mock R10-History).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum StepPlace {
    Arrange,
    PianoRoll,
    Mixer,
    Track {
        track: TrackRef,
    },
    /// "5 Surge XT ・ プラグインの窓" (spec 6).
    PluginWindow {
        strip: StripName,
    },
    /// Round 12 M5: the master's lane, at the foot of the arrange ("マスター").
    Master,
}
