use std::collections::BTreeSet;

use meloet_model::effects::EffectKind;
use meloet_model::{Bus, ClipEdge, InsertId, MarkerId};
use meloet_protocol::{
    AutomationCommand, Command, MixerCommand, SendBus, SendBus as ProtocolBus, SongCommand,
    StripRef, TimelineCommand,
};

use super::*;
use crate::play::tests::{cmd, ready};

const Q: u64 = meloet_model::TICKS_PER_QUARTER;

/// One of every kind of step. A kind added to `StepKind` and not to the list does not build.
fn every_step_kind() -> Vec<StepKind> {
    use StepKind::*;
    let (track, clip, marker) = (TrackId(1), ClipId(9), MarkerId(9));
    let strip = StripId::Track(track);
    let home = meloet_model::LaneHome::Track(track);
    let place = PluginPlace::Instrument(track);
    let target = ModelTarget::Insert {
        insert: InsertId(9),
        param: 0,
    };
    let tempo = meloet_model::Tempo::from_centi(12_000).unwrap();
    let meter = meloet_model::Meter::FOUR_FOUR;
    let kind = EffectKind::Compressor;
    let range = TickRange::new(0, 4 * Q).unwrap();
    let count = 3;
    let all = vec![
        Record {
            track,
            clip,
            takes: 1,
        },
        SwitchTake {
            clip,
            from: 0,
            to: 1,
        },
        DeleteTake { clip, index: 0 },
        DeleteOtherTakes { clip, index: 1 },
        DeleteClips { count, cut: false },
        DeleteClips { count, cut: true },
        Tempo {
            from: tempo,
            to: tempo,
        },
        Meter {
            from: meter,
            to: meter,
        },
        AddTempoPoint { tick: 4 * Q, tempo },
        MoveTempoPoint {
            from: 4 * Q,
            to: 8 * Q,
            tempo,
        },
        SetTempoPoint {
            tick: 4 * Q,
            from: tempo,
            to: tempo,
        },
        SetTempoRamp {
            tick: 4 * Q,
            on: true,
        },
        SetTempoRamp {
            tick: 4 * Q,
            on: false,
        },
        DeleteTempoPoint { tick: 4 * Q },
        AddMeterChange { bar: 4, meter },
        MoveMeterChange { from: 4, to: 8 },
        SetMeterChange {
            bar: 4,
            from: meter,
            to: meter,
        },
        DeleteMeterChange { bar: 4 },
        AddMarker { marker },
        RenameMarker { marker },
        MoveMarker { marker },
        DeleteMarker { marker },
        SetLoop { range },
        Mute { track, muted: true },
        Mute {
            track,
            muted: false,
        },
        RenameTrack { track },
        SetTrackColor { track },
        DeleteTrack { track },
        MoveTrack { track },
        AddTrack { track },
        SetInstrument { track },
        RemoveMissing {
            tracks: 1,
            inserts: 1,
        },
        WriteNote {
            clip,
            clip_made: false,
            count,
        },
        MoveNotes {
            clip,
            count,
            copy: false,
        },
        MoveNotes {
            clip,
            count,
            copy: true,
        },
        ResizeNotes { clip, count },
        DeleteNotes {
            clip,
            count,
            cut: false,
        },
        DeleteNotes {
            clip,
            count,
            cut: true,
        },
        ChangeVelocity { clip, count },
        PasteNotes { clip, count },
        Quantize { clip, count },
        Unquantize { clip, count },
        SetNotesField {
            clip,
            count,
            field: NoteField::Key,
        },
        AddControl { clip },
        MoveControls { clip, count },
        DeleteControls { clip, count },
        MoveClips { count, copy: false },
        MoveClips { count, copy: true },
        DuplicateClips { count },
        PasteClips { count },
        TrimClip {
            clip,
            edge: ClipEdge::End,
        },
        SetGain { strip },
        SetPan { strip },
        SetSend { track, bus: Bus::A },
        SetParam {
            strip,
            slot: 0,
            kind,
            param: 0,
        },
        AddEffect {
            strip,
            slot: 0,
            kind,
        },
        RemoveEffect {
            strip,
            slot: 0,
            kind,
        },
        AddPlugin { place },
        RemovePlugin { place },
        Bypass {
            strip,
            slot: 0,
            bypassed: true,
        },
        Bypass {
            strip,
            slot: 0,
            bypassed: false,
        },
        MoveInsert {
            strip,
            from: 0,
            to: 1,
        },
        ReplaceEffect { strip, slot: 0 },
        PluginWindow { place },
        SetPluginParam { place, param: 0 },
        MuteReturn {
            bus: Bus::A,
            muted: true,
        },
        SaveMuteSet { index: 0 },
        RecallMuteSet { index: 0 },
        DeleteMuteSet { index: 0 },
        RenameMuteSet { index: 0 },
        Batch { count: 3 },
        RemoveInstrument { track },
        AddLane { home, target },
        DeleteLane { home, target },
        AddAutoPoint { home, target },
        MoveAutoPoints {
            home,
            target,
            count,
        },
        DeleteAutoPoints {
            home,
            target,
            count,
        },
        WriteAutomation { home, target },
        RestLane { home, target },
        RestoreLane { home, target },
        Recovered,
        DiscardRecovered,
        SetVocalInput { track },
        SplitClips { count: 2 },
        RenameClip { clip },
        JoinClips { clip, count: 2 },
        CreateClip { clip },
        ImportAudio { count: 3 },
        SetClipGain { clip },
        SetClipFade { clip },
        SetClipFollow { clip },
        SetSourceTempo { clip },
        FixPitch { clip },
        SetPitchMethod { clip },
        SetClipPitch { clip },
        SetClipsGain { count: 3 },
        SetClipsFollow { count: 2 },
        SetClipsPitch { count: 2 },
        RemoveAudio {
            audio: meloet_model::AudioId(31),
            clips: 2,
        },
        ScaleVelocity { clip, count },
        RampVelocity { clip, count },
        RandomVelocity { clip, count },
        Legato { clip, count },
        Strum { clip, count },
        JitterStarts { clip, count },
        Transpose { clip, count },
        MirrorKeys { clip, count },
        ReverseStarts { clip, count },
        DuplicateTrack { track },
        NormalizeClips { count: 2 },
        ReverseClips { count: 1 },
        KeepPlayed {
            track,
            clip,
            takes: 1,
        },
        PlacePattern { track, clip },
        RepeatClips { count: 3 },
        ApplyPreset {
            strip,
            slot: 0,
            kind,
        },
        LowerAll { count: 4 },
        SetArp { track },
        SetSoundKnob {
            track,
            knob: meloet_model::SoundKnob::Brightness,
        },
        DuplicateSection { marker, bars: 8 },
        DeleteSection { marker, bars: 8 },
        InsertSpace { marker, bars: 4 },
        Bounce { track },
        AddFadeOut { range },
        SetComp { clip },
        ClearComp { clip },
        SetClipTune { clip },
        SetPluginOutput { track },
        WriteLyric {
            lyric: meloet_model::LyricId(9),
        },
        EditLyric {
            lyric: meloet_model::LyricId(9),
        },
        MoveLyric {
            lyric: meloet_model::LyricId(9),
        },
        DeleteLyric {
            lyric: meloet_model::LyricId(9),
        },
        PasteLyrics { count: 3 },
        AssignKnob { channel: 0, cc: 21 },
        RemoveKnob { channel: 0, cc: 21 },
        SetKey { track, slot: 0 },
        SetVoicePreset { track },
        SetVoiceStrength { track },
        GroupTracks {
            folder: meloet_model::FolderId(90),
            count: 2,
        },
        Ungroup {
            folder: meloet_model::FolderId(90),
        },
        IntoFolder {
            track,
            folder: meloet_model::FolderId(90),
        },
        OutOfFolder {
            track,
            folder: meloet_model::FolderId(90),
        },
        RenameFolder {
            folder: meloet_model::FolderId(90),
        },
        MuteFolder {
            folder: meloet_model::FolderId(90),
            muted: true,
        },
        ImportMidi {
            tracks: 2,
            notes: 40,
        },
        SetAutoCurve { home, target },
        InsertAutoShape { home, target },
        ScaleAutoPoints {
            home,
            target,
            count,
        },
        WriteChord {
            chord: meloet_model::ChordId(9),
        },
        ChangeChord {
            chord: meloet_model::ChordId(9),
        },
        MoveChord {
            chord: meloet_model::ChordId(9),
        },
        DeleteChord {
            chord: meloet_model::ChordId(9),
        },
        ReadChords { track, count: 4 },
        PlaceProgression { clip, count: 4 },
        WriteKeyChange {
            key: meloet_model::KeyChangeId(9),
        },
        ChangeKeyChange {
            key: meloet_model::KeyChangeId(9),
        },
        MoveKeyChange {
            key: meloet_model::KeyChangeId(9),
        },
        DeleteKeyChange {
            key: meloet_model::KeyChangeId(9),
        },
        FollowChords { track, on: true },
        FollowChords { track, on: false },
        WarpAudio { clip },
        SnapOnsets { clip },
        ClearWarp { clip },
        AddReturn { bus: Bus::C },
        RemoveReturn { bus: Bus::C },
        SetSendPre {
            track,
            bus: Bus::A,
            pre: true,
        },
        SetSendPre {
            track,
            bus: Bus::A,
            pre: false,
        },
        SetTrackOutput {
            track,
            to: meloet_model::OutTo::Master,
        },
        SetFolderOutput {
            folder: meloet_model::FolderId(9),
            to: meloet_model::OutTo::Master,
        },
        MoveVoiceTime { clip },
        SnapVoice { clip },
        AlignVoice { clip },
        Freeze { track },
        Unfreeze { track },
        AddLevelPoint { clip },
        MoveLevelPoint { clip },
        DeleteLevelPoint { clip },
        ClearLevel { clip },
        EvenLevel { clip },
        EvenLevelVolume { track },
        MakeSampler { track },
        SetSampler { track },
        MakeHarmony { track },
        SaveMixSnapshot { index: 0 },
        DeleteMixSnapshot { index: 0 },
        RenameMixSnapshot { index: 0 },
        ApplyMix {
            snapshot: None,
            strip: None,
        },
        MoveSection { marker, bars: 8 },
        CopySection { marker, bars: 8 },
        ReorderSections { sections: 5 },
        SetSectionColor { marker },
        MoveEqBand {
            strip: StripId::Track(track),
            slot: 0,
            band: 2,
        },
        AddEqBand {
            strip: StripId::Master,
            slot: 1,
            band: 4,
        },
        RemoveEqBand {
            strip: StripId::Track(track),
            slot: 0,
            band: 7,
        },
        AddTrackFromTemplate { track },
        PutEffectChain {
            strip: StripId::Master,
        },
        TakeFromTake { clip, count: 2 },
        MedianTake { clip, takes: 3 },
        ExtractGroove { index: 0 },
        DeleteGroove { index: 0 },
        SetGrooveParent { track, on: true },
        SetGrooveParent { track, on: false },
        Replay { track, clip },
        FixPedal { clip, count: 2 },
        SetOutside { track },
        AcceptProposal { parts: 2, of: 3 },
    ];
    for kind in &all {
        match kind {
            Record { .. }
            | SwitchTake { .. }
            | DeleteTake { .. }
            | DeleteOtherTakes { .. }
            | DeleteClips { .. }
            | Tempo { .. }
            | Meter { .. }
            | AddTempoPoint { .. }
            | MoveTempoPoint { .. }
            | SetTempoPoint { .. }
            | SetTempoRamp { .. }
            | DeleteTempoPoint { .. }
            | AddMeterChange { .. }
            | MoveMeterChange { .. }
            | SetMeterChange { .. }
            | DeleteMeterChange { .. }
            | AddMarker { .. }
            | RenameMarker { .. }
            | MoveMarker { .. }
            | DeleteMarker { .. }
            | SetLoop { .. }
            | Mute { .. }
            | RenameTrack { .. }
            | SetTrackColor { .. }
            | DeleteTrack { .. }
            | MoveTrack { .. }
            | AddTrack { .. }
            | SetInstrument { .. }
            | RemoveMissing { .. }
            | WriteNote { .. }
            | MoveNotes { .. }
            | ResizeNotes { .. }
            | DeleteNotes { .. }
            | ChangeVelocity { .. }
            | PasteNotes { .. }
            | Quantize { .. }
            | Unquantize { .. }
            | SetNotesField { .. }
            | AddControl { .. }
            | MoveControls { .. }
            | DeleteControls { .. }
            | MoveClips { .. }
            | DuplicateClips { .. }
            | PasteClips { .. }
            | TrimClip { .. }
            | SetGain { .. }
            | SetPan { .. }
            | SetSend { .. }
            | SetParam { .. }
            | AddEffect { .. }
            | RemoveEffect { .. }
            | AddPlugin { .. }
            | RemovePlugin { .. }
            | Bypass { .. }
            | MoveInsert { .. }
            | ReplaceEffect { .. }
            | PluginWindow { .. }
            | SetPluginParam { .. }
            | MuteReturn { .. }
            | SaveMuteSet { .. }
            | RecallMuteSet { .. }
            | DeleteMuteSet { .. }
            | RenameMuteSet { .. }
            | Batch { .. }
            | RemoveInstrument { .. }
            | AddLane { .. }
            | DeleteLane { .. }
            | AddAutoPoint { .. }
            | MoveAutoPoints { .. }
            | DeleteAutoPoints { .. }
            | WriteAutomation { .. }
            | RestLane { .. }
            | RestoreLane { .. }
            | Recovered
            | DiscardRecovered
            | SetVocalInput { .. }
            | SplitClips { .. }
            | RenameClip { .. }
            | JoinClips { .. }
            | CreateClip { .. }
            | ImportAudio { .. }
            | SetClipGain { .. }
            | SetClipFade { .. }
            | SetClipFollow { .. }
            | SetSourceTempo { .. }
            | FixPitch { .. }
            | SetPitchMethod { .. }
            | SetClipPitch { .. }
            | SetClipsGain { .. }
            | SetClipsFollow { .. }
            | SetClipsPitch { .. }
            | RemoveAudio { .. }
            | ScaleVelocity { .. }
            | RampVelocity { .. }
            | RandomVelocity { .. }
            | Legato { .. }
            | DuplicateTrack { .. }
            | NormalizeClips { .. }
            | ReverseClips { .. }
            | KeepPlayed { .. }
            | PlacePattern { .. }
            | RepeatClips { .. }
            | ApplyPreset { .. }
            | LowerAll { .. }
            | SetArp { .. }
            | SetSoundKnob { .. }
            | DuplicateSection { .. }
            | DeleteSection { .. }
            | InsertSpace { .. }
            | Bounce { .. }
            | AddFadeOut { .. }
            | SetComp { .. }
            | ClearComp { .. }
            | SetClipTune { .. }
            | SetPluginOutput { .. }
            | Strum { .. }
            | JitterStarts { .. }
            | Transpose { .. }
            | MirrorKeys { .. }
            | ReverseStarts { .. }
            | WriteLyric { .. }
            | EditLyric { .. }
            | MoveLyric { .. }
            | DeleteLyric { .. }
            | PasteLyrics { .. }
            | AssignKnob { .. }
            | RemoveKnob { .. }
            | SetKey { .. }
            | SetVoicePreset { .. }
            | SetVoiceStrength { .. }
            | GroupTracks { .. }
            | Ungroup { .. }
            | IntoFolder { .. }
            | OutOfFolder { .. }
            | RenameFolder { .. }
            | MuteFolder { .. }
            | ImportMidi { .. }
            | SetAutoCurve { .. }
            | InsertAutoShape { .. }
            | ScaleAutoPoints { .. }
            | WriteChord { .. }
            | ChangeChord { .. }
            | MoveChord { .. }
            | DeleteChord { .. }
            | ReadChords { .. }
            | PlaceProgression { .. }
            | WriteKeyChange { .. }
            | ChangeKeyChange { .. }
            | MoveKeyChange { .. }
            | DeleteKeyChange { .. }
            | FollowChords { .. }
            | WarpAudio { .. }
            | SnapOnsets { .. }
            | ClearWarp { .. }
            | AddReturn { .. }
            | RemoveReturn { .. }
            | SetSendPre { .. }
            | SetTrackOutput { .. }
            | SetFolderOutput { .. }
            | MoveVoiceTime { .. }
            | SnapVoice { .. }
            | AlignVoice { .. }
            | Freeze { .. }
            | Unfreeze { .. }
            | AddLevelPoint { .. }
            | MoveLevelPoint { .. }
            | DeleteLevelPoint { .. }
            | ClearLevel { .. }
            | EvenLevel { .. }
            | EvenLevelVolume { .. }
            | MakeSampler { .. }
            | SetSampler { .. }
            | MakeHarmony { .. }
            | SaveMixSnapshot { .. }
            | DeleteMixSnapshot { .. }
            | RenameMixSnapshot { .. }
            | ApplyMix { .. }
            | MoveSection { .. }
            | CopySection { .. }
            | ReorderSections { .. }
            | SetSectionColor { .. }
            | MoveEqBand { .. }
            | AddEqBand { .. }
            | RemoveEqBand { .. }
            | AddTrackFromTemplate { .. }
            | PutEffectChain { .. }
            | TakeFromTake { .. }
            | MedianTake { .. }
            | ExtractGroove { .. }
            | DeleteGroove { .. }
            | SetGrooveParent { .. }
            | Replay { .. }
            | FixPedal { .. }
            | SetOutside { .. }
            | AcceptProposal { .. } => {}
        }
    }
    all
}

fn kind_of(name: &StepName) -> String {
    serde_json::to_value(name).unwrap()["kind"]
        .as_str()
        .unwrap()
        .to_owned()
}

/// A step with no name in the history band fails here (and a name no step has, too): the
/// screen's side of it is `ui/tests/features/history/stepNames.test.ts`.
#[test]
fn every_step_has_a_name_and_every_name_a_step() {
    let doc = Doc::new_default();
    let named: BTreeSet<String> = every_step_kind()
        .into_iter()
        .map(|kind| {
            let (name, _, _) = step_text(&StepRow {
                kind,
                number: 1,
                before: &doc,
                after: &doc,
            });
            kind_of(&name)
        })
        .collect();
    let mut names: BTreeSet<String> = StepName::every_kind().iter().map(kind_of).collect();
    // The run of a macro is named by what core noted of the step (`StepNotes::macros`),
    // whatever kind the step has.
    assert!(names.remove("runMacro"));
    assert_eq!(named, names);
}

#[test]
fn the_history_section_counts_and_the_rows_say_what_each_step_did() {
    let mut m = ready();
    assert_eq!(m.view().history, HistoryView::default());
    assert!(m.history_rows(1, 100).is_empty());
    assert_eq!(m.lane(1), None);

    cmd(
        &mut m,
        Command::Timeline(TimelineCommand::SetTempo { bpm: 120.0 }),
    );
    cmd(
        &mut m,
        Command::Mixer(MixerCommand::SetGain {
            strip: StripRef::Track { id: 1 },
            db: Some(-12.0),
            commit: true,
        }),
    );
    cmd(
        &mut m,
        Command::Mixer(MixerCommand::SetGain {
            strip: StripRef::Return {
                bus: ProtocolBus::A,
            },
            db: None,
            commit: true,
        }),
    );
    let h = m.view().history;
    assert_eq!((h.total, h.redo, h.current), (3, 0, 3));
    let rows = m.history_rows(1, 100);
    assert_eq!(rows.len(), 3);
    assert_eq!(h.newest, rows[2].step);
    assert_eq!(rows.iter().map(|r| r.index).collect::<Vec<_>>(), [1, 2, 3]);
    let track = TrackRef {
        number: 1,
        name: "ピアノ".into(),
    };
    assert_eq!(
        (&rows[0].name, &rows[0].what, &rows[0].place),
        (
            &StepName::SetTempo,
            &StepWhat::Tempo {
                bar: 1,
                beat: 1,
                from_bpm: Some(96.0),
                to_bpm: Some(120.0)
            },
            &Some(StepPlace::Arrange)
        )
    );
    assert_eq!(
        (&rows[1].name, &rows[1].what, &rows[1].place),
        (
            &StepName::SetGain,
            &StepWhat::Gain {
                strip: StripName::Track { track },
                from_db: Some(0.0),
                to_db: Some(-12.0)
            },
            &Some(StepPlace::Mixer)
        )
    );
    assert_eq!(
        rows[2].what,
        StepWhat::Gain {
            strip: StripName::Return { bus: SendBus::A },
            from_db: Some(0.0),
            to_db: None
        }
    );

    // Undo moves 「いまここ」 only: the rows and their numbers stay.
    cmd(&mut m, Command::Song(SongCommand::Undo));
    cmd(&mut m, Command::Song(SongCommand::Undo));
    let undone = m.view().history;
    assert_eq!((undone.total, undone.redo, undone.current), (3, 2, 1));
    assert_eq!(undone.newest, h.newest);
    assert_eq!(m.history_rows(1, 100), rows);
    assert_eq!(m.history_rows(2, 2), rows[1..2]);
    assert_eq!(m.history_rows(0, 1), rows[..1], "rows count from 1");
    assert!(m.history_rows(4, 9).is_empty());

    // A new step takes the place of the undone ones.
    cmd(
        &mut m,
        Command::Timeline(TimelineCommand::SetMeter { num: 3, den: 4 }),
    );
    let now = m.view().history;
    assert_eq!((now.total, now.redo, now.current), (2, 0, 2));
    let new = m.history_rows(1, 100);
    assert_eq!(new[0], rows[0]);
    assert_eq!(new[1].name, StepName::SetMeter);
    assert_eq!(new[1].step, now.newest);
    assert!(rows.iter().all(|r| r.step != new[1].step));

    // A jump moves 「いまここ」 only, as undo does; a lane is a step.
    let before = m.view();
    cmd(
        &mut m,
        Command::Song(SongCommand::HistoryJump {
            index: 1,
            step: new[0].step,
        }),
    );
    let jumped = m.view().history;
    assert_eq!((jumped.total, jumped.redo, jumped.current), (2, 1, 1));
    assert_eq!(jumped.newest, now.newest);
    assert_eq!(m.history_rows(1, 100), new);
    cmd(
        &mut m,
        Command::Song(SongCommand::HistoryJump {
            index: 2,
            step: new[1].step,
        }),
    );
    assert_eq!(
        (&m.view().song, &m.view().history),
        (&before.song, &before.history)
    );
    cmd(
        &mut m,
        Command::Automation(AutomationCommand::AddLane {
            home: meloet_protocol::LaneHome::Track { track: 1 },
            target: meloet_protocol::AutoTarget::Volume,
        }),
    );
    let after = m.view();
    assert_eq!(after.history.total, before.history.total + 1);
    assert_eq!(after.song.tracks[0].lanes.len(), 1);
    assert_eq!(after.automation, meloet_protocol::AutomationView::default());
}
