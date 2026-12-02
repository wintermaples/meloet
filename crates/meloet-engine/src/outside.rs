//! A track whose sound is made outside meloet (round 14 X2): its events go into a ring that
//! another thread reads and sends to a MIDI port at the times written with them.

use rtrb::{Consumer, Producer, RingBuffer};

use crate::instrument::{Instrument, InstrumentEvent};

/// How many items a ring of an outside instrument or of the clock holds.
pub const OUTSIDE_RING: usize = 4096;

/// What the clock sends ([`crate::EngineCommand::SetMidiClock`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClockMessage {
    /// One of 24 a quarter note.
    Clock,
    Start,
    Continue,
    Stop,
    /// In sixteenth notes, 0..=16383.
    SongPosition(u16),
}

/// An item of the ring, in order.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum OutsideItem {
    /// Waits, with the ones after it, for the next `At`.
    Event(InstrumentEvent),
    Clock(ClockMessage),
    /// What waits goes out at this time (CLOCK_MONOTONIC µs).
    At(f64),
    /// A key of a keyboard: goes out at once, by itself.
    Played(InstrumentEvent),
    /// What waits is dropped, and everything sounding outside is let go at once.
    Reset,
}

/// A ring for an [`Outside`] (or the clock's, `EngineHandle::take_clock_out`): the audio
/// thread writes, another thread reads.
pub fn outside_ring() -> (Producer<OutsideItem>, OutsideReader) {
    let (tx, rx) = RingBuffer::new(OUTSIDE_RING);
    (tx, OutsideReader(rx))
}

/// The reading end of a ring of [`OutsideItem`]s.
pub struct OutsideReader(pub(crate) Consumer<OutsideItem>);

impl OutsideReader {
    pub fn pop(&mut self) -> Option<OutsideItem> {
        self.0.pop().ok()
    }

    /// The writer is gone (the instrument was dropped): nothing comes after what is here.
    pub fn is_abandoned(&self) -> bool {
        self.0.is_abandoned()
    }
}

/// The instrument of a track whose sound is an outside device: silent here. Its notes are
/// read ahead by its `early` (its [`Instrument::latency`]), and go out that much before the
/// song reaches the ear.
pub struct Outside {
    ring: Producer<OutsideItem>,
    early_ms: f32,
    early_frames: u32,
    /// Events were written since the last time.
    open: bool,
}

impl Outside {
    /// `early_ms`: how much earlier than the song the outside device is to be told.
    pub fn new(ring: Producer<OutsideItem>, early_ms: f32) -> Outside {
        Outside {
            ring,
            early_ms: early_ms.max(0.0),
            early_frames: 0,
            open: false,
        }
    }

    fn push(&mut self, item: OutsideItem) {
        // A full ring loses the item: the reader is behind by seconds, and nothing on the
        // audio thread may wait for it.
        let _ = self.ring.push(item);
    }
}

impl Instrument for Outside {
    fn prepare(&mut self, sample_rate: f32, _max_frames: usize) {
        self.early_frames = (self.early_ms * sample_rate / 1000.0).round() as u32;
    }

    fn event(&mut self, ev: InstrumentEvent) {
        self.push(OutsideItem::Event(ev));
        self.open = true;
    }

    fn played(&mut self, ev: InstrumentEvent) {
        self.push(OutsideItem::Played(ev));
    }

    fn render(&mut self, left: &mut [f32], right: &mut [f32]) {
        left.fill(0.0);
        right.fill(0.0);
    }

    fn reset(&mut self) {
        self.push(OutsideItem::Reset);
        self.open = false;
    }

    fn asks_ahead(&self) -> bool {
        true
    }

    fn ask_at(&mut self, _frames: usize, send_us: f64) {
        if self.open {
            self.push(OutsideItem::At(send_us));
            self.open = false;
        }
    }

    fn latency(&self) -> u32 {
        self.early_frames
    }
}
