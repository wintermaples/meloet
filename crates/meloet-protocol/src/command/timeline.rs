use serde::{Deserialize, Serialize};

use crate::{ChordAt, ChordName, KeyName, NoteAt, TimelineRef};

/// Screen → Rust: the intents of `Command::Timeline`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum TimelineCommand {
    /// The tempo typed into the transport. Quarter notes a minute as typed; Rust keeps 0.01 steps.
    /// It changes the tempo in force where the play line is: the tempo point at or before it
    /// (inside a ramp, the point the ramp starts from), the head's tempo when there is none.
    /// With tempo points in the song the status line says `StatusMessage::TempoPointSet`.
    SetTempo { bpm: f64 },
    /// The meter typed into the transport: of the meter change in force where the play line
    /// is, the head's when there is none. With meter changes in the song the status line says
    /// `StatusMessage::MeterChangeSet`.
    SetMeter { num: u8, den: u8 },
    // Tempo points are named by their tick and meter changes by their bar (from 0); 0 is the
    // song's head (`timeline.rs`). A command that names a place with nothing at it does
    // nothing. Each command that changes the song is one step.
    //
    // The screen snaps what it sends (tempo points and markers to the heads of beats); core
    // snaps the same way again, to the nearest head of a beat, the later one on a tie.
    /// ▸ and ▾ of the row "テンポ ・ 拍子の変更" of the arrange view (`TimelineView::open`).
    /// No step.
    SetTimelineOpen { open: bool },
    /// A double click on the tempo row. `bpm` is the tempo of the line there, which the
    /// screen reads from its map. A point already at `tick` gets `bpm`; tick 0 is
    /// the head's tempo. The new point is selected.
    AddTempoPoint { tick: u64, bpm: f64 },
    /// A drag of a tempo point, or a value typed on it: where it is and what it says when
    /// the drag ends; either may be as before. The head (`tick` 0) only takes `bpm`. A point
    /// that lands on another one takes its place (the other one goes). The point's ramp
    /// stays. Selected afterwards.
    MoveTempoPoint { tick: u64, to_tick: u64, bpm: f64 },
    /// "次の点まで、だんだん" of a tempo point's right-click menu. `tick` 0: from the head.
    SetTempoRamp { tick: u64, on: bool },
    /// A double click on the meter row: a flag at the head of `bar`. A flag already there, and
    /// bar 0 (the head's meter), get the meter. `num` 1..=12 and `den` 2, 4, 8 or 16; other
    /// values do nothing. The new flag is selected.
    AddMeterChange { bar: u32, num: u8, den: u8 },
    /// A drag of a flag. Bar 0 does not move. A flag that lands on another one takes its place.
    MoveMeterChange { bar: u32, to_bar: u32 },
    /// A meter typed on a flag (`bar` 0: the head's).
    SetMeterChange { bar: u32, num: u8, den: u8 },
    /// A press on a tempo point, a flag or a marker's name tag in a way that does not go
    /// there (the right click), and a press on nothing (`None`). A thing that is not there
    /// selects nothing. For a tempo point and a flag the status line says
    /// `StatusMessage::TempoRampSelected`, `TempoPointSelected` or `MeterChangeSelected`.
    SelectTimeline { target: Option<TimelineRef> },
    /// Delete on the selected thing, "消す" of the right-click menus. The head does not go.
    DeleteTimeline { target: TimelineRef },
    /// K: a marker where the play line is (where it is heard, while playing), snapped to the
    /// nearest head of a beat. `name` is "マーカー 4" in the screen's words, the number being
    /// the song's markers with this one. The marker is selected and its name field is open
    /// (`TimelineView::renaming`); the status line says `StatusMessage::MarkerAdded`. Markers
    /// may share a tick.
    ///
    /// `tick`: `None` for K. `Some` for a double click on an empty place of the marker row and
    /// 「ここにマーカーを足す」 of its right-click menu: the marker goes there, snapped by Rust
    /// to the nearest head of a beat; otherwise as K.
    AddMarker { name: String, tick: Option<u64> },
    /// A double click on a marker, F2 on the selected one, "名前を変える": opens its name
    /// field (`TimelineView::renaming`) and selects it. No step.
    OpenMarkerName { id: u32 },
    /// Enter in the name field. Spaces around the name are left out. An empty name, or one of
    /// spaces only, or the same name, keeps the old name and is no step. Closes the field
    /// when it is this marker's.
    RenameMarker { id: u32, name: String },
    /// Esc in the name field, and the field losing the focus. The name stays as it was (for
    /// a marker just added: the name it was added with).
    CloseMarkerName,
    /// A drag of a marker.
    MoveMarker { id: u32, tick: u64 },
    /// A press on a marker: selects it and goes to its tick as `Locate` does. No step.
    GoToMarker { id: u32 },
    /// Alt → and Alt ←: to the first marker after the play line (`forward`), or the last one
    /// before it. Nothing when there is none. Selects the marker it goes to, as a press on it
    /// does. No step.
    StepMarker { forward: bool },
    /// "ここから次のマーカーまでをループに": the loop's range becomes this marker's tick to the
    /// next marker's that is later (the song's end after the last marker, docs/architecture.md
    /// 21-12), which is one step, and the loop is turned on, which is none.
    LoopFromMarker { id: u32 },
    /// 「この区間をすぐ後ろに複製」 of a marker's menu: the section of `marker`
    /// (`MarkerView::section`) is copied right after itself (the clips cut at its ends; new
    /// clips sharing the takes, the lane points, tempo points, meter changes and markers), and
    /// what was after it moves back. One step (「区間を複製」). Only with
    /// `SectionUse::Usable`; nothing past the song's limit (`StatusMessage::SongTooLong`).
    /// The selection is let go, and the play line stays.
    DuplicateSection { marker: u32 },
    /// 「この区間を消して詰める」: everything of the section goes (its marker too) and what
    /// was after it comes forward. One step (「区間を消して詰める」); otherwise as
    /// `DuplicateSection`.
    DeleteSection { marker: u32 },
    /// 「この前に空きを入れる…」 and Enter in its box: everything from the marker's tick on
    /// (the marker too) moves back by `bars` bars of the meter there, 1..=
    /// `INSERT_SPACE_BARS_MAX`. One step (「空きを入れる」); otherwise as `DuplicateSection`.
    InsertSpace { marker: u32, bars: u32 },
    // The 「歌詞」 lane. Each that changes the song is one step and does nothing
    // while counting in or recording; `AddLyric`, `SetLyric` and `MoveLyric` select the line
    // (`TimelineRef::Lyric`, as a part of the step). A text is kept as `LyricView::text` says
    // (cut at `LYRIC_CHARS_MAX` characters); one with nothing in it does nothing.
    /// Enter in the box of a double click on an empty place of the lane: a new line at the
    /// head of the bar `tick` is in (「歌詞を書く」). Nothing when that tick has a line.
    AddLyric { tick: u64, text: String },
    /// Enter in the box of a double click on a line (「歌詞を直す」). Nothing for the text it
    /// has.
    SetLyric { id: u32, text: String },
    /// The end of a drag of a line, at `tick` as the screen snapped it to the grid
    /// (「歌詞を動かす」). A line that was at `tick` goes.
    MoveLyric { id: u32, tick: u64 },
    /// 「歌詞を貼る…」 of the lane's right-click menu: each line of `text` that is not empty goes
    /// one bar apart from the head of the bar `tick` is in, one step (「歌詞を貼る」); lines at
    /// those ticks go. Nothing past the song's limit (`StatusMessage::SongTooLong`).
    PasteLyrics { tick: u64, text: String },
    // The 「コード」 lane. Each that changes the song is one step and does nothing
    // while counting in or recording; adding, changing and moving select the chord or the key
    // change (`TimelineRef::Chord`, `TimelineRef::KeyChange`), as a part of the step.
    /// A new chord at the head of the beat `tick` is in (「コードを書く」). Nothing when that
    /// tick has a chord. The tracks that follow the chords stay as they are.
    AddChord { tick: u64, chord: ChordName },
    /// Another chord in place of `id` (「コードを変える」). The notes of the tracks that follow
    /// the chords under it move to the new chord, in the same step (spec 3).
    SetChord { id: u32, chord: ChordName },
    /// The end of a drag of a chord, at `tick` as the screen snapped it (「コードを動かす」). A
    /// chord that was at `tick` goes; the following tracks' notes whose chord changed move.
    /// Deleting a chord (`DeleteTimeline`) moves them too.
    MoveChord { id: u32, tick: u64 },
    /// A key change at the head of the bar `tick` is in (「転調を置く」). Nothing when that tick
    /// has one.
    AddKeyChange { tick: u64, key: KeyName },
    /// 「転調を変える」.
    SetKeyChange { id: u32, key: KeyName },
    /// The end of a drag of a key change (「転調を動かす」).
    MoveKeyChange { id: u32, tick: u64 },
    /// 「ノートから読む」: the chords of the notes of `track` (a keys track that is not drums)
    /// into the lane, over the bars its notes are in (「ノートからコードを読む」).
    /// `StatusMessage::NoChordsRead` when no chord comes out.
    ReadChords { track: u32 },
    /// 「並べる」 of 「進行から並べる ▾」: the notes as `AddNotesAt` writes them, and `chords` into
    /// the lane from the first bar to the end of the last one, one step (「進行を並べる」).
    /// The tracks that follow the chords stay as they are.
    PlaceProgression {
        take: Option<u32>,
        notes: Vec<NoteAt>,
        chords: Vec<ChordAt>,
    },
    /// 「コードについて行く」 of a track's menu: one step. Only a keys track that is not drums
    /// can be set on.
    SetFollowChords { track: u32, on: bool },
    // The section lane (`TimelineView::sections`). Not while counting in or
    // recording.
    /// A box of the lane dragged: the section of `marker` goes to the head of the section
    /// of `before` (`None`: after the last box) with everything it holds on every track,
    /// and what was between moves over. `copy` (Alt): a copy goes there and the section
    /// stays. One step (「セクションを動かす」「セクションを複製」). Nothing when an end is
    /// not the head of a bar (`SectionBoxView::bars`) or nothing would move.
    MoveSection {
        marker: u32,
        before: Option<u32>,
        copy: bool,
    },
    /// 「この順にする」: the song becomes what is before the first box, the boxes of `order`
    /// (one may come more than once; one left out goes) and what is after the last box. One
    /// step (「セクションを並べかえる」). Nothing for the order the song has, for an empty
    /// one, for more than `SECTION_ORDER_MAX`, or while a box cannot be moved.
    ReorderSections { order: Vec<u32> },
    /// The color of a box, 1..=5; `None`: none of its own. One step.
    SetSectionColor { marker: u32, color: Option<u8> },
    /// A box pressed while the song plays: at the end of the bar that plays, the song goes
    /// on from the head of the box (`SectionLaneView::jump` until then). Stopped, the
    /// position goes there at once. Not a step.
    JumpToSection { marker: u32 },
    /// 「並べかえの試し聞き」: the song is heard as `ReorderSections` with `order` would make
    /// it, from the head of entry `from`, and plays. Nothing of the song changes
    /// (`SectionLaneView::heard`); it ends with `EndHearSections`, when the song stops, and
    /// with any change of the song.
    HearSections { order: Vec<u32>, from: u32 },
    /// Ends 「並べかえの試し聞き」: the song stops and is where it was.
    EndHearSections,
}
