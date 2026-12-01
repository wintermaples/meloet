//! Round 14 AI1: an audio file heard as the AI link hears a rendering (loudness, peak, RMS
//! and frequency bands), at the file's own rate. For 「参考曲」 and other files to compare the
//! song with; nothing of the song changes. Not for the core thread.

use std::path::Path;

use crate::ai::{AiBand, AiBandLayout, AiBandLevel};
use crate::audiofiles::decode::Decoder;
use crate::export::analysis::{Listener, bands};

/// What [`hear_file`] heard.
#[derive(Debug, Clone, PartialEq)]
pub struct AiHeardFile {
    /// The file's own.
    pub sample_rate: u32,
    pub channels: u8,
    /// Frames heard: the whole file, or its first [`AiHeardFile::cut_at_s`] seconds.
    pub frames: u64,
    /// The file went on past the most that is heard.
    pub cut: bool,
    /// The largest sample; 1.0 is 0 dBFS.
    pub peak: f32,
    /// Over both channels (a mono file counts as both).
    pub rms: f32,
    pub lufs: Option<f32>,
    pub lufs_short_max: Option<f32>,
    pub bands: Vec<AiBand>,
    /// In the order of `bands`.
    pub levels: Vec<AiBandLevel>,
}

impl AiHeardFile {
    /// At most this much of a file is heard.
    pub const MOST_S: f64 = 1200.0;
}

/// Why a file could not be heard.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AiHeardError {
    Unreadable(String),
    Stopped,
}

/// Hears the file at `path` from its start, as stereo (a mono file on both sides), up to
/// [`AiHeardFile::MOST_S`] seconds. `stop` is asked between blocks.
pub fn hear_file(
    path: &Path,
    layout: AiBandLayout,
    stop: &dyn Fn() -> bool,
) -> Result<AiHeardFile, AiHeardError> {
    let mut decoder = Decoder::open(path).map_err(|e| AiHeardError::Unreadable(e.to_string()))?;
    let rate = decoder.sample_rate();
    let most = (AiHeardFile::MOST_S * f64::from(rate)) as u64;
    let bands = bands(layout, rate);
    let mut listener = Listener::new(rate, Some((&bands, false)), &[]);
    let (mut frames, mut peak, mut squares) = (0u64, 0f32, 0f64);
    let mut channels = 0u8;
    let mut stereo: Vec<f32> = Vec::new();
    let mut cut = false;
    loop {
        if stop() {
            return Err(AiHeardError::Stopped);
        }
        let Some((width, block)) = decoder
            .next_block()
            .map_err(|e| AiHeardError::Unreadable(e.to_string()))?
        else {
            break;
        };
        channels = width;
        let width = usize::from(width.max(1));
        stereo.clear();
        for frame in block.chunks_exact(width) {
            if frames >= most {
                cut = true;
                break;
            }
            let ok = |s: f32| if s.is_finite() { s } else { 0.0 };
            let (l, r) = (ok(frame[0]), ok(frame[width - 1]));
            peak = peak.max(l.abs()).max(r.abs());
            squares += f64::from(l) * f64::from(l) + f64::from(r) * f64::from(r);
            stereo.extend_from_slice(&[l, r]);
            frames += 1;
        }
        listener.feed(&stereo);
        if cut {
            break;
        }
    }
    let heard = listener.finish();
    let rms = match frames {
        0 => 0.0,
        n => (squares / (2.0 * n as f64)).sqrt() as f32,
    };
    Ok(AiHeardFile {
        sample_rate: rate,
        channels,
        frames,
        cut,
        peak,
        rms,
        lufs: heard.lufs,
        lufs_short_max: heard.lufs_short_max,
        bands,
        levels: heard.bands,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 16-bit wav of a sine of `hz` at `amp`, `channels` 1 or 2.
    fn sine_wav(path: &Path, hz: f64, amp: f64, seconds: f64, channels: u16) {
        let rate = 48_000u32;
        let frames = (f64::from(rate) * seconds) as u32;
        let data = frames * 2 * u32::from(channels);
        let mut bytes = Vec::new();
        bytes.extend_from_slice(b"RIFF");
        bytes.extend_from_slice(&(36 + data).to_le_bytes());
        bytes.extend_from_slice(b"WAVEfmt ");
        bytes.extend_from_slice(&16u32.to_le_bytes());
        bytes.extend_from_slice(&1u16.to_le_bytes());
        bytes.extend_from_slice(&channels.to_le_bytes());
        bytes.extend_from_slice(&rate.to_le_bytes());
        bytes.extend_from_slice(&(rate * 2 * u32::from(channels)).to_le_bytes());
        bytes.extend_from_slice(&(2 * channels).to_le_bytes());
        bytes.extend_from_slice(&16u16.to_le_bytes());
        bytes.extend_from_slice(b"data");
        bytes.extend_from_slice(&data.to_le_bytes());
        for i in 0..frames {
            let t = f64::from(i) / f64::from(rate);
            let s = ((t * hz * std::f64::consts::TAU).sin() * amp * 32767.0) as i16;
            for _ in 0..channels {
                bytes.extend_from_slice(&s.to_le_bytes());
            }
        }
        std::fs::write(path, bytes).unwrap();
    }

    fn dir(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("ai1-heard-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_low_sine_is_heard_in_the_low_band_and_mono_counts_on_both_sides() {
        let dir = dir("low");
        let (mono, stereo) = (dir.join("mono.wav"), dir.join("stereo.wav"));
        sine_wav(&mono, 80.0, 0.5, 4.0, 1);
        sine_wav(&stereo, 80.0, 0.5, 4.0, 2);
        let a = hear_file(&mono, AiBandLayout::Five, &|| false).unwrap();
        let b = hear_file(&stereo, AiBandLayout::Five, &|| false).unwrap();
        assert_eq!((a.channels, b.channels), (1, 2));
        assert_eq!(a.frames, 4 * 48_000);
        assert!(!a.cut);
        assert!((a.peak - 0.5).abs() < 0.01, "{}", a.peak);
        assert!((a.rms - 0.5 / 2f32.sqrt()).abs() < 0.01, "{}", a.rms);
        assert_eq!(a.lufs, b.lufs, "a mono file is heard as both sides");
        assert_eq!(a.bands[0].name, "low");
        assert!(a.levels[0].share > 0.95, "{:?}", a.levels);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn what_is_not_audio_is_unreadable_and_a_stop_stops() {
        let dir = dir("bad");
        let bad = dir.join("bad.wav");
        std::fs::write(&bad, b"not audio").unwrap();
        assert!(matches!(
            hear_file(&bad, AiBandLayout::Five, &|| false),
            Err(AiHeardError::Unreadable(_))
        ));
        let good = dir.join("good.wav");
        sine_wav(&good, 1000.0, 0.1, 1.0, 1);
        assert_eq!(
            hear_file(&good, AiBandLayout::Octave, &|| true),
            Err(AiHeardError::Stopped)
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
