use serde::{Deserialize, Serialize};

use crate::{ClipEdge, ClipSpot, SelectMode};

/// Screen → Rust: the intents of `Command::Arrange`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum ArrangeCommand {
    /// A plain click on a clip: it alone is selected and shown in the piano roll, and its track
    /// becomes the selected track (as `SelectTrack`). `None`: a click where there is no clip,
    /// which unselects every clip (the selected track stays).
    SelectClip { clip: Option<u32> },
    /// More than one clip. Shift + click on a clip is `Add` with that clip (it is then
    /// `selected_clip`, shown in the piano roll, and its track selected, as with `SelectClip`).
    /// A box drawn from an empty place is `Replace` with the clips it touches, Shift + box
    /// `Add`; a box changes neither the piano roll nor the selected track. Clips that are not
    /// there are ignored.
    SelectClips { clips: Vec<u32>, mode: SelectMode },
    /// Mod A while the arrange view has the keys.
    SelectAllClips,
    /// Delete: every selected clip (`ArrangeView::selected_clips`), as one step.
    DeleteSelected,
    /// ◂ ▸, T, Shift T on the selected clip. -1 is the take before, 1 the take after. On a
    /// clip with 「いいとこ取り」 the comp goes too, in the same step, and the
    /// take sounds whole. `clip` (the right-click menu of a clip: the clip pressed) names
    /// the clip in place of the selected one; left out by the keys and the buttons. A clip
    /// that is gone does nothing.
    StepTake {
        delta: i32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(test, ts(optional))]
        clip: Option<u32>,
    },
    /// "テイクを消す" (the right-click menu of a clip, the track menu): the take `clip` shows,
    /// as one step. The clip then shows the take before it (the next one when it was the first),
    /// and the takes after it move up a number. Nothing happens to a clip with one take, while
    /// recording or counting in, or to a clip that is gone, nor to a clip with
    /// 「いいとこ取り」 (`ClipView::comp`).
    DeleteTake { clip: u32 },
    /// "このテイク以外を消す" (the right-click menu of a clip): every take of `clip` but the one
    /// it shows, as one step; that take becomes the first and only one. Nothing happens when
    /// "テイクを消す" does nothing.
    DeleteOtherTakes { clip: u32 },
    /// A drag in the arrange view, of the selected clips together. Each clip moves by
    /// `ticks`, and by `tracks` rows of `SongView::tracks` (+ down, - up, 0 stays on its track).
    /// `copy`: Alt + drag. The group stops at the song's start, as one clip does. One step, or
    /// nothing at all: nothing happens when a clip would leave the tracks or overlap a clip not
    /// in `clips` (docs/architecture.md 17). Afterwards the moved clips (or the copies) are
    /// selected; `selected_clip` (or its copy) stays that, and the piano roll shows it.
    MoveClips {
        clips: Vec<u32>,
        ticks: i64,
        tracks: i32,
        copy: bool,
    },
    /// Mod D in the arrange view: copies of `clips` right after the group (the latest end among
    /// them), on their own tracks, keeping their distances. Otherwise as `MoveClips` with `copy`.
    DuplicateClips { clips: Vec<u32> },
    /// Mod C in the arrange view. Rust keeps the clips (their takes, rows and distances) until
    /// the next copy or cut; `ArrangeView::clipboard_clips` says how many.
    CopyClips { clips: Vec<u32> },
    /// Mod X in the arrange view: a copy, and the clips deleted, as one step.
    CutClips { clips: Vec<u32> },
    /// Mod V and "貼りつけ" in the arrange view, as one step. The earliest clip kept goes to
    /// `to`; the others keep their distances and their rows from it. `to: None` (Mod V): on the
    /// selected track, at the head of the bar the play position is in. Rust snaps, as it knows
    /// the bars and where the play line is while playing. `Some` (the right-click menu): where
    /// it was clicked, as it is. Nothing happens when a clip would leave the tracks or overlap
    /// (as `MoveClips`). The pasted clips are selected.
    PasteClips { to: Option<ClipSpot> },
    /// A drag on an edge. What is trimmed off stays in the take and comes back when the edge
    /// is pulled out again.
    TrimClip {
        clip: u32,
        edge: ClipEdge,
        ticks: i64,
    },
    // Vocal clips and audio files (protocol 24; spec 3, 26-A, 27-A, 29-A, 30-C;
    // docs/architecture.md 22-17).
    /// S: cuts clips in two at the play line, as one step however many
    /// (`StatusMessage::ClipSplit`): the selected clips the line is inside of, or with no
    /// clip selected the clip of the selected track under the line. Keys clips too (a note
    /// over the cut ends at it in the left clip). A vocal clip keeps its fade-in on the left
    /// half and its fade-out on the right one. Afterwards the right halves are selected.
    /// Nothing happens when the line is inside no such clip (on an edge is not inside).
    /// While playing the line is where it is heard when Rust takes the command. Not while
    /// counting in or recording.
    SplitClips,
    /// 「ここで切る」 of the right-click menu of a clip: cuts `clip` in two at `tick`, which the
    /// screen has snapped to the lines the ruler shows. Otherwise as `SplitClips` for that one
    /// clip: the same step name (`StepName::SplitClips`), `StatusMessage::ClipSplit`, the right
    /// half selected. Nothing happens when `tick` is not inside the clip. Not while counting
    /// in or recording.
    SplitClipAt { clip: u32, tick: u64 },
    /// Mod J, 「つなげる」 of the right-click menu of a clip and 「編集 ▸ クリップをつなげる」:
    /// two or more keys clips of one track become one clip, which keeps the id and the name of
    /// the earliest. The gaps between them become empty parts of the clip. The clip has one
    /// take: the shown takes joined; the other takes are not kept (undo brings them back).
    /// Two or more vocal clips of one track become one clip the same way, which
    /// plays a new file of what they sound like now, with silence in the gaps: the step is
    /// made once the file is written (`AudioWorkView::joining` meanwhile), and not when the
    /// clips are gone or other by then; a file that cannot be read or written leaves them
    /// as they are (`StatusMessage::ClipWorkFailed`), as does another render of a second
    /// engine (`StatusMessage::BounceBusy`). Nothing happens with fewer than two clips, keys
    /// and vocal clips together, a clip that is not given between them, or clips of
    /// different tracks. One step (`StepName::JoinClips`, 「（何を）」 the count of clips). Not
    /// while counting in or recording.
    JoinClips { clips: Vec<u32> },
    /// Enter in the name field of a clip, keys or vocal (pressing its name twice, F2 with the
    /// clip selected, 「名前を変える」 of the right-click menu, the name in the panel
    /// 「選んだクリップ」). Spaces around the name are left out. An empty name, or one of spaces
    /// only, or the same name, keeps the old name and is no step. One step
    /// (`StepName::RenameClip`, 「（何を）」 `StepWhat::Renamed`).
    RenameClip { clip: u32, name: String },
    /// A double click on an empty place of a keys track in the arrange, and 「ここにクリップを
    /// 作る」 of its right-click menu: an empty clip from the head of the bar of `tick`, 4 bars
    /// long or up to the next clip, named after the track, as one step
    /// (`StepName::WriteClip`). The clip is selected, and the piano roll opens and shows it.
    /// Nothing happens when `tick` is inside a clip, or on a vocal track. Not while counting
    /// in or recording.
    CreateClip { track: u32, tick: u64 },
    /// 「ピアノロールでひらく」 of the right-click menu of a keys track's header: the track is
    /// selected (as `SelectTrack`), the piano roll shows the clip of that track under the play
    /// line (selected, as `SelectClip`) or, with none there, no clip (the hint 「ここにはクリップ
    /// がありません。」; no clip of another track stays shown), and the piano roll band opens
    /// (it stays open when it is open). Nothing happens on a vocal track. Not a step. While
    /// counting in or recording the track is not selected, as with `SelectTrack`, and with no
    /// clip under the play line the piano roll keeps what it shows.
    OpenPianoRoll { track: u32 },
    /// A double click on a vocal clip: the row of its track is 160 high and shows the
    /// waveform large (`ArrangeView::tall_track`). `None`, or the track that is tall
    /// already: every row is 64 again. Not a step, not saved.
    SetTallTrack { track: Option<u32> },
    /// The handle of a clip and 「くり返す…」 (Mod R): `count` copies of `clips` as one
    /// block (the earliest start to the latest end), each right after the one before; new
    /// clips sharing the takes, without automation. `count` 1..=`REPEAT_COUNT_MAX`. All or
    /// nothing: where a copy would overlap a clip or pass the song's end, nothing (the
    /// notice of an overlap). One step (「クリップをくり返す」).
    RepeatClips { clips: Vec<u32>, count: u32 },
    // The take table (`crate::taketable`). None is a step; a cell is chosen with
    // `SetComp`.
    /// Opens the take table of a vocal clip of two takes or more (`WorkspaceView::take_table`);
    /// nothing for another clip.
    OpenTakeTable { clip: u32 },
    /// Closes it; what is heard of it stops.
    CloseTakeTable,
    /// A cell pressed, or reached with an arrow key: the row that starts at `from`
    /// (`TakeRow::from`) of the open table of `clip` is heard in take `take`
    /// (`TakeColumn::take_id`), with the rest of the song, from the head of the bar before
    /// the row's bar to a quarter note after the row. Listening only: the song does not
    /// change. Nothing while counting in or recording, for a frozen track, for a cell that
    /// is not sung, or for a clip, a row or a take the table does not have.
    HearTakeLine { clip: u32, from: u64, take: u32 },
}
