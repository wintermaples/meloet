//! Round 13 P3, 「参考曲」: the reference file made ready to be heard, off the core thread
//! (the thread `meloet-reference`). It is read as audio clips are (`audiofiles::decode`,
//! `resample`): a wav at the engine's rate with one or two channels is played from where it
//! is; anything else is decoded and brought to the rate once, into the cache
//! (`<cache>/reference/<key>-<rate>.wav`). Its loudness (BS.1770-4, gated) and true peak are
//! measured on what will be heard, and kept beside the cached file so that the next time is
//! quick. The song keeps only the file's place.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use ebur128::{EbuR128, Mode};
use meloet_protocol::EXPORT_MATCH_LUFS;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::audiofiles::decode::Decoder;
use crate::audiofiles::hex;
use crate::audiofiles::resample::Resample;
use crate::audiofiles::wav::{CacheWav, WavPcm};
use crate::pcm::PcmFile;

/// The folder of the cache the references are kept in.
pub const CACHE_REFERENCE: &str = "reference";

/// Frames read or decoded between two looks at whether the work is still wanted.
const CHUNK: usize = 4_096;

/// What is heard of a reference.
#[derive(Debug, Clone, PartialEq)]
pub struct Prepared {
    /// What the read-ahead thread opens it by (`AudioStore::set_reference`): no audio of a
    /// song has it.
    pub uid: [u8; 16],
    /// A wav at `rate` with one or two channels: the file itself, or what was made of it.
    pub pcm: PathBuf,
    pub rate: u32,
    pub frames: u64,
    /// Integrated (gated) loudness in LUFS; `None`: nothing over the gate (silence).
    pub lufs: Option<f32>,
    /// dBTP of the louder side; `None`: silence.
    pub true_peak: Option<f32>,
}

/// What the thread says of the file it was given (`Effect::PrepareReference`).
#[derive(Debug, Clone, PartialEq)]
pub enum ReferenceNews {
    Ready {
        ticket: u64,
        prepared: Prepared,
    },
    /// There is no file at the place.
    Missing {
        ticket: u64,
    },
    /// The file does not read as mono or stereo audio, or it could not be brought to the rate.
    Unreadable {
        ticket: u64,
    },
}

/// What is kept beside a cached file.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Measured {
    frames: u64,
    lufs: Option<f32>,
    true_peak: Option<f32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problem {
    Missing,
    Unreadable,
    /// It was given up (`stop`).
    Stopped,
}

/// The gain in dB that makes a reference of `lufs` and `true_peak` as loud as a song of
/// `song_lufs`; with the song not measured yet, as loud as the publishing sites play
/// ([`EXPORT_MATCH_LUFS`]). It is never so much that the reference's true peak passes 0 dBTP:
/// what comes out is cut at 0 dB. One decimal. `None` for a silent reference.
pub fn match_gain_db(
    song_lufs: Option<f32>,
    lufs: Option<f32>,
    true_peak: Option<f32>,
) -> Option<f32> {
    let lufs = lufs.filter(|l| l.is_finite())?;
    let wanted = song_lufs
        .filter(|s| s.is_finite())
        .unwrap_or(EXPORT_MATCH_LUFS)
        - lufs;
    let room = (true_peak.filter(|p| p.is_finite())).map_or(f32::INFINITY, |p| -p);
    let gain = wanted.min(room);
    Some((gain * 10.0).round() / 10.0)
}

/// The factor of a gain in dB.
pub fn factor(gain_db: f32) -> f32 {
    10f64.powf(f64::from(gain_db) / 20.0) as f32
}

/// The key of a file at a place as it is now: its place, its length and when it was last
/// changed. Another file put at the same place has another key.
fn key_of(path: &Path, meta: &fs::Metadata) -> [u8; 16] {
    let mut hash = Sha256::new();
    hash.update(path.as_os_str().as_encoded_bytes());
    hash.update(meta.len().to_le_bytes());
    let changed = (meta.modified().ok())
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_nanos());
    hash.update(changed.to_le_bytes());
    let mut key = [0u8; 16];
    key.copy_from_slice(&hash.finalize()[..16]);
    key
}

/// Makes the file at `path` ready to be heard at `rate`. `cache`: `CoreOptions::cache_dir`;
/// without one only a wav at the rate can be heard. `stop` is asked between chunks.
pub fn prepare(
    path: &Path,
    rate: u32,
    cache: Option<&Path>,
    stop: &dyn Fn() -> bool,
) -> Result<Prepared, Problem> {
    let meta = fs::metadata(path).map_err(|_| Problem::Missing)?;
    if !meta.is_file() {
        return Err(Problem::Missing);
    }
    let uid = key_of(path, &meta);
    if let Ok(wav) = WavPcm::open(path)
        && wav.sample_rate() == rate
    {
        let measured = measure(wav, rate, stop)?;
        return Ok(ready(uid, path.to_owned(), rate, measured));
    }
    let dir = cache.ok_or(Problem::Unreadable)?.join(CACHE_REFERENCE);
    let name = format!("{}-{rate}", hex(&uid));
    let pcm = dir.join(format!("{name}.wav"));
    let kept = dir.join(format!("{name}.json"));
    if let (Ok(wav), Some(measured)) = (WavPcm::open(&pcm), read_measured(&kept))
        && wav.sample_rate() == rate
        && wav.frames() == measured.frames
    {
        return Ok(ready(uid, pcm, rate, measured));
    }
    let measured = decode_into(path, &pcm, rate, stop)?;
    // Without it the file is only measured again next time.
    let _ = fs::write(&kept, serde_json::to_vec(&measured).unwrap_or_default());
    Ok(ready(uid, pcm, rate, measured))
}

fn ready(uid: [u8; 16], pcm: PathBuf, rate: u32, measured: Measured) -> Prepared {
    Prepared {
        uid,
        pcm,
        rate,
        frames: measured.frames,
        lufs: measured.lufs,
        true_peak: measured.true_peak,
    }
}

fn read_measured(path: &Path) -> Option<Measured> {
    serde_json::from_slice(&fs::read(path).ok()?).ok()
}

/// The loudness meter of what is heard: always two sides, as the master is measured.
struct Meter {
    meter: Option<EbuR128>,
    frames: u64,
    stereo: Vec<f32>,
}

impl Meter {
    fn new(rate: u32) -> Meter {
        Meter {
            meter: EbuR128::new(2, rate, Mode::I | Mode::TRUE_PEAK | Mode::HISTOGRAM).ok(),
            frames: 0,
            stereo: Vec::new(),
        }
    }

    /// `interleaved` has `channels` (1 or 2). ebur128 sets flush-to-zero in MXCSR while it
    /// filters and puts it back (docs/architecture.md 25-13); not inlined, so that nothing
    /// else moves into that stretch.
    #[inline(never)]
    fn feed(&mut self, interleaved: &[f32], channels: usize) {
        self.stereo.clear();
        for frame in interleaved.chunks_exact(channels) {
            let (l, r) = (frame[0], frame[channels - 1]);
            let ok = |s: f32| if s.is_finite() { s } else { 0.0 };
            self.stereo.extend_from_slice(&[ok(l), ok(r)]);
        }
        self.frames += (self.stereo.len() / 2) as u64;
        if let Some(meter) = &mut self.meter {
            let _ = meter.add_frames_f32(&self.stereo);
        }
    }

    fn done(self) -> Measured {
        let lufs = (self.meter.as_ref())
            .and_then(|m| m.loudness_global().ok())
            .filter(|l| l.is_finite())
            .map(|l| l as f32);
        let peak = (self.meter.as_ref()).map_or(0.0, |m| {
            (0..2)
                .filter_map(|c| m.true_peak(c).ok())
                .fold(0.0f64, f64::max)
        });
        Measured {
            frames: self.frames,
            lufs,
            true_peak: (peak > 0.0).then(|| (20.0 * peak.log10()) as f32),
        }
    }
}

fn measure(mut wav: WavPcm, rate: u32, stop: &dyn Fn() -> bool) -> Result<Measured, Problem> {
    let channels = usize::from(wav.channels().clamp(1, 2));
    let mut meter = Meter::new(rate);
    let mut block = vec![0.0f32; CHUNK * channels];
    let mut at = 0u64;
    loop {
        if stop() {
            return Err(Problem::Stopped);
        }
        let got = wav.read(at, &mut block).map_err(|_| Problem::Unreadable)?;
        if got == 0 {
            break;
        }
        meter.feed(&block[..got * channels], channels);
        at += got as u64;
    }
    Ok(meter.done())
}

/// Decodes the file into a float wav at `rate` at `out`, measuring it on the way.
fn decode_into(
    path: &Path,
    out: &Path,
    rate: u32,
    stop: &dyn Fn() -> bool,
) -> Result<Measured, Problem> {
    let mut decoder = Decoder::open(path).map_err(|_| Problem::Unreadable)?;
    let (channels, first) = match decoder.next_block() {
        Ok(Some((channels, block))) => (channels, block.to_vec()),
        _ => return Err(Problem::Unreadable),
    };
    let mut first = Some(first);
    let from = decoder.sample_rate();
    let mut wav = CacheWav::create(out, rate, channels).map_err(|_| Problem::Unreadable)?;
    let mut meter = Meter::new(rate);
    let width = usize::from(channels);
    let mut resample = if from == rate {
        None
    } else {
        match Resample::new(from, rate, channels) {
            Ok(r) => Some(r),
            Err(_) => {
                wav.abandon();
                return Err(Problem::Unreadable);
            }
        }
    };
    let mut sink = |frames: &[f32]| -> io::Result<()> {
        meter.feed(frames, width);
        wav.write(frames)
    };
    let mut fed = 0usize;
    let result = (|| -> Result<(), Problem> {
        loop {
            let held = first.take();
            let block = match &held {
                Some(block) => &block[..],
                None => match decoder.next_block().map_err(|_| Problem::Unreadable)? {
                    Some((_, block)) => block,
                    None => break,
                },
            };
            match &mut resample {
                Some(r) => r.push(block, &mut sink),
                None => sink(block),
            }
            .map_err(|_| Problem::Unreadable)?;
            fed += block.len();
            if fed >= CHUNK * width {
                fed = 0;
                if stop() {
                    return Err(Problem::Stopped);
                }
            }
        }
        if let Some(r) = resample.take() {
            r.finish(&mut sink).map_err(|_| Problem::Unreadable)?;
        }
        Ok(())
    })();
    drop(sink);
    if let Err(problem) = result {
        wav.abandon();
        return Err(problem);
    }
    wav.finish().map_err(|_| Problem::Unreadable)?;
    Ok(meter.done())
}

#[cfg(test)]
mod tests;
