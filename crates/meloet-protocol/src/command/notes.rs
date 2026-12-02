use serde::{Deserialize, Serialize};

use crate::{
    ClipEdge, ControlKind, EarFocus, EarSource, GrooveChoice, NoteAt, NoteField, NoteShape,
    QuantizeAlign, ScaleMode, SelectMode,
};

/// Screen → Rust: the intents of `Command::Notes`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum NotesCommand {
    // The piano roll and the clips. A note is named by `take`, the id of the take the
    // piano roll shows (`PianoRollView::take`), and its index in that take's notes (in order of
    // start, from 0). A command whose `take` is not the take shown now is dropped: it was aimed
    // at notes that have moved since. Fields named `start`, `at` or `tick` are song positions;
    // fields named `ticks` are how far to move.
    //
    // Every command that changes notes makes a new take (a new id) and puts it in place of the
    // shown one in its clip, so the number of takes stays the same; undo brings the old id back.
    /// A click, a box drawn with the select tool, Shift + box (`Add`), and Mod + click (`Toggle`).
    SelectNotes {
        take: u32,
        notes: Vec<u32>,
        mode: SelectMode,
    },
    /// Mod A in the piano roll.
    SelectAllNotes,
    ClearNoteSelection,
    /// The write tool: one command when the mouse button is let go. `take: None` when the piano
    /// roll shows no clip: Rust makes a clip on the track the keys play, from the bar of `start`,
    /// 4 bars long or up to the next clip, named after the track; making it and writing the note
    /// are one step (the user's decision).
    AddNote {
        take: Option<u32>,
        start: u64,
        length: u64,
        key: u8,
        velocity: u8,
    },
    /// The chord stamp of the write tool: a note on each of `keys`, all from `start` and
    /// `length` long, as one step named as `AddNote`'s (`StepName::WriteNote`, 「（何を）」 the
    /// count of notes). As `AddNote` otherwise: a note past the clip makes the clip longer, and
    /// `take: None` makes a clip. Keys past 127 are left out, and a key given twice is written
    /// once. With the scale locked, keys outside it are written too (the owner's decision,
    /// user). With no key left it does nothing. Every note written is selected
    /// afterwards.
    AddNotes {
        take: Option<u32>,
        start: u64,
        length: u64,
        keys: Vec<u8>,
        velocity: u8,
    },
    /// A drag, ← → (a grid step), ↑ ↓ (1 or 12 keys). `copy`: Alt + drag and Mod D (the copies
    /// are selected afterwards).
    MoveNotes {
        take: u32,
        notes: Vec<u32>,
        ticks: i64,
        keys: i32,
        copy: bool,
    },
    /// A drag on an edge of the notes, every note by the same amount. `End`: the end moves and
    /// the start stays. `Start`: the start moves and the end stays, so `ticks` > 0 makes
    /// the notes shorter. A note never gets shorter than 1 tick.
    ResizeNotes {
        take: u32,
        notes: Vec<u32>,
        edge: ClipEdge,
        ticks: i64,
    },
    /// The erase tool, and Delete while the piano roll has the keys. Deleting clips is
    /// `DeleteSelected`.
    DeleteNotes {
        take: u32,
        notes: Vec<u32>,
    },
    /// The velocity lane. The result stays in 1..=127.
    ChangeVelocity {
        take: u32,
        notes: Vec<u32>,
        delta: i32,
    },
    /// Mod C.
    CopyNotes {
        take: u32,
        notes: Vec<u32>,
    },
    /// Mod X.
    CutNotes {
        take: u32,
        notes: Vec<u32>,
    },
    /// Mod V: into the clip of the piano roll, the earliest note at `at`.
    PasteNotes {
        at: u64,
    },
    /// `division`: how many to a whole note (4 is a quarter, 16 a sixteenth). `triplet` makes
    /// each step 2/3 as long.
    SetGrid {
        division: u16,
        triplet: bool,
    },
    /// "スケール固定" and "音階". `root` 0..=11 is C..B. `highlight` is kept in the promise but the
    /// screen does not show or change it: it sends back the value it got.
    SetMusicalScale {
        root: u8,
        mode: ScaleMode,
        lock: bool,
        highlight: bool,
    },
    /// The piano roll sounds keys on the selected track: the write tool and the keyboard
    /// column while pressed (mock R3-PRMouse), a note while it is pressed, a drag at each change
    /// of key, ↑ ↓ on selected notes as a chord. Whatever was sounding stops first: this
    /// replaces it. Empty `keys` only stops. The screen times how long it sounds (↑ ↓: about
    /// 0.3 s) and then sends `Audition` with empty `keys`, and sends the fixed velocity while
    /// `KeyboardsView::velocity_fixed` is on. Keys outside the locked scale are left out, and
    /// keys past the first 16.
    ///
    /// Not recorded, and no `Event::Note` comes back for it. The keys lit in the piano roll's
    /// keyboard column are the keys played (`Event::Note`) and the keys the screen sounds
    /// (`sounding` in `ui/src/components/pianoroll/Roll.svelte`), so the screen lights what it
    /// sends, on its own.
    Audition {
        keys: Vec<u8>,
        velocity: u8,
    },
    AuditionOff,
    /// The quantize panel: the settings the next `Quantize` uses. `strength` and `swing` are
    /// percent, 0..=100.
    SetQuantize {
        division: u16,
        triplet: bool,
        strength: u8,
        swing: u8,
        align: QuantizeAlign,
    },
    /// Q and "かけなおす". Empty `notes`: every note of the take. The new take points to the
    /// recorded take it came from (`TakeNotes::origin`).
    Quantize {
        take: u32,
        notes: Vec<u32>,
    },
    /// "もとの位置へ戻す": the notes go back to where they are in the origin take.
    Unquantize {
        take: u32,
        notes: Vec<u32>,
    },
    /// The note list and the "選んだノート" panel. `Length` and `Velocity` set every note to
    /// `value`. `Start` puts the earliest note at `value` (a song position) and keeps the
    /// distances of the others; `Key` puts the lowest note on `value` and keeps the intervals.
    SetNotesField {
        take: u32,
        notes: Vec<u32>,
        field: NoteField,
        value: i64,
    },
    /// Control points are named by their index in the take's controls (in order of tick).
    SelectControls {
        take: u32,
        points: Vec<u32>,
        mode: SelectMode,
    },
    /// CC 0..=127 (an on/off CC such as sustain only 0 or 127), pitch bend -8192..=8191.
    AddControl {
        take: u32,
        tick: u64,
        control: ControlKind,
        value: i32,
    },
    /// `value` is how much the values change.
    MoveControls {
        take: u32,
        points: Vec<u32>,
        ticks: i64,
        value: i32,
    },
    DeleteControls {
        take: u32,
        points: Vec<u32>,
    },
    /// "そろえる" of the velocity panel, and Enter in its field: every note to `value`
    /// (1..=127), as one step. The status line says "3 ノートのベロシティを 100 にそろえました。"
    /// (`StatusMessage::VelocityMatched`). A clamped value: `ClampValue` after this one, whose
    /// sentence then replaces that one.
    MatchVelocity {
        take: u32,
        notes: Vec<u32>,
        value: u8,
    },
    /// "そろえる" of the length panel, and Enter in its field: every note
    /// to `value` ticks, as one step, each kept inside its clip as `SetNotesField` does. The
    /// status line says "3 ノートの長さを 0.240 にそろえました。" (`StatusMessage::LengthMatched`).
    /// A clamped value: `ClampValue` after this one, as for `MatchVelocity`.
    MatchLength {
        take: u32,
        notes: Vec<u32>,
        value: u64,
    },
    /// 「割合」 「かける」: the velocity of each note becomes `round(v × percent / 100)`,
    /// put into 1..=127. `percent` 10..=300. One step (「ベロシティを割合で変える」).
    ScaleVelocity {
        take: u32,
        notes: Vec<u32>,
        percent: u16,
    },
    /// 「だんだん」 「かける」: from `from` at the earliest start of the notes to `to` at the
    /// latest, in a straight line by start; notes of one start get the same value. Both
    /// 1..=127. One step (「ベロシティをだんだん変える」).
    RampVelocity {
        take: u32,
        notes: Vec<u32>,
        from: u8,
        to: u8,
    },
    /// 「ばらつき」 「かける」: each note gets a whole number from −`amount` to +`amount`
    /// (1..=32) added, put into 1..=127. The number comes from (`seed`, the note's index):
    /// the screen makes a new `seed` for each press, and the same command gives the same
    /// result. One step (「ベロシティをばらつかせる」).
    RandomVelocity {
        take: u32,
        notes: Vec<u32>,
        amount: u8,
        seed: u32,
    },
    /// 「次の音までのばす」: each note ends where the nearest later start among the notes
    /// is (shorter too); notes of one start end together; the notes of the latest start stay.
    /// At least 1 tick. One step (「次の音までのばす」).
    Legato {
        take: u32,
        notes: Vec<u32>,
    },
    /// 「並べる」 of 「進行から並べる ▾」: notes of different starts, as one step named as
    /// `AddNotes`'s (`StepName::WriteNote`). Notes already there stay. A note past the clip
    /// makes the clip longer as pasting does; `take` as for `AddNotes`.
    AddNotesAt {
        take: Option<u32>,
        notes: Vec<NoteAt>,
    },
    /// The ▶ of a row of the piano roll's 「パターン ▾」: the pattern once, at the tempo of
    /// the bar of the play line, as `PlaySample` plays (through the master fader, not
    /// recorded), with the kit of `track` (`TrackView::id`) when it is a kit of meloet or an
    /// SF2 kit, else (none, a plugin, not a kit) the studio kit
    /// (`PianoRollView::pattern_sample`). `StopSample` stops it.
    PlayPattern {
        id: String,
        track: Option<u32>,
    },
    /// 「置く」 (Enter) of 「パターン ▾」: the pattern's notes from `start` (the head of its
    /// first bar, which the screen finds as for 「並べる」), written as `AddNotesAt` writes
    /// (`take` the same way; notes there stay, a note on the key and start of one there is
    /// not written again), only where the piano roll shows drum rows: a kit of meloet, an
    /// SF2 kit or a plugin that names its keys. On an SF2 kit or such a plugin, notes on keys
    /// it does not have are left out (`StatusMessage::PatternKeysMissing`; with every note
    /// left out, nothing is written). The play line goes to the end of the pattern. One step
    /// (「パターンを置く」). Nothing while counting in or recording, nor where a bar it covers is
    /// not 4/4 (`StatusMessage::PatternNeedsFourFour`).
    AddPattern {
        take: Option<u32>,
        id: String,
        start: u64,
    },
    /// 「ノートを加工する」 of the right panel: `shape` on the notes (indexes in `take`, the
    /// shown take) as one step; the notes stay selected. Starts stay inside the clip (a note
    /// already outside only cannot go further out). Nothing while counting in or recording,
    /// nor for an old `take` or no notes.
    ShapeNotes {
        take: u32,
        notes: Vec<u32>,
        shape: NoteShape,
    },
    /// 「1 音ずつ」 of the piano roll's tool row (`PianoRollView::step_input`). Taken only
    /// while the song stands still; it goes off when play, a count-in or a recording starts,
    /// when the piano roll closes, and with another song. Not a step. While on, each key
    /// pressed on a keyboard (or the PC keyboard) writes a note at the play line, one grid
    /// step long, at the velocity played; the keys held together are one chord and one step
    /// (「ノートを書く」), into the shown clip (it grows as pasting does), else on the play
    /// target track as `AddNote` with no take. When all are let go, the play line moves one
    /// grid step on. The keys sound as always.
    SetStepInput {
        on: bool,
    },
    /// ← and → while 「1 音ずつ」 is on: the play line to the line of the grid
    /// (`PianoRollView::grid`) before or after it. Nothing while it is off.
    StepPlayLine {
        forward: bool,
    },
    // Keys takes compared note by note (`crate::take_compare`).
    /// 「テイク N とくらべる」: the piano roll shows the take of number `number` (from 1) of
    /// the keys clip `clip` over the shown take (`PianoRollView::compare`); `None` ends it.
    /// Not a step, not saved. Nothing for a clip the piano roll does not show, a vocal clip,
    /// the shown take's own number and a number the clip does not have. It ends by itself when
    /// the take compared with is gone or becomes the shown one.
    CompareTake {
        clip: u32,
        number: Option<u32>,
    },
    /// 「こちらをもらう」: where the picked notes are, the shown take `take` becomes as the
    /// take `other` (its id) of the same clip is. `mine` are indexes in the shown take,
    /// `theirs` in the other take: a note both have gets the other's start, length and
    /// velocity; a note only the other has is added; a note only the shown take has goes.
    /// One step (`StepName::TakeFromTake`), a new take in place of the shown one as for every
    /// edit of notes; the notes that came are selected. Nothing for an old `take`, an `other`
    /// that is not a take of the clip, an index past the end, or when nothing would change.
    TakeFromTake {
        take: u32,
        other: u32,
        mine: Vec<u32>,
        theirs: Vec<u32>,
    },
    /// 「真ん中をとる」: a new take at the end of the takes of the clip that shows `take`,
    /// made of its takes of the numbers `numbers` (from 1, two or more): each note more than
    /// half of them played, with the median start, length and velocity. The clip shows it;
    /// the takes it was made from stay. One step (`StepName::MedianTake`). Nothing for an old
    /// `take`, a number the clip does not have, fewer than two takes, or when no note is in
    /// more than half of them.
    MedianTake {
        take: u32,
        numbers: Vec<u32>,
    },
    // Grooves (`crate::grooves`).
    /// 「型」 and 「強さも寄せる」 of the quantize panel: what the next `Quantize` pulls
    /// toward. Not a step; kept with the song like `SetQuantize`. A choice that names nothing
    /// is dropped.
    SetGroove {
        choice: GrooveChoice,
        velocity: bool,
    },
    /// 「ノリを取り出す」: the groove of `clip` (the notes of a keys clip, the onsets of a
    /// vocal clip's audio, which are listened for first) is kept in the song under the
    /// clip's name, on the grid of the quantize panel, and becomes the chosen 「型」. One
    /// step; `StatusMessage::GrooveTaken` or `GrooveNotTaken` says how it went.
    ExtractGroove {
        clip: u32,
    },
    /// A kept groove leaves the song (`GrooveView::id`). One step.
    DeleteGroove {
        id: u32,
    },
    /// 「ノリの親にする」: `track` gets the mark (and the track that had it loses it), `None`
    /// takes it off. One step.
    SetGrooveParent {
        track: Option<u32>,
    },
    // Keeping the player's habit (`crate::habit`). Not a step: a setting of the quantize
    // panel, kept in the song with the others.
    /// 「クセを残す」 of the quantize panel (`PianoRollView::habit`).
    SetKeepHabit {
        keep: bool,
    },
    // 「ペダルのにごり取り」 (`crate::pedal`).
    /// 「ペダルのにごり取り」 「直す」: the pedal changes of the spots at `spots` (indexes in
    /// `PianoRollView::pedal`) of the shown take `take` moved. One step
    /// (`StepName::FixPedal`), a new take in place of the shown one; the moved pedal points
    /// are selected. Nothing for an old `take`, an index past the end, or when none of the
    /// spots can be put right.
    FixPedal {
        take: u32,
        spots: Vec<u32>,
    },
    // The ear-copy desk (`earcopy`). None is a step; nothing is saved. A note
    // is written from it with `AddNote`.
    /// 「耳コピ」 of the piano roll's toolbar: the desk opens (`PianoRollView::ear`) or
    /// closes; closing stops what it plays. Its source, speed and focus are kept while meloet
    /// runs.
    SetEarCopy {
        on: bool,
    },
    /// What the desk listens to. A track that is not a vocal track of the song, or the
    /// reference while the song has none, is passed over.
    SetEarSource {
        source: EarSource,
    },
    /// How fast the part is heard, in percent; brought into
    /// `EAR_SPEED_LEAST..=EAR_SPEED_MOST`.
    SetEarSpeed {
        percent: u8,
    },
    SetEarFocus {
        focus: EarFocus,
    },
    /// ▶ and ■ of the desk: the part heard again and again on the sample seat, or not. ▶
    /// does nothing while the song moves; the song starting, a sample or a material tried,
    /// and the desk closing stop it.
    PlayEarCopy {
        on: bool,
    },
}
