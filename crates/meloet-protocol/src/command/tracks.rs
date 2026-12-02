use serde::{Deserialize, Serialize};

use crate::{MissingRef, MonitorEffects, StripRef, TemplateFrom, VocalInput};

/// Screen → Rust: the intents of `Command::Tracks`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum TracksCommand {
    // Tracks are named by `TrackView::id` in every command, never by their number: the
    // numbers change when tracks are added, deleted or moved, and a command sent just before
    // that must not land on another track. A command for a track that is gone does nothing.
    /// A click on a track's header. The track becomes the selected one
    /// (`SongView::play_target`): the keys play it, and R records to it. There is no other
    /// "armed" keys track (spec 3, 12-A). Selecting a vocal track turns its ● on
    /// (`TrackKindView::Vocal::armed`), and the keys stay on the keys track selected last
    /// (`SongView::keys_target`).
    ///
    /// `from_arm`: sent by the ● of a track, the ● of the mixer and "録音待機" of the
    /// right-click menu, which only select the track. On the track already selected it does
    /// nothing (the ● cannot be turned off); on another track the status line says
    /// `StatusMessage::ArmMoved`.
    ///
    /// While counting in or recording the selected track stays as it is.
    SelectTrack { track: u32, from_arm: bool },
    // The four below change the song: each is one step that undo takes back, and none does
    // anything while counting in or recording.
    /// "トラックを消す" of the right-click menu and the track menu. Does not ask. The track goes
    /// with its clips; the track below it becomes the selected one (the one above when it was
    /// the last; none when the song has no track left). The status line says
    /// `StatusMessage::TrackDeleted`.
    DeleteTrack { track: u32 },
    /// Enter in the name field (a double click on the name, F2, "名前を変える"). Spaces around
    /// the name are left out. An empty name, or one of spaces only, keeps the old name and is
    /// no step.
    RenameTrack { track: u32, name: String },
    /// A drag of the header, "上へ動かす", "下へ動かす". `to`: the track's place among the
    /// tracks as they are afterwards, from 0; past the end is the end. The numbers follow the
    /// new order, the colors stay with their tracks. The selected track stays the same track.
    MoveTrack { track: u32, to: u32 },
    /// "色 ▸". `color` 1..=5 (`color.track.1` to `color.track.5`); other values do nothing.
    SetTrackColor { track: u32, color: u8 },
    /// 「曲から外す」 on a notice of `ShelfView::missing`, as one step: every track that uses
    /// it gets the sine wave (its notes and its name stay), and every insert slot that holds
    /// it is emptied. Not while counting in or recording.
    RemoveMissing { missing: MissingRef },
    // Vocal tracks, the input and the latency (protocol 23; spec 3, 23-A, 24-C, 25-B, 33-A).
    /// 「＋ 歌のトラック」 under the tracks and 「歌のトラックを足す」 of the menu: a vocal track
    /// named 「歌」 (「歌 2」 when there is one) below the last track, with 「入口 1 ・ モノ」,
    /// selected and with its ● on. One step. The status line says
    /// `StatusMessage::VocalTrackAdded`, or `StatusMessage::NoInput` when the PC has no input
    /// (the track is made all the same).
    AddVocalTrack,
    /// A row of the list under 「入口 1 ・ モノ ▾」 of a vocal track's header and of its
    /// instrument slot in the mixer. One step; nothing for a keys track, the input the track
    /// has already, and while counting in or recording.
    SetVocalInput { track: u32, input: VocalInput },
    /// The ● of a vocal track (header, mixer, 「録音待機」 of the right-click menu): on or
    /// off, whichever track is selected (spec 3, 24-C). No step. Nothing for a keys track
    /// (its ● is `SelectTrack` with `from_arm`), and while counting in or recording.
    ToggleVocalArm { track: u32 },
    /// 「モニター」 of a vocal track (header, the right half of the input meter). No step, and
    /// not saved. The first time it is turned on the status line says
    /// `StatusMessage::MonitorFirstOn`.
    ToggleMonitor { track: u32 },
    /// 「トラックを複製」 of a track header's right-click menu: a copy of the track right
    /// below it, selected. One step (「トラックを複製」).
    DuplicateTrack { track: u32 },
    /// 「効果 ▾」 of a vocal track (the right part of the input meter): 「リバーブ」 and 「明るさ」
    /// of what is heard through its 「モニター」. Not a step; taken while counting in and
    /// recording. `commit: false` (a drag, at most once a frame): only the sound changes.
    /// `commit: true` (the release, a key, a typed value; Esc sends the value from before):
    /// the song keeps it (`TrackView::monitor_effects`). Values are rounded to whole percent
    /// and tenths of a dB and brought into their ranges. Nothing for a keys track, or for a
    /// vocal track whose 「モニター」 is off.
    SetMonitorEffects {
        track: u32,
        effects: MonitorEffects,
        commit: bool,
    },
    /// 「フォルダにまとめる」 (a track's right-click): the tracks (`TrackView::id`, at least
    /// one) go into a new folder, right above the first of them; the others come up to right
    /// below it, in their order. One step. Nothing while counting in or recording, for a
    /// track that is in a folder already, or when the song has `MAX_FOLDERS` folders.
    GroupTracks { tracks: Vec<u32> },
    /// 「フォルダをほどく」: the folder and its bus go; its tracks stay where they are. One
    /// step. Nothing while counting in or recording.
    UngroupFolder { folder: u32 },
    /// The end of a drag of a track's head: the track goes to index `to` of the tracks as
    /// they are afterwards (as `MoveTrack`) and is in `folder` there (`None`: in none). A drop
    /// onto a folder's row or between its tracks is into it; a drop above its row or below its
    /// last track is out of it. One step (「フォルダに入れる」, 「フォルダから出す」, or that of
    /// `MoveTrack`). Nothing when it would not land next to a track of `folder`, when it lands
    /// between two tracks of another folder, and while counting in or recording. A folder
    /// left with no track goes in the same step.
    PlaceTrack {
        track: u32,
        to: u32,
        folder: Option<u32>,
    },
    /// 「フォルダの名前を変える」, as `RenameTrack`.
    RenameFolder { folder: u32, name: String },
    /// ▾ / ▸ of a folder's row. Not a step; saved with the song; works while recording.
    FoldFolder { folder: u32, folded: bool },
    /// The M of a folder's strip, as `ToggleReturnMute`: its tracks do not play (their sends
    /// go quiet too) and the bus is silent. One step, saved; works while recording.
    ToggleFolderMute { folder: u32 },
    /// The S of a folder's strip: every track of it is soloed, or none when every one is.
    /// As `ToggleSolo`, not a step and not saved.
    ToggleFolderSolo { folder: u32 },
    /// The ❄ of a keys track. `on`: 「フリーズ」, one step; the track goes on sounding through
    /// its instrument and its inserts until its baked sound is made
    /// (`FreezeState::Preparing`), then the baked sound takes over and its plugins are
    /// stopped. Without `on`: 「フリーズをとく」, one step; the plugins come back with the
    /// states they had, and the baked sound goes on sounding until they are loaded. Refused
    /// with `StatusMessage::FreezeBlocked` for a track with no clip or with an insert that
    /// listens to another track; nothing for a vocal track.
    SetFrozen { track: u32, on: bool },
    /// The ❄ of a track whose baked sound stands in by itself (`FreezeState::StandIn`): its
    /// instrument and its inserts sound again, until meloet is started again or the track
    /// changes. Not a step.
    EndStandIn { track: u32 },
    // Templates (`templates`). Keeping and deleting are no steps.
    /// 「雛形として残す…」 of a track or of the song, 「エフェクトの並びを残す…」 of a strip:
    /// kept under `name` (the spaces at its ends taken off, at most `TEMPLATE_NAME_MAX`
    /// characters), then `StatusMessage::TemplateKept`. A template of that kind with that
    /// name is written over in its place. Nothing for a name that is no name, a track or
    /// strip not there, or a strip with no effect.
    KeepTemplate { from: TemplateFrom, name: String },
    /// 「雛形からトラックを足す ▸」: a track as the template has it, at the end, selected. One
    /// step (`StepName::AddTrackFromTemplate`). Not while counting in or recording.
    AddTrackFromTemplate { id: u32 },
    /// 「残した並びを入れる ▸」: the chain's effects in the strip's free slots, in their
    /// order, after those it has. One step (`StepName::PutEffectChain`);
    /// `StatusMessage::ChainDoesNotFit` and nothing when there are too few free slots.
    PutEffectChain { id: u32, strip: StripRef },
    /// 「雛形を消す ▸」.
    DeleteTemplate { id: u32 },
}
