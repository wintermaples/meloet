//! The MIDI clock to outside devices (round 14 X2): 24 clocks a quarter note while the song
//! plays or records (not while counting in), with the song position and Continue (Start from
//! the head) when it starts or jumps, and Stop when it stops. Worked out for every stretch
//! from the tempo map, so a clock lands on its frame without cutting the stretches.

use rtrb::Producer;

use crate::outside::{ClockMessage, OutsideItem};
use meloet_model::TICKS_PER_QUARTER;

/// Ticks from one clock to the next.
pub(crate) const CLOCK_TICKS: u64 = TICKS_PER_QUARTER / 24;
/// The unit of the song position.
const SIXTEENTH: u64 = TICKS_PER_QUARTER / 4;
const MOST_SIXTEENTHS: u64 = 16_383;
/// Stop, the song position and Continue go this long before the clock that follows them: a
/// receiver needs at least 1 ms (MIDI 1.0 Detailed Specification, System Real Time).
const LEAD_US: f64 = 1_000.0;

/// One stretch as the clock sees it.
pub(crate) struct Stretch {
    /// Playing or recording (not counting in).
    pub moving: bool,
    /// The position at its first frame.
    pub tick: f64,
    /// Where the song is after it, if it goes on (no loop, no jump).
    pub end_tick: f64,
    /// When its first frame reaches the ear (CLOCK_MONOTONIC µs).
    pub start_us: f64,
    pub us_per_frame: f64,
}

pub(crate) struct ClockOut {
    ring: Producer<OutsideItem>,
    /// [`crate::EngineCommand::SetMidiClock`].
    on: bool,
    /// The receivers were started and not stopped since.
    running: bool,
    /// The tick of the next clock.
    next: u64,
    /// Where the next stretch starts if the song goes on.
    expect: f64,
    /// When the last clock goes: what comes after it is not put before it.
    last_us: f64,
}

impl ClockOut {
    pub fn new(ring: Producer<OutsideItem>) -> ClockOut {
        ClockOut {
            ring,
            on: false,
            running: false,
            next: 0,
            expect: 0.0,
            last_us: f64::MIN,
        }
    }

    /// [`crate::EngineCommand::SetMidiClock`]. On again (another port): the receivers are
    /// started anew where the song is; the thread stopped the port before.
    pub fn set(&mut self, on: bool) {
        if on {
            self.running = false;
        }
        self.on = on;
    }

    /// Whether [`ClockOut::stretch`] has anything to do.
    pub fn busy(&self) -> bool {
        self.on || self.running
    }

    /// The clocks of one stretch. `frame_of`: the frame, counted from the stretch's first,
    /// where the song reaches a tick, or `None` when that is not in the stretch.
    pub fn stretch(&mut self, s: &Stretch, frame_of: impl Fn(u64) -> Option<u64>) {
        let wanted = self.on && s.moving;
        let jumped = (s.tick - self.expect).abs() > 1.0;
        let lead_us = (s.start_us - LEAD_US).max(self.last_us);
        if self.running && (!wanted || jumped) {
            self.send(&[ClockMessage::Stop], lead_us);
            self.running = false;
        }
        if !wanted {
            return;
        }
        if !self.running {
            // A receiver can only be put on a sixteenth: it waits for the first one ahead.
            let sixteenths = (s.tick / SIXTEENTH as f64 - 1e-6).ceil().max(0.0) as u64;
            self.next = sixteenths * SIXTEENTH;
            if sixteenths == 0 {
                self.send(&[ClockMessage::Start], lead_us);
            } else {
                let at = sixteenths.min(MOST_SIXTEENTHS) as u16;
                let start = [ClockMessage::SongPosition(at), ClockMessage::Continue];
                self.send(&start, lead_us);
            }
            self.running = true;
        }
        while let Some(frame) = frame_of(self.next) {
            let at = s.start_us + frame as f64 * s.us_per_frame;
            self.send(&[ClockMessage::Clock], at);
            self.last_us = at;
            self.next += CLOCK_TICKS;
        }
        self.expect = s.end_tick;
    }

    fn send(&mut self, messages: &[ClockMessage], at: f64) {
        // A full ring loses them: the reader is behind by seconds.
        for &m in messages {
            let _ = self.ring.push(OutsideItem::Clock(m));
        }
        let _ = self.ring.push(OutsideItem::At(at));
    }
}
