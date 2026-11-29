//! Round 13 P3, the reference track: a file heard in place of the song while the song plays,
//! made as loud as the song (docs/spec/3-bands.md, P3). Its audio comes as a vocal track's
//! does, on a ring of its own that the read-ahead thread fills ([`REFERENCE_SEAT`]), with one
//! clip from the song's head. The song goes on being rendered under it, so going back to the
//! song is at once. Only for listening: an export's engine is never told of it.

use crate::clipplay::{ClipPlayer, StreamCtx, StreamNow};

use super::Mono;

/// The seat the reference's ring and clip are on, in [`super::EngineCommand::SetStream`],
/// [`super::EngineCommand::SetClips`] and the read-ahead thread's wants. No track has it.
pub const REFERENCE_SEAT: usize = (u32::MAX - 1) as usize;

/// The most the reference is turned up by, linear (+24 dB).
pub const REFERENCE_GAIN_MAX: f32 = 15.848_932;

/// The longest the master's inserts may hold the song back by and the reference still waits
/// for it.
const DELAY_S: f32 = 1.0;

/// What [`Reference::finish`] found for the piece.
#[derive(Clone, Copy)]
pub(super) struct Finished {
    /// The output is a blend of the song and the reference (and not the song alone).
    pub heard: bool,
    /// The reference's frames go to the analysis ring.
    pub written: bool,
}

pub(super) struct Reference {
    pub clips: ClipPlayer,
    /// The toggle (`SetReference`).
    on: bool,
    /// How much of what is heard is the reference: 0 the song, 1 the reference.
    mix: f32,
    gain: f32,
    gain_target: f32,
    /// How far `gain` moves in a frame on its way to `gain_target`.
    gain_step: f32,
    /// The reference over the piece, as it is heard (`finish`).
    pub left: Box<[f32]>,
    pub right: Box<[f32]>,
    delay: Delay,
    /// Frames of silence the delay line still takes before nothing of the last file is in it.
    flush: usize,
    /// The song counts as playing (`finish`): it plays, or stopped less than the master's
    /// delay ago, so what is heard turns back to the song where the song stopped.
    playing: bool,
    /// Frames the song still counts as playing for after it stops.
    held: u32,
}

impl Reference {
    pub fn new(max_frames: usize, sample_rate: u32) -> Reference {
        Reference {
            clips: ClipPlayer::new(),
            on: false,
            mix: 0.0,
            gain: 1.0,
            gain_target: 1.0,
            gain_step: 0.0,
            left: vec![0.0; max_frames].into_boxed_slice(),
            right: vec![0.0; max_frames].into_boxed_slice(),
            delay: Delay::new(sample_rate),
            flush: 0,
            playing: false,
            held: 0,
        }
    }

    /// Outside the audio thread, as `Engine::prepare`.
    pub fn prepare(&mut self, sample_rate: u32) {
        self.clips.rest();
        self.mix = 0.0;
        self.gain = self.gain_target;
        if self.delay.rate != sample_rate {
            self.delay = Delay::new(sample_rate);
        } else {
            self.delay.clear();
        }
        self.flush = 0;
        self.playing = false;
        self.held = 0;
    }

    /// `gain` is linear, and goes there over `ramp` frames; one that is not a number leaves
    /// the gain as it was.
    pub fn set(&mut self, on: bool, gain: f32, ramp: u32) {
        self.on = on;
        if gain.is_finite() {
            self.gain_target = gain.clamp(0.0, REFERENCE_GAIN_MAX);
        }
        if self.mix == 0.0 {
            // Not heard: nothing to move smoothly.
            self.gain = self.gain_target;
        }
        self.gain_step = (self.gain_target - self.gain) / ramp.max(1) as f32;
    }

    /// Over the stretch `from..to` of the piece: the reference's audio from its ring, always
    /// read so that it is ready the moment it is wanted.
    pub fn render(&mut self, from: usize, to: usize, now: Option<StreamNow>, ctx: &mut StreamCtx) {
        let (left, right) = (&mut self.left[from..to], &mut self.right[from..to]);
        left.fill(0.0);
        right.fill(0.0);
        if self.clips.is_active() {
            ctx.now = now;
            // Late frames are not the song's: they are not counted with its vocal tracks.
            self.clips.render(left, right, true, ctx);
        }
    }

    /// After the master's inserts, over the piece's first `frames`: the reference is held back
    /// by what holds the song back (`ear`), turned to its gain and mixed to mono as the song
    /// is (`mono`, a copy of the song's before its own `mix`). `playing`: the song plays (not
    /// counting in, not recording).
    pub fn finish(
        &mut self,
        frames: usize,
        ear: u32,
        (mut mono, mono_step): (Mono, f32),
        fade: u32,
        playing: bool,
    ) -> Finished {
        self.playing = playing || self.held > 0;
        self.held = if playing {
            ear
        } else {
            self.held.saturating_sub(frames as u32)
        };
        let target = self.target();
        let heard = target > 0.0 || self.mix > 0.0;
        let silent = Finished {
            heard: false,
            written: false,
        };
        if self.clips.is_active() || heard {
            self.flush = self.delay.frames.len();
        } else if self.flush == 0 {
            return silent;
        } else {
            self.flush = self.flush.saturating_sub(frames);
        }
        let (left, right) = (&mut self.left[..frames], &mut self.right[..frames]);
        // Also while off: what the line holds is ready the moment the toggle is turned on.
        self.delay.run(left, right, ear, fade);
        if !self.on && !heard {
            return silent;
        }
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            if self.gain != self.gain_target {
                self.gain += self.gain_step;
                let past = if self.gain_step > 0.0 {
                    self.gain >= self.gain_target
                } else {
                    self.gain <= self.gain_target
                };
                if past {
                    self.gain = self.gain_target;
                }
            }
            let (a, b) = (*l * self.gain, *r * self.gain);
            (*l, *r) = if a.is_finite() && b.is_finite() {
                (a, b)
            } else {
                (0.0, 0.0)
            };
        }
        mono.mix(left, right, mono_step);
        Finished {
            heard,
            written: self.on,
        }
    }

    fn target(&self) -> f32 {
        if self.on && self.playing && self.clips.is_active() {
            1.0
        } else {
            0.0
        }
    }

    /// The share of the reference in what is heard at the next frame, on its way to the
    /// target over 10 ms (`fade`).
    pub fn next_mix(&mut self, fade: u32) -> f32 {
        let target = self.target();
        let step = 1.0 / fade.max(1) as f32;
        self.mix = if self.mix < target {
            (self.mix + step).min(target)
        } else {
            (self.mix - step).max(target)
        };
        self.mix
    }
}

/// Holds the reference back by as many frames as the master's inserts hold the song; when that
/// changes, the old place goes over to the new one in 10 ms.
struct Delay {
    rate: u32,
    frames: Box<[[f32; 2]]>,
    /// Where the next frame goes.
    at: usize,
    delay: u32,
    /// The delay before the last change, while it goes over.
    old: u32,
    blend_left: u32,
    blend: u32,
}

impl Delay {
    fn new(rate: u32) -> Delay {
        let length = ((DELAY_S * rate as f32) as usize).max(1) + 1;
        Delay {
            rate,
            frames: vec![[0.0; 2]; length].into_boxed_slice(),
            at: 0,
            delay: 0,
            old: 0,
            blend_left: 0,
            blend: 1,
        }
    }

    fn clear(&mut self) {
        self.frames.fill([0.0; 2]);
        self.blend_left = 0;
    }

    fn tap(&self, back: u32) -> [f32; 2] {
        let length = self.frames.len();
        self.frames[(self.at + length - back as usize) % length]
    }

    fn run(&mut self, left: &mut [f32], right: &mut [f32], want: u32, fade: u32) {
        let want = want.min(self.frames.len() as u32 - 1);
        // One change at a time: the next waits until the one before has gone over.
        if want != self.delay && self.blend_left == 0 {
            self.old = self.delay;
            self.delay = want;
            self.blend = fade.max(1);
            self.blend_left = self.blend;
        }
        // Written always, so that a delay that grows finds what came before it.
        let length = self.frames.len();
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            self.frames[self.at] = [*l, *r];
            let mut out = self.tap(self.delay);
            if self.blend_left > 0 {
                let old = self.tap(self.old);
                let w = self.blend_left as f32 / self.blend as f32;
                out = [
                    out[0] + (old[0] - out[0]) * w,
                    out[1] + (old[1] - out[1]) * w,
                ];
                self.blend_left -= 1;
            }
            (*l, *r) = (out[0], out[1]);
            self.at = (self.at + 1) % length;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_delay_holds_back_and_goes_over_smoothly() {
        let mut delay = Delay::new(1_000);
        let mut left: Vec<f32> = (1..=10).map(|i| i as f32).collect();
        let mut right = left.clone();
        delay.run(&mut left, &mut right, 3, 4);
        // Going from 0 to 3 frames back: the old place (the frame itself) fades out.
        assert_eq!(left[0], 1.0);
        assert!((left[4] - 2.0).abs() < 1e-6, "{left:?}");
        assert_eq!(left[9], 7.0);
        let mut left: Vec<f32> = (11..=14).map(|i| i as f32).collect();
        let mut right = left.clone();
        delay.run(&mut left, &mut right, 3, 4);
        assert_eq!(left, [8.0, 9.0, 10.0, 11.0]);
    }

    #[test]
    fn a_delay_that_changes_again_while_going_over_waits_and_never_jumps() {
        let mut delay = Delay::new(1_000);
        let mut out = Vec::new();
        let mut at = 0u32;
        for (frames, want) in [(10u32, 0u32), (2, 4), (8, 8), (20, 8)] {
            let mut left: Vec<f32> = (at..at + frames).map(|i| i as f32).collect();
            let mut right = left.clone();
            delay.run(&mut left, &mut right, want, 8);
            out.extend(left);
            at += frames;
        }
        // A ramp held back by more and more: it slows down, and never goes back.
        for pair in out.windows(2) {
            let step = pair[1] - pair[0];
            assert!((0.0..=1.0).contains(&step), "{out:?}");
        }
        assert_eq!(out[out.len() - 1], (at - 1 - 8) as f32);
    }

    #[test]
    fn a_gain_that_is_no_number_is_not_taken() {
        let mut reference = Reference::new(64, 48_000);
        reference.set(true, 0.5, 960);
        reference.set(true, f32::NAN, 960);
        assert_eq!(reference.gain_target, 0.5);
        reference.set(true, 1.0e9, 960);
        assert_eq!(reference.gain_target, REFERENCE_GAIN_MAX);
    }
}
