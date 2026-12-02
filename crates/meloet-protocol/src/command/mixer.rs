use serde::{Deserialize, Serialize};

use crate::{ClashFix, MixFrom, MixMatchOver, OutputRef, SendBus, StripRef, VoicePresetId};

/// Screen → Rust: the intents of `Command::Mixer`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum MixerCommand {
    /// M, and Shift M on the selected track. Mute is part of the song: saved, and one step
    /// that undo takes back. A muted track is silent when the song plays (and while recording),
    /// but keys played on it still sound: mute is only about what the song plays. A muted
    /// track stays silent when it is soloed too.
    ToggleMute { track: u32 },
    /// S, and Shift S on the selected track. Solo is only for listening: not saved, not a
    /// step. Any number of tracks may be soloed; while one is, the song plays only the soloed
    /// tracks. Keys played sound on the selected track all the same.
    ToggleSolo { track: u32 },
    // The mixer. A strip is named by `StripRef`, an insert slot by `InsertRef`.
    //
    // Fader, pan, send and parameter each come with `commit`, because a drag must be heard
    // while it goes on and still be one step:
    // - `commit: false` (every move of a drag): only the sound changes. The song does not,
    //   nothing is a step, and no state comes back; the screen shows the value it drags.
    //   Rust keeps the value as a "preview" of that one fader, pan, send or parameter.
    // - `commit: true` (the button let go, a value typed, a key step): the song gets the
    //   value as one step, and the preview of that control is over. A value the song has
    //   already is no step.
    // - `CancelMixPreview` (Esc during the drag): every preview is over and the sound is
    //   back at the song's values.
    // The keys (spec 3, 86-7: ↑ ↓ ← →, Home on a fader, pan or send that has the focus) use
    // the same two: every key step is sent with `commit: false`, and the screen sends the
    // value once more with `commit: true` when no key was pressed for 1 second after the last
    // one was let go, or the focus leaves. So the run of key steps is one step.
    // A preview is also over when the song changes under it (a step, undo, redo, another
    // song). All of this works while counting in or recording too, as do `ToggleReturnMute`,
    // `RemoveEffect` and the mute of a track: none of them moves where a take is recorded.
    // Values out of range are brought into range by Rust.
    /// The fader of a strip. `db`: `None` is −∞; below −60 becomes −∞, above +6 becomes +6
    /// (spec 2 「メーターとフェーダーの目盛」). Rust keeps 0.01 steps.
    SetGain {
        strip: StripRef,
        db: Option<f32>,
        commit: bool,
    },
    /// The pan knob: -100 (all left) to 100 (all right), 0 the middle ("L 20" is -20). The
    /// master has one too (mock F4-Mixer).
    SetPan {
        strip: StripRef,
        pan: i32,
        commit: bool,
    },
    /// How much of a track goes to a return, taken after its fader and pan or before them
    /// (`SetSendPre`). `db` as in `SetGain`. Nothing for a return the song does not have.
    SetSend {
        track: u32,
        bus: SendBus,
        db: Option<f32>,
        commit: bool,
    },
    /// Esc while a fader, pan, send or parameter is dragged (see above).
    CancelMixPreview,
    /// The M of a return strip: the return is silent, or sounds again. Part of the song (one
    /// step, saved), as the mute of a track is. The S and ● of a return, and M, S and ● of
    /// the master, do nothing and have no command (spec 7 A-11).
    ToggleReturnMute { bus: SendBus },
    /// 「全部のトラックを 6 dB 下げる」: the fader of every track (not the returns, not the
    /// master) `db` (> 0) lower; one at −∞ stays, none goes below −60 dB. A track whose
    /// volume a lane moves (not resting) gets every point of the lane lowered instead. One
    /// step (「全部のトラックを下げる」). The notice goes until the next play.
    LowerAllTracks { db: f32 },
    /// 「閉じる」 on `StatusMessage::TooLoud`: not again until the next play.
    DismissTooLoud,
    // Protocol 34: mute sets
    // in the menu at the head of the mixer band. A set is named by its name
    // (`SongView::mute_sets`). Each does nothing while counting in or recording, and nothing
    // for a name the song has no set of; no status line says why.
    /// Keeps the mutes of every track and of the two returns, and which tracks are soloed,
    /// as the set `name` (the spaces at its ends taken off; 1 to `MUTE_SET_NAME_MAX`
    /// characters, no control characters). A set of that name is written over only with
    /// `overwrite`, in its place; a new one goes last. One step (「ミュートのセットを保存する」).
    /// Nothing for a name that is no name, a name taken without `overwrite`, a new set past
    /// `MUTE_SETS_MAX`, or a set that holds this already.
    SaveMuteSet { name: String, overwrite: bool },
    /// The tracks the set names and the returns are muted as it says, as one step
    /// (「ミュートのセットを呼び出す」), and those tracks are soloed as it says (no step: undo
    /// leaves the solo). Tracks deleted since are skipped; tracks added since stay as they
    /// are; a mute lane that moves a mute that changes rests, as with M. No step when the
    /// mutes are as the set says (`MuteSetView::as_now`).
    RecallMuteSet { name: String },
    /// One step (「ミュートのセットを消す」); the mutes stay as they are.
    DeleteMuteSet { name: String },
    /// The set keeps its place and gets the name `to` (as `SaveMuteSet`'s `name`). One step
    /// (「ミュートのセットの名前を変える」). Nothing for a name that is no name, the name it
    /// has, or the name of another set.
    RenameMuteSet { name: String, to: String },
    /// 「参考曲を選ぶ…」: the PC's open window for a wav, flac, mp3 or ogg file; the one chosen
    /// becomes the song's reference (only its place is kept). Not a step.
    ChooseReference,
    /// 「外す」: the song has no reference any more. Not a step.
    RemoveReference,
    /// The 「参考曲」 toggle: while the song plays, what is heard is the reference instead of
    /// the song. Nothing for `on` unless `ReferenceView::state` is `Ready`. Not a step, not kept.
    SetReference { on: bool },
    /// 「声の音 ▾」 of a vocal track's strip: the inserts a voice preset put go, and with
    /// `preset` its chain of built-in effects goes into the first slots, at the track's 「強さ」
    /// (`VOICE_STRENGTH_DEFAULT` when none was chosen), the person's inserts after it in their
    /// order; `None` is 「なし」. One step (「声の音を選ぶ」). When the chain and the person's
    /// inserts do not fit: `StatusMessage::VoiceNoRoom`. Nothing for a keys track, when it is so
    /// already, and while counting in or recording.
    SetVoicePreset {
        track: u32,
        preset: Option<VoicePresetId>,
    },
    /// 「強さ」 of the chosen preset, 0..=`VOICE_STRENGTH_MAX` percent, as the mixer's drags
    /// (`commit` as in `SetGain`; Esc: `CancelMixPreview`): the parameters of the preset's
    /// inserts move as `meloet_model::voice` scales them, but one changed by hand and one a
    /// lane moves. Release is one step (「声の音の強さを変える」). Nothing with no preset
    /// chosen, for a keys track, and while counting in or recording.
    SetVoiceStrength {
        track: u32,
        strength: u8,
        commit: bool,
    },
    /// 「リターンを足す」: a new return on the first free letter (C to H), at 0 dB, in the
    /// middle, with no effects; one step. `StatusMessage::TooManyReturns` at `MAX_RETURNS`.
    AddReturn,
    /// 「リターンを消す」: the return goes with its effects, and every track's send to it and
    /// the lanes of those sends with it; one step. Nothing for A and B, which stay, and for
    /// a return the song does not have.
    RemoveReturn { bus: SendBus },
    /// 「フェーダーの前から送る」 (`pre`) and 「フェーダーの後から送る」: where the send of
    /// `track` to `bus` is taken, before the track's fader and pan (after its inserts) or
    /// after them; one step.
    SetSendPre { track: u32, bus: SendBus, pre: bool },
    /// 「出し先」 of a track: where its sound goes after its fader, pan and sends; one step
    /// (「出し先を変える」). The rows of the arrange do not change: the track stays in its
    /// folder, or in none.
    SetTrackOutput { track: u32, to: OutputRef },
    /// 「出し先」 of a folder's bus. A way that would bring the bus its own sound back is
    /// refused (`StatusMessage::OutputLoop`; `FolderView::output_blocked` lists them).
    SetFolderOutput { folder: u32, to: OutputRef },
    // Mix snapshots, and hearing an old mix (`crate::mix_snapshots`).
    /// 「今のミックスを残す…」: the song's mix now is kept as the snapshot `name` (the spaces
    /// at its ends taken off; not empty, at most `MIX_SNAPSHOT_NAME_MAX` characters). One
    /// step. A snapshot of that name is written over only with `overwrite`; nothing when the
    /// name is taken and it is not, when the song has `MIX_SNAPSHOTS_MAX` snapshots, and when
    /// the snapshot would be as it is. Not while counting in or recording, as the next two.
    SaveMixSnapshot { name: String, overwrite: bool },
    /// One step.
    DeleteMixSnapshot { name: String },
    /// The snapshot keeps its place and gets the name `to`. One step; nothing when another
    /// snapshot has that name.
    RenameMixSnapshot { name: String, to: String },
    /// 「ミックスだけこの時にして聞く」 of a row of the history band, and 「聞く」 of a snapshot:
    /// the song as it is now is heard with that mix (`WorkspaceView::mix_listen`), in place
    /// of what was heard (an open 「聞きくらべ」 closes). Listening only: no step, nothing
    /// saved. Nothing when `from` names nothing.
    ListenMix { from: MixFrom },
    /// 「この時」 (`true`) and 「今」 of the box, while a mix is heard.
    SetListenMixThen { then: bool },
    /// 「やめる」: the song's own mix is heard again.
    EndListenMix,
    /// 「この時のミックスにする」: the mix becomes the song's, as one step
    /// (`StepName::ApplyMix`), and what it makes is what `ListenMix` of it lets hear. With
    /// `strip` only that strip (「選んだトラックだけ」). Hearing a mix ends. Nothing when `from`
    /// names nothing or the song is as the mix says already; not while counting in or
    /// recording.
    ApplyMix {
        from: MixFrom,
        strip: Option<StripRef>,
    },
    // The whole-mix level match (`mix_match`). Each does nothing while no mix
    // is heard. Not steps.
    /// 「音量をそろえる」 of the mix heard (`MixLevelView::matched`).
    SetListenMixMatch { on: bool },
    /// The two mixes are measured anew over `over` (`MixLevelView::over`), also when it is
    /// the stretch measured already.
    MeasureListenMix { over: MixMatchOver },
    /// 「ぶつかりを見る」 of a track (`TrackView::id`): its clash map is measured (again) off
    /// the core thread, as the export renders, each track alone (`AppState::clash`). A map
    /// being measured is given up. Not a step; nothing changes in the song. Nothing while
    /// counting in or recording, or for a track that is gone; while the export or a bounce
    /// renders the status line says `StatusMessage::BounceBusy`.
    ShowClash { track: u32 },
    /// The map goes away (its measuring is given up). Not a step.
    CloseClash,
    /// A fix of the map: on track `partner` (one of `ClashView::partners`), in band `band`
    /// (from 0, low), at `ClashPartnerView::hz` of that band. `Cut`: a band of its first
    /// built-in EQ (one step 「EQ の帯域を足す」), or a new EQ in its first empty slot with
    /// that band (one step 「エフェクトを入れる」). `Duck`: a new dynamic EQ in its first empty
    /// slot that listens to the chosen track (one step 「エフェクトを入れる」). The effect then
    /// becomes the selected insert, as `SelectInsert`. Nothing while the map is not `Ready`,
    /// while counting in or recording, or for a track the map did not compare.
    FixClash {
        partner: u32,
        band: u8,
        fix: ClashFix,
    },
}
