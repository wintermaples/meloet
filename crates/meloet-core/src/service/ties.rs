//! The keyboard knobs on the MIDI thread: which control changes are tied, or
//! wanted for a tie, and the newest value of each for the core thread. Only atomics: the MIDI
//! thread never waits, and many turns of a knob while the core is busy are one `Msg::Knobs`.
//!
//! A control change that is the knobs' reaches nothing else: not the instrument (so not a
//! recording), not the held pedals of the telemetry, not the screen's key events.

use std::sync::atomic::Ordering::{AcqRel, Acquire, Relaxed, Release};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU16, AtomicU64};

use meloet_model::ties::{CHANNELS, MAX_KNOB_CC};

/// Every channel and number.
const KNOBS: usize = CHANNELS as usize * 128;
pub(super) const WORDS: usize = KNOBS / 64;
const NO_KNOB: u16 = u16::MAX;

/// Which knobs are tied: one bit for each channel and number.
pub(super) type TiedBits = [u64; WORDS];

pub(super) fn knob_index(channel: u8, cc: u8) -> usize {
    usize::from(channel % CHANNELS) * 128 + usize::from(cc & 0x7f)
}

fn knob_of(index: usize) -> (u8, u8) {
    ((index / 128) as u8, (index % 128) as u8)
}

/// The bits of `knobs` (channel, number).
pub(super) fn tied_bits(knobs: impl IntoIterator<Item = (u8, u8)>) -> TiedBits {
    let mut bits = [0; WORDS];
    for (channel, cc) in knobs {
        let i = knob_index(channel, cc);
        bits[i / 64] |= 1 << (i % 64);
    }
    bits
}

/// What came from the knobs since the core thread last looked.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Turned {
    /// The first knob turned while a tie was wanted: channel and number.
    pub(super) learned: Option<(u8, u8)>,
    /// The newest value of each tied knob that moved: channel, number, value.
    pub(super) moved: Vec<(u8, u8, u8)>,
}

pub(super) struct KnobWatch {
    learning: AtomicBool,
    tied: [AtomicU64; WORDS],
    /// The newest value of each knob not read yet, plus 1; 0 when none waits.
    values: [AtomicU8; KNOBS],
    /// `knob_index` of the first knob turned while learning, or `NO_KNOB`.
    learned: AtomicU16,
    /// A `Msg::Knobs` is on its way and not read yet.
    told: AtomicBool,
}

impl Default for KnobWatch {
    fn default() -> Self {
        Self {
            learning: AtomicBool::new(false),
            tied: std::array::from_fn(|_| AtomicU64::new(0)),
            values: std::array::from_fn(|_| AtomicU8::new(0)),
            learned: AtomicU16::new(NO_KNOB),
            told: AtomicBool::new(false),
        }
    }
}

impl KnobWatch {
    /// On the MIDI thread, for a control change. `None`: not the knobs', it goes on as
    /// before. `Some(tell)`: the knobs keep it, and with `tell` the core thread is to get a
    /// `Msg::Knobs`. `release`: it lets go of a pedal or the wheel its keyboard holds; that is
    /// no knob turned for a tie, and goes on to the instrument.
    pub(super) fn saw(&self, channel: u8, cc: u8, value: u8, release: bool) -> Option<bool> {
        if cc > MAX_KNOB_CC {
            return None;
        }
        let i = knob_index(channel, cc);
        if self.tied[i / 64].load(Relaxed) & (1 << (i % 64)) != 0 {
            self.values[i].store(value.min(127) + 1, Release);
        } else if self.learning.load(Relaxed) && !release {
            let _ = (self.learned).compare_exchange(NO_KNOB, i as u16, Release, Relaxed);
        } else {
            return None;
        }
        Some(!self.told.swap(true, AcqRel))
    }

    /// On the core thread, for a `Msg::Knobs`. What comes after this is told again.
    pub(super) fn take(&self) -> Turned {
        self.told.swap(false, AcqRel);
        let learned = match self.learned.swap(NO_KNOB, Acquire) {
            NO_KNOB => None,
            i => Some(knob_of(usize::from(i))),
        };
        let mut moved = Vec::new();
        for (i, value) in self.values.iter().enumerate() {
            if value.load(Relaxed) != 0 {
                let v = value.swap(0, Acquire);
                if v != 0 {
                    let (channel, cc) = knob_of(i);
                    moved.push((channel, cc, v - 1));
                }
            }
        }
        Turned { learned, moved }
    }

    /// On the core thread, after each input: the knobs tied now, and whether the next knob
    /// turned is wanted for a tie.
    pub(super) fn publish(&self, learning: bool, tied: &TiedBits) {
        for (word, bits) in self.tied.iter().zip(tied) {
            word.store(*bits, Relaxed);
        }
        self.learning.store(learning, Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tied_knob_is_kept_and_its_newest_value_read_once() {
        let watch = KnobWatch::default();
        assert_eq!(watch.saw(0, 21, 10, false), None, "nothing is tied yet");
        watch.publish(false, &tied_bits([(0, 21), (15, 119)]));
        assert_eq!(
            watch.saw(0, 21, 10, false),
            Some(true),
            "the first tells the core"
        );
        assert_eq!(
            watch.saw(0, 21, 30, false),
            Some(false),
            "the next waits for it"
        );
        assert_eq!(watch.saw(15, 119, 127, false), Some(false));
        assert_eq!(watch.saw(1, 21, 5, false), None, "another channel");
        assert_eq!(watch.saw(0, 123, 0, false), None, "never a knob");
        assert_eq!(
            watch.take(),
            Turned {
                learned: None,
                moved: vec![(0, 21, 30), (15, 119, 127)],
            }
        );
        assert_eq!(watch.take(), Turned::default());
        assert_eq!(
            watch.saw(0, 21, 0, false),
            Some(true),
            "told again after a read"
        );
        assert_eq!(watch.take().moved, [(0, 21, 0)]);
    }

    #[test]
    fn while_learning_the_first_knob_turned_is_kept() {
        let watch = KnobWatch::default();
        watch.publish(true, &[0; WORDS]);
        assert_eq!(watch.saw(3, 74, 64, false), Some(true));
        assert_eq!(
            watch.saw(0, 1, 2, false),
            Some(false),
            "kept from the instrument"
        );
        assert_eq!(watch.saw(0, 120, 0, false), None);
        let turned = watch.take();
        assert_eq!(turned.learned, Some((3, 74)));
        assert!(turned.moved.is_empty(), "the knob that ties moves nothing");
        watch.publish(false, &tied_bits([(3, 74)]));
        assert_eq!(watch.saw(0, 1, 2, false), None);
        assert_eq!(watch.saw(3, 74, 70, false), Some(true));
    }
}
