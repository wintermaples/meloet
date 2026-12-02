//! The rules that write notes: `write_notes`, the bulk write of `import_midi` and
//! `copy_notes`, `delete_notes` and the edits of notes by their indexes. Nothing is selected
//! or opened on the screen: the AI is not the one looking at it.

use meloet_core::ai::{AiAsk, AiNoteWhy, AiRefusal, RuleView, refusal};
use meloet_model::edit::{EditError, MAX_TICK};
use meloet_model::history::StepKind;
use meloet_model::notes::{self, CutAt, NotesEdited, WriteAt, WriteTold};
use meloet_model::{
    ClipEdge, ClipId, Doc, Edit, Made, Note, NoteField, QuantizeSettings, TakeId, TempoMap,
    TrackId, quantize,
};
use meloet_protocol::{NoteShape, StrumFrom};

use super::Told;

/// Where written notes go.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AiPlace {
    /// The track of this number (from 1, as the arrange shows it): the clip that holds the
    /// earliest start, or else a new clip.
    Track(u32),
    /// This keys clip; it grows when the notes go past it.
    Clip(u32),
}

/// A note to put in, before it is known to fit: it may start before the song or after its
/// end, and its key may be off the keyboard (a file brought in, a moved copy).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AiNote {
    pub start: i64,
    pub length: u64,
    pub key: i32,
    pub velocity: u8,
}

/// Which notes of a clip's shown take to copy. Only notes that sound (those that start
/// inside the clip) are copied, as long as they sound.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AiPick {
    All,
    /// Indexes in the take.
    Notes(Vec<u32>),
    /// Notes that start in `[from, to)`.
    Range {
        from: u64,
        to: u64,
    },
}

/// How far copied notes move.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AiShift {
    Ticks(i64),
    /// Whole bars, counted from the bar of the earliest copied note.
    Bars(i64),
    /// The clip's start (the range's `from` for [`AiPick::Range`]) goes to this tick.
    To(u64),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AiNoteNot {
    /// The note's index in the ask (for a copy: in the take copied from).
    pub index: u32,
    pub note: AiNote,
    pub why: AiNoteWhy,
}

/// A note written shorter than asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AiNoteCut {
    pub index: u32,
    pub note: AiNote,
    /// The length it got.
    pub length: u64,
    /// At the end of the clip made for the write; else at the end of the song.
    pub at_clip_end: bool,
}

/// At most this many notes are listed in [`AiNotesDone::not_written`] and in `cut`.
pub const MAX_TOLD: usize = 200;

/// What a write of notes did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AiNotesDone {
    pub clip: u32,
    /// The clip's track, as its number from 1.
    pub track: u32,
    pub clip_made: bool,
    /// The clip's start and end before the write; `None` for a clip made.
    pub was: Option<(u64, u64)>,
    pub now: (u64, u64),
    pub written: u32,
    /// The first [`MAX_TOLD`]; `not_written_count` is how many there are.
    pub not_written: Vec<AiNoteNot>,
    pub not_written_count: u32,
    pub cut: Vec<AiNoteCut>,
    pub cut_count: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub enum AiNoteEdit {
    Move {
        ticks: i64,
        keys: i32,
        copy: bool,
    },
    Resize {
        edge: ClipEdge,
        ticks: i64,
    },
    Velocity {
        delta: i32,
    },
    /// Each picked note gets the value.
    Set {
        field: NoteField,
        value: i64,
    },
    Quantize(QuantizeSettings),
    /// Back to where they were played.
    Unquantize,
    /// 「ノートを加工する」.
    Shape(NoteShape),
}

/// What a rule over notes tells: the clip it wrote into, the take that clip shows once the
/// edit is taken, and for a write of notes where they went and which were left out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wrote {
    pub clip: u32,
    pub take: Option<u32>,
    pub notes: Option<Box<AiNotesDone>>,
}

/// Song positions; `from` of the notes is ignored.
pub fn write(at: AiPlace, notes: Vec<Note>) -> (AiAsk, Told<Wrote>) {
    super::ask("write notes", move |view| write_notes(view, at, &notes))
}

/// Many notes as one step. Those that cannot be written are told. Into a track: the clip
/// that holds the earliest start, or a new clip as long as the notes need. Refused when a
/// clip of the track is in the way.
pub fn put(at: AiPlace, notes: Vec<AiNote>) -> (AiAsk, Told<Wrote>) {
    super::ask("put in the notes", move |view| {
        put_notes(view, at, &notes, None)
    })
}

/// Notes of the take `clip` shows into another place, as [`put`]. `take`: refused when the
/// clip shows another take now.
pub fn copy(
    clip: u32,
    take: Option<u32>,
    pick: AiPick,
    to: AiPlace,
    shift: AiShift,
    transpose: i32,
) -> (AiAsk, Told<Wrote>) {
    super::ask("copy notes", move |view| {
        copy_notes(view, clip, take, &pick, to, shift, transpose)
    })
}

/// Indexes in the take, which must be the take a clip shows now.
pub fn delete(take: u32, notes: Vec<u32>) -> (AiAsk, Told<Wrote>) {
    super::ask("delete notes", move |view| delete_notes(view, take, &notes))
}

/// Notes of the take a clip shows now, by their indexes in it.
pub fn edit(take: u32, notes: Vec<u32>, edit: AiNoteEdit) -> (AiAsk, Told<Wrote>) {
    super::ask("edit notes", move |view| {
        edit_notes(view, take, &notes, &edit)
    })
}

/// The notes left out, the list kept short.
#[derive(Default)]
struct LeftOut {
    not_written: Vec<AiNoteNot>,
    not_written_count: u32,
}

impl LeftOut {
    fn not(&mut self, index: u32, note: AiNote, why: AiNoteWhy) {
        self.not_written_count += 1;
        if self.not_written.len() < MAX_TOLD {
            self.not_written.push(AiNoteNot { index, note, why });
        }
    }
}

fn as_asked(n: &Note) -> AiNote {
    AiNote {
        start: n.start as i64,
        length: n.length,
        key: i32::from(n.key),
        velocity: n.velocity,
    }
}

/// Where the notes start and end, each as long as the song lets it be.
fn reach_of(notes: &[Note]) -> (u64, u64) {
    let first = notes.iter().map(|n| n.start).min().unwrap_or(0);
    let last = (notes.iter())
        .map(|n| n.start + n.length.min(MAX_TICK.saturating_sub(n.start)))
        .max()
        .unwrap_or(0);
    (first, last)
}

/// `Command::ShapeNotes` on the notes `picked` of `clip`'s shown take, as the piano roll's
/// right panel does it on the clip it shows.
fn shaped(
    doc: &Doc,
    clip: ClipId,
    picked: &[usize],
    shape: NoteShape,
) -> Result<NotesEdited, EditError> {
    match shape {
        NoteShape::Strum { ms, from } => {
            let from = match from {
                StrumFrom::Top => notes::StrumFrom::Top,
                StrumFrom::Bottom => notes::StrumFrom::Bottom,
            };
            notes::strum(doc, clip, picked, ms, from)
        }
        NoteShape::Jitter { ms, seed } => notes::jitter_starts(doc, clip, picked, ms, seed),
        NoteShape::Transpose { semitones } => notes::transpose(doc, clip, picked, semitones),
        NoteShape::Mirror => notes::mirror_keys(doc, clip, picked),
        NoteShape::Reverse => notes::reverse_starts(doc, clip, picked),
    }
}

/// The id of the track of number `number` (from 1).
fn track_numbered(doc: &Doc, number: u32) -> Result<TrackId, AiRefusal> {
    let index = number
        .checked_sub(1)
        .ok_or(AiRefusal::NoSuchTrack(number))?;
    (doc.tracks.get(index as usize))
        .map(|t| t.id)
        .ok_or(AiRefusal::NoSuchTrack(number))
}

/// The clip of the track that holds `tick`.
fn clip_holding(doc: &Doc, track: TrackId, tick: u64) -> Option<ClipId> {
    let t = doc.track(track)?;
    (t.clips.iter())
        .find(|c| c.start <= tick && tick < c.end)
        .map(|c| c.id)
}

/// Why `clip` cannot grow by bars to hold `first..last`: the clip of its track it would
/// run into.
fn in_the_way(doc: &Doc, clip: ClipId, (first, last): (u64, u64)) -> AiRefusal {
    let Some((track, c)) = doc.clip(clip) else {
        return AiRefusal::Overlap;
    };
    let map = TempoMap::new(&doc.timeline);
    let start = c.start.min(map.meter_at(first).bar_tick);
    let end = c.end.max(map.bar_at_or_after(last).min(MAX_TICK));
    (track.clips.iter())
        .find(|o| o.id != clip && o.start < end && start < o.end)
        .map_or(AiRefusal::Overlap, |o| AiRefusal::OverlapsClip {
            clip: o.id.0,
            start: o.start,
            end: o.end,
        })
}

/// Refuses, naming the clip, when a clip of `track` holds `tick` or starts after it before
/// `end`.
fn free(doc: &Doc, track: TrackId, tick: u64, end: u64) -> Result<(), AiRefusal> {
    let t = (doc.track(track)).ok_or(AiRefusal::NoSuchTrack(track.0))?;
    if t.kind.is_vocal() {
        return Err(AiRefusal::NotKeys);
    }
    let in_the_way = (t.clips.iter()).find(|c| c.start < end.max(tick + 1) && tick < c.end);
    match in_the_way {
        Some(c) => Err(AiRefusal::OverlapsClip {
            clip: c.id.0,
            start: c.start,
            end: c.end,
        }),
        None => Ok(()),
    }
}

/// The keys clip that shows `take` now.
fn clip_showing(doc: &Doc, take: u32) -> Result<ClipId, AiRefusal> {
    (doc.tracks.iter())
        .flat_map(|t| t.clips.iter())
        .find(|c| c.is_keys() && c.active_take().take.id == TakeId(take))
        .map(|c| c.id)
        .ok_or(AiRefusal::NoSuchTake(take))
}

/// What is told of an edit of `clip`: the take it shows in the song the edit makes.
fn wrote(edit: &Edit, clip: ClipId, notes: Option<AiNotesDone>) -> Wrote {
    let take = (edit.doc.clip(clip))
        .filter(|(_, c)| c.is_keys())
        .map(|(_, c)| c.active_take_id().0);
    Wrote {
        clip: clip.0,
        take,
        notes: notes.map(Box::new),
    }
}

/// The edit of a write of notes, and what became of `asked` (the notes given to the model,
/// each with the index it is told by).
fn notes_written(
    (edited, told): (NotesEdited, WriteTold),
    was: Option<(u64, u64)>,
    asked: &[(u32, AiNote)],
    mut left_out: LeftOut,
) -> (Edit, Wrote) {
    for &i in &told.dropped {
        let (index, note) = asked[i];
        left_out.not(index, note, AiNoteWhy::PastClipEnd);
    }
    let cut = (told.cut.iter().take(MAX_TOLD))
        .map(|c| AiNoteCut {
            index: asked[c.index].0,
            note: asked[c.index].1,
            length: c.length,
            at_clip_end: c.at == CutAt::ClipEnd,
        })
        .collect();
    let clip = edited.clip;
    let doc = &edited.edit.doc;
    let track = (doc.tracks.iter())
        .position(|t| t.clips.iter().any(|c| c.id == clip))
        .map_or(0, |i| i as u32 + 1);
    let now = (doc.clip(clip)).map_or((0, 0), |(_, c)| (c.start, c.end));
    let done = AiNotesDone {
        clip: clip.0,
        track,
        clip_made: told.clip_made,
        was: was.filter(|_| !told.clip_made),
        now,
        written: (asked.len() - told.dropped.len()) as u32,
        not_written: left_out.not_written,
        not_written_count: left_out.not_written_count,
        cut,
        cut_count: told.cut.len() as u32,
    };
    let wrote = wrote(&edited.edit, clip, Some(done));
    (edited.edit, wrote)
}

pub fn write_notes(
    view: &RuleView<'_>,
    at: AiPlace,
    notes: &[Note],
) -> Result<(Edit, Wrote), AiRefusal> {
    let doc = view.doc;
    let reach = reach_of(notes);
    let (at, target) = match at {
        AiPlace::Track(number) => {
            let track = track_numbered(doc, number)?;
            (WriteAt::Track(track), clip_holding(doc, track, reach.0))
        }
        AiPlace::Clip(clip) => (WriteAt::Clip(ClipId(clip)), Some(ClipId(clip))),
    };
    let was = target
        .and_then(|c| doc.clip(c))
        .map(|(_, c)| (c.start, c.end));
    let written = match (at, target) {
        (WriteAt::Track(track), None) => in_new_clip(doc, track, reach, notes, true)?,
        _ => notes::write_notes_told(doc, at, notes).map_err(|e| match e {
            EditError::Overlap => target.map_or(AiRefusal::Overlap, |c| in_the_way(doc, c, reach)),
            e => refusal(e),
        })?,
    };
    let asked: Vec<(u32, AiNote)> = (notes.iter().enumerate())
        .map(|(i, n)| (i as u32, as_asked(n)))
        .collect();
    Ok(notes_written(written, was, &asked, LeftOut::default()))
}

/// The notes in a clip made for them on `track`, as long as they need: from the head of
/// the bar of the earliest start (`reach.0`) to the end of the bar that holds the last
/// end (`reach.1`). With `usual` it is no shorter than a clip the write tool makes
/// there (`NEW_CLIP_BARS` bars, or up to the next clip). Refused, naming the clip, when
/// a clip of the track is in the way of the notes.
fn in_new_clip(
    doc: &Doc,
    track: TrackId,
    reach: (u64, u64),
    notes: &[Note],
    usual: bool,
) -> Result<(NotesEdited, WriteTold), AiRefusal> {
    if notes.is_empty() {
        return Err(AiRefusal::Unchanged);
    }
    let map = TempoMap::new(&doc.timeline);
    let needed = map.bar_at_or_after(reach.1).min(MAX_TICK);
    let next = (doc.track(track).into_iter())
        .flat_map(|t| t.clips.iter())
        .filter(|c| c.start > reach.0)
        .map(|c| c.start)
        .fold(MAX_TICK, u64::min);
    let end = if usual && reach.1 <= next {
        let bars = map.tick_of_bar(map.meter_at(reach.0).bar + notes::NEW_CLIP_BARS);
        needed.max(bars).min(next)
    } else {
        needed
    };
    free(doc, track, reach.0, end)?;
    let (made, clip) = notes::create_clip_to(doc, track, reach.0, end).map_err(refusal)?;
    let (mut edited, mut wrote) =
        notes::write_notes_told(&made.doc, WriteAt::Clip(clip), notes).map_err(refusal)?;
    edited.edit.step = StepKind::WriteNote {
        clip,
        clip_made: true,
        count: notes.len(),
    };
    wrote.clip_made = true;
    Ok((edited, wrote))
}

/// Many notes as one step; `labels` are the indexes they are told by (else their place
/// in `notes`). A note that cannot be in the song is left out and told; a clip made for
/// the notes is as long as they need, to the end of a bar. Nothing is written when a
/// clip of the track is in the way.
pub fn put_notes(
    view: &RuleView<'_>,
    at: AiPlace,
    notes: &[AiNote],
    labels: Option<&[u32]>,
) -> Result<(Edit, Wrote), AiRefusal> {
    let doc = view.doc;
    let mut left_out = LeftOut::default();
    let mut asked = Vec::with_capacity(notes.len());
    let mut fits = Vec::with_capacity(notes.len());
    for (i, n) in notes.iter().enumerate() {
        if n.length == 0 || !(1..=127).contains(&n.velocity) {
            return Err(AiRefusal::BadNote);
        }
        let index = labels.map_or(i as u32, |l| l[i]);
        let why = if n.start < 0 {
            Some(AiNoteWhy::BeforeSongStart)
        } else if n.start as u64 >= MAX_TICK {
            Some(AiNoteWhy::PastSongEnd)
        } else if !(0..=127).contains(&n.key) {
            Some(AiNoteWhy::KeyOutOfRange)
        } else {
            None
        };
        match why {
            Some(why) => left_out.not(index, *n, why),
            None => {
                asked.push((index, *n));
                fits.push(Note {
                    start: n.start as u64,
                    length: n.length,
                    key: n.key as u8,
                    velocity: n.velocity,
                    from: None,
                    made: Made::New,
                });
            }
        }
    }
    if fits.is_empty() {
        return Err((left_out.not_written.first())
            .map_or(AiRefusal::Unchanged, |n| AiRefusal::NoNoteFits(n.why)));
    }
    let reach = reach_of(&fits);
    let (track, target) = match at {
        AiPlace::Clip(clip) => (None, Some(ClipId(clip))),
        AiPlace::Track(number) => {
            let track = track_numbered(doc, number)?;
            (Some(track), clip_holding(doc, track, reach.0))
        }
    };
    let (written, was) = match (target, track) {
        (Some(clip), _) => {
            let was = doc.clip(clip).map(|(_, c)| (c.start, c.end));
            let written = notes::write_notes_told(doc, WriteAt::Clip(clip), &fits);
            let written = written.map_err(|e| match e {
                EditError::Overlap => in_the_way(doc, clip, reach),
                e => refusal(e),
            })?;
            (written, was)
        }
        (None, Some(track)) => (in_new_clip(doc, track, reach, &fits, false)?, None),
        (None, None) => return Err(AiRefusal::Unchanged),
    };
    Ok(notes_written(written, was, &asked, left_out))
}

/// Notes of the take `clip` shows, as they sound, moved and transposed into `to`.
pub fn copy_notes(
    view: &RuleView<'_>,
    clip: u32,
    take: Option<u32>,
    pick: &AiPick,
    to: AiPlace,
    shift: AiShift,
    transpose: i32,
) -> Result<(Edit, Wrote), AiRefusal> {
    let doc = view.doc;
    let (track, c) = doc.clip(ClipId(clip)).ok_or(AiRefusal::NoSuchClip(clip))?;
    if !c.is_keys() {
        return Err(AiRefusal::NotKeys);
    }
    let shown = c.active_take();
    if let Some(take) = take.filter(|&t| shown.take.id != TakeId(t)) {
        return Err(AiRefusal::NoSuchTake(take));
    }
    let zero = c.zero(shown);
    let (start, end) = (c.start as i64, c.end as i64);
    let all: Vec<&Note> = shown.take.notes.iter().collect();
    let mut picked: Vec<u32> = match pick {
        AiPick::Notes(indexes) => indexes.clone(),
        _ => (0..all.len() as u32).collect(),
    };
    picked.sort_unstable();
    picked.dedup();
    if let Some(&i) = picked.iter().find(|&&i| i as usize >= all.len()) {
        return Err(AiRefusal::NoSuchNote(i));
    }
    let mut sounding = Vec::new();
    // Asked for by index, but trimmed off.
    let mut silent = Vec::new();
    for &i in &picked {
        let n = all[i as usize];
        let at = zero + n.start as i64;
        let source = AiNote {
            start: at,
            length: n.length,
            key: i32::from(n.key),
            velocity: n.velocity,
        };
        if at < start || at >= end {
            if matches!(pick, AiPick::Notes(_)) {
                silent.push((i, source));
            }
            continue;
        }
        if let AiPick::Range { from, to } = *pick
            && !(from as i64..to as i64).contains(&at)
        {
            continue;
        }
        let length = n.length.min((end - at) as u64);
        sounding.push((i, AiNote { length, ..source }));
    }
    let first = sounding.iter().map(|(_, n)| n.start).min();
    let delta = match shift {
        AiShift::Ticks(ticks) => ticks,
        AiShift::To(tick) => {
            let from = match *pick {
                AiPick::Range { from, .. } => from as i64,
                _ => start,
            };
            (tick as i64).saturating_sub(from)
        }
        AiShift::Bars(bars) => {
            let map = TempoMap::new(&doc.timeline);
            let bar = map.meter_at(first.unwrap_or(start) as u64).bar as i64;
            let to = bar.saturating_add(bars);
            if to < 0 {
                return Err(AiRefusal::NoNoteFits(AiNoteWhy::BeforeSongStart));
            }
            map.tick_of_bar(to as u64).min(MAX_TICK) as i64 - map.tick_of_bar(bar as u64) as i64
        }
    };
    let same_place = match to {
        AiPlace::Clip(to) => to == clip,
        AiPlace::Track(number) => track_numbered(doc, number)? == track.id,
    };
    if same_place && delta == 0 && transpose == 0 {
        return Err(AiRefusal::Unchanged);
    }
    let labels: Vec<u32> = sounding.iter().map(|(i, _)| *i).collect();
    let notes: Vec<AiNote> = (sounding.iter())
        .map(|(_, n)| AiNote {
            start: n.start.saturating_add(delta),
            key: n.key.saturating_add(transpose),
            ..*n
        })
        .collect();
    if notes.is_empty() {
        return Err(match silent.first() {
            Some(_) => AiRefusal::NoNoteFits(AiNoteWhy::OutsideSourceClip),
            None => AiRefusal::Unchanged,
        });
    }
    let (edit, mut wrote) = put_notes(view, to, &notes, Some(&labels))?;
    if let Some(done) = &mut wrote.notes {
        done.not_written_count += silent.len() as u32;
        let room = MAX_TOLD.saturating_sub(done.not_written.len());
        let silent = silent
            .into_iter()
            .take(room)
            .map(|(index, note)| AiNoteNot {
                index,
                note,
                why: AiNoteWhy::OutsideSourceClip,
            });
        done.not_written.extend(silent);
    }
    Ok((edit, wrote))
}

pub fn delete_notes(
    view: &RuleView<'_>,
    take: u32,
    picked: &[u32],
) -> Result<(Edit, Wrote), AiRefusal> {
    let clip = clip_showing(view.doc, take)?;
    let picked: Vec<usize> = picked.iter().map(|&i| i as usize).collect();
    let deleted = notes::delete_notes(view.doc, clip, &picked, false).map_err(refusal)?;
    let wrote = wrote(&deleted.edit, clip, None);
    Ok((deleted.edit, wrote))
}

pub fn edit_notes(
    view: &RuleView<'_>,
    take: u32,
    picked: &[u32],
    how: &AiNoteEdit,
) -> Result<(Edit, Wrote), AiRefusal> {
    let doc = view.doc;
    let clip = clip_showing(doc, take)?;
    let picked: Vec<usize> = picked.iter().map(|&i| i as usize).collect();
    let edited = match *how {
        AiNoteEdit::Move { ticks, keys, copy } => {
            notes::move_notes(doc, clip, &picked, ticks, keys, copy)
        }
        AiNoteEdit::Resize { edge, ticks } => notes::resize_notes(doc, clip, &picked, edge, ticks),
        AiNoteEdit::Velocity { delta } => notes::change_velocity(doc, clip, &picked, delta),
        AiNoteEdit::Set { field, value } => {
            notes::set_notes_field(doc, clip, &picked, field, value)
        }
        AiNoteEdit::Quantize(settings) => {
            quantize::quantize(doc, clip, &picked, settings).map(|(e, _)| e)
        }
        AiNoteEdit::Unquantize => quantize::unquantize(doc, clip, &picked),
        AiNoteEdit::Shape(shape) => shaped(doc, clip, &picked, shape),
    };
    let edit = edited.map_err(refusal)?.edit;
    let wrote = wrote(&edit, clip, None);
    Ok((edit, wrote))
}

#[cfg(test)]
mod tests;
