//! The bound on the keys waiting for the MIDI thread, for an OS that hands keys over on threads
//! of its own (Windows). Past [`WAITING_MOST`] keys are dropped, as the ALSA sequencer drops
//! them past its pool, until the thread takes the mark the first drop sent: then it tells
//! [`crate::MidiMessage::Overrun`], and the keys that were still waiting are dropped too. So
//! every key that reaches the sink before a drop is followed by an `Overrun`, and every key that
//! reaches it after one was let in after that `Overrun`.

use std::sync::atomic::{AtomicU32, Ordering};

/// The keys that may wait, as many as the Linux side asks the sequencer to keep.
pub(crate) const WAITING_MOST: u32 = 2000;

/// The keys waiting, the dropping flag and the generation share one word, so that letting a
/// key in and starting to drop are one step for every thread.
const COUNT: u32 = 0x7fff;
const DROPPING: u32 = 0x8000;
const GENERATION: u32 = 16;

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Admit {
    /// Send the key with this generation, and give it to [`Gate::take`] when it is taken.
    Send(u16),
    /// Drop the key.
    Drop,
    /// Drop the key and send the mark, once, behind every key sent before.
    DropAndMark,
}

#[derive(Default)]
pub(crate) struct Gate {
    state: AtomicU32,
}

impl Gate {
    /// On the thread that has a key.
    pub(crate) fn admit(&self) -> Admit {
        let mut admit = Admit::Drop;
        let _ = (self.state).try_update(Ordering::AcqRel, Ordering::Acquire, |s| {
            if s & DROPPING != 0 {
                admit = Admit::Drop;
                None
            } else if s & COUNT >= WAITING_MOST {
                admit = Admit::DropAndMark;
                Some(s | DROPPING)
            } else {
                admit = Admit::Send((s >> GENERATION) as u16);
                Some(s + 1)
            }
        });
        admit
    }

    /// On the thread that has a key it could not read: the same as a key dropped.
    pub(crate) fn lost(&self) -> bool {
        let before = self.state.fetch_or(DROPPING, Ordering::AcqRel);
        before & DROPPING == 0
    }

    /// The MIDI thread took a key sent with [`Admit::Send`]. `false`: the key was let in before
    /// the last mark was taken, and is dropped.
    pub(crate) fn take(&self, generation: u16) -> bool {
        let before = self.state.fetch_sub(1, Ordering::AcqRel);
        (before >> GENERATION) as u16 == generation
    }

    /// The MIDI thread took the mark: the keys still waiting are dropped, and new keys are let
    /// in again.
    pub(crate) fn mark_taken(&self) {
        (self.state).update(Ordering::AcqRel, Ordering::Acquire, |s| {
            let generation = (s >> GENERATION).wrapping_add(1) << GENERATION;
            generation | (s & COUNT)
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fill(gate: &Gate) -> Vec<u16> {
        (0..WAITING_MOST)
            .map(|_| match gate.admit() {
                Admit::Send(g) => g,
                other => panic!("{other:?}"),
            })
            .collect()
    }

    #[test]
    fn keys_are_let_in_up_to_the_bound_and_then_dropped_with_one_mark() {
        let gate = Gate::default();
        let sent = fill(&gate);
        assert!(sent.iter().all(|&g| g == 0));
        assert_eq!(gate.admit(), Admit::DropAndMark);
        assert_eq!(gate.admit(), Admit::Drop);
        // Taking keys makes room, but the drop goes on until the mark is taken.
        assert!(gate.take(0));
        assert_eq!(gate.admit(), Admit::Drop);
    }

    #[test]
    fn keys_still_waiting_when_the_mark_is_taken_are_dropped_and_new_ones_come_in() {
        let gate = Gate::default();
        fill(&gate);
        assert_eq!(gate.admit(), Admit::DropAndMark);
        // Ten were taken before the mark, which came behind all of them.
        for _ in 0..10 {
            assert!(gate.take(0));
        }
        gate.mark_taken();
        // Room for ten, in the new generation.
        for _ in 0..10 {
            assert_eq!(gate.admit(), Admit::Send(1));
        }
        assert_eq!(gate.admit(), Admit::DropAndMark);
        // The rest of the old generation goes.
        for _ in 10..WAITING_MOST {
            assert!(!gate.take(0));
        }
        for _ in 0..10 {
            assert!(gate.take(1));
        }
    }

    #[test]
    fn a_key_that_could_not_be_read_sends_one_mark() {
        let gate = Gate::default();
        assert_eq!(gate.admit(), Admit::Send(0));
        assert!(gate.lost());
        assert!(!gate.lost());
        assert_eq!(gate.admit(), Admit::Drop);
        gate.mark_taken();
        assert!(!gate.take(0), "the key before the mark was taken after it");
        assert_eq!(gate.admit(), Admit::Send(1));
    }

    #[test]
    fn the_generation_wraps() {
        let gate = Gate::default();
        for _ in 0..=u16::MAX {
            gate.mark_taken();
        }
        assert_eq!(gate.admit(), Admit::Send(0));
        assert!(gate.take(0));
        gate.mark_taken();
        assert_eq!(gate.admit(), Admit::Send(1));
    }
}
