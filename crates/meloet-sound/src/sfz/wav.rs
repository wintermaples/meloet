//! What a WAV file's `smpl` chunk says: the key it was recorded at and its first loop. SFZ
//! files lean on it when they give no loop of their own.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) struct SampleChunk {
    pub unity_key: Option<u8>,
    /// The first loop's first and last frame (both played).
    pub looped: Option<(u64, u64)>,
}

/// Chunks looked at before giving up.
const MAX_CHUNKS: usize = 64;

/// `None` for a file that is not a WAV file, or has no `smpl` chunk.
pub(super) fn sample_chunk(path: &Path) -> Option<SampleChunk> {
    let mut file = File::open(path).ok()?;
    let mut head = [0u8; 12];
    file.read_exact(&mut head).ok()?;
    if &head[0..4] != b"RIFF" || &head[8..12] != b"WAVE" {
        return None;
    }
    for _ in 0..MAX_CHUNKS {
        let mut chunk = [0u8; 8];
        file.read_exact(&mut chunk).ok()?;
        let size = u32::from_le_bytes(chunk[4..8].try_into().ok()?);
        if &chunk[0..4] == b"smpl" {
            let mut body = vec![0u8; (size as usize).min(36 + 24)];
            file.read_exact(&mut body).ok()?;
            return Some(read_smpl(&body));
        }
        let padded = i64::from(size) + i64::from(size & 1);
        file.seek(SeekFrom::Current(padded)).ok()?;
    }
    None
}

fn read_smpl(body: &[u8]) -> SampleChunk {
    let word = |at: usize| {
        body.get(at..at + 4)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    };
    let unity_key = word(12).filter(|k| *k <= 127).map(|k| k as u8);
    let loops = word(28).unwrap_or(0);
    let looped = if loops > 0 {
        match (word(36 + 8), word(36 + 12)) {
            (Some(start), Some(end)) if start < end => Some((u64::from(start), u64::from(end))),
            _ => None,
        }
    } else {
        None
    };
    SampleChunk { unity_key, looped }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_unity_key_and_the_first_loop() {
        let mut smpl = vec![0u8; 36 + 24];
        smpl[12..16].copy_from_slice(&64u32.to_le_bytes());
        smpl[28..32].copy_from_slice(&1u32.to_le_bytes());
        smpl[44..48].copy_from_slice(&100u32.to_le_bytes());
        smpl[48..52].copy_from_slice(&899u32.to_le_bytes());
        assert_eq!(
            read_smpl(&smpl),
            SampleChunk {
                unity_key: Some(64),
                looped: Some((100, 899))
            }
        );
        smpl[28..32].copy_from_slice(&0u32.to_le_bytes());
        assert_eq!(read_smpl(&smpl).looped, None);
        assert_eq!(read_smpl(&smpl[..20]).looped, None);
    }
}
