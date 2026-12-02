//! The mixer as the engine was given it, and the one place where effects are made.

use std::collections::BTreeMap;

use meloet_engine::{Effect, EngineCommand, MixStrip};
use meloet_model::mixer::{move_slot, moved_slot};
use meloet_model::{Arp, Gain, INSERT_SLOTS, Insert, Inserts, Pan, Sends, SendsPre, SoundKnobs};
use meloet_sound::effects;

use crate::play::{EngineOp, StripSeat};

#[derive(Debug, Clone, PartialEq, Default)]
struct Strip {
    level: Option<(Gain, Pan)>,
    sends: Option<(Sends, SendsPre)>,
    knobs: Option<SoundKnobs>,
    inserts: Inserts,
    /// The slots that are passed by, whatever they hold (a plugin is not in `inserts`).
    bypassed: [bool; INSERT_SLOTS],
    /// 「アルペジオ」 of the track on the seat: not the mixer's, but the engine keeps it with
    /// the seat as it keeps the strip.
    arp: Option<Arp>,
    /// The seat each slot hears in place of its own sound (round 13 P2).
    keys: [Option<usize>; INSERT_SLOTS],
    /// The bus of the folder the track on the seat goes to (round 13 P1); for the bus of a
    /// folder, the bus it goes to (round 14 M1).
    folder: Option<usize>,
}

/// What the engine was told about each strip, to tell an engine made anew.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct MixBook {
    strips: BTreeMap<StripSeat, Strip>,
    /// Round 14 M11: the slot heard in and out in turn (`EngineOp::ListenSlot`, never one
    /// with no slot).
    listen: Option<EngineOp>,
    /// Round 14 M5: the slot whose sound goes to the watch ring, and its number.
    watch: Option<((StripSeat, usize), u32)>,
    /// Round 14 M10: the gain after the master's inserts, when it is not 0 dB.
    trim: Option<Gain>,
}

impl MixBook {
    /// Takes in an op about the mixer. Returns false for any other op.
    pub fn note(&mut self, op: &EngineOp) -> bool {
        match op {
            EngineOp::Strip { strip, gain, pan } => {
                self.strips.entry(*strip).or_default().level = Some((*gain, *pan));
            }
            EngineOp::Sends { seat, sends, pre } => {
                let strip = self.strips.entry(StripSeat::Track(*seat)).or_default();
                strip.sends = Some((*sends, *pre));
            }
            EngineOp::Knobs { seat, knobs } => {
                let strip = self.strips.entry(StripSeat::Track(*seat)).or_default();
                strip.knobs = Some(*knobs);
            }
            EngineOp::Insert {
                strip,
                slot,
                insert,
            } => {
                if let Some(place) = self
                    .strips
                    .entry(*strip)
                    .or_default()
                    .inserts
                    .get_mut(*slot)
                {
                    place.clone_from(insert);
                }
            }
            EngineOp::Param {
                strip,
                slot,
                param,
                value,
            } => {
                let strip = self.strips.get_mut(strip);
                if let Some(insert) = strip.and_then(|s| s.inserts.get_mut(*slot)?.as_mut()) {
                    insert.set(*param, *value);
                }
            }
            EngineOp::Bypass {
                strip,
                slot,
                bypassed,
            } => {
                let strip = self.strips.entry(*strip).or_default();
                if let Some(mark) = strip.bypassed.get_mut(*slot) {
                    *mark = *bypassed;
                }
            }
            EngineOp::MoveInsert { strip, from, to } => {
                if let Some(EngineOp::ListenSlot {
                    at: Some((s, slot)),
                    ..
                }) = self.listen.as_mut()
                    && s == strip
                {
                    *slot = moved_slot(*slot, *from, *to);
                }
                if let Some(((s, slot), _)) = self.watch.as_mut()
                    && s == strip
                {
                    *slot = moved_slot(*slot, *from, *to);
                }
                let strip = self.strips.entry(*strip).or_default();
                move_slot(&mut strip.inserts, *from, *to);
                move_slot(&mut strip.bypassed, *from, *to);
                move_slot(&mut strip.keys, *from, *to);
            }
            EngineOp::Key { seat, slot, source } => {
                let strip = self.strips.entry(StripSeat::Track(*seat)).or_default();
                if let Some(mark) = strip.keys.get_mut(*slot) {
                    *mark = *source;
                }
            }
            EngineOp::Arp { seat, arp } => {
                let strip = self.strips.entry(StripSeat::Track(*seat)).or_default();
                strip.arp = Some(*arp);
            }
            EngineOp::TrackFolder { seat, folder } => {
                let strip = self.strips.entry(StripSeat::Track(*seat)).or_default();
                strip.folder = *folder;
            }
            EngineOp::ClearFolder { folder } => {
                self.strips.remove(&StripSeat::Folder(*folder));
                self.forget_listen(StripSeat::Folder(*folder));
            }
            EngineOp::ListenSlot { at, .. } => {
                self.listen = at.is_some().then(|| op.clone());
            }
            EngineOp::WatchSlot { at, serial } => {
                self.watch = at.map(|at| (at, *serial));
            }
            EngineOp::ListenTrim { gain } => {
                self.trim = (*gain != Gain::UNITY).then_some(*gain);
            }
            EngineOp::FolderOut { folder, to } => {
                let strip = self.strips.entry(StripSeat::Folder(*folder)).or_default();
                strip.folder = *to;
            }
            // The engine empties the strip with the seat. Not a mixer op: the seats see it.
            EngineOp::ClearSeat { seat } => {
                self.strips.remove(&StripSeat::Track(*seat));
                self.forget_listen(StripSeat::Track(*seat));
                return false;
            }
            _ => return false,
        }
        true
    }

    /// The strip is a new one in the engine: no slot of it is heard in and out, or watched.
    fn forget_listen(&mut self, strip: StripSeat) {
        self.listen.take_if(
            |op| matches!(op, EngineOp::ListenSlot { at: Some((s, _)), .. } if *s == strip),
        );
        self.watch.take_if(|((s, _), _)| *s == strip);
    }

    /// The ops that bring an empty engine to this.
    pub fn ops(&self) -> Vec<EngineOp> {
        let mut ops = Vec::new();
        for (&strip, s) in &self.strips {
            if let Some((gain, pan)) = s.level {
                ops.push(EngineOp::Strip { strip, gain, pan });
            }
            if let (StripSeat::Track(seat), Some((sends, pre))) = (strip, s.sends) {
                ops.push(EngineOp::Sends { seat, sends, pre });
            }
            if let (StripSeat::Track(seat), Some(knobs)) = (strip, s.knobs) {
                ops.push(EngineOp::Knobs { seat, knobs });
            }
            if let (StripSeat::Track(seat), Some(arp)) = (strip, s.arp) {
                ops.push(EngineOp::Arp { seat, arp });
            }
            for (slot, insert) in s.inserts.iter().enumerate() {
                if insert.is_some() {
                    ops.push(EngineOp::Insert {
                        strip,
                        slot,
                        insert: insert.clone(),
                    });
                }
            }
            for (slot, bypassed) in s.bypassed.iter().enumerate() {
                if *bypassed {
                    ops.push(EngineOp::Bypass {
                        strip,
                        slot,
                        bypassed: true,
                    });
                }
            }
            for (slot, source) in s.keys.iter().enumerate() {
                if let (StripSeat::Track(seat), Some(_)) = (strip, source) {
                    ops.push(EngineOp::Key {
                        seat,
                        slot,
                        source: *source,
                    });
                }
            }
            if let (StripSeat::Track(seat), Some(_)) = (strip, s.folder) {
                ops.push(EngineOp::TrackFolder {
                    seat,
                    folder: s.folder,
                });
            }
            // The ways of a song's buses make no ring, so neither do some of them, in
            // whatever order an empty engine is told them.
            if let (StripSeat::Folder(folder), Some(_)) = (strip, s.folder) {
                ops.push(EngineOp::FolderOut {
                    folder,
                    to: s.folder,
                });
            }
        }
        ops.extend(self.listen.clone());
        ops.extend(self.watch.map(|(at, serial)| EngineOp::WatchSlot {
            at: Some(at),
            serial,
        }));
        ops.extend(self.trim.map(|gain| EngineOp::ListenTrim { gain }));
        ops
    }
}

pub(crate) fn mix_strip(strip: StripSeat) -> MixStrip {
    match strip {
        StripSeat::Track(seat) => MixStrip::Track(seat),
        StripSeat::Return(bus) => MixStrip::Return(bus.index()),
        StripSeat::Master => MixStrip::Master,
        StripSeat::Folder(seat) => MixStrip::Folder(seat),
    }
}

/// The effect of an insert with its values. Call it outside the audio thread; the engine's
/// handle prepares what it gets. `None` for a plugin: its effect is not made here.
pub(crate) fn make(insert: &Insert) -> Option<Box<dyn Effect>> {
    let mut effect = effects::create(insert.kind()?);
    for (param, value) in insert.values().iter().enumerate() {
        effect.set_param(param as u32, *value);
    }
    Some(effect)
}

/// The command of a mixer op that carries no effect. `None` for any other op.
pub(crate) fn command(op: &EngineOp) -> Option<EngineCommand> {
    Some(match *op {
        EngineOp::Strip { strip, gain, pan } => EngineCommand::SetStrip {
            strip: mix_strip(strip),
            gain: gain.linear(),
            pan: f32::from(pan.get()) / 100.0,
        },
        EngineOp::Sends { seat, sends, pre } => EngineCommand::SetSends {
            track: seat,
            sends: sends.map(Gain::linear),
            pre: (pre.iter().enumerate()).fold(0, |bits, (bus, pre)| bits | u8::from(*pre) << bus),
        },
        EngineOp::Knobs { seat, knobs } => EngineCommand::SetKnobs {
            track: seat,
            knobs: knobs.values().map(|percent| percent / 100.0),
        },
        EngineOp::Param {
            strip,
            slot,
            param,
            value,
        } => EngineCommand::SetEffectParam {
            strip: mix_strip(strip),
            slot,
            param,
            value,
        },
        EngineOp::Bypass {
            strip,
            slot,
            bypassed,
        } => EngineCommand::SetBypass {
            strip: mix_strip(strip),
            slot,
            bypassed,
        },
        EngineOp::MoveInsert { strip, from, to } => EngineCommand::MoveEffect {
            strip: mix_strip(strip),
            from,
            to,
        },
        EngineOp::Arp { seat, arp } => EngineCommand::SetArp { track: seat, arp },
        EngineOp::Key { seat, slot, source } => EngineCommand::SetKey {
            track: seat,
            slot,
            source,
        },
        EngineOp::TrackFolder { seat, folder } => EngineCommand::SetTrackFolder {
            track: seat,
            folder,
        },
        EngineOp::ClearFolder { folder } => EngineCommand::ClearFolder { folder },
        EngineOp::ListenSlot {
            at,
            out,
            heard,
            passed,
            serial,
        } => EngineCommand::SetListenSlot {
            at: at.map(|(strip, slot)| (mix_strip(strip), slot)),
            out,
            heard: heard.linear(),
            passed: passed.linear(),
            serial,
        },
        EngineOp::FolderOut { folder, to } => EngineCommand::SetFolderOut { folder, to },
        EngineOp::WatchSlot { at, serial } => EngineCommand::SetWatchSlot {
            at: at.map(|(strip, slot)| (mix_strip(strip), slot)),
            serial,
        },
        EngineOp::ListenTrim { gain } => EngineCommand::SetListenTrim {
            gain: gain.linear(),
        },
        _ => return None,
    })
}
