use serde::{Deserialize, Serialize};

use crate::{
    BlobPart, ClipField, CompPiece, DropMode, EvenLevelAsk, GuideChoice, HarmonyKind, PitchFix,
    PitchMethod, StretchChange, TickSpan,
};

/// Screen → Rust: the intents of `Command::Audio`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum AudioCommand {
    /// A value of a vocal clip, as one step: the end of a drag of the volume line or of a
    /// fade handle, a double click on the volume line (`GainDb` 0), and a value typed into
    /// the panel 「選んだクリップ」. `value` is ticks, or dB for `GainDb`. Rust puts it into
    /// its range (the volume `CLIP_GAIN_MIN_DB..=CLIP_GAIN_MAX_DB`; a fade no longer than the
    /// clip less the other fade; a length of at least a tick). `Start` and `Length` also work
    /// on a keys clip; a `Start` or `Length` that would overlap another clip does nothing
    /// (`StatusMessage::ClipsNotMoved`). Nothing happens for a `clip` that is no clip's id,
    /// or a value that is not a number.
    SetClipField {
        clip: u32,
        field: ClipField,
        value: f64,
    },
    /// 「音のファイルを入れる…」 of the menu 「ファイル」 (`track: None`) and of the right click
    /// on a vocal track (its id): Rust shows the PC's window for choosing files (wav, mp3,
    /// flac, ogg; more than one may be chosen). They go in at the play line: on `track`, or
    /// for `None` on the selected track when that is a vocal track, else on a new vocal
    /// track. More than one go one after the other in the order of their names
    /// (`DropMode::InRow`). One step for all of them (`StatusMessage::AudioImported`); a
    /// file that does not read is left out (`StatusMessage::AudioUnreadable`). A file that
    /// would overlap a clip of the track goes to a new vocal track. Not while counting in
    /// or recording.
    ImportAudio {
        track: Option<u32>,
    },
    /// The screen's answer to `Event::FileDrop`: where the audio files that were let go of
    /// go. `drop` is that event's; an answer to another drop does nothing. `track`: the
    /// vocal track they were let go of over, `None` over a keys track or below the tracks
    /// (a new vocal track). `tick`: where, already on the beat. `mode` for two or more
    /// files (spec 3, 30-C): `Separate` makes a new vocal track for each of them, whatever
    /// `track` is; `InRow` puts them on `track`. One file alone goes on `track`. Otherwise
    /// as `ImportAudio`.
    DropAudio {
        drop: u32,
        track: Option<u32>,
        tick: u64,
        mode: DropMode,
    },
    /// 「さがす…」 on the notice of an audio file that is not found
    /// (`SelectedClip::missing`): Rust shows the PC's window for choosing a file. The chosen
    /// file is copied to where the song looks for its audio, under the missing file's name,
    /// and every clip that plays it sounds again. Not a step: the song does not change.
    /// 「曲から外す」 is `RemoveMissing` with `MissingRef::Audio`.
    FindAudio {
        audio: u32,
    },
    // Stretching and pitch (protocol 25; spec 3, 28-A and Y22; docs/architecture.md 22-19).
    /// A row of the group 「のび縮み ・ 音の高さ」 of the panel 「選んだクリップ」, as one step:
    /// a switch that was pressed, or a number that was typed (`StretchChange`). The clip's
    /// place and its length in ticks stay whatever changes; what changes is which audio of
    /// the file sounds where, and how. When the audio no longer comes out as the file is, it
    /// is made anew (`AudioJobKind::Rendering`), and until that is done the clip sounds
    /// unstretched and unpitched. Nothing happens for a `clip` that is no vocal clip's id, a
    /// value the clip has already, a number that is not one, or while counting in or
    /// recording.
    SetClipStretch {
        clip: u32,
        change: StretchChange,
    },
    /// 「さがす」 beside 「この音のテンポ」: Rust takes the length of the clip's audio as 1, 2,
    /// 4 or 8 bars of the meter at the clip's start; of the tempos that makes, those from 60
    /// to 180; of those, the one nearest to the song's tempo at the clip's start (as a
    /// ratio; of two as near, the slower). It becomes the tempo of the audio, as
    /// `StretchChange::SourceBpm` (one step, a new take;
    /// `StatusMessage::SourceTempoFound`). Following stays as it is: the person turns it on.
    /// When no tempo fits, nothing changes (`StatusMessage::SourceTempoNotFound`). Nothing
    /// happens for a `clip` that is no vocal clip's id, or while counting in or recording.
    FindSourceTempo {
        clip: u32,
    },
    /// The end of a drag of the volume line of one of two or more selected vocal clips
    /// (39-B): every clip of `clips` moves by the same `by_db`, each put into
    /// `CLIP_GAIN_MIN_DB..=CLIP_GAIN_MAX_DB` on its own. One step (`StepName::SetClipGain`,
    /// `StepWhat::Clips`). Ids that are no vocal clip's are passed by; nothing happens when
    /// none is left, for 0, or a value that is not a number.
    ShiftClipGains {
        clips: Vec<u32>,
        by_db: f64,
    },
    /// 「音量」 typed into 「まとめて変える」 (40-A): every clip of `clips` gets `db`, put into
    /// its range. One step, as `ShiftClipGains`.
    SetClipGains {
        clips: Vec<u32>,
        db: f64,
    },
    /// 「曲のテンポについていく」, 「音の高さ」 or 「声の感じを保つ」 of 「まとめて変える」: the
    /// change of `SetClipStretch` for every clip of `clips`, as one step. `SourceBpm` does
    /// nothing here (it is only in the panel of one clip). Clips that have the value
    /// already are left as they are; nothing happens when every one has it.
    SetClipsStretch {
        clips: Vec<u32>,
        change: StretchChange,
    },
    /// 「ノーマライズ」 of the right-click menu of vocal clips: the volume of each clip, so
    /// that the loudest sample of its shown take is −1.0 dBFS. One step (「ノーマライズ」).
    NormalizeClips {
        clips: Vec<u32>,
    },
    /// 「逆にする」: the shown take of each vocal clip becomes a new take of its audio
    /// backwards. One step (「逆にする」) once the files are made. A clip
    /// with 「いいとこ取り」 (`ClipView::comp`) is passed by.
    ReverseClips {
        clips: Vec<u32>,
    },
    /// 「音のクリップにする」 of the right-click menu of keys clips: the track of `clips`
    /// sounds alone, through its instrument and inserts (fader 0 dB, pan in the middle, no
    /// sends, no inserts of the master), from the earliest start to the latest end and its
    /// tail (10 s at most), in a background job (`AudioWorkView::bounce`). When done, one
    /// step (「音のクリップにする」): a new vocal track right below with the audio, its name
    /// 「（元の名前）（音）」, the volume, pan and sends of the track; the track is muted.
    /// Nothing for clips of more than one track or no keys clip; refused
    /// (`StatusMessage::BounceBusy`) while an export, the AI link's export or another bounce
    /// runs or the export dialog is open, and at 1024 tracks (`StatusMessage::TooManyTracks`).
    /// When the job is done: while counting in or recording, the step waits for the end; a
    /// track that is gone by then, or another song, throws the audio away
    /// (`StatusMessage::BounceGone`); 1024 tracks by then, too (`StatusMessage::TooManyTracks`).
    BounceToAudio {
        clips: Vec<u32>,
    },
    /// 「このトラックを音にする」 of the right-click menu of a keys track's head: as
    /// `BounceToAudio`, from the first clip's start to the last clip's end. A track with no
    /// clip: `StatusMessage::NothingToBounce`.
    BounceTrack {
        track: u32,
    },
    /// 「やめる」 of the status line while bouncing: the job stops, what it made is thrown
    /// away (`StatusMessage::BounceCancelled`).
    CancelBounce,
    /// The end of a drag over a take's row of the band 「いいとこ取り」: the clip's comp
    /// becomes `pieces` (`ClipView::comp`), one step (「いいとこ取り」). `span` is the clip's
    /// start and end as the screen drew the band: when the clip has another start or end by
    /// now, or `pieces` break the rules of `CompPiece` (the first at 0, in the order of
    /// `from`, inside the clip, no two in a row of one take) or name no take of the clip,
    /// nothing happens. Only for a vocal clip of two takes or more. The takes do not change.
    SetComp {
        clip: u32,
        span: TickSpan,
        pieces: Vec<CompPiece>,
    },
    /// 「もとに戻す」 of the band: the comp goes, and the shown take sounds whole. One step
    /// (「いいとこ取りを外す」). Nothing for a clip with no comp.
    ClearComp {
        clip: u32,
    },
    /// 「音程を直す」: the blobs of the shown take of the vocal clip `clip` that start at the
    /// file frames `blobs` (`VoiceBlob::from`) are moved, put on keys, made flat or brought
    /// to the scale (`change`). One step (`StepName::FixPitch`): the clip shows a take with a
    /// new id over the same audio, and the sound is made in the background as for
    /// 「音程を寄せる」.
    /// Nothing when `take` is not the clip's shown take any more, for a blob that is not
    /// there, when nothing would change, while the pitch is not found yet
    /// (`VoiceState::Ready` only), and while counting in or recording.
    FixPitch {
        clip: u32,
        take: u32,
        blobs: Vec<u64>,
        change: PitchFix,
    },
    /// 「作り方」 of the vocal clip `clip` (`VoiceView::method`). One step
    /// (`StepName::SetPitchMethod`); the sound of a tuned or fixed clip is made again where
    /// the engine changes. Nothing for the method the clip has, for a keys clip, and while
    /// counting in or recording.
    SetPitchMethod {
        clip: u32,
        method: PitchMethod,
    },
    /// 「ワープ」 of the panel 「選んだクリップ」: the onsets of the panel's clip are looked for
    /// and shown (`SelectedClip::warp`). Not part of the song and not a step; off at first.
    ShowWarp {
        on: bool,
    },
    /// A warp marker dragged: the audio of the onset `onset` (a frame of `WarpView::onsets`)
    /// of the take `take` (the one the clip shows) is to sound at `tick` of the song. The
    /// onsets beside it stay where they sound (the ends of the take where there is none), and
    /// the audio between is stretched, to no more than twice or half its speed. One step
    /// (`StepName::WarpAudio`): the clip shows a take with a new id over the same audio. An
    /// old `take`, an `onset` that is none, a `tick` that is no number and a place it is at
    /// already do nothing.
    MoveWarpMarker {
        clip: u32,
        take: u32,
        onset: u64,
        tick: f64,
    },
    /// 「頭を拍に寄せる」: every onset of what the clip sounds goes to the nearest line of a
    /// grid of `grid` ticks (the lines the piano roll draws: counted from the head of each
    /// time signature), the stronger first where two cannot both go; the clip's two ends stay. One step (`StepName::SnapOnsets`).
    SnapOnsets {
        clip: u32,
        take: u32,
        grid: u64,
    },
    /// 「ワープを消す」: the take loses its markers. One step (`StepName::ClearWarp`).
    ClearWarp {
        clip: u32,
        take: u32,
    },
    // `crate::voice_time`: the timing of a vocal clip's voice. Each of the three
    // that move is one step and gives the clip a take with a new id over the same audio and
    // other warp markers; an old `take`, a blob that is none, and a place the blobs are at
    // already do nothing.
    /// The blobs `blobs` (`VoiceBlob::from`) of the take `take` dragged left or right:
    /// `part` of each moves by the same distance, the one that brings `part` of the blob
    /// `anchor` (one of `blobs`) to `tick` of the song, as far as the audio beside them is
    /// stretched to no more than twice or half its speed. The heads of the blobs before and
    /// after stay where they sound. `StepName::MoveVoiceTime`.
    MoveVoiceBlobs {
        clip: u32,
        take: u32,
        blobs: Vec<u64>,
        part: BlobPart,
        anchor: u64,
        tick: f64,
    },
    /// 「頭を拍に寄せる」 of the chosen blobs: the head of each goes to the nearest line of a
    /// grid of `grid` ticks (the lines the piano roll draws: counted from the head of each
    /// time signature). A blob keeps its length when the silence after it can take that up; else only its head moves. `StepName::SnapVoice`.
    SnapVoiceBlobs {
        clip: u32,
        take: u32,
        blobs: Vec<u64>,
        grid: u64,
    },
    /// 「主旋律にそろえる」 of the chosen blobs: each head goes to the head of the lead
    /// (`VoiceView::lead`, when it is `ready`) it is matched to, in the order of both and no
    /// further than `ALIGN_REACH_MS` away; a blob with no partner stays.
    /// `StepName::AlignVoice`.
    AlignVoiceBlobs {
        clip: u32,
        take: u32,
        blobs: Vec<u64>,
    },
    /// 「主旋律」 of the piano roll's voice panel: the vocal track whose voice the chosen blobs
    /// are aligned to, or none. Its voice is looked for under the shown clip. Not part of the
    /// song and not a step; none at first. Nothing for a track that is no vocal track.
    SetVoiceLead {
        track: Option<u32>,
    },
    /// A point put on the volume line of a vocal clip at `tick` (from the clip's start; put
    /// inside it), at `db` (put into the clip volume's range). On a clip with no line the
    /// line also gets a point at each end at 0 dB. One step (`StepName::AddLevelPoint`).
    AddLevelPoint {
        clip: u32,
        tick: u64,
        db: f32,
    },
    /// The point of the line at tick `from` dragged to `tick` and `db`; it stays between
    /// the points beside it. One step. Nothing when the line has no point at `from`.
    MoveLevelPoint {
        clip: u32,
        from: u64,
        tick: u64,
        db: f32,
    },
    /// The point of the line at `tick` taken away (a double click on it); the last one
    /// takes the line with it. One step.
    DeleteLevelPoint {
        clip: u32,
        tick: u64,
    },
    /// 「線を消す」: the clip's volume line goes. One step.
    ClearLevel {
        clip: u32,
    },
    /// 「大きさをそろえる」: the sung words of the clip are found and measured (and, into the
    /// lane, the accompaniment around them; `SelectedClip::leveling` meanwhile), then one
    /// step (`StepName::EvenLevel`) writes the line, if the clip is still as it was. Not
    /// taken while counting in or recording, or while it is at work for a clip already.
    EvenLevel {
        clip: u32,
        ask: EvenLevelAsk,
    },
    // 「ハモリを作る」 (`crate::harmony`).
    /// 「ハモリを作る」 of the vocal clip `clip`, whose shown take is `take`: a new vocal track
    /// right below the clip's, with one clip in the same place over the same audio, each blob
    /// of its voice moved to the note of the chord or the scale a third away (`kind`), or the
    /// clip moved by an octave. One step (`StepName::MakeHarmony`). Nothing when `take` is not
    /// the clip's shown take any more, for a clip of 「いいとこ取り」, while the pitch is not
    /// found yet (`VoiceState::Ready` only), and while counting in or recording;
    /// `StatusMessage::TooManyTracks` when the song has no room for a track.
    MakeHarmony {
        clip: u32,
        take: u32,
        kind: HarmonyKind,
    },
    // The guide for singing and 「歌い直しリスト」 (`retake`). None is a step.
    /// 「お手本」 (`WorkspaceView::sing_guide`): not part of the song, kept while it is open.
    SetSingGuide {
        guide: GuideChoice,
    },
    /// Opens 「歌い直しリスト」 of a vocal track (`WorkspaceView::retake`); nothing for another
    /// track.
    OpenRetakeList {
        track: u32,
    },
    CloseRetakeList,
    /// A line of the list: 「録音の範囲」 becomes the line and 「パンチ」 is on, the play line
    /// goes to the head of the bar before the line's bar, the list's track is selected, and
    /// the song plays (`record: false`) or records (`true`). Nothing while counting in or
    /// recording, or for a line not on the list.
    RetakeLine {
        line: u32,
        record: bool,
    },
}
