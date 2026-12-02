//! What a strip of the mixer does to sound on the audio thread: the effects in its insert
//! slots, its fader and pan, and (for a track) its sends. docs/architecture.md 19-11.

use std::f32::consts::FRAC_PI_2;

use rtrb::Producer;

use crate::automation::{AutoClock, AutoSet, EFFECT_STEP};
use crate::effect::{Effect, EffectContext};
use crate::listen::ListenAid;

/// The insert slots of a strip. Sound goes through them from the first to the last.
pub const INSERT_SLOTS: usize = 4;

/// How long a fader, a pan or a send takes to reach a new value, in a straight line.
pub const RAMP_S: f32 = 0.020;

/// The returns, and the sends of a track (round 14 M1).
pub const RETURNS: usize = 8;

/// Sends to return A and to return B only, linear.
pub fn sends_ab(a: f32, b: f32) -> [f32; RETURNS] {
    let mut sends = [0.0; RETURNS];
    (sends[0], sends[1]) = (a, b);
    sends
}

/// The buses of folders (round 13 P1): what the tracks of a folder go through on their way
/// to the master.
pub const FOLDER_BUSES: usize = 16;

/// A strip of the mixer, as the engine numbers them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum MixStrip {
    /// A track of the engine; the audition track too.
    Track(usize),
    /// 0 is return A, 1 is return B, up to [`RETURNS`].
    Return(usize),
    Master,
    // round 13 P1
    /// The bus of a folder, 0..[`FOLDER_BUSES`].
    Folder(usize),
}

/// What a pan (−1.0 all left, 0.0 the middle, 1.0 all right) multiplies left and right by.
///
/// A balance: in the middle both sides are untouched, and turning to one side takes the other
/// side down along a quarter of a cosine, to nothing at the end. A side never gets louder, so
/// a pan cannot push a strip over its fader, and a stereo instrument keeps its own left and
/// right (nothing is folded from one side into the other).
pub fn pan_gains(pan: f32) -> [f32; 2] {
    let down = |amount: f32| {
        if amount >= 1.0 {
            0.0
        } else {
            (amount * FRAC_PI_2).cos()
        }
    };
    if !pan.is_finite() {
        [1.0, 1.0]
    } else if pan > 0.0 {
        [down(pan), 1.0]
    } else {
        [1.0, down(-pan)]
    }
}

/// A value that goes to its target in a straight line.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Ramp {
    now: f32,
    target: f32,
    step: f32,
    /// Frames until `now` is `target`.
    left: u32,
}

impl Ramp {
    pub fn at(value: f32) -> Ramp {
        Ramp {
            now: value,
            target: value,
            step: 0.0,
            left: 0,
        }
    }

    /// `frames` 0: at once.
    pub fn set(&mut self, target: f32, frames: u32) {
        self.target = target;
        if frames == 0 || target == self.now {
            self.snap();
        } else {
            self.step = (target - self.now) / frames as f32;
            self.left = frames;
        }
    }

    pub fn snap(&mut self) {
        self.now = self.target;
        self.left = 0;
    }

    pub fn steady(&self) -> bool {
        self.left == 0
    }

    pub fn now(&self) -> f32 {
        self.now
    }

    pub fn target(&self) -> f32 {
        self.target
    }

    /// Neither sounding nor about to.
    pub fn silent(&self) -> bool {
        self.now == 0.0 && self.target == 0.0
    }

    #[inline]
    pub fn next(&mut self) -> f32 {
        if self.left > 0 {
            self.left -= 1;
            self.now = if self.left == 0 {
                self.target
            } else {
                self.now + self.step
            };
        }
        self.now
    }
}

/// Round 14 M11: listen-only gains of what a slot gives, while its effect is heard and while
/// it is passed by. Belong to the slot, as 「とばす」 does.
#[derive(Clone, Copy, Debug)]
struct Trim {
    heard: Ramp,
    passed: Ramp,
}

impl Default for Trim {
    fn default() -> Trim {
        Trim {
            heard: Ramp::at(1.0),
            passed: Ramp::at(1.0),
        }
    }
}

impl Trim {
    /// Both at 1.0 and staying there: nothing is multiplied.
    fn plain(&self) -> bool {
        let one = |r: &Ramp| r.steady() && r.now == 1.0;
        one(&self.heard) && one(&self.passed)
    }

    #[inline]
    fn next(&mut self) -> (f32, f32) {
        (self.heard.next(), self.passed.next())
    }

    fn snap(&mut self) {
        self.heard.snap();
        self.passed.snap();
    }
}

/// What the compared slot is to sound like (round 14 M11).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct SlotListen {
    /// 「切る」: passed by with its effect's delay kept.
    pub out: bool,
    /// Linear.
    pub heard: f32,
    pub passed: f32,
}

/// One insert slot. When its effect changes, what it sounded like before (the effect that
/// was there, or the sound passing through untouched) fades into what it sounds like now.
///
/// A slot that is passed by lets the sound through untouched and keeps its effect running on
/// that sound, unheard: when the effect is heard again, its tail and its envelopes are where
/// they would have been, and nothing starts from silence.
#[derive(Default)]
struct Slot {
    effect: Option<Box<dyn Effect>>,
    /// The effect that was here before, until the fade is over and the retired ring takes it.
    old: Option<Box<dyn Effect>>,
    fade_left: u32,
    /// 「とばす」. Belongs to the slot: an effect put into it later comes in passed by.
    bypassed: bool,
    /// Taken out of the chain while it goes to another place of its strip.
    lifted: bool,
    /// Frames until the slot is all the way passed by, or all the way heard again.
    pass_left: u32,
    /// The track whose sound after its fader the effect hears to know how far to bring the
    /// sound down ([`Effect::process_keyed`]); `None`: the sound it works on. Belongs to the
    /// slot, as `bypassed` does.
    key: Option<usize>,
    // round 14 M11
    /// The one slot of the engine being compared: the sound around it goes through the delay
    /// of [`ListenAid`], and what goes in and comes out goes to the compare ring.
    compared: bool,
    /// Passed by for listening (「切る」 of the comparison). Unlike `bypassed` its effect's delay
    /// still counts, and the sound around it is delayed as much, so nothing moves in time.
    out: bool,
    trim: Trim,
    // round 14 M5
    /// The one slot of the engine whose sound goes to the watch ring.
    watched: bool,
}

impl Slot {
    fn passed_by(&self) -> bool {
        self.bypassed || self.lifted || self.out
    }

    fn holds(&self) -> bool {
        self.effect.is_some() || self.old.is_some()
    }

    /// Neither heard nor on its way to being heard.
    fn unheard(&self) -> bool {
        !self.holds() || self.passed_by() && self.pass_left == 0
    }

    /// `fade` 0: at once. A fade that is under way turns around where it is.
    fn pass(&mut self, bypassed: bool, lifted: bool, fade: u32) {
        self.marks(bypassed, lifted, self.out, fade);
    }

    fn marks(&mut self, bypassed: bool, lifted: bool, out: bool, fade: u32) {
        let was = self.passed_by();
        self.bypassed = bypassed;
        self.lifted = lifted;
        self.out = out;
        if self.passed_by() != was {
            self.pass_left = if self.holds() {
                fade.saturating_sub(self.pass_left)
            } else {
                0
            };
        }
    }

    /// `fade` 0: at once.
    fn set(
        &mut self,
        effect: Option<Box<dyn Effect>>,
        fade: u32,
        retired: &mut Producer<Box<dyn Effect>>,
    ) {
        // Cannot fail: a command is taken only while every effect of a strip fits, and the
        // engine is the only producer.
        if let Some(before) = self.old.take() {
            let _ = retired.push(before);
        }
        self.old = std::mem::replace(&mut self.effect, effect);
        self.fade_left = fade;
        if fade == 0
            && let Some(old) = self.old.take()
        {
            let _ = retired.push(old);
        }
    }

    /// Compared (round 14 M11): the gains go from where they are over `ramp`. Returns whether
    /// the slot was not the compared one before.
    fn listen(&mut self, listen: SlotListen, fade: u32, ramp: u32) -> bool {
        let fresh = !self.compared;
        self.compared = true;
        self.marks(self.bypassed, self.lifted, listen.out, fade);
        let gain = |g: f32| if g.is_finite() { g.max(0.0) } else { 1.0 };
        self.trim.heard.set(gain(listen.heard), ramp);
        self.trim.passed.set(gain(listen.passed), ramp);
        fresh
    }

    /// Not compared any more: heard as its marks say, the gains back to 1.0 over `ramp`.
    fn unlisten(&mut self, fade: u32, ramp: u32) {
        self.compared = false;
        self.marks(self.bypassed, self.lifted, false, fade);
        self.trim.heard.set(1.0, ramp);
        self.trim.passed.set(1.0, ramp);
    }

    /// `quiet`: every sample of `io` is 0.0. Returns whether they still are: the slot was left
    /// out, as running it would have changed nothing. `owes`: set when the effect that was
    /// here before has faded out and waits to be given back ([`Strip::give_back`]).
    fn process(&mut self, io: &mut Io<'_>, owes: &mut bool, quiet: bool) -> bool {
        if quiet && self.rests(&io.keys) {
            return true;
        }
        self.sound(io, owes);
        if self.watched
            && let Some(aid) = io.listen.as_deref_mut()
        {
            aid.watch.write(io.left, io.right);
        }
        false
    }

    /// Fed silence, the slot gives silence and nothing in it moves: no fade, no gain on its way,
    /// no ring to write to, a key that is silent too, and an effect that rests. (An effect
    /// that has faded out and only waits to be given back does not count.)
    fn rests(&self, keys: &Keys<'_>) -> bool {
        self.fade_left == 0
            && self.pass_left == 0
            && !self.compared
            && !self.watched
            && self.trim.plain()
            && self.key.is_none_or(|key| !keys.hears(key))
            && self.effect.as_ref().is_none_or(|effect| effect.resting())
    }

    fn sound(&mut self, io: &mut Io<'_>, owes: &mut bool) {
        let frames = io.left.len();
        let plain = self.trim.plain();
        if !self.holds() {
            self.fade_left = 0;
            self.pass_left = 0;
            if !plain {
                let passed_by = self.passed_by();
                for (l, r) in io.left.iter_mut().zip(io.right.iter_mut()) {
                    let (heard, passed) = self.trim.next();
                    let gain = if passed_by { passed } else { heard };
                    *l *= gain;
                    *r *= gain;
                }
            }
            return;
        }
        let passed_by = self.passed_by();
        let mut aid = if self.compared {
            io.listen.as_deref_mut()
        } else {
            None
        };
        let around = passed_by || self.pass_left > 0 || !plain || aid.is_some();
        if around {
            io.dry_l[..frames].copy_from_slice(io.left);
            io.dry_r[..frames].copy_from_slice(io.right);
        }
        if let Some(aid) = aid.as_deref_mut() {
            // While its delay counts, the sound that goes past it is as late as the effect's.
            let delay = match (&self.effect, self.bypassed) {
                (Some(effect), false) => effect.latency(),
                _ => 0,
            };
            (aid.delay).run(&mut io.dry_l[..frames], &mut io.dry_r[..frames], delay);
        }
        if self.fade_left > 0 {
            let n = io.left.len().min(self.fade_left as usize);
            let (before_l, before_r) = (&mut io.spare_l[..n], &mut io.spare_r[..n]);
            before_l.copy_from_slice(&io.left[..n]);
            before_r.copy_from_slice(&io.right[..n]);
            if let Some(old) = self.old.as_mut() {
                run(
                    old.as_mut(),
                    before_l,
                    before_r,
                    io.keys.of(self.key, n),
                    &io.ctx,
                );
            }
            if let Some(effect) = self.effect.as_mut() {
                run(
                    effect.as_mut(),
                    io.left,
                    io.right,
                    io.keys.of(self.key, frames),
                    &io.ctx,
                );
            }
            for i in 0..n {
                let level = (self.fade_left - i as u32) as f32 / io.fade_frames as f32;
                io.left[i] += (before_l[i] - io.left[i]) * level;
                io.right[i] += (before_r[i] - io.right[i]) * level;
            }
            self.fade_left -= n as u32;
        } else if let Some(effect) = self.effect.as_mut() {
            run(
                effect.as_mut(),
                io.left,
                io.right,
                io.keys.of(self.key, frames),
                &io.ctx,
            );
        }
        if let Some(aid) = aid {
            let (dry_l, dry_r) = (&io.dry_l[..frames], &io.dry_r[..frames]);
            aid.tap.write(dry_l, dry_r, io.left, io.right);
        }
        if around {
            let n = frames.min(self.pass_left as usize);
            for i in 0..n {
                let to_go = (self.pass_left - i as u32) as f32 / io.fade_frames as f32;
                let heard = if passed_by { to_go } else { 1.0 - to_go };
                let (gain, pass) = if plain { (1.0, 1.0) } else { self.trim.next() };
                let (dry_l, dry_r) = (io.dry_l[i] * pass, io.dry_r[i] * pass);
                io.left[i] = dry_l + (io.left[i] * gain - dry_l) * heard;
                io.right[i] = dry_r + (io.right[i] * gain - dry_r) * heard;
            }
            self.pass_left -= n as u32;
            if plain {
                if passed_by {
                    io.left[n..].copy_from_slice(&io.dry_l[n..frames]);
                    io.right[n..].copy_from_slice(&io.dry_r[n..frames]);
                }
            } else {
                for i in n..frames {
                    let (gain, pass) = self.trim.next();
                    if passed_by {
                        io.left[i] = io.dry_l[i] * pass;
                        io.right[i] = io.dry_r[i] * pass;
                    } else {
                        io.left[i] *= gain;
                        io.right[i] *= gain;
                    }
                }
            }
        }
        *owes |= self.fade_left == 0 && self.old.is_some();
    }
}

fn run(
    effect: &mut dyn Effect,
    left: &mut [f32],
    right: &mut [f32],
    key: Option<[&[f32]; 2]>,
    ctx: &EffectContext,
) {
    match key {
        Some([key_l, key_r]) => effect.process_keyed(left, right, key_l, key_r, ctx),
        None => effect.process(left, right, ctx),
    }
}

/// The sounds of the tracks after their faders, over the stretch being rendered, as far as
/// the slots that hear one of them are to have them (「何の音で下げるか」, round 13 P2).
#[derive(Clone, Copy)]
pub(crate) struct Keys<'a> {
    /// The tracks whose sound the slots of this strip hear now, each with its left and right
    /// over the piece.
    pub heard: &'a [(usize, [&'a [f32]; 2])],
    /// What a slot hears of any other track.
    pub silence: &'a [f32],
    /// Where the sound of the `Io` begins in the piece.
    pub from: usize,
}

impl Keys<'static> {
    /// For a strip whose slots hear only their own sound.
    pub const NONE: Keys<'static> = Keys {
        heard: &[],
        silence: &[],
        from: 0,
    };
}

impl<'a> Keys<'a> {
    /// What a slot that hears `key` hears over `frames` from `from`; `None`: its own sound.
    fn of(&self, key: Option<usize>, frames: usize) -> Option<[&'a [f32]; 2]> {
        let track = key?;
        let span = self.from..self.from + frames;
        match self.heard.iter().find(|(heard, _)| *heard == track) {
            Some((_, [left, right])) => Some([left.get(span.clone())?, right.get(span)?]),
            None => {
                let silence = self.silence.get(..frames)?;
                Some([silence, silence])
            }
        }
    }

    fn hears(&self, track: usize) -> bool {
        self.heard.iter().any(|(heard, _)| *heard == track)
    }

    fn at(self, from: usize) -> Keys<'a> {
        Keys {
            from: self.from + from,
            ..self
        }
    }
}

/// The sound a strip works on, in place, and what its slots need for it.
pub(crate) struct Io<'a> {
    pub left: &'a mut [f32],
    pub right: &'a mut [f32],
    /// As long as `left` at least; for the sound of a slot before its effect changed.
    pub spare_l: &'a mut [f32],
    pub spare_r: &'a mut [f32],
    /// As long as `left` at least; for the sound that goes past a slot.
    pub dry_l: &'a mut [f32],
    pub dry_r: &'a mut [f32],
    pub ctx: EffectContext,
    pub fade_frames: u32,
    pub keys: Keys<'a>,
    /// Round 14 M11: for the slot being compared, whichever strip it is on.
    pub listen: Option<&'a mut ListenAid>,
}

/// An effect on its way to another slot of its strip.
///
/// The same effect cannot sound at both places at once, so the two orders cannot be laid over
/// each other. Instead the effect fades out of the chain where it is, the slots change places
/// while it is not heard (the others keep their order, so nothing is heard of that), and it
/// fades in where it is now: two fades of [`crate::FADE_S`], each between two sounds that are
/// both whole. The effect runs all the while.
#[derive(Clone, Copy)]
struct Move {
    from: usize,
    to: usize,
    fade: u32,
}

impl Move {
    /// Where the slot that will be at `slot` is until the move lands.
    fn before(&self, slot: usize) -> usize {
        let (from, to) = (self.from, self.to);
        if slot == to {
            from
        } else if from < to && (from..to).contains(&slot) {
            slot + 1
        } else if to < from && (to + 1..=from).contains(&slot) {
            slot - 1
        } else {
            slot
        }
    }
}

fn rotate(slots: &mut [Slot], from: usize, to: usize) {
    if from < to {
        slots[from..=to].rotate_left(1);
    } else {
        slots[to..=from].rotate_right(1);
    }
}

pub(crate) struct Strip {
    slots: [Slot; INSERT_SLOTS],
    moving: Option<Move>,
    /// Fader × pan, per side.
    left: Ramp,
    right: Ramp,
    sends: [Ramp; RETURNS],
    /// How much of each send is taken before the fader and pan: 0 all after, 1 all before.
    /// One way goes over into the other in a straight line, as a value does.
    pre: [Ramp; RETURNS],
    /// The values the hand put, which automation that plays takes the place of: the gain
    /// (linear), the pan (−1..=1) and the sends (linear).
    hand: (f32, f32),
    hand_sends: [f32; RETURNS],
    /// Some slot holds an effect that has faded out and found no room in the retired ring,
    /// or was not offered it yet ([`Strip::give_back`]).
    owes: bool,
}

/// The automation of an insert's parameters, with where the song is.
pub(crate) struct SlotAuto<'a> {
    pub set: &'a mut AutoSet,
    pub clock: &'a dyn AutoClock,
}

impl Strip {
    pub fn new() -> Strip {
        Strip {
            slots: Default::default(),
            moving: None,
            left: Ramp::at(1.0),
            right: Ramp::at(1.0),
            sends: [Ramp::at(0.0); RETURNS],
            pre: [Ramp::at(0.0); RETURNS],
            hand: (1.0, 0.0),
            hand_sends: [0.0; RETURNS],
            owes: false,
        }
    }

    pub fn hand(&self) -> (f32, f32) {
        self.hand
    }

    pub fn hand_send(&self, bus: usize) -> f32 {
        self.hand_sends[bus]
    }

    /// Fader and pan go to these values over `frames`, whatever the hand put (automation).
    pub fn steer_level(&mut self, gain: f32, pan: f32, frames: u32) {
        let [l, r] = pan_gains(pan);
        self.left.set(gain * l, frames);
        self.right.set(gain * r, frames);
    }

    /// A send goes to `gain` over `frames` (automation).
    pub fn steer_send(&mut self, bus: usize, gain: f32, frames: u32) {
        self.sends[bus].set(gain, frames);
    }

    /// The delays of the slots from `slot` on, which hear the sound ahead of the song.
    fn delay_from(&self, slot: usize) -> u32 {
        (self.slots[slot..].iter())
            .filter(|slot| !slot.bypassed)
            .filter_map(|slot| slot.effect.as_ref())
            .fold(0u32, |sum, effect| sum.saturating_add(effect.latency()))
    }

    /// The delays of the effects in the slots, added up. A slot that is passed by delays
    /// nothing.
    pub fn latency(&self) -> u32 {
        (self.slots.iter())
            .filter(|slot| !slot.bypassed)
            .filter_map(|slot| slot.effect.as_ref())
            .fold(0u32, |sum, effect| sum.saturating_add(effect.latency()))
    }

    /// How far the limiters in slots that are not passed by hold the sound down, the most of
    /// them, in dB; `None` when there is no such limiter. A slot on its way to another place
    /// still counts, and the effect a slot fades out from does not.
    pub fn limiting_db(&self) -> Option<f32> {
        (self.slots.iter())
            .filter(|slot| !slot.bypassed && !slot.out)
            .filter_map(|slot| slot.effect.as_ref())
            .filter(|effect| effect.is_limiter())
            .map(|effect| effect.reduction_db())
            .reduce(f32::max)
    }

    /// `gain` is linear. `frames` 0: at once.
    pub fn set_level(&mut self, gain: f32, pan: f32, frames: u32) {
        if !gain.is_finite() {
            return;
        }
        let [l, r] = pan_gains(pan);
        let gain = gain.max(0.0);
        self.hand = (gain, if pan.is_finite() { pan } else { 0.0 });
        self.left.set(gain * l, frames);
        self.right.set(gain * r, frames);
    }

    /// `pre`: bit `bus` set when that send is taken before the fader and pan.
    pub fn set_sends(&mut self, sends: [f32; RETURNS], pre: u8, frames: u32) {
        for (ramp, gain) in self.sends.iter_mut().zip(sends) {
            if gain.is_finite() {
                ramp.set(gain.max(0.0), frames);
            }
        }
        for (hand, gain) in self.hand_sends.iter_mut().zip(sends) {
            if gain.is_finite() {
                *hand = gain.max(0.0);
            }
        }
        for (bus, ramp) in self.pre.iter_mut().enumerate() {
            let before = if pre & (1 << bus) != 0 { 1.0 } else { 0.0 };
            // A send that gives nothing is where it is told at once: nothing is heard of it.
            let frames = if self.sends[bus].silent() { 0 } else { frames };
            ramp.set(before, frames);
        }
    }

    /// Whether some send takes the sound before the fader, or is on its way between the
    /// two: [`Strip::send`] is then to be given that sound. A send that gives nothing now
    /// counts too: a lane may bring it up within the stretch.
    pub fn wants_pre(&self) -> bool {
        self.pre.iter().any(|pre| !pre.silent())
    }

    /// Whether the send to `bus` gives something now, or is about to.
    pub fn sends_to(&self, bus: usize) -> bool {
        !self.sends[bus].silent()
    }

    /// The send to `bus` stays where it is over the stretch: of a silent sound it adds only
    /// zeros.
    pub fn send_steady(&self, bus: usize) -> bool {
        self.sends[bus].steady() && self.pre[bus].steady() && self.sends[bus].now.is_finite()
    }

    /// The send to `bus` gives nothing: it is taken where it was told, with no way there.
    pub fn send_rests(&mut self, bus: usize) {
        self.pre[bus].snap();
    }

    /// The strip is not rendered: its fader and pan are where they go, with no way there.
    pub fn rest(&mut self) {
        self.left.snap();
        self.right.snap();
    }

    /// Whether some slot holds an effect, one that fades out too.
    pub fn holds_effects(&self) -> bool {
        self.slots.iter().any(Slot::holds)
    }

    /// The effect comes back on the ring when `slot` is not one.
    pub fn set_effect(
        &mut self,
        slot: usize,
        effect: Option<Box<dyn Effect>>,
        fade: u32,
        retired: &mut Producer<Box<dyn Effect>>,
    ) {
        self.land();
        match self.slots.get_mut(slot) {
            Some(slot) => slot.set(effect, fade, retired),
            None => {
                if let Some(effect) = effect {
                    let _ = retired.push(effect);
                }
            }
        }
    }

    /// The slot as the commands number it: a move that has not landed yet counts as done.
    fn slot_mut(&mut self, slot: usize) -> Option<&mut Slot> {
        let slot = self.moving.map_or(slot, |m| m.before(slot));
        self.slots.get_mut(slot)
    }

    pub fn set_param(&mut self, slot: usize, param: u32, value: f32) {
        if let Some(effect) = self.slot_mut(slot).and_then(|s| s.effect.as_mut()) {
            effect.set_param(param, value);
        }
    }

    /// What the effect in the slot hears to know how far to bring the sound down: the sound of
    /// track `key` after its fader, or its own (`None`).
    pub fn set_key(&mut self, slot: usize, key: Option<usize>) {
        if let Some(slot) = self.slot_mut(slot) {
            slot.key = key;
        }
    }

    /// The tracks the slots hear in place of their own sound.
    pub fn keys(&self) -> impl Iterator<Item = usize> + '_ {
        self.slots.iter().filter_map(|slot| slot.key)
    }

    /// 「とばす」 and 「もどす」. `fade` 0: at once.
    pub fn set_bypass(&mut self, slot: usize, bypassed: bool, fade: u32) {
        if let Some(slot) = self.slot_mut(slot) {
            slot.pass(bypassed, slot.lifted, fade);
        }
    }

    /// Round 14 M11: `slot` (as the commands number it) is the one compared, sounding as
    /// `listen` says, and a slot of the strip that was compared before is not any more; `None`:
    /// no slot of the strip is. Returns whether `slot` was not compared before. `fade` and
    /// `ramp` 0: at once.
    pub fn set_listen(
        &mut self,
        slot: Option<usize>,
        listen: SlotListen,
        fade: u32,
        ramp: u32,
    ) -> bool {
        let named = slot.map(|s| self.moving.map_or(s, |m| m.before(s)));
        let mut fresh = false;
        for (at, s) in self.slots.iter_mut().enumerate() {
            if Some(at) == named {
                fresh = s.listen(listen, fade, ramp);
            } else if s.compared {
                s.unlisten(fade, ramp);
            }
        }
        fresh
    }

    // round 14 M5
    /// `slot` (as the commands number it) is the one whose sound goes to the watch ring, and
    /// no other slot of the strip; `None`: no slot of the strip.
    pub fn set_watch(&mut self, slot: Option<usize>) {
        let named = slot.map(|s| self.moving.map_or(s, |m| m.before(s)));
        for (at, s) in self.slots.iter_mut().enumerate() {
            s.watched = Some(at) == named;
        }
    }

    /// The slot `from` goes to `to`, and the slots between move by one. `fade` 0: at once.
    pub fn move_effect(&mut self, from: usize, to: usize, fade: u32) {
        self.land();
        if from >= INSERT_SLOTS || to >= INSERT_SLOTS || from == to {
            return;
        }
        // Passing only slots that are not heard changes nothing in the sound, and neither
        // does moving one that is not heard.
        let passes_heard = (from.min(to)..=from.max(to))
            .filter(|at| *at != from)
            .any(|at| !self.slots[at].unheard());
        if fade == 0 || self.slots[from].unheard() || !passes_heard {
            rotate(&mut self.slots, from, to);
            return;
        }
        let slot = &mut self.slots[from];
        slot.pass(slot.bypassed, true, fade);
        self.moving = Some(Move { from, to, fade });
    }

    /// The effect on its way is at its new place, and fades in there from as far out as it
    /// had got.
    fn land(&mut self) {
        if let Some(m) = self.moving.take() {
            rotate(&mut self.slots, m.from, m.to);
            let slot = &mut self.slots[m.to];
            slot.pass(slot.bypassed, false, m.fade);
        }
    }

    /// `quiet`: every sample of `io` is 0.0. Returns whether they still are: every slot was
    /// left out. Nothing goes to the retired ring from here: an effect that has faded out
    /// waits in its slot for [`Strip::give_back`].
    pub fn inserts(
        &mut self,
        io: &mut Io<'_>,
        mut auto: Option<SlotAuto<'_>>,
        mut quiet: bool,
    ) -> bool {
        if self
            .moving
            .is_some_and(|m| self.slots[m.from].pass_left == 0)
        {
            self.land();
        }
        let moving = self.moving;
        for at in 0..INSERT_SLOTS {
            // The lanes number the slots as the commands do.
            let named = (0..INSERT_SLOTS).find(|&s| moving.map_or(s, |m| m.before(s)) == at);
            let lanes = (auto.as_mut()).filter(|a| named.is_some_and(|s| a.set.has_slot(s)));
            let (Some(a), Some(named)) = (lanes, named) else {
                quiet = self.slots[at].process(io, &mut self.owes, quiet);
                continue;
            };
            let ahead = u64::from(self.delay_from(at));
            let slot = &mut self.slots[at];
            let Some(effect) = slot.effect.as_mut() else {
                quiet = slot.process(io, &mut self.owes, quiet);
                continue;
            };
            if effect.takes_points() {
                a.set
                    .effect_points(named, a.clock, ahead, io.left.len(), effect.as_mut());
                quiet = slot.process(io, &mut self.owes, quiet);
                continue;
            }
            let frames = io.left.len();
            let mut from = 0;
            let mut left_out = quiet;
            while from < frames {
                let to = (from + EFFECT_STEP).min(frames);
                if let Some(effect) = slot.effect.as_mut() {
                    a.set
                        .effect_values(named, a.clock, ahead + from as u64, effect.as_mut());
                }
                let mut piece = Io {
                    left: &mut io.left[from..to],
                    right: &mut io.right[from..to],
                    spare_l: &mut *io.spare_l,
                    spare_r: &mut *io.spare_r,
                    dry_l: &mut *io.dry_l,
                    dry_r: &mut *io.dry_r,
                    ctx: io.ctx,
                    fade_frames: io.fade_frames,
                    keys: io.keys.at(from),
                    listen: io.listen.as_deref_mut(),
                };
                left_out &= slot.process(&mut piece, &mut self.owes, quiet);
                from = to;
            }
            quiet = left_out;
        }
        quiet
    }

    /// Fader and pan, in place. Returns the peaks, and whether every sample is a number.
    /// `quiet`: every sample is 0.0, and a fader that stays where it is leaves them so.
    pub fn level(&mut self, left: &mut [f32], right: &mut [f32], quiet: bool) -> ([f32; 2], bool) {
        let mut peak = [0.0f32; 2];
        let mut finite = true;
        if self.left.steady() && self.right.steady() {
            if quiet && self.left.now.is_finite() && self.right.now.is_finite() {
                return (peak, finite);
            }
            let (gl, gr) = (self.left.now, self.right.now);
            for (l, r) in left.iter_mut().zip(right.iter_mut()) {
                *l *= gl;
                *r *= gr;
                peak = [peak[0].max(l.abs()), peak[1].max(r.abs())];
                finite &= l.is_finite() & r.is_finite();
            }
        } else {
            for (l, r) in left.iter_mut().zip(right.iter_mut()) {
                *l *= self.left.next();
                *r *= self.right.next();
                peak = [peak[0].max(l.abs()), peak[1].max(r.abs())];
                finite &= l.is_finite() & r.is_finite();
            }
        }
        (peak, finite)
    }

    /// Adds what goes to return `bus` to `to`: of `post` (the strip's sound after its fader
    /// and pan), of `pre` (its sound before them, after the slots), or of both while the send
    /// goes over from one to the other. `pre` is there whenever [`Strip::wants_pre`] said so
    /// before the fader was applied. Returns whether anything was added.
    pub fn send(
        &mut self,
        bus: usize,
        post: [&[f32]; 2],
        pre: Option<[&[f32]; 2]>,
        to: [&mut [f32]; 2],
    ) -> bool {
        let ramp = &mut self.sends[bus];
        let before = &mut self.pre[bus];
        if ramp.silent() {
            before.snap();
            return false;
        }
        let [to_l, to_r] = to;
        let frames = post[0].len();
        // All of one, or on the way from one to the other.
        let [src_l, src_r] = match pre {
            Some(pre) if !before.silent() => {
                if !before.steady() {
                    let ([post_l, post_r], [pre_l, pre_r]) = (post, pre);
                    for i in 0..frames {
                        let gain = ramp.next();
                        let x = before.next();
                        to_l[i] += (post_l[i] + (pre_l[i] - post_l[i]) * x) * gain;
                        to_r[i] += (post_r[i] + (pre_r[i] - post_r[i]) * x) * gain;
                    }
                    return true;
                }
                pre
            }
            // With no sound from before the fader the way there cannot be heard: it is
            // where it goes.
            None => {
                before.snap();
                post
            }
            Some(_) => post,
        };
        if ramp.steady() {
            let gain = ramp.now;
            for (to, src) in [(to_l, src_l), (to_r, src_r)] {
                for (to, src) in to.iter_mut().zip(src) {
                    *to += src * gain;
                }
            }
        } else {
            for i in 0..frames {
                let gain = ramp.next();
                to_l[i] += src_l[i] * gain;
                to_r[i] += src_r[i] * gain;
            }
        }
        true
    }

    /// Fader, pan, sends and the slots are where they are going, without the way there. An
    /// old effect stays if the ring is full.
    pub fn end_fades(&mut self, retired: &mut Producer<Box<dyn Effect>>) {
        self.left.snap();
        self.right.snap();
        for send in self.sends.iter_mut().chain(&mut self.pre) {
            send.snap();
        }
        self.land();
        for slot in &mut self.slots {
            slot.fade_left = 0;
            slot.pass_left = 0;
            slot.trim.snap();
            if !retired.is_full()
                && let Some(old) = slot.old.take()
            {
                let _ = retired.push(old);
            }
        }
    }

    /// The slots are where they are going, without the way there and without running: the
    /// strip of a frozen track (M7). An old effect waits for [`Strip::give_back`].
    pub fn slots_rest(&mut self) {
        self.land();
        for slot in &mut self.slots {
            slot.fade_left = 0;
            slot.pass_left = 0;
            slot.trim.snap();
            self.owes |= slot.old.is_some();
        }
    }

    /// The effects that have faded out go to the ring, as far as it has room; the others
    /// wait for the next call.
    pub fn give_back(&mut self, retired: &mut Producer<Box<dyn Effect>>) {
        if !self.owes {
            return;
        }
        self.owes = false;
        for slot in &mut self.slots {
            if slot.fade_left > 0 || slot.old.is_none() {
                continue;
            }
            if retired.is_full() {
                self.owes = true;
            } else if let Some(old) = slot.old.take() {
                let _ = retired.push(old);
            }
        }
    }

    /// For a new stream. Not on the audio thread: an old effect is dropped here if the ring
    /// is full.
    pub fn prepare(
        &mut self,
        sample_rate: f32,
        max_frames: usize,
        retired: &mut Producer<Box<dyn Effect>>,
    ) {
        self.end_fades(retired);
        for slot in &mut self.slots {
            slot.old = None;
            if let Some(effect) = slot.effect.as_mut() {
                effect.prepare(sample_rate, max_frames);
            }
        }
    }

    /// Back to a new strip: its effects go to the ring.
    pub fn clear(&mut self, retired: &mut Producer<Box<dyn Effect>>) {
        for slot in &mut self.slots {
            for effect in [slot.effect.take(), slot.old.take()].into_iter().flatten() {
                let _ = retired.push(effect);
            }
            slot.fade_left = 0;
            slot.compared = false;
            slot.watched = false;
            slot.marks(false, false, false, 0);
            slot.trim = Trim::default();
            slot.key = None;
        }
        self.moving = None;
        self.left = Ramp::at(1.0);
        self.right = Ramp::at(1.0);
        self.sends = [Ramp::at(0.0); RETURNS];
        self.pre = [Ramp::at(0.0); RETURNS];
        self.hand = (1.0, 0.0);
        self.hand_sends = [0.0; RETURNS];
    }
}
