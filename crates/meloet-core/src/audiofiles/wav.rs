//! Wav files as the read-ahead thread reads them: straight from the disk, a stretch at a
//! time, never the whole file in memory. And the float wav the cache is written as.

use std::fs::File;
use std::io::{self, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use meloet_export::wav::{HEAD, TAG_FLOAT, TAG_PCM, head_of, wav_head};
use meloet_protocol::RecordFormat;

use crate::pcm::PcmFile;

/// How the samples of a wav file are written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Coding {
    /// Unsigned, 8 bits.
    U8,
    I16,
    I24,
    I32,
    F32,
    F64,
}

impl Coding {
    fn bytes(self) -> usize {
        match self {
            Coding::U8 => 1,
            Coding::I16 => 2,
            Coding::I24 => 3,
            Coding::I32 | Coding::F32 => 4,
            Coding::F64 => 8,
        }
    }

    fn sample(self, b: &[u8]) -> f32 {
        match self {
            Coding::U8 => (f32::from(b[0]) - 128.0) / 128.0,
            Coding::I16 => f32::from(i16::from_le_bytes([b[0], b[1]])) / 32_768.0,
            Coding::I24 => (i32::from_le_bytes([0, b[0], b[1], b[2]]) >> 8) as f32 / 8_388_608.0,
            Coding::I32 => {
                (f64::from(i32::from_le_bytes([b[0], b[1], b[2], b[3]])) / 2_147_483_648.0) as f32
            }
            Coding::F32 => f32::from_le_bytes([b[0], b[1], b[2], b[3]]),
            Coding::F64 => {
                f64::from_le_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]) as f32
            }
        }
    }
}

/// A wav file open for reading.
pub struct WavPcm {
    file: File,
    coding: Coding,
    /// The bits of a sample that hold sound, when the extensible head says fewer than the
    /// container has (24 in 32) and the song file has a word for them.
    valid_bits: Option<u8>,
    channels: u8,
    sample_rate: u32,
    /// Where the samples start in the file.
    data: u64,
    frames: u64,
    bytes: Vec<u8>,
}

fn bad(what: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, what.to_owned())
}

const TAG_EXTENSIBLE: u16 = 0xFFFE;
/// A length that says "to the end of the file" (a file still being written, or one that
/// ended early: docs/architecture.md 22-7).
const UNKNOWN: u32 = 0xFFFF_FFFF;

impl WavPcm {
    /// Opens a wav file of 1 or 2 channels of plain samples. An error for anything else:
    /// such a file is decoded into the cache first.
    pub fn open(path: &Path) -> io::Result<WavPcm> {
        let mut file = File::open(path)?;
        let len = file.metadata()?.len();
        let mut head = [0u8; 12];
        file.read_exact(&mut head)?;
        if &head[0..4] != b"RIFF" || &head[8..12] != b"WAVE" {
            return Err(bad("not a wav file"));
        }
        let mut format: Option<(Coding, Option<u8>, u8, u32)> = None;
        let mut at = 12u64;
        loop {
            let mut chunk = [0u8; 8];
            file.seek(SeekFrom::Start(at))?;
            file.read_exact(&mut chunk)?;
            let size = u32::from_le_bytes([chunk[4], chunk[5], chunk[6], chunk[7]]);
            let body = at + 8;
            match &chunk[0..4] {
                b"fmt " => {
                    let mut f = [0u8; 40];
                    let n = (size as usize).min(40);
                    if n < 16 {
                        return Err(bad("the fmt chunk is too short"));
                    }
                    file.read_exact(&mut f[..n])?;
                    let word = |i: usize| u16::from_le_bytes([f[i], f[i + 1]]);
                    let mut tag = word(0);
                    let mut valid = None;
                    if tag == TAG_EXTENSIBLE && n >= 26 {
                        // The first two bytes of the sub-format are the plain tag.
                        tag = word(24);
                        valid = Some(word(18));
                    }
                    let channels = word(2);
                    let sample_rate = u32::from_le_bytes([f[4], f[5], f[6], f[7]]);
                    let block = usize::from(word(12));
                    let coding = match (tag, word(14)) {
                        (TAG_PCM, 8) => Coding::U8,
                        (TAG_PCM, 16) => Coding::I16,
                        (TAG_PCM, 24) => Coding::I24,
                        (TAG_PCM, 32) => Coding::I32,
                        (TAG_FLOAT, 32) => Coding::F32,
                        (TAG_FLOAT, 64) => Coding::F64,
                        _ => return Err(bad("samples of a kind that is not read as they are")),
                    };
                    if !(1..=2).contains(&channels)
                        || !super::decode::RATES.contains(&sample_rate)
                        || block != coding.bytes() * usize::from(channels)
                    {
                        return Err(bad("not 1 or 2 channels of plain samples"));
                    }
                    // Valid bits the song file has no word for (20 in 24, 12 in 16) are
                    // told as the container's.
                    let valid_bits = (valid.and_then(|v| u8::try_from(v).ok()))
                        .filter(|&v| usize::from(v) < coding.bytes() * 8)
                        .filter(|v| meloet_songfile::AUDIO_BITS.contains(v));
                    format = Some((coding, valid_bits, channels as u8, sample_rate));
                }
                b"data" => {
                    let (coding, valid_bits, channels, sample_rate) =
                        format.ok_or_else(|| bad("the samples come before their format"))?;
                    let frame = (coding.bytes() * usize::from(channels)) as u64;
                    let there = len.saturating_sub(body);
                    let bytes = if size == UNKNOWN {
                        there
                    } else {
                        u64::from(size).min(there)
                    };
                    return Ok(WavPcm {
                        file,
                        coding,
                        valid_bits,
                        channels,
                        sample_rate,
                        data: body,
                        frames: bytes / frame,
                        bytes: Vec::new(),
                    });
                }
                _ => {}
            }
            // Chunks are padded to an even length.
            at = body + u64::from(size) + u64::from(size & 1);
            if at + 8 > len {
                return Err(bad("no samples in the wav file"));
            }
        }
    }

    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    /// The bits of a sample as the file has them.
    pub fn bits(&self) -> u8 {
        (self.coding.bytes() * 8) as u8
    }

    /// The bits of a sample that hold sound: [`bits`](Self::bits), or fewer when the
    /// extensible head says so (24 in 32), one of `meloet_songfile::AUDIO_BITS`. What the file
    /// row shows and the song file keeps.
    pub fn valid_bits(&self) -> u8 {
        self.valid_bits.unwrap_or_else(|| self.bits())
    }

    /// The bytes of one frame.
    pub fn frame_bytes(&self) -> usize {
        self.coding.bytes() * usize::from(self.channels)
    }

    /// The head of a file of `frames` frames of samples of this file's kind.
    pub fn head_for(&self, frames: u64) -> [u8; HEAD as usize] {
        let tag = match self.coding {
            Coding::F32 | Coding::F64 => TAG_FLOAT,
            _ => TAG_PCM,
        };
        let data = frames.saturating_mul(self.frame_bytes() as u64);
        let data = u32::try_from(data)
            .ok()
            .filter(|&d| d < UNKNOWN - HEAD as u32)
            .unwrap_or(UNKNOWN);
        head_of(
            self.sample_rate,
            self.channels.into(),
            tag,
            self.bits().into(),
            data,
        )
    }

    /// What a byte of silence is in this file's samples.
    pub fn silent_byte(&self) -> u8 {
        if self.coding == Coding::U8 { 0x80 } else { 0 }
    }

    /// The frames from `frame` on as the file has them, as many whole frames as `out` holds
    /// and the file has. Returns how many frames were read.
    pub fn read_raw(&mut self, frame: u64, out: &mut [u8]) -> io::Result<usize> {
        let size = self.frame_bytes();
        let count = ((out.len() / size) as u64).min(self.frames.saturating_sub(frame)) as usize;
        if count == 0 {
            return Ok(0);
        }
        self.file
            .seek(SeekFrom::Start(self.data + frame * size as u64))?;
        self.file.read_exact(&mut out[..count * size])?;
        Ok(count)
    }

    /// Frames as [`WavPcm::read_raw`] gives them, as samples, interleaved.
    pub fn samples_of(&self, raw: &[u8], out: &mut Vec<f32>) {
        out.clear();
        let sample = self.coding.bytes();
        out.extend(raw.chunks_exact(sample).map(|b| self.coding.sample(b)));
    }
}

impl PcmFile for WavPcm {
    fn channels(&self) -> u8 {
        self.channels
    }

    fn frames(&self) -> u64 {
        self.frames
    }

    fn read(&mut self, frame: u64, out: &mut [f32]) -> io::Result<usize> {
        let channels = usize::from(self.channels);
        let wanted = (out.len() / channels) as u64;
        let count = wanted.min(self.frames.saturating_sub(frame)) as usize;
        if count == 0 {
            return Ok(0);
        }
        let sample = self.coding.bytes();
        self.bytes.resize(count * channels * sample, 0);
        self.file.seek(SeekFrom::Start(
            self.data + frame * (channels * sample) as u64,
        ))?;
        self.file.read_exact(&mut self.bytes)?;
        for (o, b) in out.iter_mut().zip(self.bytes.chunks_exact(sample)) {
            *o = self.coding.sample(b);
        }
        Ok(count)
    }
}

/// A 32-bit float wav being written into the cache: under a temporary name until
/// [`CacheWav::finish`], so that a file with the final name is always whole.
pub struct CacheWav {
    out: BufWriter<File>,
    bytes: Vec<u8>,
    temp: PathBuf,
    path: PathBuf,
    channels: u8,
    sample_rate: u32,
    samples: u64,
}

fn float_head(sample_rate: u32, channels: u8, data: u32) -> [u8; 44] {
    wav_head(sample_rate, channels.into(), RecordFormat::Bits32, data)
}

impl CacheWav {
    pub fn create(path: &Path, sample_rate: u32, channels: u8) -> io::Result<CacheWav> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let mut temp = path.as_os_str().to_owned();
        temp.push(".part");
        let temp = PathBuf::from(temp);
        let mut out = BufWriter::with_capacity(1 << 16, File::create(&temp)?);
        out.write_all(&float_head(sample_rate, channels, UNKNOWN))?;
        Ok(CacheWav {
            out,
            bytes: Vec::new(),
            temp,
            path: path.to_owned(),
            channels,
            sample_rate,
            samples: 0,
        })
    }

    /// The next frames, interleaved.
    pub fn write(&mut self, interleaved: &[f32]) -> io::Result<()> {
        self.bytes.clear();
        self.bytes
            .extend(interleaved.iter().flat_map(|s| s.to_le_bytes()));
        self.out.write_all(&self.bytes)?;
        self.samples += interleaved.len() as u64;
        Ok(())
    }

    /// Puts the length into the head and gives the file its name. Not synced: the file can
    /// be made again. Returns how many frames it holds.
    pub fn finish(self) -> io::Result<u64> {
        self.close(false)
    }

    /// As [`CacheWav::finish`], synced before it gets its name: what is found under the
    /// name after a power cut is whole, for a file that is taken as ready when it opens.
    pub fn finish_synced(self) -> io::Result<u64> {
        self.close(true)
    }

    fn close(self, sync: bool) -> io::Result<u64> {
        let CacheWav {
            out,
            temp,
            path,
            channels,
            sample_rate,
            samples,
            ..
        } = self;
        let mut file = out.into_inner().map_err(|e| e.into_error())?;
        // Longer than a wav can say: the length stays "to the end of the file".
        if let Ok(data) = u32::try_from(samples * 4)
            && data < UNKNOWN - HEAD as u32
        {
            file.seek(SeekFrom::Start(0))?;
            file.write_all(&float_head(sample_rate, channels, data))?;
        }
        if sync {
            file.sync_data()?;
        }
        drop(file);
        std::fs::rename(&temp, &path)?;
        Ok(samples / u64::from(channels.max(1)))
    }

    /// Lets go of a file that will not be finished.
    pub fn abandon(self) {
        let temp = self.temp.clone();
        drop(self);
        let _ = std::fs::remove_file(temp);
    }
}
