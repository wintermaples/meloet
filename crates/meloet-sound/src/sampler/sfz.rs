//! A bank of the regions of an SFZ file (round 14, X6; docs/architecture.md 27-25). Built off
//! the audio thread by `crate::sfz`, which reads the text and the files.
//!
//! Every region goes the way of a SoundFont zone (a [`Shape`]: the volume envelope, the pan,
//! controllers 7, 10 and 11), so nothing new runs on the audio thread. A stereo file is two
//! mono parts, one on each side, as a stereo SF2 sample.

use super::bank::{Region, RoundRobin, SampleBank, SampleData, Trigger};
use super::shape::{EnvShape, FLAT_Q, LfoShape, OPEN_CENTS, Shape};

/// The level a voice with a shape starts from is that of controller 7 at its default (100):
/// this brings the top of the envelope back to the file's own level.
const VOLUME_100: f32 = (127.0 * 127.0) / (100.0 * 100.0);
/// A mono file in the middle is 3 dB down on each side: each side has it as it was.
const MIDDLE: f32 = std::f32::consts::SQRT_2;
/// Voices at once; a stereo region takes two.
const VOICES_MONO: usize = 128;
const VOICES_STEREO: usize = 256;

/// One mono part of a region in the player's units.
pub(crate) struct SfzPart {
    /// The place of its mono file in the list given with it.
    pub sample: u32,
    pub keys: (u8, u8),
    /// 1..=127.
    pub velocities: (u8, u8),
    pub root: u8,
    pub tune_cents: f32,
    /// Cents of pitch per key.
    pub keytrack_cents: f32,
    pub gain_db: f32,
    /// The side of a stereo half (-1 or 1), or 0 for a mono file.
    pub side: f32,
    /// -1..1, the region's own pan.
    pub pan: f32,
    /// -1..1 (SFZ's amp_veltrack / 100).
    pub veltrack: f32,
    /// Frames `start..end` of the part's file.
    pub looped: Option<(usize, usize)>,
    pub loop_until_release: bool,
    /// Plays to its end; the key going up does nothing.
    pub one_shot: bool,
    /// Starts when the key goes up.
    pub release_trigger: bool,
    pub rt_decay_db_per_s: f32,
    /// (turn, turns) counted from 0: of the regions that take turns on the same keys and
    /// velocities, this one plays on turn `turn` of `turns`.
    pub turn: Option<(u32, u32)>,
    /// The bit of its own off group, and the bits of the groups that stop it.
    pub choke_group: u64,
    pub choked_by: u64,
    pub envelope: EnvShape,
}

const STILL: EnvShape = EnvShape {
    delay_s: 0.0,
    attack_s: 0.0,
    hold_s: 0.0,
    decay_s: 1.0,
    sustain: 0.0,
    release_s: 0.01,
    key_hold: 0.0,
    key_decay: 0.0,
};

const NO_LFO: LfoShape = LfoShape {
    delay_s: 0.0,
    hz: 0.0,
};

/// (trigger, keys, velocities, count) of a set of regions that take turns.
type TurnSet = (Trigger, u8, u8, u8, u8, u32);

impl SampleBank {
    /// The bank of an SFZ file. `samples` are mono files as (frames a second, frames); the
    /// caller has checked that every part's file and loop are there.
    pub(crate) fn from_sfz(
        name: String,
        samples: Vec<(f32, Vec<i16>)>,
        parts: Vec<SfzPart>,
    ) -> SampleBank {
        let stereo = parts.iter().any(|p| p.side != 0.0);
        let samples: Vec<SampleData> = samples
            .into_iter()
            .map(|(rate, data)| SampleData {
                rate,
                channels: 1,
                frames: data.len(),
                data,
            })
            .collect();
        let mut sets: Vec<TurnSet> = Vec::new();
        let mut spans = Vec::with_capacity(parts.len());
        let mut regions = Vec::with_capacity(parts.len());
        for p in parts {
            let trigger = if p.release_trigger {
                Trigger::Release
            } else {
                Trigger::Attack
            };
            let round_robin = p.turn.map(|(turn, count)| {
                let id = (
                    trigger,
                    p.keys.0,
                    p.keys.1,
                    p.velocities.0,
                    p.velocities.1,
                    count,
                );
                let group = sets.iter().position(|s| *s == id).unwrap_or_else(|| {
                    sets.push(id);
                    sets.len() - 1
                });
                RoundRobin {
                    index: turn,
                    count,
                    group: group as u32,
                }
            });
            let middle = if p.side == 0.0 { MIDDLE } else { 1.0 };
            spans.push((trigger, p.keys.0, p.keys.1));
            regions.push(Region {
                sample: p.sample,
                vel_lo: p.velocities.0,
                vel_hi: p.velocities.1,
                root: p.root,
                tune_semitones: p.tune_cents / 100.0,
                keytrack: p.keytrack_cents / 100.0,
                gain: 10.0_f32.powf(p.gain_db / 20.0) * VOLUME_100 * middle / 32768.0,
                pan_left: 1.0,
                pan_right: 1.0,
                veltrack: p.veltrack,
                attack_s: 0.0,
                release_s: 0.0,
                rt_decay_db_per_s: p.rt_decay_db_per_s,
                looped: p.looped,
                loop_decay_db_per_s: 0.0,
                one_shot: p.one_shot,
                round_robin,
                choke_group: p.choke_group,
                choked_by: p.choked_by,
                shape: Some(Box::new(Shape {
                    volume: p.envelope,
                    modulation: STILL,
                    mod_to_pitch: 0.0,
                    mod_to_filter: 0.0,
                    vibrato: NO_LFO,
                    vibrato_to_pitch: 0.0,
                    lfo: NO_LFO,
                    lfo_to_pitch: 0.0,
                    lfo_to_filter: 0.0,
                    lfo_to_volume_db: 0.0,
                    filter_cents: OPEN_CENTS,
                    filter_q: FLAT_Q,
                    pan: (p.side + p.pan).clamp(-1.0, 1.0),
                    loop_until_release: p.loop_until_release,
                })),
            });
        }
        let voices = if stereo { VOICES_STEREO } else { VOICES_MONO };
        let mut bank = SampleBank::from_regions(name, voices, true, samples, &spans, regions);
        bank.round_robin_groups = sets.len();
        bank
    }
}
