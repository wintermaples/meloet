//! The openings of the MIDI input ports of an OS that opens each port by itself, slowly at times
//! (Windows), and the [`Book`] they serve. Pure: the OS side ([`Side`]) starts, cancels and
//! closes as it is told, and says how each opening ended ([`Ports::answered`]).
//!
//! One port is opened at a time, in the order asked for; a port that waits for its next try
//! does not hold the others back. An opening that has not ended after [`OPEN_WITHIN`] is given
//! up and asked for again at once; one that ends without a port, or cannot be started, is asked
//! for again after a wait ([`RETRY_AFTER`]): right after a device is plugged in, Windows may tell
//! of a port before the port opens. Only when [`OPEN_TRIES`] openings came to nothing does the
//! port count as one that cannot be opened, and only then can the trouble line say so. A port
//! that a given-up opening gives after all is taken while its port is still being opened.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use crate::book::{Book, Do};
use crate::trouble::{PcFacts, troubles};
use crate::{MidiMessage, MidiOptions, Trouble};

/// An opening of a port takes tens of milliseconds. Now and then one never ends (seen with
/// Windows MIDI Services): past this it is given up and asked for again.
pub(crate) const OPEN_WITHIN: Duration = Duration::from_secs(1);

/// The openings of a port that may come to nothing (given up, or ended without a port) before
/// it counts as one that cannot be opened.
pub(crate) const OPEN_TRIES: u32 = 4;

/// The waits before the second, the third and the fourth opening of a port whose opening ended
/// without a port: about 2 s from the first to the last.
pub(crate) const RETRY_AFTER: [Duration; 3] = [
    Duration::from_millis(250),
    Duration::from_millis(500),
    Duration::from_millis(1_000),
];

/// Windows tells of the ports of a device that is plugged in one at a time. A port told of
/// after `Ready` is opened this long after, so that the other ports of its device are known by
/// then and the one that carries the keys is not mistaken.
pub(crate) const SETTLE: Duration = Duration::from_millis(200);

/// What the OS side does for [`Ports`].
pub(crate) trait Side {
    /// Starts opening the port `id`; how it ends comes back with `serial`. False: it could not
    /// be started.
    fn start(&mut self, serial: u32, id: &str) -> bool;
    /// Gives up the opening `serial`.
    fn cancel(&mut self, serial: u32);
    /// Stops listening to the port `id` and closes it.
    fn close(&mut self, id: &str);
    fn tell(&mut self, message: MidiMessage);
}

/// A port to open.
#[derive(Debug)]
struct Queued {
    id: String,
    /// The openings it has had.
    tries: u32,
    /// Not opened before this.
    at: Instant,
}

/// The opening going on.
#[derive(Debug)]
struct Flight {
    serial: u32,
    id: String,
    give_up_at: Instant,
    /// The openings of the port, this one too.
    tries: u32,
}

#[derive(Debug, Default)]
struct Openings {
    /// The serial given to the last opening started.
    serials: u32,
    queued: VecDeque<Queued>,
    flight: Option<Flight>,
    /// Openings given up while they went on, with their port.
    abandoned: Vec<(u32, String)>,
}

impl Openings {
    fn being_opened(&self, id: &str) -> bool {
        self.flight.as_ref().is_some_and(|f| f.id == id) || self.queued.iter().any(|q| q.id == id)
    }

    fn ask(&mut self, id: String, at: Instant) {
        if !self.being_opened(&id) {
            self.queued.push_back(Queued { id, tries: 0, at });
        }
    }

    /// No more openings of the port `id`: the serial of the one going on, to cancel.
    fn forget(&mut self, id: &str) -> Option<u32> {
        self.queued.retain(|q| q.id != id);
        self.abandoned.retain(|(_, a)| a != id);
        self.flight.take_if(|f| f.id == id).map(|f| f.serial)
    }

    /// When the opening going on is given up, else when the first port that waits is due.
    fn next_at(&self) -> Option<Instant> {
        match &self.flight {
            Some(flight) => Some(flight.give_up_at),
            None => self.queued.iter().map(|q| q.at).min(),
        }
    }

    /// The next opening, when none is going on: the first port, in order, that is due.
    fn start(&mut self, now: Instant) -> Option<(u32, String)> {
        if self.flight.is_some() {
            return None;
        }
        let i = self.queued.iter().position(|q| q.at <= now)?;
        let Queued { id, tries, .. } = self.queued.remove(i)?;
        self.serials = self.serials.wrapping_add(1);
        let serial = self.serials;
        self.flight = Some(Flight {
            serial,
            id: id.clone(),
            give_up_at: now + OPEN_WITHIN,
            tries: tries + 1,
        });
        Some((serial, id))
    }

    /// The port of the opening `serial`, when what it gives is to be listened to: the opening
    /// going on, or one given up while its port is still being opened.
    fn awaited(&self, serial: u32) -> Option<&str> {
        if let Some(flight) = self.flight.as_ref().filter(|f| f.serial == serial) {
            return Some(&flight.id);
        }
        let (_, id) = self.abandoned.iter().find(|(s, _)| *s == serial)?;
        self.being_opened(id).then_some(id.as_str())
    }

    /// The opening `serial` gave a port that is listened to now: its id, and the serial of
    /// another opening of it going on, to cancel.
    fn opened(&mut self, serial: u32) -> Option<(String, Option<u32>)> {
        let id = self.awaited(serial)?.to_owned();
        self.queued.retain(|q| q.id != id);
        self.abandoned.retain(|(_, a)| *a != id);
        let other = (self.flight.take_if(|f| f.id == id))
            .map(|f| f.serial)
            .filter(|s| *s != serial);
        Some((id, other))
    }

    /// The opening `serial` ended without a port, or could not be started: the port is asked
    /// for again after a wait, or, at its last try, its id comes back (it cannot be opened).
    fn failed(&mut self, serial: u32, now: Instant) -> Option<String> {
        self.abandoned.retain(|(s, _)| *s != serial);
        let flight = self.flight.take_if(|f| f.serial == serial)?;
        if flight.tries >= OPEN_TRIES {
            self.abandoned.retain(|(_, a)| *a != flight.id);
            return Some(flight.id);
        }
        let wait = RETRY_AFTER[(flight.tries as usize)
            .saturating_sub(1)
            .min(RETRY_AFTER.len() - 1)];
        self.queued.push_back(Queued {
            id: flight.id,
            tries: flight.tries,
            at: now + wait,
        });
        None
    }

    /// The opening going on has taken too long: its serial, to cancel; the port is asked for
    /// again at once, or, at its last try, its id comes back too (it cannot be opened).
    fn overdue(&mut self, now: Instant) -> Option<(u32, Option<String>)> {
        let flight = self.flight.take_if(|f| f.give_up_at <= now)?;
        if flight.tries >= OPEN_TRIES {
            self.abandoned.retain(|(_, a)| *a != flight.id);
            return Some((flight.serial, Some(flight.id)));
        }
        self.abandoned.push((flight.serial, flight.id.clone()));
        self.queued.push_back(Queued {
            id: flight.id,
            tries: flight.tries,
            at: now,
        });
        Some((flight.serial, None))
    }
}

/// The book of the ports, their openings, and why a keyboard may not show.
pub(crate) struct Ports {
    book: Book,
    openings: Openings,
    /// What the PC said when it was last read.
    pc: PcFacts,
    /// The last [`MidiMessage::Trouble`] told.
    told: Vec<Trouble>,
}

impl Ports {
    pub(crate) fn new(options: MidiOptions) -> Ports {
        Ports {
            book: Book::new(options),
            openings: Openings::default(),
            pc: PcFacts::default(),
            told: Vec::new(),
        }
    }

    pub(crate) fn book(&self) -> &Book {
        &self.book
    }

    /// When an opening is due or overdue.
    pub(crate) fn next_at(&self) -> Option<Instant> {
        self.openings.next_at()
    }

    /// Runs a step of the book at `now`, does what it asks in order, starts the openings that
    /// are due, and tells why a keyboard may not show when that changed.
    pub(crate) fn step(
        &mut self,
        now: Instant,
        side: &mut impl Side,
        step: impl FnOnce(&mut Book, &mut Vec<Do>),
    ) {
        let mut first = Vec::new();
        step(&mut self.book, &mut first);
        self.carry_out(first, now, side);
    }

    /// The port the opening `serial` gives, when it is to be listened to; otherwise the OS side
    /// lets it go.
    pub(crate) fn awaited(&self, serial: u32) -> Option<&str> {
        self.openings.awaited(serial)
    }

    /// How the opening `serial` ended: with the port [`Ports::awaited`] named listened to, or
    /// without a port.
    pub(crate) fn answered(
        &mut self,
        serial: u32,
        listened: bool,
        now: Instant,
        side: &mut impl Side,
    ) {
        let mut first = Vec::new();
        if listened {
            if let Some((id, other)) = self.openings.opened(serial) {
                if let Some(other) = other {
                    side.cancel(other);
                }
                self.book.opened(&id, true, &mut first);
            }
        } else if let Some(id) = self.openings.failed(serial, now) {
            self.book.opened(&id, false, &mut first);
        }
        self.carry_out(first, now, side);
    }

    /// A time waited for has come: an opening that takes too long is given up, the ports that
    /// are due are opened, and `Ready` is told when the openings at the start take longer than
    /// `ready_by`.
    pub(crate) fn on_time(&mut self, now: Instant, ready_by: Instant, side: &mut impl Side) {
        let mut first = Vec::new();
        if let Some((serial, gave_up)) = self.openings.overdue(now) {
            side.cancel(serial);
            if let Some(id) = gave_up {
                self.book.opened(&id, false, &mut first);
            }
        }
        if ready_by <= now {
            self.book.ready_now(&mut first);
        }
        self.carry_out(first, now, side);
    }

    /// What the PC says now.
    pub(crate) fn looked(&mut self, pc: PcFacts, side: &mut impl Side) {
        self.pc = pc;
        self.tell_troubles(side);
    }

    fn carry_out(&mut self, first: Vec<Do>, now: Instant, side: &mut impl Side) {
        let mut todo = VecDeque::from(first);
        loop {
            while let Some(next) = todo.pop_front() {
                match next {
                    Do::Open(id) => {
                        let at = if self.book.is_ready() {
                            now + SETTLE
                        } else {
                            now
                        };
                        self.openings.ask(id, at);
                    }
                    Do::Close(id) => {
                        if let Some(serial) = self.openings.forget(&id) {
                            side.cancel(serial);
                        }
                        side.close(&id);
                    }
                    Do::Tell(message) => side.tell(message),
                }
            }
            // A port that cannot be started waits for its next try (or is given up), so this
            // ends.
            let Some((serial, id)) = self.openings.start(now) else {
                break;
            };
            if !side.start(serial, &id)
                && let Some(id) = self.openings.failed(serial, now)
            {
                let mut more = Vec::new();
                self.book.opened(&id, false, &mut more);
                todo.extend(more);
            }
        }
        self.tell_troubles(side);
    }

    /// Tells why a keyboard may not show, when that changed since it was last told. Nothing
    /// before `Ready`.
    fn tell_troubles(&mut self, side: &mut impl Side) {
        if !self.book.is_ready() {
            return;
        }
        let now = troubles(&self.pc, &self.book.unopened(), &self.book.heard());
        if now != self.told {
            self.told.clone_from(&now);
            side.tell(MidiMessage::Trouble(now));
        }
    }
}

#[cfg(test)]
mod tests;
