//! What the insert slot being compared needs beside its own marks (the gains
//! and 「切る」 are the slot's, `crate::mixer`): the delay that keeps the sound around it in
//! time while it is heard passed by, and the ring its sound in and out is measured from. One
//! for the whole engine: one slot is compared at a time. Only for listening: an export's
//! engine is never told of a compared slot.

use crate::analysis::{CompareWriter, WatchWriter};

/// The longest delay of an effect the sound around a compared slot is delayed by: 1.36 s at
/// 48 kHz, 0.34 s at 192 kHz. A plugin that delays more is heard passed by early by its delay.
pub const LISTEN_DELAY_FRAMES: usize = 1 << 16;

/// The sound going into the compared slot, kept for as long as its effect delays.
pub(crate) struct ListenDelay {
    left: Box<[f32]>,
    right: Box<[f32]>,
    /// Where the next frame is written.
    at: usize,
    /// Frames written since the slot was compared: an older one is not the slot's.
    filled: usize,
    /// What goes out goes over from the sound as it went in to the delayed sound in a blend of
    /// `blend` frames, once the line holds the slot's sound for the delay; `blend_left` of it
    /// is still to come.
    blend: u32,
    blend_left: u32,
}

impl ListenDelay {
    fn new() -> ListenDelay {
        ListenDelay {
            left: vec![0.0; LISTEN_DELAY_FRAMES].into_boxed_slice(),
            right: vec![0.0; LISTEN_DELAY_FRAMES].into_boxed_slice(),
            at: 0,
            filled: 0,
            blend: 1,
            blend_left: 0,
        }
    }

    /// Another slot is compared, or the stream is new. `fade`: the length of the blend into
    /// the delayed sound.
    pub fn forget(&mut self, fade: u32) {
        self.filled = 0;
        self.blend = fade.max(1);
        self.blend_left = self.blend;
    }

    /// Takes in what goes into the slot, in place: it comes out `delay` frames later. Until
    /// that much has come in since [`ListenDelay::forget`], and for a delay longer than the
    /// line, it comes out as it went in; from there it goes over to the delayed sound in the
    /// blend `forget` was given, as it cannot go back in time at once.
    pub fn run(&mut self, left: &mut [f32], right: &mut [f32], delay: u32) {
        let delay = delay as usize;
        let room = delay < LISTEN_DELAY_FRAMES;
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            let (in_l, in_r) = (*l, *r);
            if room && delay > 0 && self.filled >= delay {
                let from = (self.at + LISTEN_DELAY_FRAMES - delay) % LISTEN_DELAY_FRAMES;
                let (late_l, late_r) = (self.left[from], self.right[from]);
                if self.blend_left > 0 {
                    let w = self.blend_left as f32 / self.blend as f32;
                    *l = late_l + (in_l - late_l) * w;
                    *r = late_r + (in_r - late_r) * w;
                    self.blend_left -= 1;
                } else {
                    (*l, *r) = (late_l, late_r);
                }
            }
            self.left[self.at] = in_l;
            self.right[self.at] = in_r;
            self.at = (self.at + 1) % LISTEN_DELAY_FRAMES;
            self.filled = self.filled.saturating_add(1);
        }
    }
}

/// Handed to every strip's slots; only the compared one uses `delay` and `tap`, only the
/// watched one `watch`.
pub(crate) struct ListenAid {
    pub delay: ListenDelay,
    pub tap: CompareWriter,
    pub watch: WatchWriter,
}

impl ListenAid {
    pub fn new(tap: CompareWriter, watch: WatchWriter) -> ListenAid {
        ListenAid {
            delay: ListenDelay::new(),
            tap,
            watch,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_delay_line_gives_back_what_went_in_that_many_frames_later() {
        let mut d = ListenDelay::new();
        d.forget(4);
        let mut left: Vec<f32> = (1..=10).map(|i| i as f32).collect();
        let mut right: Vec<f32> = left.iter().map(|x| -x).collect();
        d.run(&mut left, &mut right, 3);
        // Before 3 frames have come in, what comes in goes out; then it goes over to what came
        // in 3 frames before in 4 frames, never back at once.
        assert_eq!(&left[..3], &[1.0, 2.0, 3.0]);
        assert_eq!(&left[3..], &[4.0, 4.25, 4.5, 4.75, 5.0, 6.0, 7.0]);
        assert_eq!(&right[3..5], &[-4.0, -4.25]);
        let mut more = [11.0, 12.0];
        let mut more_r = [0.0, 0.0];
        d.run(&mut more, &mut more_r, 3);
        assert_eq!(more, [8.0, 9.0]);
        // No delay, or one longer than the line: as it went in.
        let mut same = [5.0];
        d.run(&mut same, &mut [0.0], 0);
        assert_eq!(same, [5.0]);
        d.run(&mut same, &mut [0.0], LISTEN_DELAY_FRAMES as u32);
        assert_eq!(same, [5.0]);
        d.forget(4);
        let mut after = [1.0];
        d.run(&mut after, &mut [0.0], 1);
        assert_eq!(
            after,
            [1.0],
            "what came before the slot was compared is not its"
        );
    }
}
