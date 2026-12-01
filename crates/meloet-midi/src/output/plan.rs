//! When what goes out goes out: the items the sources put in their rings become sends with a
//! time, in order, and what a source left sounding is let go when it ends (round 14 X2). No
//! device here, so it is tested on its own.

use crate::{MidiEvent, OutEvent, OutItem, OutSource};

/// A group of events that waits this long for its time is sent as it is: its writer stopped
/// asking (an instrument set aside, or fading out after it was replaced).
pub(crate) const STALE_US: f64 = 5_000.0;

/// Names a source for as long as the output runs.
pub type SourceId = u64;

/// Where a source sends to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OutDest {
    /// A port by [`crate::OutPort::id`].
    Port(String),
    /// The port the clock goes to now ([`crate::MidiOutput::set_clock_port`]).
    Clock,
}

/// One send: what, where, and from which source.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Outgoing {
    pub at: f64,
    pub dest: OutDest,
    pub event: OutEvent,
}

#[derive(Debug)]
struct Due {
    at: f64,
    /// Real-time messages before notes at the same time, then in the order they came.
    rank: u8,
    order: u64,
    source: SourceId,
    what: What,
}

#[derive(Debug, Clone, Copy)]
enum What {
    Event(OutEvent),
    /// Let go of what the source holds at that time.
    AllOff,
}

/// What a source has sounding on the far side, to be let go when it ends.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct Held {
    /// One bit a key, per channel.
    keys: [u128; 16],
    pedal: u16,
    modulation: u16,
    bend: u16,
    /// Start or Continue went out and no Stop after it.
    running: bool,
}

impl Held {
    fn saw(&mut self, event: OutEvent) {
        let (channel, event) = match event {
            OutEvent::Voice { channel, event } => (channel, event),
            OutEvent::Start | OutEvent::Continue | OutEvent::Stop => {
                self.running = event != OutEvent::Stop;
                return;
            }
            OutEvent::Clock | OutEvent::SongPosition(_) => return,
        };
        let (c, bit) = (usize::from(channel & 15), 1u16 << (channel & 15));
        match event {
            MidiEvent::NoteOn { note, velocity } if velocity > 0 => {
                self.keys[c] |= 1 << (note & 127)
            }
            MidiEvent::NoteOn { note, .. } | MidiEvent::NoteOff { note, .. } => {
                self.keys[c] &= !(1 << (note & 127))
            }
            MidiEvent::Control {
                controller: 64,
                value,
            } => set(&mut self.pedal, bit, value >= 64),
            MidiEvent::Control {
                controller: 1,
                value,
            } => set(&mut self.modulation, bit, value > 0),
            MidiEvent::PitchBend { value } => set(&mut self.bend, bit, value != 0),
            MidiEvent::Control { .. } => {}
        }
    }

    /// The events that let go of everything held, and nothing held after them.
    fn let_go(&mut self) -> Vec<OutEvent> {
        let mut out = Vec::new();
        if self.running {
            out.push(OutEvent::Stop);
        }
        for channel in 0..16u8 {
            let c = usize::from(channel);
            let bit = 1u16 << channel;
            let voice = |event| OutEvent::Voice { channel, event };
            for note in (0..128u8).filter(|n| self.keys[c] & (1 << n) != 0) {
                out.push(voice(MidiEvent::NoteOff { note, velocity: 0 }));
            }
            if self.pedal & bit != 0 {
                out.push(voice(MidiEvent::Control {
                    controller: 64,
                    value: 0,
                }));
            }
            if self.modulation & bit != 0 {
                out.push(voice(MidiEvent::Control {
                    controller: 1,
                    value: 0,
                }));
            }
            if self.bend & bit != 0 {
                out.push(voice(MidiEvent::PitchBend { value: 0 }));
            }
        }
        *self = Held::default();
        out
    }
}

fn set(bits: &mut u16, bit: u16, on: bool) {
    if on {
        *bits |= bit;
    } else {
        *bits &= !bit;
    }
}

struct Source {
    id: SourceId,
    dest: OutDest,
    ring: Box<dyn OutSource>,
    /// Events that wait for their time ([`OutItem::At`] or [`OutItem::Now`]).
    open: Vec<What>,
    /// When the first of `open` was read.
    opened_us: f64,
    held: Held,
}

/// Every source and what waits to be sent.
#[derive(Default)]
pub(crate) struct Plan {
    sources: Vec<Source>,
    due: Vec<Due>,
    order: u64,
    next_id: SourceId,
    /// What ended sources let go of, sent first.
    gone: Vec<Outgoing>,
}

impl Plan {
    pub fn add(&mut self, dest: OutDest, ring: Box<dyn OutSource>) -> SourceId {
        self.next_id += 1;
        let id = self.next_id;
        self.sources.push(Source {
            id,
            dest,
            ring,
            open: Vec::new(),
            opened_us: 0.0,
            held: Held::default(),
        });
        id
    }

    pub fn is_idle(&self) -> bool {
        self.sources.is_empty() && self.due.is_empty() && self.gone.is_empty()
    }

    /// The time of the first send that waits.
    pub fn next_at(&self) -> Option<f64> {
        self.due.iter().map(|d| d.at).reduce(f64::min)
    }

    /// Reads every ring. `now`: the clock now, for what goes at once.
    pub fn take_in(&mut self, now: f64) {
        let mut gone = Vec::new();
        for i in 0..self.sources.len() {
            // Read before asking whether the writer is gone, so nothing written last is lost.
            while let Some(item) = self.sources[i].ring.next() {
                self.item(i, item, now);
            }
            let source = &mut self.sources[i];
            if !source.open.is_empty() && now - source.opened_us >= STALE_US {
                self.close(i, now);
            }
            if self.sources[i].ring.ended() {
                gone.push(i);
            }
        }
        for i in gone.into_iter().rev() {
            self.end(i, now);
        }
    }

    fn item(&mut self, i: usize, item: OutItem, now: f64) {
        let source = &mut self.sources[i];
        match item {
            OutItem::Event(event) => {
                if source.open.is_empty() {
                    source.opened_us = now;
                }
                source.open.push(What::Event(event));
            }
            OutItem::AllOff => {
                if source.open.is_empty() {
                    source.opened_us = now;
                }
                source.open.push(What::AllOff);
            }
            OutItem::At(at) => self.close(i, at),
            OutItem::Now => self.close(i, now),
            OutItem::Played(event) => {
                self.order += 1;
                let id = self.sources[i].id;
                self.due.push(Due {
                    at: now,
                    rank: 1,
                    order: self.order,
                    source: id,
                    what: What::Event(event),
                });
            }
            OutItem::Reset => {
                let id = source.id;
                source.open.clear();
                self.due.retain(|d| d.source != id);
                self.release(i, now);
            }
        }
    }

    /// The events that wait in source `i` go at `at`.
    fn close(&mut self, i: usize, at: f64) {
        let source = &mut self.sources[i];
        for what in std::mem::take(&mut source.open) {
            self.order += 1;
            let rank = match what {
                What::Event(OutEvent::Voice { .. }) | What::AllOff => 1,
                What::Event(_) => 0,
            };
            self.due.push(Due {
                at,
                rank,
                order: self.order,
                source: source.id,
                what,
            });
        }
    }

    /// Lets go at `at` of all source `i` holds once what is due before it is sent: whatever
    /// it holds then.
    fn release(&mut self, i: usize, at: f64) {
        let id = self.sources[i].id;
        self.order += 1;
        self.due.push(Due {
            at,
            rank: 1,
            order: self.order,
            source: id,
            what: What::AllOff,
        });
    }

    /// A source whose writer is gone: what it sent is let go at once, and it is forgotten once
    /// that went out.
    fn end(&mut self, i: usize, now: f64) {
        let source = &mut self.sources[i];
        let id = source.id;
        source.open.clear();
        self.due.retain(|d| d.source != id);
        let source = self.sources.remove(i);
        let mut held = source.held;
        for event in held.let_go() {
            self.gone.push(Outgoing {
                at: now,
                dest: source.dest.clone(),
                event,
            });
        }
    }

    /// Every source ends as if its writer were gone.
    pub fn end_all(&mut self, now: f64) {
        while !self.sources.is_empty() {
            self.end(self.sources.len() - 1, now);
        }
    }

    /// What is due at `now` or before, in order.
    pub fn due(&mut self, now: f64) -> Vec<Outgoing> {
        let mut out = std::mem::take(&mut self.gone);
        if self.due.iter().all(|d| d.at > now) {
            return out;
        }
        self.due.sort_by(|a, b| {
            (a.at.total_cmp(&b.at))
                .then(a.rank.cmp(&b.rank))
                .then(a.order.cmp(&b.order))
        });
        let ready = self.due.partition_point(|d| d.at <= now);
        for d in self.due.drain(..ready).collect::<Vec<_>>() {
            let Some(source) = self.sources.iter_mut().find(|s| s.id == d.source) else {
                continue;
            };
            let events = match d.what {
                What::Event(event) => {
                    source.held.saw(event);
                    vec![event]
                }
                What::AllOff => source.held.let_go(),
            };
            out.extend(events.into_iter().map(|event| Outgoing {
                at: d.at,
                dest: source.dest.clone(),
                event,
            }));
        }
        out
    }
}

#[cfg(test)]
mod tests;
