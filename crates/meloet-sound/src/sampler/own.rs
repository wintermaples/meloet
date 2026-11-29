//! A bank made of a piece of the song's own audio (round 14, E4; docs/architecture.md 27-12):
//! one sound on every key, or slices on keys from `FIRST_SLICE_KEY` up. Built off the audio
//! thread from the piece in memory; every change of the form builds a new bank.
//!
//! The regions go the way of a SoundFont zone (a [`Shape`]: attack, decay, sustain and
//! release), so a stereo piece is two mono regions, one on each side, as a stereo SF2 sample.

use meloet_model::sampler::FIRST_SLICE_KEY;
use meloet_model::{KeysForm, SamplerForm, SlicesForm};

use super::bank::{Region, SampleBank, SampleData, Trigger};
use super::shape::{EnvShape, FLAT_Q, LfoShape, OPEN_CENTS, Shape};

/// Notes at once; a stereo piece takes two voices for each.
const NOTES: usize = 32;
/// Faded in at the head of a slice and out at the end of a piece that does not loop, so
/// that a cut does not click.
const FADE_IN_S: f32 = 0.001;
const FADE_OUT_S: f32 = 0.004;
/// The end of a loop is faded into what comes before its start, so the turn is smooth.
const LOOP_CROSSFADE_S: f32 = 0.010;
/// The level a voice of a SoundFont zone starts from is that of controller 7 at its
/// default (100): this brings the top of the envelope back to the piece's own level.
const VOLUME_100: f32 = (127.0 * 127.0) / (100.0 * 100.0);
/// Equal power puts a sound in the middle 3 dB down on each side: a mono piece is that much
/// louder, so each side has it as it was.
const MIDDLE: f32 = std::f32::consts::SQRT_2;
/// Decay and release fall in a straight line in dB over this range ([`EnvShape`]).
const RANGE_DB: f32 = 96.0;

/// The piece a sound is made of, at the file's own rate. Stereo is interleaved.
#[derive(Debug, Clone, PartialEq)]
pub struct OwnAudio {
    pub sample_rate: u32,
    /// 1 or 2.
    pub channels: u8,
    pub data: Vec<i16>,
}

impl OwnAudio {
    pub fn frames(&self) -> usize {
        self.data.len() / usize::from(self.channels.clamp(1, 2))
    }

    /// One channel of frames `from..to`, the ends kept inside the piece.
    fn channel(&self, channel: usize, from: u64, to: u64) -> Vec<i16> {
        let n = usize::from(self.channels.clamp(1, 2));
        let frames = self.frames();
        let (from, to) = ((from as usize).min(frames), (to as usize).min(frames));
        (from..to.max(from))
            .map(|f| self.data[f * n + channel])
            .collect()
    }
}

/// How far down the envelope stays for a level of `percent`, as a share of [`RANGE_DB`].
fn fall_of(percent: u8) -> f32 {
    if percent == 0 {
        1.0
    } else {
        (-20.0 * (f32::from(percent) / 100.0).log10() / RANGE_DB).clamp(0.0, 1.0)
    }
}

/// The envelope of the keys form: the decay reaches the sustain level in `decay_ms` and the
/// release goes from there to silence in `release_ms` (the envelope counts both over the
/// whole range).
fn keys_envelope(k: &KeysForm) -> EnvShape {
    let fall = fall_of(k.sustain);
    let s = |ms: u32| ms as f32 / 1000.0;
    EnvShape {
        delay_s: 0.0,
        attack_s: s(k.attack_ms),
        hold_s: 0.0,
        decay_s: if fall > 0.0 {
            s(k.decay_ms) / fall
        } else {
            1.0
        },
        sustain: fall,
        release_s: if fall < 1.0 {
            s(k.release_ms) / (1.0 - fall)
        } else {
            s(k.release_ms)
        },
        key_hold: 0.0,
        key_decay: 0.0,
    }
}

/// A slice plays whole at the top of its envelope.
const SLICE_ENVELOPE: EnvShape = EnvShape {
    delay_s: 0.0,
    attack_s: 0.0,
    hold_s: 0.0,
    decay_s: 1.0,
    sustain: 0.0,
    release_s: 0.01,
    key_hold: 0.0,
    key_decay: 0.0,
};

const STILL: EnvShape = EnvShape {
    sustain: 1.0,
    ..SLICE_ENVELOPE
};

const NO_LFO: LfoShape = LfoShape {
    delay_s: 0.0,
    hz: 0.0,
};

fn shape(volume: EnvShape, pan: f32) -> Box<Shape> {
    Box::new(Shape {
        volume,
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
        pan,
        loop_until_release: false,
    })
}

fn fade_in(data: &mut [i16], frames: usize) {
    let n = frames.min(data.len() / 4);
    for (i, x) in data[..n].iter_mut().enumerate() {
        *x = (f32::from(*x) * (i as f32 / n as f32)) as i16;
    }
}

fn fade_out(data: &mut [i16], frames: usize) {
    let n = frames.min(data.len() / 4);
    let len = data.len();
    for (i, x) in data[len - n..].iter_mut().enumerate() {
        *x = (f32::from(*x) * ((n - 1 - i) as f32 / n as f32)) as i16;
    }
}

/// The frames before the loop's end go over into the ones before its start, so the frame
/// after the end (the start) follows the last one smoothly.
fn crossfade_loop(data: &mut [i16], (start, end): (usize, usize), frames: usize) {
    let n = frames.min((end - start) / 2).min(start);
    for k in 0..n {
        let w = (k + 1) as f32 / (n + 1) as f32;
        let (to, from) = (end - n + k, start - n + k);
        data[to] = (f32::from(data[to]) * (1.0 - w) + f32::from(data[from]) * w).round() as i16;
    }
}

/// The parts of the bank: their frames of the piece, keys, root, whether they are let go of
/// with their key, a loop inside them and the envelope.
struct Part {
    from: u64,
    to: u64,
    keys: (u8, u8),
    root: u8,
    keytrack: f32,
    one_shot: bool,
    looped: Option<(usize, usize)>,
    volume: EnvShape,
}

fn keys_part(k: &KeysForm) -> Part {
    Part {
        from: k.start,
        to: k.end,
        keys: (0, 127),
        root: k.root,
        keytrack: 1.0,
        one_shot: false,
        looped: (k.looped).map(|(a, b)| ((a - k.start) as usize, (b - k.start) as usize)),
        volume: keys_envelope(k),
    }
}

fn slice_parts(s: &SlicesForm, frames: u64) -> Vec<Part> {
    (0..s.cuts.len())
        .filter_map(|i| {
            let (from, to) = s.slice(i, frames)?;
            let key = FIRST_SLICE_KEY.checked_add(i as u8).filter(|k| *k <= 127)?;
            Some(Part {
                from,
                to,
                keys: (key, key),
                root: key,
                keytrack: 0.0,
                one_shot: true,
                looped: None,
                volume: SLICE_ENVELOPE,
            })
        })
        .collect()
}

impl SampleBank {
    /// The bank of a sound of the song's audio: `audio` is its piece, `form` what is done
    /// with it (checked by `SamplerRef::is_valid`; values out of the piece are kept inside).
    pub fn from_own(name: &str, audio: &OwnAudio, form: &SamplerForm) -> SampleBank {
        let frames = audio.frames() as u64;
        let parts = match form {
            SamplerForm::Keys(k) if frames >= meloet_model::sampler::MIN_FRAMES => {
                vec![keys_part(&k.tidied(frames))]
            }
            SamplerForm::Keys(_) => Vec::new(),
            SamplerForm::Slices(s) => slice_parts(s, frames),
        };
        let rate = audio.sample_rate.max(1) as f32;
        let channels = usize::from(audio.channels.clamp(1, 2));
        let pans: &[f32] = if channels == 2 { &[-1.0, 1.0] } else { &[0.0] };
        let level = VOLUME_100 * if channels == 2 { 1.0 } else { MIDDLE } / 32768.0;
        let mut samples = Vec::with_capacity(parts.len() * channels);
        let mut spans = Vec::with_capacity(parts.len() * channels);
        let mut regions = Vec::with_capacity(parts.len() * channels);
        for part in parts {
            for (channel, &pan) in pans.iter().enumerate() {
                let mut data = audio.channel(channel, part.from, part.to);
                if data.len() < 4 {
                    continue;
                }
                if part.one_shot {
                    fade_in(&mut data, (FADE_IN_S * rate) as usize);
                }
                match part.looped {
                    Some(looped) => {
                        crossfade_loop(&mut data, looped, (LOOP_CROSSFADE_S * rate) as usize)
                    }
                    None => fade_out(&mut data, (FADE_OUT_S * rate) as usize),
                }
                let looped = part.looped.filter(|&(a, b)| a < b && b <= data.len());
                spans.push((Trigger::Attack, part.keys.0, part.keys.1));
                regions.push(Region {
                    sample: samples.len() as u32,
                    vel_lo: 1,
                    vel_hi: 127,
                    root: part.root,
                    tune_semitones: 0.0,
                    keytrack: part.keytrack,
                    gain: level,
                    pan_left: 1.0,
                    pan_right: 1.0,
                    veltrack: 1.0,
                    attack_s: 0.0,
                    release_s: 0.0,
                    rt_decay_db_per_s: 0.0,
                    looped,
                    loop_decay_db_per_s: 0.0,
                    one_shot: part.one_shot,
                    round_robin: None,
                    choke_group: 0,
                    choked_by: 0,
                    shape: Some(shape(part.volume, pan)),
                });
                samples.push(SampleData {
                    rate,
                    channels: 1,
                    frames: data.len(),
                    data,
                });
            }
        }
        let keys = matches!(form, SamplerForm::Keys(_));
        SampleBank::from_regions(
            name.to_owned(),
            NOTES * channels,
            keys,
            samples,
            &spans,
            regions,
        )
    }
}

#[cfg(test)]
mod tests;
