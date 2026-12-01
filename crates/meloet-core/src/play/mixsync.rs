//! Tells the engine what the mixer is to sound like: the song's values, what is heard in their
//! place while a listen-only state is on (round 14 M11, `listen.rs`), and the previews of the
//! controls being dragged on top. Only what differs from what the engine was told last is
//! sent, strip by strip (docs/architecture.md 19-11).

use std::sync::Arc;

use meloet_engine::FOLDER_BUSES;
use meloet_model::mixer::{insert_moves, move_slot, moved_slot, new_track_sends};
use meloet_model::{
    Arp, Bus, Channel, FolderId, Gain, INSERT_SLOTS, Insert, Inserts, MAX_RETURNS, NO_SENDS, OutTo,
    Pan, PluginPlace, PluginRef, Return, Sends, SendsPre, SoundKnobs, StripId, Track,
};

use super::listen::Listen;
use super::mixer::Preview;
use super::plugs::{Spot, Want};
use super::seats::AUDITION_SEAT;
use super::shelf::Mode;
use super::{EngineOp, Play, StripSeat};
use crate::state::Effect;

/// What the engine was told about one strip. A new one is the engine's strip before it is
/// told anything.
#[derive(Debug, Clone, PartialEq)]
struct Told {
    gain: Gain,
    pan: Pan,
    sends: Sends,
    /// The sends it was told to take before the fader.
    pre: SendsPre,
    inserts: Inserts,
    /// The slots it was told to pass by. A mark of the slot, apart from what it holds.
    bypassed: [bool; INSERT_SLOTS],
    /// The knobs of a track's sound.
    knobs: SoundKnobs,
    /// The seat each slot was told to hear (round 13 P2). A mark of the slot, as `bypassed`.
    keys: [Option<usize>; INSERT_SLOTS],
}

impl Told {
    fn new() -> Told {
        Told {
            gain: Gain::UNITY,
            pan: Pan::CENTER,
            sends: NO_SENDS,
            pre: SendsPre::default(),
            inserts: Inserts::default(),
            bypassed: [false; INSERT_SLOTS],
            knobs: SoundKnobs::default(),
            keys: [None; INSERT_SLOTS],
        }
    }
}

/// The knobs of `track` as they are to sound: the song's, with a knob being dragged on top.
fn knobs_of(track: &Track, previews: &[Preview]) -> SoundKnobs {
    previews.iter().fold(track.knobs, |knobs, p| match *p {
        Preview::Knob {
            track: t,
            knob,
            value,
        } if t == track.id => knobs.with(knob, value).unwrap_or(knobs),
        _ => knobs,
    })
}

/// The slot the engine was told is heard in and out in turn (round 14 M11).
#[derive(Debug, Clone, Copy, PartialEq)]
struct ToldListen {
    at: (StripSeat, usize),
    out: bool,
    heard: Gain,
    passed: Gain,
    serial: u32,
}

#[derive(Debug)]
pub(super) struct MixTold {
    /// By seat; the audition seat is the last.
    tracks: Vec<Told>,
    /// By the letter. A return the song does not have is a new strip.
    returns: [Told; MAX_RETURNS],
    master: Told,
    /// 「アルペジオ」 as the engine was told it, by seat (`EngineOp::Arp`); a seat it was
    /// told nothing of has it off.
    arps: Vec<Arp>,
    /// The folder on each bus of the engine (round 13 P1). A folder keeps its bus while it
    /// is in the song; a new one takes the first free bus.
    folders: [Option<FolderId>; FOLDER_BUSES],
    folder_strips: Vec<Told>,
    /// The bus each track seat was told to go to (`EngineOp::TrackFolder`).
    routes: Vec<Option<usize>>,
    // round 14 M11
    listen: Option<ToldListen>,
    /// The bus each bus was told to go to (`EngineOp::FolderOut`, round 14 M1).
    outs: [Option<usize>; FOLDER_BUSES],
    // round 14 M5
    /// The slot whose sound goes to the watch ring (`EngineOp::WatchSlot`), and the number of
    /// the last one told.
    watch: Option<(StripSeat, usize)>,
    watch_serial: u32,
    // round 14 M10
    /// The gain after the master's inserts (`EngineOp::ListenTrim`).
    trim: Gain,
}

impl MixTold {
    pub fn new() -> MixTold {
        MixTold {
            tracks: vec![Told::new(); AUDITION_SEAT + 1],
            returns: std::array::from_fn(|_| Told::new()),
            master: Told::new(),
            arps: vec![Arp::default(); AUDITION_SEAT + 1],
            folders: [None; FOLDER_BUSES],
            folder_strips: vec![Told::new(); FOLDER_BUSES],
            routes: vec![None; AUDITION_SEAT + 1],
            listen: None,
            outs: [None; FOLDER_BUSES],
            watch: None,
            watch_serial: 0,
            trim: Gain::UNITY,
        }
    }

    /// Whether the bus `seat` would get its own sound back if it went to `to`, as the
    /// engine was told the buses go.
    fn would_ring(&self, seat: usize, to: Option<usize>) -> bool {
        let mut at = to;
        for _ in 0..=FOLDER_BUSES {
            match at {
                None => return false,
                Some(a) if a == seat => return true,
                Some(a) => at = self.outs[a],
            }
        }
        true
    }

    /// Tells the engine where each bus goes now (`want`, by bus). One bus at a time, never
    /// one whose new way would close a ring with the ways the others still have: the engine
    /// does not take such a way. When each of those left waits for another, one of them goes
    /// by the master in between.
    fn sync_outs(&mut self, want: [Option<usize>; FOLDER_BUSES], effects: &mut Vec<Effect>) {
        let mut tell = |told: &mut MixTold, seat: usize, to: Option<usize>| {
            told.outs[seat] = to;
            effects.push(Effect::Engine(EngineOp::FolderOut { folder: seat, to }));
        };
        // Each round tells a bus its way, or takes one of the ways that are in the way out.
        for _ in 0..=2 * FOLDER_BUSES {
            let mut moved = false;
            for seat in 0..FOLDER_BUSES {
                if self.outs[seat] != want[seat] && !self.would_ring(seat, want[seat]) {
                    tell(self, seat, want[seat]);
                    moved = true;
                }
            }
            if moved {
                continue;
            }
            let stuck = (0..FOLDER_BUSES)
                .find(|&seat| self.outs[seat] != want[seat] && self.outs[seat].is_some());
            match stuck {
                Some(seat) => tell(self, seat, None),
                None => return,
            }
        }
    }

    /// The bus of the folder `id`.
    pub fn folder_seat(&self, id: FolderId) -> Option<usize> {
        self.folders.iter().position(|f| *f == Some(id))
    }

    pub fn folder_on(&self, seat: usize) -> Option<FolderId> {
        *self.folders.get(seat)?
    }

    /// The engine emptied the seat (`EngineOp::ClearSeat`): its strip is a new one.
    pub fn seat_cleared(&mut self, seat: usize) {
        if let Some(told) = self.tracks.get_mut(seat) {
            *told = Told::new();
        }
        if let Some(arp) = self.arps.get_mut(seat) {
            *arp = Arp::default();
        }
        if let Some(route) = self.routes.get_mut(seat) {
            *route = None;
        }
        self.listen.take_if(|l| l.at.0 == StripSeat::Track(seat));
        self.watch.take_if(|w| w.0 == StripSeat::Track(seat));
    }

    fn strip(&self, strip: StripSeat) -> Option<&Told> {
        match strip {
            StripSeat::Track(seat) => self.tracks.get(seat),
            StripSeat::Return(bus) => Some(&self.returns[bus.index()]),
            StripSeat::Master => Some(&self.master),
            StripSeat::Folder(seat) => self.folder_strips.get(seat),
        }
    }

    fn strip_mut(&mut self, strip: StripSeat) -> Option<&mut Told> {
        match strip {
            StripSeat::Track(seat) => self.tracks.get_mut(seat),
            StripSeat::Return(bus) => Some(&mut self.returns[bus.index()]),
            StripSeat::Master => Some(&mut self.master),
            StripSeat::Folder(seat) => self.folder_strips.get_mut(seat),
        }
    }
}

/// One strip as it is to sound.
struct Wanted<'a> {
    seat: StripSeat,
    /// What the previews name it by; `None` for the audition seat.
    id: Option<StripId>,
    channel: &'a Channel,
    sends: Sends,
    pre: SendsPre,
    /// A muted return: its fader counts as −∞.
    muted: bool,
    /// The seat each slot hears in place of its own sound.
    keys: [Option<usize>; INSERT_SLOTS],
}

/// An insert slot and the plugin the song has in it now; `None` when it held one before and
/// holds none now.
type PlugAsk = (StripSeat, usize, Option<Arc<PluginRef>>);

fn sync_strip(
    told: &mut Told,
    want: Wanted,
    (listen, previews): (&Listen, &[Preview]),
    plugs: &mut Vec<PlugAsk>,
    effects: &mut Vec<Effect>,
) {
    let mine = |strip: &StripId| Some(*strip) == want.id;
    let mut gain = want.channel.gain;
    let mut pan = want.channel.pan;
    let mut sends = want.sends;
    if let Some(id) = want.id {
        gain = listen.gain(id).unwrap_or(gain);
        pan = listen.pan(id).unwrap_or(pan);
        if let StripId::Track(track) = id {
            for bus in Bus::ALL {
                if let Some(g) = listen.send(track, bus) {
                    sends[bus.index()] = g;
                }
            }
        }
    }
    for p in previews {
        match p {
            Preview::Gain(strip, g) if mine(strip) => gain = *g,
            Preview::Pan(strip, p) if mine(strip) => pan = *p,
            Preview::Send(track, bus, g) if mine(&StripId::Track(*track)) => {
                sends[bus.index()] = *g;
            }
            _ => {}
        }
    }
    if want.muted {
        gain = Gain::SILENT;
    }
    let strip = want.seat;
    if (gain, pan) != (told.gain, told.pan) {
        (told.gain, told.pan) = (gain, pan);
        effects.push(Effect::Engine(EngineOp::Strip { strip, gain, pan }));
    }
    let mut pre = want.pre;
    if let Some(StripId::Track(track)) = want.id {
        for bus in Bus::ALL {
            pre[bus.index()] = listen.send_pre(track, bus).unwrap_or(pre[bus.index()]);
        }
    }
    if let (StripSeat::Track(seat), true) = (strip, (sends, pre) != (told.sends, told.pre)) {
        (told.sends, told.pre) = (sends, pre);
        effects.push(Effect::Engine(EngineOp::Sends { seat, sends, pre }));
    }
    if let StripSeat::Track(seat) = strip {
        for (slot, (told, source)) in told.keys.iter_mut().zip(want.keys).enumerate() {
            if *told != source {
                *told = source;
                effects.push(Effect::Engine(EngineOp::Key { seat, slot, source }));
            }
        }
    }
    let told_bypassed = &mut told.bypassed;
    for (slot, (told, insert)) in (told.inserts.iter_mut())
        .zip(&want.channel.inserts)
        .enumerate()
    {
        let insert = insert.as_ref();
        let heard = |i: &Insert| want.id.and_then(|id| listen.bypassed(id, i.id));
        let bypassed = insert.is_some_and(|i| heard(i).unwrap_or(i.bypassed));
        if told_bypassed[slot] != bypassed {
            told_bypassed[slot] = bypassed;
            effects.push(Effect::Engine(EngineOp::Bypass {
                strip,
                slot,
                bypassed,
            }));
        }
        if let Some(plugin) = insert.and_then(Insert::plugin_ref) {
            // A plugin is not made here: the book loads it and puts it into the slot, which
            // is empty until then. An effect of meloet that was there goes now.
            if told.as_ref().is_some_and(|t| t.kind().is_some()) {
                effects.push(Effect::Engine(EngineOp::Insert {
                    strip,
                    slot,
                    insert: None,
                }));
            }
            if told.as_ref() != insert {
                told.clone_from(&insert.cloned());
            }
            plugs.push((strip, slot, Some(plugin.clone())));
            continue;
        }
        if told.as_ref().is_some_and(|t| t.kind().is_none()) {
            plugs.push((strip, slot, None));
        }
        let previewed = |param: u32, value: f32| {
            let value = (want.id.zip(insert))
                .and_then(|(id, i)| listen.param(id, i.id, param))
                .unwrap_or(value);
            let hit = previews.iter().find_map(|p| match p {
                Preview::Param {
                    strip: s,
                    slot: at,
                    kind,
                    param: n,
                    value,
                } if mine(s)
                    && *at == slot
                    && Some(*kind) == insert.and_then(Insert::kind)
                    && *n == param =>
                {
                    Some(*value)
                }
                _ => None,
            });
            hit.unwrap_or(value)
        };
        match (told.as_mut(), insert) {
            (Some(told), Some(insert)) if told.kind().is_some() && told.kind() == insert.kind() => {
                // The effect of the slot is this insert's from now on, as it is when the
                // song is another one: a later move finds it by the id.
                told.id = insert.id;
                for (param, value) in insert.values().iter().enumerate() {
                    let param = param as u32;
                    let value = previewed(param, *value);
                    if told.value(param) != Some(value) {
                        told.set(param, value);
                        effects.push(Effect::Engine(EngineOp::Param {
                            strip,
                            slot,
                            param,
                            value,
                        }));
                    }
                }
            }
            (None, None) => {}
            // Another effect, one more or one less: only then is an effect made or put away.
            _ => {
                let mut insert = insert.cloned();
                if let Some(insert) = insert.as_mut() {
                    for param in 0..insert.values().len() as u32 {
                        let value = previewed(param, insert.values()[param as usize]);
                        insert.set(param, value);
                    }
                }
                told.clone_from(&insert);
                effects.push(Effect::Engine(EngineOp::Insert {
                    strip,
                    slot,
                    insert,
                }));
            }
        }
    }
}

impl Play {
    /// Tells the engine what changed in the mixer since it was last told. After every input
    /// and every change of the song; when nothing changed it sends nothing.
    pub fn sync_mix(&mut self, effects: &mut Vec<Effect>) {
        let listen = &self.heard_listen();
        let doc = &self.song.doc;
        let unloaded: Vec<usize> = (self.seats.taken())
            .map(|(seat, ..)| seat)
            .filter(|seat| self.seat_unloaded(*seat))
            .collect();
        let previews = self.mixer.previews();
        let told = &mut self.mix_told;
        let asks = &mut Vec::new();
        // A folder that is gone: the engine makes its bus new once its tracks have faded out
        // of it, as it was until then; its plugins are let go of now. A new one takes the first
        // free bus, one not just let go of when there is such.
        let mut freed = Vec::new();
        for seat in 0..FOLDER_BUSES {
            if told.folders[seat].is_some_and(|id| doc.folder(id).is_none()) {
                let strip = StripSeat::Folder(seat);
                for (slot, insert) in told.folder_strips[seat].inserts.iter().enumerate() {
                    if insert.as_ref().is_some_and(|i| i.kind().is_none()) {
                        asks.push((strip, slot, None));
                    }
                }
                told.folders[seat] = None;
                told.folder_strips[seat] = Told::new();
                told.listen.take_if(|l| l.at.0 == StripSeat::Folder(seat));
                told.watch.take_if(|w| w.0 == StripSeat::Folder(seat));
                // The engine's new bus goes to the master.
                told.outs[seat] = None;
                freed.push(seat);
                effects.push(Effect::Engine(EngineOp::ClearFolder { folder: seat }));
            }
        }
        for f in &doc.folders {
            if told.folder_seat(f.id).is_some() {
                continue;
            }
            let free = |seat: &usize| told.folders[*seat].is_none();
            let seat = (0..FOLDER_BUSES)
                .filter(free)
                .find(|seat| !freed.contains(seat))
                .or_else(|| (0..FOLDER_BUSES).find(free));
            if let Some(seat) = seat {
                told.folders[seat] = Some(f.id);
            }
        }
        for f in &doc.folders {
            let Some(seat) = told.folder_seat(f.id) else {
                continue;
            };
            let want = Wanted {
                seat: StripSeat::Folder(seat),
                id: Some(StripId::Folder(f.id)),
                channel: &f.channel,
                sends: NO_SENDS,
                pre: SendsPre::default(),
                muted: f.muted,
                keys: [None; INSERT_SLOTS],
            };
            let wanted = (listen, previews);
            sync_strip(&mut told.folder_strips[seat], want, wanted, asks, effects);
        }
        // Where the buses go, before the tracks are sent into them.
        let mut outs = [None; FOLDER_BUSES];
        for f in &doc.folders {
            if let (Some(seat), Some(OutTo::Folder(to))) = (
                told.folder_seat(f.id),
                meloet_model::mixer::folder_output(doc, f.id),
            ) {
                outs[seat] = told.folder_seat(to);
            }
        }
        told.sync_outs(outs, effects);
        for t in &doc.tracks {
            let Some(seat) = self.seats.of(t.id) else {
                continue;
            };
            let keys = (t.channel.inserts.each_ref()).map(|i| {
                i.as_ref()
                    .and_then(|i| i.key)
                    .and_then(|k| self.seats.of(k))
            });
            // A frozen track that sounds baked holds no plugin (M7): its slots count as empty
            // of them, so they are let go of, and wanted again when it thaws.
            let bare;
            let mut channel = &t.channel;
            if unloaded.contains(&seat) {
                let mut inserts = t.channel.inserts.clone();
                for slot in &mut inserts {
                    slot.take_if(|i| i.plugin_ref().is_some());
                }
                bare = Channel {
                    inserts,
                    ..t.channel.clone()
                };
                channel = &bare;
            }
            let want = Wanted {
                seat: StripSeat::Track(seat),
                id: Some(StripId::Track(t.id)),
                channel,
                sends: t.sends,
                pre: t.sends_pre,
                muted: false,
                keys,
            };
            sync_strip(
                &mut told.tracks[seat],
                want,
                (listen, previews),
                asks,
                effects,
            );
            let knobs = knobs_of(t, previews);
            if told.tracks[seat].knobs != knobs {
                told.tracks[seat].knobs = knobs;
                effects.push(Effect::Engine(EngineOp::Knobs { seat, knobs }));
            }
            if told.arps[seat] != t.arp {
                told.arps[seat] = t.arp;
                effects.push(Effect::Engine(EngineOp::Arp { seat, arp: t.arp }));
            }
            let route = match meloet_model::mixer::track_output(doc, t.id) {
                Some(OutTo::Folder(folder)) => told.folder_seat(folder),
                _ => None,
            };
            if told.routes[seat] != route {
                told.routes[seat] = route;
                effects.push(Effect::Engine(EngineOp::TrackFolder {
                    seat,
                    folder: route,
                }));
            }
        }
        // An instrument tried for a new track sounds as the track will: with the sends a
        // track of its group starts with.
        let plain = Channel::default();
        let audition = Wanted {
            seat: StripSeat::Track(AUDITION_SEAT),
            id: None,
            channel: &plain,
            sends: match (self.shelf.mode, &self.shelf.trial) {
                (Mode::NewTrack, Some(instrument)) => new_track_sends(instrument),
                _ => NO_SENDS,
            },
            pre: SendsPre::default(),
            muted: false,
            keys: [None; INSERT_SLOTS],
        };
        sync_strip(
            &mut told.tracks[AUDITION_SEAT],
            audition,
            (listen, previews),
            asks,
            effects,
        );
        // A return the song does not have is a new strip: what it held goes.
        let none = Return {
            channel: Channel::default(),
            muted: false,
        };
        for bus in Bus::ALL {
            let r = doc.returns.get(bus).map_or(&none, |r| &**r);
            let want = Wanted {
                seat: StripSeat::Return(bus),
                id: Some(StripId::Return(bus)),
                channel: &r.channel,
                sends: NO_SENDS,
                pre: SendsPre::default(),
                muted: r.muted,
                keys: [None; INSERT_SLOTS],
            };
            sync_strip(
                &mut told.returns[bus.index()],
                want,
                (listen, previews),
                asks,
                effects,
            );
        }
        let master = Wanted {
            seat: StripSeat::Master,
            id: Some(StripId::Master),
            channel: &doc.master,
            sends: NO_SENDS,
            pre: SendsPre::default(),
            muted: false,
            keys: [None; INSERT_SLOTS],
        };
        sync_strip(&mut told.master, master, (listen, previews), asks, effects);
        for (strip, slot, plugin) in std::mem::take(asks) {
            let spot = Spot::Insert(strip, slot);
            let Some(plugin) = plugin else {
                self.drop_plug(spot, effects);
                continue;
            };
            let held = self.plug_ticket(spot).is_some();
            // Another plugin was in the slot, and the engine still has it.
            if self.want_plug(spot, &plugin, None, effects) != Want::Kept && held {
                effects.push(Effect::Engine(EngineOp::Insert {
                    strip,
                    slot,
                    insert: None,
                }));
            }
        }
        self.sync_listen_slot(listen, effects);
        self.sync_watch_slot(effects);
        let trim = listen.trim.unwrap_or(Gain::UNITY);
        if trim != self.mix_told.trim {
            self.mix_told.trim = trim;
            effects.push(Effect::Engine(EngineOp::ListenTrim { gain: trim }));
        }
    }

    /// The slot whose sound goes to the watch ring, where its insert is now (round 14 M5).
    fn sync_watch_slot(&mut self, effects: &mut Vec<Effect>) {
        let wanted =
            (self.eq_watched()).and_then(|(strip, slot)| Some((self.strip_seat(strip)?, slot)));
        if wanted == self.mix_told.watch {
            return;
        }
        self.mix_told.watch = wanted;
        let serial = match wanted {
            Some(_) => {
                let told = &mut self.mix_told.watch_serial;
                *told = told.wrapping_add(1).max(1);
                *told
            }
            None => 0,
        };
        effects.push(Effect::Engine(EngineOp::WatchSlot { at: wanted, serial }));
    }

    /// The slot heard in and out in turn, where its insert is now (round 14 M11).
    fn sync_listen_slot(&mut self, listen: &Listen, effects: &mut Vec<Effect>) {
        let wanted = listen.slot.and_then(|l| {
            let seat = self.strip_seat(l.strip)?;
            let inserts = &self.song.doc.channel(l.strip)?.inserts;
            let slot =
                (inserts.iter()).position(|i| i.as_ref().is_some_and(|i| i.id == l.insert))?;
            Some(ToldListen {
                at: (seat, slot),
                out: l.out,
                heard: l.heard,
                passed: l.passed,
                serial: l.serial,
            })
        });
        if wanted == self.mix_told.listen {
            return;
        }
        self.mix_told.listen = wanted;
        effects.push(Effect::Engine(match wanted {
            Some(l) => EngineOp::ListenSlot {
                at: Some(l.at),
                out: l.out,
                heard: l.heard,
                passed: l.passed,
                serial: l.serial,
            },
            None => EngineOp::ListenSlot {
                at: None,
                out: false,
                heard: Gain::UNITY,
                passed: Gain::UNITY,
                serial: 0,
            },
        }));
    }

    /// The song is another `Doc` of its history (a step, one taken back, a jump over many):
    /// an insert the engine was told of that is in another slot of its strip now, told by
    /// its `InsertId`, is moved there as it sounds, and whatever names a slot of the strip
    /// follows. [`Play::sync_mix`] then finds it where it is, and makes nothing anew for it.
    pub(super) fn inserts_follow(&mut self, effects: &mut Vec<Effect>) {
        let doc = &self.song.doc;
        let tracks = doc
            .tracks
            .iter()
            .map(|t| (StripId::Track(t.id), &t.channel));
        let returns = (doc.returns.lettered()).map(|(bus, r)| (StripId::Return(bus), &r.channel));
        let master: &Channel = &doc.master;
        let folders = (doc.folders.iter()).map(|f| (StripId::Folder(f.id), &f.channel));
        let mut moved = Vec::new();
        for (strip, channel) in tracks
            .chain(folders)
            .chain(returns)
            .chain([(StripId::Master, master)])
        {
            let seat = self.strip_seat(strip);
            let Some((seat, told)) = seat.and_then(|s| Some((s, self.mix_told.strip(s)?))) else {
                continue;
            };
            for (from, to) in insert_moves(&told.inserts, &channel.inserts) {
                moved.push((strip, seat, from, to));
            }
        }
        for (strip, seat, from, to) in moved {
            let follow = |place: PluginPlace| match place {
                PluginPlace::Insert(s, slot) if s == strip => {
                    PluginPlace::Insert(s, moved_slot(slot, from, to))
                }
                other => other,
            };
            self.selection_follows(follow);
            self.shelf_follows(strip, from, to);
            if let Some(told) = self.mix_told.strip_mut(seat) {
                move_slot(&mut told.inserts, from, to);
                move_slot(&mut told.bypassed, from, to);
                move_slot(&mut told.keys, from, to);
            }
            if let Some(listen) = self.mix_told.listen.as_mut()
                && listen.at.0 == seat
            {
                listen.at.1 = moved_slot(listen.at.1, from, to);
            }
            if let Some(watch) = self.mix_told.watch.as_mut()
                && watch.0 == seat
            {
                watch.1 = moved_slot(watch.1, from, to);
            }
            self.plugs_follow(seat, from, to);
            effects.push(Effect::Engine(EngineOp::MoveInsert {
                strip: seat,
                from,
                to,
            }));
        }
    }

    /// The seat's track is gone: the engine empties the seat, strip and all.
    pub(super) fn clear_seat(&mut self, seat: usize, effects: &mut Vec<Effect>) {
        self.mix_told.seat_cleared(seat);
        self.freeze_seat_cleared(seat);
        // The engine forgets the seat's voice too.
        self.voices_sent.retain(|(s, _)| *s != seat);
        self.seat_plugs_gone(seat, effects);
        effects.push(Effect::Engine(EngineOp::ClearSeat { seat }));
    }
}

#[cfg(test)]
mod tests;
