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
    fn reset_silences_it() {
        let sound = Arc::new(MaterialSound::new(vec![1.0; 8], vec![1.0; 8]));
        let mut player = MaterialPlayer::new(sound);
        player.reset();
        let (mut l, mut r) = ([9.0f32; 4], [9.0f32; 4]);
        player.render(&mut l, &mut r);
        assert_eq!((l, r), ([0.0; 4], [0.0; 4]));
    }
}
