//! Who made what (「AI の手伝いの記録」; docs/architecture.md 27-40).
//!
//! Every note carries a [`Made`]. The other things the record follows ([`Thing`]) are in the
//! song's [`MadeBook`], which holds only what is not the person's alone. Both are in the
//! `Doc`, so undo and redo bring them back with the rest. [`settle`] is the one place that
//! sets them: the history calls it for every step, with who made the step.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use crate::automation::{AutoTarget, Lane, LaneHome};
use crate::chunked::ChunkedVec;
use crate::effects::EffectKind;
use crate::lyrics::LyricId;
use crate::mixer::{self, Bus, Channel, Gain, Insert, InsertId, Pan, StripId};
use crate::song::{Clip, ClipId, ClipTake, Doc, Note, Take, TakeId, Track};
use crate::time::{Meter, Tempo};
use crate::{InstrumentRef, TrackId, TrackKind};

/// Who a step comes from: the person at the screen and the keyboard, or the AI link.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Author {
    #[default]
    Person,
    Ai,
}

/// Who made a note or a [`Thing`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
#[repr(u8)]
pub enum Made {
    /// Played, written or set by the person; also everything in a song from before the
    /// record was kept.
    #[default]
    Person = 0,
    /// Written or set by the AI link, and as it left it.
    Ai = 1,
    /// Written by the AI link, then changed by the person.
    AiEdited = 2,
    /// Made by the person, then changed by the AI link.
    PersonAiEdited = 3,
    /// A note that comes from no other note and is in no step yet: [`settle`] gives it to
    /// whoever makes the step. Counts as the person's wherever it is still met.
    New = 4,
}

impl Made {
    /// [`Made::New`] as the person's.
    pub fn settled(self) -> Made {
        match self {
            Made::New => Made::Person,
            made => made,
        }
    }

    /// The number of a settled mark, as the song file and the take binary keep it.
    pub fn number(self) -> u8 {
        self.settled() as u8
    }

    /// `None` for a number no settled mark has.
    pub fn from_number(number: u8) -> Option<Made> {
        match number {
            0 => Some(Made::Person),
            1 => Some(Made::Ai),
            2 => Some(Made::AiEdited),
            3 => Some(Made::PersonAiEdited),
            _ => None,
        }
    }

    /// The mark of something `author` has just made.
    fn started_by(author: Author) -> Made {
        match author {
            Author::Person => Made::Person,
            Author::Ai => Made::Ai,
        }
    }

    /// The mark of something with this mark that `author` has just changed. What both have
    /// had a hand in stays so whoever changes it later.
    fn changed_by(self, author: Author) -> Made {
        match (self, author) {
            (Made::New, _) => Made::started_by(author),
            (Made::Ai, Author::Person) => Made::AiEdited,
            (Made::Person, Author::Ai) => Made::PersonAiEdited,
            (made, _) => made,
        }
    }
}

/// What the record follows besides the notes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Thing {
    /// A clip: where it is, its name, its takes and which of them sounds.
    Clip(ClipId),
    /// A lyric line: its place and its text.
    Lyric(LyricId),
    /// An automation lane: its points.
    Lane(LaneHome, AutoTarget),
    /// A fader.
    Volume(StripId),
    Pan(StripId),
    /// How much of a track goes to a return.
    Send(TrackId, Bus),
    /// The sound of a track.
    Instrument(TrackId),
    /// What sits in an insert slot: which effect, its bypass and its key; for a plugin its
    /// state too.
    Effect(InsertId),
    /// A value of an effect that comes with meloet, by its place in the table.
    Param(InsertId, u32),
    /// The tempo from a tick on; 0 is the head's.
    Tempo(u64),
    /// The meter from a bar on; 0 is the head's.
    Meter(u32),
}

impl Thing {
    /// One value with no parts: whoever sets it last has decided it.
    fn one_value(self) -> bool {
        !matches!(
            self,
            Thing::Clip(_) | Thing::Lyric(_) | Thing::Lane(..) | Thing::Effect(_)
        )
    }
}

/// The marks of the things that are not the person's alone. Never holds [`Made::Person`] or
/// [`Made::New`], and nothing the song no longer has.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MadeBook(BTreeMap<Thing, Made>);

impl MadeBook {
    pub fn of(&self, thing: Thing) -> Made {
        self.0.get(&thing).copied().unwrap_or(Made::Person)
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// In the order of [`Thing`].
    pub fn iter(&self) -> impl Iterator<Item = (Thing, Made)> + '_ {
        self.0.iter().map(|(t, m)| (*t, *m))
    }

    fn set(&mut self, thing: Thing, made: Made) {
        match made.settled() {
            Made::Person => self.0.remove(&thing),
            made => self.0.insert(thing, made),
        };
    }
}

impl MadeBook {
    /// The book of a song that is read: `marks` but those of things `doc` does not have.
    pub fn for_doc(doc: &Doc, marks: impl IntoIterator<Item = (Thing, Made)>) -> MadeBook {
        let mut side = Side::default();
        side.timeline(doc);
        side.lyrics(doc);
        side.channel(StripId::Master, &doc.master);
        for (bus, ret) in doc.returns.lettered() {
            side.channel(StripId::Return(bus), &ret.channel);
        }
        for f in &doc.folders {
            side.channel(StripId::Folder(f.id), &f.channel);
        }
        for lane in &doc.master_lanes {
            side.lane(LaneHome::Master, lane);
        }
        for track in &doc.tracks {
            side.track(track);
            track.clips.iter().for_each(|clip| side.clip(clip));
            for lane in &track.automation {
                side.lane(LaneHome::Track(track.id), lane);
            }
        }
        let there: HashSet<Thing> = side.seen.iter().map(|s| s.thing).collect();
        (marks.into_iter())
            .filter(|(thing, _)| there.contains(thing))
            .collect()
    }
}

impl FromIterator<(Thing, Made)> for MadeBook {
    fn from_iter<I: IntoIterator<Item = (Thing, Made)>>(iter: I) -> Self {
        let mut book = MadeBook::default();
        for (thing, made) in iter {
            book.set(thing, made);
        }
        book
    }
}

/// What a [`Thing`] is at one moment, to tell whether a step changed it.
#[derive(Debug, Clone, Copy)]
enum Val<'a> {
    Clip(&'a Arc<Clip>),
    Lyric(u64, &'a str),
    Lane(&'a Arc<Lane>),
    Gain(Gain),
    Pan(Pan),
    Instrument(&'a InstrumentRef),
    Effect(&'a Insert),
    Param(f32),
    Tempo(Tempo, bool),
    Meter(Meter),
}

impl Val<'_> {
    fn same(&self, other: &Val<'_>) -> bool {
        match (self, other) {
            (Val::Clip(a), Val::Clip(b)) => a == b,
            (Val::Lyric(at, a), Val::Lyric(bt, b)) => at == bt && a == b,
            (Val::Lane(a), Val::Lane(b)) => {
                Arc::ptr_eq(a, b)
                    || (a.step == b.step && a.resting == b.resting && a.points == b.points)
            }
            (Val::Gain(a), Val::Gain(b)) => a == b,
            (Val::Pan(a), Val::Pan(b)) => a == b,
            (Val::Instrument(a), Val::Instrument(b)) => a == b,
            (Val::Effect(a), Val::Effect(b)) => {
                same_effect(a, b) && a.bypassed == b.bypassed && a.key == b.key
            }
            (Val::Param(a), Val::Param(b)) => a.to_bits() == b.to_bits(),
            (Val::Tempo(a, ar), Val::Tempo(b, br)) => a == b && ar == br,
            (Val::Meter(a), Val::Meter(b)) => a == b,
            _ => false,
        }
    }
}

/// The same effect that comes with meloet, or the same plugin in the same state.
fn same_effect(a: &Insert, b: &Insert) -> bool {
    a.kind() == b.kind() && a.plugin_ref() == b.plugin_ref()
}

/// A thing of the song as a step left it. `plain`: it is as a new owner starts with, so that
/// nobody has decided it yet.
struct Seen<'a> {
    thing: Thing,
    val: Val<'a>,
    plain: bool,
}

/// The things of the parts of the song a step changed, on one side of the step.
#[derive(Default)]
struct Side<'a> {
    seen: Vec<Seen<'a>>,
}

impl<'a> Side<'a> {
    fn put(&mut self, thing: Thing, val: Val<'a>) {
        self.seen.push(Seen {
            thing,
            val,
            plain: false,
        });
    }

    fn put_plain(&mut self, thing: Thing, val: Val<'a>, plain: bool) {
        self.seen.push(Seen { thing, val, plain });
    }

    fn channel(&mut self, strip: StripId, channel: &'a Channel) {
        self.put_plain(
            Thing::Volume(strip),
            Val::Gain(channel.gain),
            channel.gain == Gain::default(),
        );
        self.put_plain(
            Thing::Pan(strip),
            Val::Pan(channel.pan),
            channel.pan == Pan::default(),
        );
        for insert in channel.inserts.iter().flatten() {
            self.put(Thing::Effect(insert.id), Val::Effect(insert));
            let first = insert
                .kind()
                .map(|kind| Insert::new_on(insert.id, kind, strip));
            for (i, value) in insert.values().iter().enumerate() {
                let plain = (first.as_ref())
                    .and_then(|f| f.value(i as u32))
                    .is_some_and(|d| d.to_bits() == value.to_bits());
                self.put_plain(Thing::Param(insert.id, i as u32), Val::Param(*value), plain);
            }
        }
    }

    /// The things of `track` but its clips and lanes, which the caller goes through.
    fn track(&mut self, track: &'a Track) {
        self.channel(StripId::Track(track.id), &track.channel);
        self.put(
            Thing::Instrument(track.id),
            Val::Instrument(&track.instrument),
        );
        let first = mixer::new_track_sends(&track.instrument);
        for bus in Bus::ALL {
            let send = track.sends[bus.index()];
            // A vocal track does not start with the sends of its sound.
            let plain = match track.kind {
                TrackKind::Keys => send == first[bus.index()],
                _ => true,
            };
            self.put_plain(Thing::Send(track.id, bus), Val::Gain(send), plain);
        }
    }

    fn clip(&mut self, clip: &'a Arc<Clip>) {
        self.put(Thing::Clip(clip.id), Val::Clip(clip));
    }

    fn lane(&mut self, home: LaneHome, lane: &'a Arc<Lane>) {
        self.put(Thing::Lane(home, lane.target), Val::Lane(lane));
    }

    fn timeline(&mut self, doc: &'a Doc) {
        let t = &doc.timeline;
        self.put_plain(Thing::Tempo(0), Val::Tempo(t.tempo, t.head_ramp), true);
        self.put_plain(Thing::Meter(0), Val::Meter(t.meter), true);
        for p in &t.tempo_points {
            self.put(Thing::Tempo(p.tick), Val::Tempo(p.tempo, p.ramp));
        }
        for m in &t.meter_changes {
            self.put(Thing::Meter(m.bar), Val::Meter(m.meter));
        }
    }

    fn lyrics(&mut self, doc: &'a Doc) {
        for line in doc.lyrics.iter() {
            self.put(Thing::Lyric(line.id), Val::Lyric(line.tick, &line.text));
        }
    }
}

/// A keys clip of the new `Doc` whose notes may need their marks set: its track and place
/// there, the clip it was before the step, and the track its track was.
struct NotesOf<'a> {
    track: usize,
    clip: usize,
    was: Option<&'a Arc<Clip>>,
    track_was: Option<&'a Track>,
}

/// What the clips of a step hold that other clips of the song held before it: a recording
/// and a join put the takes and the notes of several clips into one.
struct Gathered<'a> {
    before: &'a Doc,
    /// Every take of the keys clips of `before`, once asked for.
    takes: Option<HashSet<*const Take>>,
    /// By track of the new `Doc`, once asked for: where the notes with the watched mark
    /// were in the song, in the clips of that track the step changed or took away.
    places: HashMap<usize, HashSet<Place>>,
}

impl Gathered<'_> {
    /// `take` was in a clip before the step: it is as it was made, and stays so.
    fn had(&mut self, take: &Arc<Take>) -> bool {
        let before = self.before;
        let takes = self.takes.get_or_insert_with(|| {
            (before.tracks.iter())
                .flat_map(|t| t.clips.iter())
                .flat_map(|c| c.keys())
                .map(|ct| Arc::as_ptr(&ct.take))
                .collect()
        });
        takes.contains(&Arc::as_ptr(take))
    }

    /// A note with the mark `made` was at `place` of the song in a clip of `was` that is
    /// not in `now`, the track at `track`, as it was.
    fn was_at(
        &mut self,
        track: usize,
        (was, now): (Option<&Track>, &Track),
        made: Made,
        place: &Place,
    ) -> bool {
        let Some(was) = was else {
            return false;
        };
        let places = self.places.entry(track).or_insert_with(|| {
            let stays: HashSet<*const Clip> = now.clips.iter().map(Arc::as_ptr).collect();
            (was.clips.iter())
                .filter(|c| !stays.contains(&Arc::as_ptr(c)))
                .flat_map(|c| places_of(c, made))
                .filter(|place| place.0)
                .collect()
        });
        places.contains(place)
    }
}

/// Sets the marks of `after`, the `Doc` a step by `author` makes of `before`. The marks
/// `after` came with are not trusted but for those its notes carry: the book is worked out
/// again from that of `before` and from what the step changed.
///
/// - A note that is [`Made::New`] is the author's.
/// - A note in a new take of a clip `before` has too, with the other side's mark, that is in
///   no take of that clip as it is (same key, length and velocity at the same place of the
///   song or of the clip), nor at the same place of the song in a clip of its track that the
///   step changed or took away, was changed by the author.
/// - A take that is in a clip of `before` is not touched, whichever clip has it now.
/// - A [`Thing`] `before` does not have is the author's, unless it is a value as a new track
///   or effect starts with. One that changed: a single value is the AI's when the AI set it,
///   and both's when the person changed what the AI set; a thing with parts is both's once
///   the other side changes it.
/// - What the song no longer has leaves the book.
pub fn settle(before: &Doc, after: &mut Doc, author: Author) {
    let (book, notes) = {
        let (mut was, mut now) = (Side::default(), Side::default());
        let mut notes: Vec<NotesOf<'_>> = Vec::new();
        let after: &Doc = after;

        if !Arc::ptr_eq(&before.timeline, &after.timeline) {
            was.timeline(before);
            now.timeline(after);
        }
        if !Arc::ptr_eq(&before.lyrics, &after.lyrics) {
            was.lyrics(before);
            now.lyrics(after);
        }
        if !Arc::ptr_eq(&before.master, &after.master) {
            was.channel(StripId::Master, &before.master);
            now.channel(StripId::Master, &after.master);
        }
        for bus in Bus::ALL {
            let (b, a) = (before.returns.get(bus), after.returns.get(bus));
            if let (Some(b), Some(a)) = (b, a)
                && Arc::ptr_eq(b, a)
            {
                continue;
            }
            if let Some(b) = b {
                was.channel(StripId::Return(bus), &b.channel);
            }
            if let Some(a) = a {
                now.channel(StripId::Return(bus), &a.channel);
            }
        }
        let folders_same = before.folders.len() == after.folders.len()
            && (before.folders.iter().zip(&after.folders)).all(|(b, a)| Arc::ptr_eq(b, a));
        if !folders_same {
            for f in &before.folders {
                was.channel(StripId::Folder(f.id), &f.channel);
            }
            for f in &after.folders {
                now.channel(StripId::Folder(f.id), &f.channel);
            }
        }
        let lanes_same = before.master_lanes.len() == after.master_lanes.len()
            && (before.master_lanes.iter().zip(&after.master_lanes))
                .all(|(b, a)| Arc::ptr_eq(b, a));
        if !lanes_same {
            for lane in &before.master_lanes {
                was.lane(LaneHome::Master, lane);
            }
            for lane in &after.master_lanes {
                now.lane(LaneHome::Master, lane);
            }
        }

        // The tracks: one that is the same `Arc` on both sides is skipped, and so are the
        // clips and lanes of a changed track that are at the same place of it.
        let in_after: HashMap<TrackId, usize> = (after.tracks.iter().enumerate())
            .map(|(i, t)| (t.id, i))
            .collect();
        let mut before_clips: Option<HashMap<ClipId, &Arc<Clip>>> = None;
        for b in &before.tracks {
            match in_after.get(&b.id) {
                Some(&at) if Arc::ptr_eq(b, &after.tracks[at]) => {}
                Some(&at) => {
                    let a = &after.tracks[at];
                    was.track(b);
                    for (ci, clip) in b.clips.iter().enumerate() {
                        if !(a.clips.get(ci)).is_some_and(|c| Arc::ptr_eq(c, clip)) {
                            was.clip(clip);
                        }
                    }
                    for (li, lane) in b.automation.iter().enumerate() {
                        if !(a.automation.get(li)).is_some_and(|l| Arc::ptr_eq(l, lane)) {
                            was.lane(LaneHome::Track(b.id), lane);
                        }
                    }
                }
                None => {
                    was.track(b);
                    b.clips.iter().for_each(|clip| was.clip(clip));
                    (b.automation.iter()).for_each(|lane| was.lane(LaneHome::Track(b.id), lane));
                }
            }
        }
        for (ti, a) in after.tracks.iter().enumerate() {
            let b = (before.tracks.get(ti))
                .filter(|b| b.id == a.id)
                .or_else(|| before.track(a.id));
            if b.is_some_and(|b| Arc::ptr_eq(b, a)) {
                continue;
            }
            now.track(a);
            for (ci, clip) in a.clips.iter().enumerate() {
                let aligned = b.and_then(|b| b.clips.get(ci));
                if aligned.is_some_and(|c| Arc::ptr_eq(c, clip)) {
                    continue;
                }
                now.clip(clip);
                if clip.is_keys() {
                    let was = match aligned.filter(|c| c.id == clip.id) {
                        Some(c) => Some(c),
                        None => (before_clips.get_or_insert_with(|| clips_by_id(before)))
                            .get(&clip.id)
                            .copied(),
                    };
                    notes.push(NotesOf {
                        track: ti,
                        clip: ci,
                        was,
                        track_was: b.map(|b| &**b),
                    });
                }
            }
            for (li, lane) in a.automation.iter().enumerate() {
                let aligned = b.and_then(|b| b.automation.get(li));
                if !aligned.is_some_and(|l| Arc::ptr_eq(l, lane)) {
                    now.lane(LaneHome::Track(a.id), lane);
                }
            }
        }

        let book = settle_book(&before.made, &was, &now, author);
        let notes: Vec<(usize, usize, Vec<ClipTake>)> = {
            let mut done: HashMap<TakeId, Arc<Take>> = HashMap::new();
            let mut gathered = Gathered {
                before,
                takes: None,
                places: HashMap::new(),
            };
            (notes.iter())
                .filter_map(|n| {
                    let takes = settle_clip(n, after, author, &mut done, &mut gathered)?;
                    Some((n.track, n.clip, takes))
                })
                .collect()
        };
        (book, notes)
    };
    after.made = match book {
        Some(book) => Arc::new(book),
        None => before.made.clone(),
    };
    for (ti, ci, takes) in notes {
        let track = Arc::make_mut(&mut after.tracks[ti]);
        let clip = Arc::make_mut(&mut track.clips[ci]);
        if let Some(keys) = clip.takes.keys_mut() {
            *keys = takes;
        }
    }
}

fn clips_by_id(doc: &Doc) -> HashMap<ClipId, &Arc<Clip>> {
    (doc.tracks.iter())
        .flat_map(|t| t.clips.iter())
        .map(|c| (c.id, c))
        .collect()
}

/// The book after a step: `None` when it is the one before. `was` and `now`: the things of
/// the parts the step changed, before and after.
fn settle_book(
    book: &MadeBook,
    was: &Side<'_>,
    now: &Side<'_>,
    author: Author,
) -> Option<MadeBook> {
    let old: HashMap<Thing, &Seen<'_>> = was.seen.iter().map(|s| (s.thing, s)).collect();
    let mut changes: Vec<(Thing, Made)> = Vec::new();
    let mut there: HashSet<Thing> = HashSet::with_capacity(now.seen.len());
    for s in &now.seen {
        there.insert(s.thing);
        let old = old.get(&s.thing);
        let marked = match old {
            Some(_) => book.of(s.thing),
            None => Made::Person,
        };
        let made = match old {
            Some(o) if o.val.same(&s.val) => marked,
            Some(_) if s.thing.one_value() => match author {
                Author::Ai => Made::Ai,
                Author::Person => marked.changed_by(author),
            },
            Some(_) => marked.changed_by(author),
            None if s.plain => Made::Person,
            None => Made::started_by(author),
        };
        if made != book.of(s.thing) {
            changes.push((s.thing, made));
        }
    }
    for s in &was.seen {
        if !there.contains(&s.thing) && book.of(s.thing) != Made::Person {
            changes.push((s.thing, Made::Person));
        }
    }
    if changes.is_empty() {
        return None;
    }
    let mut book = book.clone();
    for (thing, made) in changes {
        book.set(thing, made);
    }
    Some(book)
}

/// A note as [`settle`] looks for it in the clip before the step: where it starts, counted
/// from the head of the song (`true`) or from the head of the clip, its length, key and
/// velocity.
type Place = (bool, i128, u64, u8, u8);

/// The takes of the clip `of` names in `after`, with the marks of their notes set; `None`
/// when they stay as they are. `done`: the takes of this step that were given new marks
/// already, so that a take two clips share stays one take.
fn settle_clip(
    of: &NotesOf<'_>,
    after: &Doc,
    author: Author,
    done: &mut HashMap<TakeId, Arc<Take>>,
    gathered: &mut Gathered<'_>,
) -> Option<Vec<ClipTake>> {
    let track: &Track = &after.tracks[of.track];
    let clip: &Clip = &track.clips[of.clip];
    let was: Option<&Clip> = of.was.map(|c| &**c);
    // The mark the author's change turns into another one.
    let watched = match author {
        Author::Person => Made::Ai,
        Author::Ai => Made::Person,
    };
    let mut kept: Option<HashSet<Place>> = None;
    let mut changed = false;
    let takes = (clip.keys().iter())
        .map(|ct| {
            let old = (was.iter().flat_map(|w| w.keys())).any(|w| Arc::ptr_eq(&w.take, &ct.take));
            if old {
                return ct.clone();
            }
            if let Some(take) = done.get(&ct.take.id) {
                changed = true;
                return ClipTake {
                    take: take.clone(),
                    offset: ct.offset,
                };
            }
            let take = &ct.take;
            let any = |made: Made| take.notes.iter().any(|n| n.made == made);
            let watch = was.filter(|_| any(watched));
            let origin_new = (take.origin.as_ref())
                .is_some_and(|o| o.take.notes.iter().any(|n| n.made == Made::New));
            if !any(Made::New) && watch.is_none() && !origin_new {
                return ct.clone();
            }
            if gathered.had(take) {
                return ct.clone();
            }
            let zero = i128::from(ct.offset);
            let head = i128::from(clip.start);
            let notes: Vec<Note> = (take.notes.iter())
                .map(|n| {
                    let made = match (n.made, watch) {
                        (Made::New, _) => Made::started_by(author),
                        (made, Some(w)) if made == watched => {
                            let kept = kept.get_or_insert_with(|| places_of(w, watched).collect());
                            let at = zero + i128::from(n.start);
                            let place =
                                |song: bool, at: i128| (song, at, n.length, n.key, n.velocity);
                            let here = kept.contains(&place(true, head + at))
                                || kept.contains(&place(false, at))
                                || gathered.was_at(
                                    of.track,
                                    (of.track_was, track),
                                    watched,
                                    &place(true, head + at),
                                );
                            match here {
                                true => made,
                                false => made.changed_by(author),
                            }
                        }
                        (made, _) => made,
                    };
                    Note { made, ..*n }
                })
                .collect();
            let origin = take.origin.as_ref().map(|o| match origin_new {
                false => o.clone(),
                true => crate::song::TakeOrigin {
                    take: Arc::new(Take {
                        notes: ChunkedVec::sharing(
                            &(o.take.notes.iter())
                                .map(|n| Note {
                                    made: match n.made {
                                        Made::New => Made::started_by(author),
                                        made => made,
                                    },
                                    ..*n
                                })
                                .collect::<Vec<_>>(),
                            &o.take.notes,
                        ),
                        ..(*o.take).clone()
                    }),
                    settings: o.settings,
                },
            });
            let new = Arc::new(Take {
                id: take.id,
                length: take.length,
                notes: ChunkedVec::sharing(&notes, &take.notes),
                controls: take.controls.clone(),
                origin,
            });
            done.insert(take.id, new.clone());
            changed = true;
            ClipTake {
                take: new,
                offset: ct.offset,
            }
        })
        .collect();
    changed.then_some(takes)
}

/// Where the notes of `clip` with the mark `made` are, in every take of it.
fn places_of(clip: &Clip, made: Made) -> impl Iterator<Item = Place> + '_ {
    let head = i128::from(clip.start);
    (clip.keys().iter()).flat_map(move |ct| {
        let zero = i128::from(ct.offset);
        (ct.take.notes.iter())
            .filter(move |n| n.made == made)
            .flat_map(move |n| {
                let at = zero + i128::from(n.start);
                [
                    (true, head + at, n.length, n.key, n.velocity),
                    (false, at, n.length, n.key, n.velocity),
                ]
            })
    })
}

/// How many of something each made.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Counts {
    pub person: u32,
    pub ai: u32,
    pub ai_edited: u32,
    pub person_ai_edited: u32,
}

impl Counts {
    pub fn add(&mut self, made: Made) {
        match made.settled() {
            Made::Ai => self.ai += 1,
            Made::AiEdited => self.ai_edited += 1,
            Made::PersonAiEdited => self.person_ai_edited += 1,
            _ => self.person += 1,
        }
    }

    pub fn total(&self) -> u32 {
        self.person + self.ai + self.ai_edited + self.person_ai_edited
    }

    /// How many the AI link had a hand in.
    pub fn with_ai(&self) -> u32 {
        self.ai + self.ai_edited + self.person_ai_edited
    }

    fn plus(&mut self, other: &Counts) {
        self.person += other.person;
        self.ai += other.ai;
        self.ai_edited += other.ai_edited;
        self.person_ai_edited += other.person_ai_edited;
    }
}

/// What a group of single values the AI link set is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ValueKind {
    Volume,
    Pan,
    Send,
    /// The values of an effect that comes with meloet.
    Effect(EffectKind),
    /// The sound of a track.
    Instrument,
    Tempo,
    Meter,
}

impl ValueKind {
    /// The order the groups are listed in: as the variants are, the effects in the order
    /// of [`EffectKind`].
    fn order(self) -> (u8, u8) {
        match self {
            ValueKind::Volume => (0, 0),
            ValueKind::Pan => (1, 0),
            ValueKind::Send => (2, 0),
            ValueKind::Effect(kind) => (3, kind as u8),
            ValueKind::Instrument => (4, 0),
            ValueKind::Tempo => (5, 0),
            ValueKind::Meter => (6, 0),
        }
    }
}

/// The single values of one kind the AI link set: how many are as it left them, and how
/// many the person changed afterwards.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ValueGroup {
    pub kind: ValueKind,
    pub ai: u32,
    pub ai_edited: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrackRecord {
    pub track: TrackId,
    pub vocal: bool,
    /// The notes that show and sound: those of each clip's shown take that start inside
    /// the clip.
    pub notes: Counts,
    pub clips: Counts,
    /// The automation lanes.
    pub lanes: Counts,
}

/// The record of a song, counted.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Record {
    /// In the order of the tracks.
    pub tracks: Vec<TrackRecord>,
    /// The notes of all tracks.
    pub notes: Counts,
    /// The clips of the vocal tracks.
    pub vocal_clips: Counts,
    /// The lyric lines.
    pub lyrics: Counts,
    /// The automation lanes, the master's too.
    pub lanes: Counts,
    /// The effects in the insert slots.
    pub effects: Counts,
    /// In the order of [`ValueKind`]; only kinds with a value the AI link set.
    pub values: Vec<ValueGroup>,
}

impl Record {
    /// Nothing in the song has the AI link's hand in it.
    pub fn all_person(&self) -> bool {
        self.notes.with_ai() == 0
            && self.vocal_clips.with_ai() == 0
            && self.lyrics.with_ai() == 0
            && self.lanes.with_ai() == 0
            && self.effects.with_ai() == 0
            && self.values.is_empty()
            && self.tracks.iter().all(|t| t.clips.with_ai() == 0)
    }

    /// How many single values the AI link set, and how many of them the person changed.
    pub fn value_counts(&self) -> (u32, u32) {
        (self.values.iter()).fold((0, 0), |(ai, edited), g| (ai + g.ai, edited + g.ai_edited))
    }
}

/// Counts the marks of `doc`.
pub fn record(doc: &Doc) -> Record {
    let book = &doc.made;
    let mut out = Record::default();
    for track in &doc.tracks {
        let mut t = TrackRecord {
            track: track.id,
            vocal: track.kind != TrackKind::Keys,
            notes: Counts::default(),
            clips: Counts::default(),
            lanes: Counts::default(),
        };
        for clip in &track.clips {
            t.clips.add(book.of(Thing::Clip(clip.id)));
            let Some(shown) = clip.keys().get(clip.active) else {
                continue;
            };
            let zero = i128::from(clip.zero(shown));
            let before = |at: u64| {
                let at = i128::from(at) - zero;
                (shown.take.notes).partition_point(|n| i128::from(n.start) < at)
            };
            let (from, to) = (before(clip.start), before(clip.end));
            (shown.take.notes.iter().skip(from).take(to - from)).for_each(|n| t.notes.add(n.made));
        }
        for lane in &track.automation {
            t.lanes
                .add(book.of(Thing::Lane(LaneHome::Track(track.id), lane.target)));
        }
        out.notes.plus(&t.notes);
        out.lanes.plus(&t.lanes);
        if t.vocal {
            out.vocal_clips.plus(&t.clips);
        }
        out.tracks.push(t);
    }
    for lane in &doc.master_lanes {
        (out.lanes).add(book.of(Thing::Lane(LaneHome::Master, lane.target)));
    }
    for line in doc.lyrics.iter() {
        out.lyrics.add(book.of(Thing::Lyric(line.id)));
    }
    let mut kinds: HashMap<InsertId, Option<EffectKind>> = HashMap::new();
    let channels = (doc.tracks.iter().map(|t| &t.channel))
        .chain(doc.returns.iter().map(|r| &r.channel))
        .chain(doc.folders.iter().map(|f| &f.channel))
        .chain([&*doc.master]);
    for insert in channels.flat_map(|c| c.inserts.iter().flatten()) {
        kinds.insert(insert.id, insert.kind());
        out.effects.add(book.of(Thing::Effect(insert.id)));
    }
    let mut values: BTreeMap<(u8, u8), (ValueKind, u32, u32)> = BTreeMap::new();
    for (thing, made) in book.iter() {
        let kind = match thing {
            Thing::Volume(_) => ValueKind::Volume,
            Thing::Pan(_) => ValueKind::Pan,
            Thing::Send(..) => ValueKind::Send,
            Thing::Instrument(_) => ValueKind::Instrument,
            Thing::Tempo(_) => ValueKind::Tempo,
            Thing::Meter(_) => ValueKind::Meter,
            Thing::Param(id, _) => match kinds.get(&id) {
                Some(Some(kind)) => ValueKind::Effect(*kind),
                _ => continue,
            },
            Thing::Clip(_) | Thing::Lyric(_) | Thing::Lane(..) | Thing::Effect(_) => continue,
        };
        let group = values.entry(kind.order()).or_insert((kind, 0, 0));
        match made {
            Made::Ai => group.1 += 1,
            _ => group.2 += 1,
        }
    }
    out.values = (values.into_values())
        .map(|(kind, ai, ai_edited)| ValueGroup {
            kind,
            ai,
            ai_edited,
        })
        .collect();
    out
}

#[cfg(test)]
mod tests;
