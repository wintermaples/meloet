//! The mixer: what each strip holds (fader, pan, inserts, sends), the returns and the
//! master, and the steps that change them (spec 3 「センド」, docs/architecture.md 19-3).

use std::sync::Arc;

use crate::automation::{AutoTarget, drop_orphan_lanes, lower_volume_points};
use crate::edit::{Edit, EditError, Ids, track_index, with_instrument};
use crate::effects::{EffectKind, delay, reverb};
use crate::folders::{Folder, FolderId};
use crate::history::StepKind;
use crate::instrument::{InstrumentGroup, PluginRef};
use crate::song::{Doc, Song, Track};
use crate::{InstrumentRef, TrackId};

/// The insert slots of a strip (mock F4-Mixer).
pub const INSERT_SLOTS: usize = 4;

/// A fader or send level: −∞, or −60.00 to +6.00 dB in steps of 0.01 (spec 2 「メーターと
/// フェーダーの目盛」).
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
pub struct Gain(f64);

impl Gain {
    pub const MAX_DB: f64 = 6.0;
    pub const MIN_DB: f64 = -60.0;
    pub const UNITY: Gain = Gain(0.0);
    pub const SILENT: Gain = Gain(f64::NEG_INFINITY);

    /// Below −60 dB (and what is not a number) is −∞; above +6 dB is +6 dB.
    pub fn from_db(db: f64) -> Gain {
        let db = (db * 100.0).round() / 100.0;
        if db.is_nan() || db < Self::MIN_DB {
            Self::SILENT
        } else {
            Gain(db.min(Self::MAX_DB))
        }
    }

    /// `None` is −∞.
    pub fn db(self) -> Option<f64> {
        self.0.is_finite().then_some(self.0)
    }

    /// What the samples are multiplied by.
    pub fn linear(self) -> f32 {
        self.db().map_or(0.0, |db| 10f64.powf(db / 20.0) as f32)
    }

    /// The length of the fader at this level, 0..=1: the scale of spec 2 「メーターとフェーダーの
    /// 目盛」 (+6 is 1, 0 dB is 0.8, −60 and −∞ are 0), in straight pieces between its marks.
    /// What an automation point of a fader or a send holds (docs/architecture.md 21-5); the
    /// screen's `dbToFrac` gives the same.
    pub fn position(self) -> f32 {
        let Some(db) = self.db() else {
            return 0.0;
        };
        if db >= Self::MAX_DB {
            return 1.0;
        }
        for pair in FADER_SCALE.windows(2) {
            let ((hi_db, hi_len), (lo_db, lo_len)) = (pair[0], pair[1]);
            if db >= lo_db {
                return ((lo_len + (db - lo_db) / (hi_db - lo_db) * (hi_len - lo_len)) / 100.0)
                    as f32;
            }
        }
        0.0
    }

    /// The level at a length of the fader, as [`Gain::position`] measures it; 0 is −∞.
    pub fn from_position(position: f32) -> Gain {
        if position.is_nan() || position <= 0.0 {
            return Self::SILENT;
        }
        let len = f64::from(position.min(1.0)) * 100.0;
        for pair in FADER_SCALE.windows(2) {
            let ((hi_db, hi_len), (lo_db, lo_len)) = (pair[0], pair[1]);
            if len >= lo_len {
                return Gain::from_db(lo_db + (len - lo_len) / (hi_len - lo_len) * (hi_db - lo_db));
            }
        }
        Self::SILENT
    }

    /// `db` lower: −∞ stays, and nothing goes below −60 dB.
    pub fn lowered(self, db: f64) -> Gain {
        match self.db() {
            Some(now) => Gain::from_db((now - db).max(Self::MIN_DB)),
            None => self,
        }
    }

    /// [`Gain::lowered`] for a place of the knob: 0 (−∞) stays, and a place that would read
    /// −60 dB is [`LOWEST_HEARD_PLACE`], as −60 dB itself is the place 0.
    pub fn lowered_place(place: f32, db: f64) -> f32 {
        if place.is_nan() || place <= 0.0 {
            return place;
        }
        let lower = Gain::from_position(place).lowered(db).position();
        if lower > 0.0 {
            lower
        } else {
            LOWEST_HEARD_PLACE
        }
    }
}

/// The lowest place of a fader's knob that is not −∞: it reads −60 dB.
pub const LOWEST_HEARD_PLACE: f32 = 1e-5;

/// The marks of the fader's scale, top down: dB and the length there in percent
/// (`meterScale` in ui/src/design/tokens.ts).
const FADER_SCALE: [(f64, f64); 7] = [
    (6.0, 100.0),
    (0.0, 80.0),
    (-3.0, 70.0),
    (-6.0, 60.0),
    (-12.0, 40.0),
    (-24.0, 20.0),
    (-60.0, 0.0),
];

impl Default for Gain {
    fn default() -> Self {
        Self::UNITY
    }
}

// Never NaN: every way to make a `Gain` turns NaN into −∞. Not `Hash`: −0.0 equals 0.0.
impl Eq for Gain {}

/// −100 (all left) to 100 (all right); 0 is the middle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub struct Pan(i8);

impl Pan {
    pub const CENTER: Pan = Pan(0);

    pub fn new(value: i32) -> Pan {
        Pan(value.clamp(-100, 100) as i8)
    }

    pub fn get(self) -> i8 {
        self.0
    }

    /// `(pan + 100) / 200`: 0 all left, 0.5 the middle, 1 all right (docs/architecture.md 21-5).
    pub fn position(self) -> f32 {
        (f32::from(self.0) + 100.0) / 200.0
    }

    /// The pan at an automation position, not rounded to a whole step: −1.0 all left to 1.0
    /// all right, as the engine takes it.
    pub fn unit_at(position: f32) -> f32 {
        if position.is_nan() {
            return 0.0;
        }
        position.clamp(0.0, 1.0) * 2.0 - 1.0
    }
}

/// The mix, in percent, a reverb or a delay starts with on a track or on the master.
pub const INSERT_MIX: f32 = 30.0;

/// Names what was put into an insert slot, from `Doc::next_id`. It stays with the effect when
/// the slots of its strip are put in another order; what replaces it has another one.
/// Automation names the insert by it (docs/architecture.md 21-5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct InsertId(pub u32);

/// What sits in an insert slot: an effect that comes with meloet, with one value for every
/// parameter of its table, each inside its range, or a plugin with its state.
#[derive(Debug, Clone, PartialEq)]
pub struct Insert {
    pub id: InsertId,
    effect: InsertEffect,
    /// 「とばす」 (spec 3, 13-A): the sound passes the slot by. The values stay.
    pub bypassed: bool,
    /// 「何の音で下げるか」 (spec 3): the track whose sound after its fader the
    /// compressor or the gate of a track listens to, to know how far to bring its own sound
    /// down. `None`: its own sound, 「このトラック」. Only [`EffectKind::takes_key`] effects on
    /// a track have one ([`set_key`]).
    pub key: Option<TrackId>,
    /// A voice preset put it (`crate::voice`): another preset replaces it.
    pub voice: bool,
}

#[derive(Debug, Clone, PartialEq)]
enum InsertEffect {
    Builtin { kind: EffectKind, values: Vec<f32> },
    Plugin(Arc<PluginRef>),
}

impl Insert {
    /// With the defaults of the table.
    pub fn new(id: InsertId, kind: EffectKind) -> Insert {
        Insert {
            id,
            effect: InsertEffect::Builtin {
                kind,
                values: kind.params().iter().map(|p| p.default).collect(),
            },
            bypassed: false,
            key: None,
            voice: false,
        }
    }

    pub fn plugin(id: InsertId, plugin: Arc<PluginRef>) -> Insert {
        Insert {
            id,
            effect: InsertEffect::Plugin(plugin),
            bypassed: false,
            key: None,
            voice: false,
        }
    }

    /// As it starts in an empty slot of `strip`. A reverb or a delay on a track or on the
    /// master, where the sound itself goes through it, starts with its mix at
    /// [`INSERT_MIX`]; on a return, which carries only what was sent, it is all effect, as
    /// its table says.
    pub fn new_on(id: InsertId, kind: EffectKind, strip: StripId) -> Insert {
        let mut insert = Insert::new(id, kind);
        let mix = match kind {
            EffectKind::Reverb => Some(reverb::MIX),
            EffectKind::Delay => Some(delay::MIX),
            _ => None,
        };
        if let (Some(mix), StripId::Track(_) | StripId::Master) = (mix, strip) {
            insert.set(mix, INSERT_MIX);
        }
        insert
    }

    /// `None` for a plugin.
    pub fn kind(&self) -> Option<EffectKind> {
        match &self.effect {
            InsertEffect::Builtin { kind, .. } => Some(*kind),
            InsertEffect::Plugin(_) => None,
        }
    }

    /// `None` for an effect that comes with meloet.
    pub fn plugin_ref(&self) -> Option<&Arc<PluginRef>> {
        match &self.effect {
            InsertEffect::Builtin { .. } => None,
            InsertEffect::Plugin(plugin) => Some(plugin),
        }
    }

    /// In the order of the table. Empty for a plugin: its values are in its state.
    pub fn values(&self) -> &[f32] {
        match &self.effect {
            InsertEffect::Builtin { values, .. } => values,
            InsertEffect::Plugin(_) => &[],
        }
    }

    pub fn value(&self, param: u32) -> Option<f32> {
        self.values().get(param as usize).copied()
    }

    /// Sets a parameter, brought into its range. `false` when the effect has no such
    /// parameter, and for a plugin.
    pub fn set(&mut self, param: u32, value: f32) -> bool {
        let InsertEffect::Builtin { kind, values } = &mut self.effect else {
            return false;
        };
        match kind.clamp(param, value) {
            Some(v) => {
                values[param as usize] = v;
                true
            }
            None => false,
        }
    }
}

/// Where a plugin sits in the song: as the instrument of a track, or in an insert slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PluginPlace {
    Instrument(TrackId),
    Insert(StripId, usize),
}

/// Why the state of a plugin changed, for the step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PluginChange {
    /// Whatever was changed while the person was in the plugin's window (spec 3, 15-C).
    Window,
    /// One parameter, moved in the parameters panel; the plugin's own number for it.
    Param(u32),
}

/// Sound goes through the slots from the first to the last (spec 5 「インサート」).
pub type Inserts = [Option<Insert>; INSERT_SLOTS];

/// What every strip has.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Channel {
    pub gain: Gain,
    pub pan: Pan,
    pub inserts: Inserts,
}

impl Channel {
    fn with_first(id: InsertId, kind: EffectKind) -> Channel {
        let mut channel = Channel::default();
        channel.inserts[0] = Some(Insert::new(id, kind));
        channel
    }
}

/// At most this many returns in a song, and sends on a track.
pub const MAX_RETURNS: usize = 8;

/// A send and the return it goes to. A and B are always there (spec 3 Y9); C to H are there
/// once added ([`add_return`]) and keep their letter until taken away.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Bus {
    A,
    B,
    C,
    D,
    E,
    F,
    G,
    H,
}

impl Bus {
    pub const ALL: [Bus; MAX_RETURNS] = [
        Bus::A,
        Bus::B,
        Bus::C,
        Bus::D,
        Bus::E,
        Bus::F,
        Bus::G,
        Bus::H,
    ];

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn from_index(index: usize) -> Option<Bus> {
        Self::ALL.get(index).copied()
    }

    /// A and B: the song always has them.
    pub fn fixed(self) -> bool {
        matches!(self, Bus::A | Bus::B)
    }

    /// "A" to "H".
    pub fn letter(self) -> char {
        (b'A' + self as u8) as char
    }
}

/// How much of a track goes to each return, by [`Bus::index`]. What goes to a return the
/// song does not have is −∞.
pub type Sends = [Gain; MAX_RETURNS];

/// Nothing to any return.
pub const NO_SENDS: Sends = [Gain::SILENT; MAX_RETURNS];

/// `a` to return A, `b` to return B, and nothing to the others.
pub fn sends_ab(a: Gain, b: Gain) -> Sends {
    let mut sends = NO_SENDS;
    (sends[0], sends[1]) = (a, b);
    sends
}

/// Which sends are taken before the track's fader and pan (after its inserts), by
/// [`Bus::index`]; the others after them.
pub type SendsPre = [bool; MAX_RETURNS];

/// Where the sound of a track or of a folder's bus goes when the person chose it
/// ([`set_track_output`], [`set_folder_output`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum OutTo {
    Master,
    /// The bus of a folder.
    Folder(FolderId),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Return {
    pub channel: Channel,
    /// The return is silent. Saved with the song.
    pub muted: bool,
}

/// The returns of a song, by their letter. A and B are always there.
#[derive(Debug, Clone, PartialEq)]
pub struct Returns([Option<Arc<Return>>; MAX_RETURNS]);

impl Returns {
    /// A and B as given, and no others.
    pub fn new(a: Arc<Return>, b: Arc<Return>) -> Returns {
        let mut all: [Option<Arc<Return>>; MAX_RETURNS] = Default::default();
        all[0] = Some(a);
        all[1] = Some(b);
        Returns(all)
    }

    pub fn get(&self, bus: Bus) -> Option<&Arc<Return>> {
        self.0[bus.index()].as_ref()
    }

    pub fn has(&self, bus: Bus) -> bool {
        self.0[bus.index()].is_some()
    }

    /// The return to change. `None` when the song does not have it.
    pub fn get_mut(&mut self, bus: Bus) -> Option<&mut Arc<Return>> {
        self.0[bus.index()].as_mut()
    }

    /// Puts `ret` on `bus`, in place of what was there.
    pub fn put(&mut self, bus: Bus, ret: Arc<Return>) {
        self.0[bus.index()] = Some(ret);
    }

    /// Takes the return away. A and B stay.
    pub fn take(&mut self, bus: Bus) -> Option<Arc<Return>> {
        if bus.fixed() {
            return None;
        }
        self.0[bus.index()].take()
    }

    /// The returns the song has, A first.
    pub fn iter(&self) -> impl Iterator<Item = &Arc<Return>> {
        self.0.iter().flatten()
    }

    pub fn iter_mut(&mut self) -> impl Iterator<Item = &mut Arc<Return>> {
        self.0.iter_mut().flatten()
    }

    /// The returns the song has with their letters, A first.
    pub fn lettered(&self) -> impl Iterator<Item = (Bus, &Arc<Return>)> {
        (Bus::ALL.into_iter().zip(&self.0)).filter_map(|(bus, r)| Some((bus, r.as_ref()?)))
    }

    pub fn count(&self) -> usize {
        self.0.iter().flatten().count()
    }

    /// The first letter with no return.
    pub fn first_free(&self) -> Option<Bus> {
        Bus::ALL.into_iter().find(|bus| !self.has(*bus))
    }
}

/// `[0]` is A and `[1]` is B, which are always there. A return the song may not have is
/// asked for with [`Returns::get`]: this panics for one.
impl std::ops::Index<usize> for Returns {
    type Output = Arc<Return>;

    fn index(&self, index: usize) -> &Arc<Return> {
        self.0[index].as_ref().expect("a return the song has")
    }
}

impl std::ops::IndexMut<usize> for Returns {
    fn index_mut(&mut self, index: usize) -> &mut Arc<Return> {
        self.0[index].as_mut().expect("a return the song has")
    }
}

impl<'a> IntoIterator for &'a Returns {
    type Item = &'a Arc<Return>;
    type IntoIter = std::iter::Flatten<std::slice::Iter<'a, Option<Arc<Return>>>>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter().flatten()
    }
}

impl<'a> IntoIterator for &'a mut Returns {
    type Item = &'a mut Arc<Return>;
    type IntoIter = std::iter::Flatten<std::slice::IterMut<'a, Option<Arc<Return>>>>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter_mut().flatten()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum StripId {
    Track(TrackId),
    Return(Bus),
    Master,
    /// The bus of a folder.
    Folder(FolderId),
}

/// The sends of a track that is new (spec 3 Y9): piano and keys, pads and strings, and
/// synths send −15 dB to A, drums −24 dB, basses nothing. Nothing goes to B. Guitars and wind
/// instruments are not in Y9; they send as the piano does. An SF2 preset and a plugin send as
/// their group does ([`InstrumentRef::group`]).
pub fn new_track_sends(instrument: &InstrumentRef) -> Sends {
    let a = match instrument.group() {
        InstrumentGroup::PianoKeys
        | InstrumentGroup::Guitar
        | InstrumentGroup::PadStrings
        | InstrumentGroup::Wind
        | InstrumentGroup::Synth => Gain::from_db(-15.0),
        InstrumentGroup::Drums => Gain::from_db(-24.0),
        InstrumentGroup::Bass => Gain::SILENT,
    };
    let mut sends = NO_SENDS;
    sends[Bus::A.index()] = a;
    sends
}

/// The `next_id` of a new song: its three inserts ([`new_song_returns`], [`new_song_master`])
/// have the ids 1, 2 and 3.
pub const NEW_SONG_NEXT_ID: u32 = 4;

/// The returns of a new song: a reverb on A and a delay on B.
pub fn new_song_returns() -> Returns {
    let [a, b] = [(1, EffectKind::Reverb), (2, EffectKind::Delay)].map(|(id, kind)| {
        Arc::new(Return {
            channel: Channel::with_first(InsertId(id), kind),
            muted: false,
        })
    });
    Returns::new(a, b)
}

/// The master of a new song: a limiter, whose default ceiling is −0.3 dB.
pub fn new_song_master() -> Arc<Channel> {
    Arc::new(Channel::with_first(InsertId(3), EffectKind::Limiter))
}

/// The id of an insert put in now, and the `next_id` after it.
fn new_insert_id(doc: &Doc) -> Result<(InsertId, u32), EditError> {
    let mut ids = Ids(doc.next_id);
    Ok((InsertId(ids.next()?), ids.0))
}

impl Doc {
    pub fn channel(&self, strip: StripId) -> Option<&Channel> {
        match strip {
            StripId::Track(id) => self.track(id).map(|t| &t.channel),
            StripId::Return(bus) => self.returns.get(bus).map(|r| &r.channel),
            StripId::Master => Some(&self.master),
            StripId::Folder(id) => self.folder(id).map(|f| &f.channel),
        }
    }

    pub fn insert(&self, strip: StripId, slot: usize) -> Option<&Insert> {
        self.channel(strip)?.inserts.get(slot)?.as_ref()
    }
}

/// A `Doc` whose strip `strip` is changed by `change`; the other strips stay shared.
pub(crate) fn with_channel(
    doc: &Doc,
    strip: StripId,
    change: impl FnOnce(&mut Channel) -> Result<(), EditError>,
) -> Result<Doc, EditError> {
    let mut new = doc.clone();
    match strip {
        StripId::Track(id) => {
            let ti = track_index(doc, id)?;
            let mut track = Track::clone(&doc.tracks[ti]);
            change(&mut track.channel)?;
            // What went out of a slot takes the lanes of its parameters along.
            drop_orphan_lanes(&mut track);
            new.tracks[ti] = Arc::new(track);
        }
        StripId::Return(bus) => {
            let old = doc.returns.get(bus).ok_or(EditError::NoSuchReturn)?;
            let mut ret = Return::clone(old);
            change(&mut ret.channel)?;
            new.returns.put(bus, Arc::new(ret));
        }
        StripId::Master => {
            let mut master = Channel::clone(&doc.master);
            change(&mut master)?;
            new.master = Arc::new(master);
        }
        StripId::Folder(id) => {
            let at =
                (doc.folders.iter().position(|f| f.id == id)).ok_or(EditError::NoSuchFolder)?;
            let mut folder = Folder::clone(&doc.folders[at]);
            change(&mut folder.channel)?;
            new.folders[at] = Arc::new(folder);
        }
    }
    Ok(new)
}

fn unless_same<T: PartialEq>(place: &mut T, value: T) -> Result<(), EditError> {
    if *place == value {
        return Err(EditError::Unchanged);
    }
    *place = value;
    Ok(())
}

/// The fader.
pub fn set_gain(doc: &Doc, strip: StripId, gain: Gain) -> Result<Edit, EditError> {
    Ok(Edit {
        doc: with_channel(doc, strip, |c| unless_same(&mut c.gain, gain))?,
        step: StepKind::SetGain { strip },
    })
}

pub fn set_pan(doc: &Doc, strip: StripId, pan: Pan) -> Result<Edit, EditError> {
    Ok(Edit {
        doc: with_channel(doc, strip, |c| unless_same(&mut c.pan, pan))?,
        step: StepKind::SetPan { strip },
    })
}

pub fn set_send(doc: &Doc, track: TrackId, bus: Bus, gain: Gain) -> Result<Edit, EditError> {
    if !doc.returns.has(bus) {
        return Err(EditError::NoSuchReturn);
    }
    let ti = track_index(doc, track)?;
    let mut t = Track::clone(&doc.tracks[ti]);
    unless_same(&mut t.sends[bus.index()], gain)?;
    let mut new = doc.clone();
    new.tracks[ti] = Arc::new(t);
    Ok(Edit {
        doc: new,
        step: StepKind::SetSend { track, bus },
    })
}

/// Sets a parameter of the effect in `slot`, brought into its range. `kind` is the effect the
/// caller means: `NoSuchInsert` when the slot is empty or holds another effect, or the effect
/// has no parameter `param`.
pub fn set_param(
    doc: &Doc,
    strip: StripId,
    slot: usize,
    kind: EffectKind,
    param: u32,
    value: f32,
) -> Result<Edit, EditError> {
    let new = with_channel(doc, strip, |c| {
        let insert = (c.inserts.get_mut(slot).and_then(Option::as_mut))
            .filter(|i| i.kind() == Some(kind))
            .ok_or(EditError::NoSuchInsert)?;
        let before = insert.value(param).ok_or(EditError::NoSuchInsert)?;
        insert.set(param, value);
        if insert.value(param) == Some(before) {
            return Err(EditError::Unchanged);
        }
        Ok(())
    })?;
    Ok(Edit {
        doc: new,
        step: StepKind::SetParam {
            strip,
            slot,
            kind,
            param,
        },
    })
}

/// Puts `kind`, as it starts on that strip ([`Insert::new_on`]), in an empty slot
/// (`SlotTaken` otherwise).
pub fn add_effect(
    doc: &Doc,
    strip: StripId,
    slot: usize,
    kind: EffectKind,
) -> Result<Edit, EditError> {
    let (id, next_id) = new_insert_id(doc)?;
    let mut new = with_channel(doc, strip, |c| {
        let place = c.inserts.get_mut(slot).ok_or(EditError::NoSuchInsert)?;
        if place.is_some() {
            return Err(EditError::SlotTaken);
        }
        *place = Some(Insert::new_on(id, kind, strip));
        Ok(())
    })?;
    new.next_id = next_id;
    Ok(Edit {
        doc: new,
        step: StepKind::AddEffect { strip, slot, kind },
    })
}

/// Puts a plugin, as it is given, in an empty slot (`SlotTaken` otherwise).
pub fn add_plugin_effect(
    doc: &Doc,
    strip: StripId,
    slot: usize,
    plugin: Arc<PluginRef>,
) -> Result<Edit, EditError> {
    let (id, next_id) = new_insert_id(doc)?;
    let mut new = with_channel(doc, strip, |c| {
        let place = c.inserts.get_mut(slot).ok_or(EditError::NoSuchInsert)?;
        if place.is_some() {
            return Err(EditError::SlotTaken);
        }
        *place = Some(Insert::plugin(id, plugin));
        Ok(())
    })?;
    new.next_id = next_id;
    Ok(Edit {
        doc: new,
        step: StepKind::AddPlugin {
            place: PluginPlace::Insert(strip, slot),
        },
    })
}

/// Empties the slot. The other slots stay where they are.
pub fn remove_effect(doc: &Doc, strip: StripId, slot: usize) -> Result<Edit, EditError> {
    let mut kind = None;
    let new = with_channel(doc, strip, |c| {
        let gone = c.inserts.get_mut(slot).and_then(Option::take);
        kind = Some(gone.ok_or(EditError::NoSuchInsert)?.kind());
        Ok(())
    })?;
    Ok(Edit {
        doc: new,
        step: match kind.expect("set when the slot held an effect") {
            Some(kind) => StepKind::RemoveEffect { strip, slot, kind },
            None => StepKind::RemovePlugin {
                place: PluginPlace::Insert(strip, slot),
            },
        },
    })
}

/// Flips 「とばす」 of the effect or plugin in `slot` (`NoSuchInsert` for an empty one).
pub fn toggle_bypass(doc: &Doc, strip: StripId, slot: usize) -> Result<Edit, EditError> {
    let mut bypassed = false;
    let new = with_channel(doc, strip, |c| {
        let insert =
            (c.inserts.get_mut(slot).and_then(Option::as_mut)).ok_or(EditError::NoSuchInsert)?;
        insert.bypassed = !insert.bypassed;
        bypassed = insert.bypassed;
        Ok(())
    })?;
    Ok(Edit {
        doc: new,
        step: StepKind::Bypass {
            strip,
            slot,
            bypassed,
        },
    })
}

/// Where the slot `slot` of a strip is once its slot `from` went to `to`: the slots between
/// the two move by one, towards where `from` was.
pub fn moved_slot(slot: usize, from: usize, to: usize) -> usize {
    if slot == from {
        to
    } else if from < to && (from + 1..=to).contains(&slot) {
        slot - 1
    } else if to < from && (to..from).contains(&slot) {
        slot + 1
    } else {
        slot
    }
}

/// Takes the slot `from` to `to`, moving the slots between by one. Nothing for a place
/// that is not there.
pub fn move_slot<T>(slots: &mut [T], from: usize, to: usize) {
    if from >= slots.len() || to >= slots.len() {
        return;
    }
    if from < to {
        slots[from..=to].rotate_left(1);
    } else {
        slots[to..=from].rotate_right(1);
    }
}

/// The moves ([`move_slot`], in this order) that bring every insert `have` and `want` both
/// hold, told by its id, to the slot `want` has it in. Empty when each is there already.
/// One move when one explains it; else moves that leave the inserts already in place where
/// they are.
pub fn insert_moves(have: &Inserts, want: &Inserts) -> Vec<(usize, usize)> {
    type Ids = [Option<InsertId>; INSERT_SLOTS];
    let ids = |slots: &Inserts| -> Ids {
        std::array::from_fn(|i| slots[i].as_ref().map(|insert| insert.id))
    };
    let (want, mut now) = (ids(want), ids(have));
    let have = now;
    let kept = |id: &Option<InsertId>| id.is_some() && want.contains(id) && have.contains(id);
    let placed = |now: &Ids| (0..INSERT_SLOTS).all(|i| !kept(&want[i]) || now[i] == want[i]);
    if placed(&now) {
        return Vec::new();
    }
    for from in 0..INSERT_SLOTS {
        for to in 0..INSERT_SLOTS {
            let mut tried = now;
            move_slot(&mut tried, from, to);
            if placed(&tried) {
                return vec![(from, to)];
            }
        }
    }
    let mut moves = Vec::new();
    for (to, wanted) in want.iter().enumerate() {
        // The insert that belongs here, or else something that belongs nowhere, so that no
        // insert that is kept sits in a slot where another thing is put.
        let from = if kept(wanted) {
            (to..INSERT_SLOTS).find(|&i| now[i] == *wanted)
        } else {
            (to..INSERT_SLOTS).find(|&i| !kept(&now[i]))
        };
        if let Some(from) = from.filter(|&from| from != to) {
            move_slot(&mut now, from, to);
            moves.push((from, to));
        }
    }
    moves
}

/// Moves what `from` holds to the slot `to` (past the last slot is the last slot); the slots
/// between move by one, empty ones too. `NoSuchInsert` for an empty slot, `Unchanged` when it
/// is there already.
pub fn move_insert(doc: &Doc, strip: StripId, from: usize, to: usize) -> Result<Edit, EditError> {
    let to = to.min(INSERT_SLOTS - 1);
    let new = with_channel(doc, strip, |c| {
        if c.inserts.get(from).is_none_or(Option::is_none) {
            return Err(EditError::NoSuchInsert);
        }
        if from == to {
            return Err(EditError::Unchanged);
        }
        move_slot(&mut c.inserts, from, to);
        Ok(())
    })?;
    Ok(Edit {
        doc: new,
        step: StepKind::MoveInsert { strip, from, to },
    })
}

/// `with`: what goes in, given its id; a new one, so that automation of what was there does
/// not move what replaces it.
fn replace(
    doc: &Doc,
    strip: StripId,
    slot: usize,
    with: impl FnOnce(InsertId) -> Insert,
) -> Result<Edit, EditError> {
    let (id, next_id) = new_insert_id(doc)?;
    let with = with(id);
    let mut new = with_channel(doc, strip, |c| {
        let place =
            (c.inserts.get_mut(slot).and_then(Option::as_mut)).ok_or(EditError::NoSuchInsert)?;
        let same_plugin = match (place.plugin_ref(), with.plugin_ref()) {
            (Some(a), Some(b)) => a.key == b.key,
            _ => false,
        };
        if same_plugin || place.kind().is_some() && place.kind() == with.kind() {
            return Err(EditError::Unchanged);
        }
        *place = with;
        Ok(())
    })?;
    new.next_id = next_id;
    Ok(Edit {
        doc: new,
        step: StepKind::ReplaceEffect { strip, slot },
    })
}

/// Puts `kind`, as it starts on that strip ([`Insert::new_on`]), in place of what `slot`
/// holds, and heard. `NoSuchInsert` for an empty slot, `Unchanged` when it holds that kind
/// already.
pub fn replace_effect(
    doc: &Doc,
    strip: StripId,
    slot: usize,
    kind: EffectKind,
) -> Result<Edit, EditError> {
    replace(doc, strip, slot, |id| Insert::new_on(id, kind, strip))
}

/// Puts a plugin, as it is given, in place of what `slot` holds, and heard. `NoSuchInsert`
/// for an empty slot, `Unchanged` when it holds the plugin of that key already.
pub fn replace_plugin_effect(
    doc: &Doc,
    strip: StripId,
    slot: usize,
    plugin: Arc<PluginRef>,
) -> Result<Edit, EditError> {
    replace(doc, strip, slot, |id| Insert::plugin(id, plugin))
}

/// What 「曲から外す」 names: every preset of an SF2 file, a plugin by its exact key, or an
/// SFZ file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Missing<'a> {
    Sf2(&'a str),
    Plugin(&'a str),
    Sfz(&'a str),
}

/// Takes `missing` out of the song: every track that sounds with it gets the sine wave (its
/// name and its notes stay), and every insert slot that holds it is emptied. `Unchanged`
/// when the song does not use it.
pub fn remove_missing(doc: &Doc, missing: Missing) -> Result<Edit, EditError> {
    let uses = |instrument: &InstrumentRef| match (instrument, missing) {
        (InstrumentRef::Sf2(s), Missing::Sf2(file)) => &*s.file == file,
        (InstrumentRef::Plugin(p), Missing::Plugin(key)) => &*p.key == key,
        (InstrumentRef::Sfz(s), Missing::Sfz(file)) => &*s.file == file,
        _ => false,
    };
    let held = |insert: &Option<Insert>| {
        let plugin = insert.as_ref().and_then(Insert::plugin_ref);
        matches!((plugin, missing), (Some(p), Missing::Plugin(key)) if &*p.key == key)
    };
    let (mut tracks, mut inserts) = (0, 0);
    let mut empty = |channel: &mut Channel| {
        for slot in channel.inserts.iter_mut().filter(|slot| held(slot)) {
            *slot = None;
            inserts += 1;
        }
    };
    let mut new = doc.clone();
    for slot in &mut new.tracks {
        if !uses(&slot.instrument) && !slot.channel.inserts.iter().any(held) {
            continue;
        }
        let mut track = Track::clone(slot);
        if uses(&track.instrument) {
            track = with_instrument(&track, InstrumentRef::SINE);
            tracks += 1;
        }
        empty(&mut track.channel);
        drop_orphan_lanes(&mut track);
        *slot = Arc::new(track);
    }
    for slot in &mut new.returns {
        if slot.channel.inserts.iter().any(held) {
            let mut ret = Return::clone(slot);
            empty(&mut ret.channel);
            *slot = Arc::new(ret);
        }
    }
    if new.master.inserts.iter().any(held) {
        let mut master = Channel::clone(&new.master);
        empty(&mut master);
        new.master = Arc::new(master);
    }
    for slot in &mut new.folders {
        if slot.channel.inserts.iter().any(held) {
            let mut folder = Folder::clone(slot);
            empty(&mut folder.channel);
            *slot = Arc::new(folder);
        }
    }
    if tracks + inserts == 0 {
        return Err(EditError::Unchanged);
    }
    Ok(Edit {
        doc: new,
        step: StepKind::RemoveMissing { tracks, inserts },
    })
}

impl Doc {
    /// The plugin at `place`; `None` when something else is there, or nothing.
    pub fn plugin(&self, place: PluginPlace) -> Option<&Arc<PluginRef>> {
        match place {
            PluginPlace::Instrument(track) => match &self.track(track)?.instrument {
                InstrumentRef::Plugin(plugin) => Some(plugin),
                _ => None,
            },
            PluginPlace::Insert(strip, slot) => self.insert(strip, slot)?.plugin_ref(),
        }
    }
}

/// The plugin at `place` has another state: what it said of itself after the change. `key` is
/// the plugin the caller means: `NoSuchPlugin` when the place holds another one by now, or
/// none. The same state again is `Unchanged`.
pub fn set_plugin_state(
    doc: &Doc,
    place: PluginPlace,
    key: &str,
    state: Arc<[u8]>,
    change: PluginChange,
) -> Result<Edit, EditError> {
    let old = (doc.plugin(place))
        .filter(|p| &*p.key == key)
        .ok_or(EditError::NoSuchPlugin)?;
    if old.state == state {
        return Err(EditError::Unchanged);
    }
    let plugin = Arc::new(old.with_state(state));
    let new = match place {
        PluginPlace::Instrument(track) => {
            let ti = track_index(doc, track)?;
            let mut new = doc.clone();
            new.tracks[ti] = Arc::new(Track {
                instrument: InstrumentRef::Plugin(plugin),
                ..Track::clone(&doc.tracks[ti])
            });
            new
        }
        PluginPlace::Insert(strip, slot) => with_channel(doc, strip, |c| {
            let insert = (c.inserts.get_mut(slot).and_then(Option::as_mut))
                .ok_or(EditError::NoSuchPlugin)?;
            insert.effect = InsertEffect::Plugin(plugin);
            Ok(())
        })?,
    };
    Ok(Edit {
        doc: new,
        step: match change {
            PluginChange::Window => StepKind::PluginWindow { place },
            PluginChange::Param(param) => StepKind::SetPluginParam { place, param },
        },
    })
}

/// The song with `state` as the state of the plugin at `place`: what a save writes. The
/// song itself keeps the state it knows.
pub fn with_plugin_state(song: &mut Song, place: PluginPlace, state: Vec<u8>) {
    let Some(key) = song.doc.plugin(place).map(|p| p.key.clone()) else {
        return;
    };
    if state.is_empty() {
        return;
    }
    if let Ok(edit) = set_plugin_state(&song.doc, place, &key, state.into(), PluginChange::Window) {
        song.doc = edit.doc;
    }
}

/// 「全部のトラックを下げる」: every track `db` (> 0) lower, as one step. A
/// track whose volume a lane moves (not resting) gets every point of the lane lowered and
/// keeps its fader; the others get their fader lowered ([`Gain::lowered`]). The returns and
/// the master stay. `Unchanged` when no track changes.
pub fn lower_all_tracks(doc: &Doc, db: f64) -> Result<Edit, EditError> {
    if !(db.is_finite() && db > 0.0) {
        return Err(EditError::Unchanged);
    }
    let mut new = doc.clone();
    let mut count = 0;
    for (ti, track) in doc.tracks.iter().enumerate() {
        let lane_moves = (track.lane(AutoTarget::Volume)).is_some_and(|lane| lane.moves());
        if lane_moves {
            match lower_volume_points(&new, ti, db) {
                Ok(lowered) => new = lowered,
                Err(EditError::Unchanged) => continue,
                Err(e) => return Err(e),
            }
        } else {
            let gain = track.channel.gain.lowered(db);
            if gain == track.channel.gain {
                continue;
            }
            Arc::make_mut(&mut new.tracks[ti]).channel.gain = gain;
        }
        count += 1;
    }
    if count == 0 {
        return Err(EditError::Unchanged);
    }
    Ok(Edit {
        doc: new,
        step: StepKind::LowerAll { count },
    })
}

/// Mutes the return, or lets it sound again. `NoSuchReturn` when the song does not have it.
pub fn toggle_return_mute(doc: &Doc, bus: Bus) -> Result<Edit, EditError> {
    let old = doc.returns.get(bus).ok_or(EditError::NoSuchReturn)?;
    let muted = !old.muted;
    let mut new = doc.clone();
    new.returns.put(
        bus,
        Arc::new(Return {
            muted,
            ..Return::clone(old)
        }),
    );
    Ok(Edit {
        doc: new,
        step: StepKind::MuteReturn { bus, muted },
    })
}

pub mod eq;
mod keys;
mod routing;
pub(crate) use keys::forget_key;
pub use keys::{can_listen, depends_on, drop_bad_keys, set_key};
pub(crate) use routing::forget_outputs;
pub use routing::{
    add_return, folder_can_go_to, folder_output, mend_routing, remove_return, set_folder_output,
    set_send_pre, set_track_output, track_output,
};

#[cfg(test)]
mod tests;
