//! Round 14 X3: the trial of a material of the shelf (a loop or a one-shot of the person's
//! own folders), played once on the engine's sample seat. The core reads the file, brings it
//! to the engine's rate and to the song's tempo on a thread of its own; this only plays what
//! it made, from its first frame to its last.

use std::sync::Arc;

use meloet_engine::{Instrument, InstrumentEvent};

/// The audio of a trial, at the engine's rate, as it is to be heard.
#[derive(Default, PartialEq)]
pub struct MaterialSound {
    pub left: Box<[f32]>,
    pub right: Box<[f32]>,
}

impl std::fmt::Debug for MaterialSound {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "MaterialSound({} frames)", self.frames())
    }
}

impl MaterialSound {
    /// `right` as long as `left`: a shorter one is filled with silence.
    pub fn new(left: Vec<f32>, mut right: Vec<f32>) -> MaterialSound {
        right.resize(left.len(), 0.0);
        MaterialSound {
            left: left.into_boxed_slice(),
            right: right.into_boxed_slice(),
        }
    }

    pub fn frames(&self) -> usize {
        self.left.len()
    }
}

/// Plays a [`MaterialSound`] once. Keys and controllers are passed over.
pub struct MaterialPlayer {
    sound: Arc<MaterialSound>,
    at: usize,
}

impl MaterialPlayer {
    pub fn new(sound: Arc<MaterialSound>) -> MaterialPlayer {
        MaterialPlayer { sound, at: 0 }
    }
}

impl Instrument for MaterialPlayer {
    fn prepare(&mut self, _sample_rate: f32, _max_frames: usize) {}

    fn event(&mut self, _ev: InstrumentEvent) {}

    fn render(&mut self, left: &mut [f32], right: &mut [f32]) {
        let frames = left.len().min(right.len());
        let sound = &*self.sound;
        let end = sound.frames().min(sound.right.len());
        let from = self.at.min(end);
        let n = (end - from).min(frames);
        left[..n].copy_from_slice(&sound.left[from..from + n]);
        right[..n].copy_from_slice(&sound.right[from..from + n]);
        left[n..frames].fill(0.0);
        right[n..frames].fill(0.0);
        self.at = from + n;
    }

    fn reset(&mut self) {
        self.at = self.sound.frames();
    }
}

/// Plays a [`MaterialSound`] again and again from its head (round 14 E12, the ear-copy
/// desk), until it is reset. Keys and controllers are passed over.
pub struct MaterialLoop {
    sound: Arc<MaterialSound>,
    at: usize,
    stopped: bool,
}

impl MaterialLoop {
    pub fn new(sound: Arc<MaterialSound>) -> MaterialLoop {
        MaterialLoop {
            sound,
            at: 0,
            stopped: false,
        }
    }
}

impl Instrument for MaterialLoop {
    fn prepare(&mut self, _sample_rate: f32, _max_frames: usize) {}

    fn event(&mut self, _ev: InstrumentEvent) {}

    fn render(&mut self, left: &mut [f32], right: &mut [f32]) {
        let frames = left.len().min(right.len());
        let sound = &*self.sound;
        let end = sound.frames().min(sound.right.len());
        let mut done = 0;
        while !self.stopped && end > 0 && done < frames {
            if self.at >= end {
                self.at = 0;
            }
            let n = (end - self.at).min(frames - done);
            left[done..done + n].copy_from_slice(&sound.left[self.at..self.at + n]);
            right[done..done + n].copy_from_slice(&sound.right[self.at..self.at + n]);
            self.at += n;
            done += n;
        }
        left[done..frames].fill(0.0);
        right[done..frames].fill(0.0);
    }

    fn reset(&mut self) {
        self.stopped = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plays_the_sound_once_and_then_silence() {
        let sound = Arc::new(MaterialSound::new(
            (1..=5).map(|v| v as f32).collect(),
            vec![-1.0, -2.0],
        ));
        let mut player = MaterialPlayer::new(sound);
        let (mut l, mut r) = ([9.0f32; 3], [9.0f32; 3]);
        player.render(&mut l, &mut r);
        assert_eq!((l, r), ([1.0, 2.0, 3.0], [-1.0, -2.0, 0.0]));
        player.render(&mut l, &mut r);
        assert_eq!((l, r), ([4.0, 5.0, 0.0], [0.0; 3]));
        player.render(&mut l, &mut r);
        assert_eq!((l, r), ([0.0; 3], [0.0; 3]));
    }

    #[test]
    fn a_loop_starts_again_from_its_head_until_it_is_reset() {
        let sound = Arc::new(MaterialSound::new(
            vec![1.0, 2.0, 3.0],
            vec![-1.0, -2.0, -3.0],
        ));
        let mut player = MaterialLoop::new(sound);
        let (mut l, mut r) = ([9.0f32; 7], [9.0f32; 7]);
        player.render(&mut l, &mut r);
        assert_eq!(l, [1.0, 2.0, 3.0, 1.0, 2.0, 3.0, 1.0]);
        assert_eq!(r, [-1.0, -2.0, -3.0, -1.0, -2.0, -3.0, -1.0]);
        let (mut l, mut r) = ([9.0f32; 2], [9.0f32; 2]);
        player.render(&mut l, &mut r);
        assert_eq!(l, [2.0, 3.0]);
        player.reset();
        player.render(&mut l, &mut r);
        assert_eq!((l, r), ([0.0; 2], [0.0; 2]));
        let mut empty = MaterialLoop::new(Arc::new(MaterialSound::default()));
        let (mut l, mut r) = ([9.0f32; 3], [9.0f32; 3]);
        empty.render(&mut l, &mut r);
        assert_eq!((l, r), ([0.0; 3], [0.0; 3]));
    }

    #[test]
    fn reset_silences_it() {
        let sound = Arc::new(MaterialSound::new(vec![1.0; 8], vec![1.0; 8]));
        let mut player = MaterialPlayer::new(sound);
        player.reset();
        let (mut l, mut r) = ([9.0f32; 4], [9.0f32; 4]);
        player.render(&mut l, &mut r);
        assert_eq!((l, r), ([0.0; 4], [0.0; 4]));
    }
}
