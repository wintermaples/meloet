//! The head of the wav files meloet writes: an export's here, and in `meloet-core` a
//! recording's, the cache's and a clip played backwards.

use meloet_protocol::RecordFormat;

/// The format tag of samples that are whole numbers.
pub const TAG_PCM: u16 = 1;
/// The format tag of samples that are floats.
pub const TAG_FLOAT: u16 = 3;

/// The bytes of the head.
pub const HEAD: u64 = 44;

/// The head of a wav that meloet writes (a recording, an export, the cache): `data` bytes of
/// samples of `format`, integer PCM or, at 32 bits, float. `data` is `0xFFFF_FFFF` while
/// the file is written; the lengths stop there.
pub fn wav_head(
    sample_rate: u32,
    channels: u16,
    format: RecordFormat,
    data: u32,
) -> [u8; HEAD as usize] {
    let tag = if format == RecordFormat::Bits32 {
        TAG_FLOAT
    } else {
        TAG_PCM
    };
    head_of(sample_rate, channels, tag, format.bits().into(), data)
}

/// The head of `data` bytes of samples of the format `tag`, `bits` bits each.
pub fn head_of(
    sample_rate: u32,
    channels: u16,
    tag: u16,
    bits: u16,
    data: u32,
) -> [u8; HEAD as usize] {
    let block = u32::from(bits / 8) * u32::from(channels);
    let mut h = [0u8; HEAD as usize];
    h[0..4].copy_from_slice(b"RIFF");
    h[4..8].copy_from_slice(&data.saturating_add(HEAD as u32 - 8).to_le_bytes());
    h[8..16].copy_from_slice(b"WAVEfmt ");
    h[16..20].copy_from_slice(&16u32.to_le_bytes());
    h[20..22].copy_from_slice(&tag.to_le_bytes());
    h[22..24].copy_from_slice(&channels.to_le_bytes());
    h[24..28].copy_from_slice(&sample_rate.to_le_bytes());
    h[28..32].copy_from_slice(&sample_rate.saturating_mul(block).to_le_bytes());
    h[32..34].copy_from_slice(&(block as u16).to_le_bytes());
    h[34..36].copy_from_slice(&bits.to_le_bytes());
    h[36..40].copy_from_slice(b"data");
    h[40..44].copy_from_slice(&data.to_le_bytes());
    h
}

#[cfg(test)]
mod tests {
    /// The bytes the recording, the export and the cache wrote before they shared one head.
    #[test]
    fn the_head_of_a_wav_is_the_bytes_it_always_was() {
        use meloet_protocol::RecordFormat;
        let head = super::wav_head;
        let cases: [(u32, u16, RecordFormat, u32, &[u8; 44]); 3] = [
            (
                48_000,
                2,
                RecordFormat::Bits24,
                0xFFFF_FFFF,
                b"RIFF\xff\xff\xff\xffWAVEfmt \x10\x00\x00\x00\x01\x00\x02\x00\x80\xbb\x00\x00\x00e\x04\x00\x06\x00\x18\x00data\xff\xff\xff\xff",
            ),
            (
                44_100,
                1,
                RecordFormat::Bits32,
                1_000,
                b"RIFF\x0c\x04\x00\x00WAVEfmt \x10\x00\x00\x00\x03\x00\x01\x00D\xac\x00\x00\x10\xb1\x02\x00\x04\x00 \x00data\xe8\x03\x00\x00",
            ),
            (
                44_100,
                2,
                RecordFormat::Bits16,
                0xFFFF_FFF0,
                b"RIFF\xff\xff\xff\xffWAVEfmt \x10\x00\x00\x00\x01\x00\x02\x00D\xac\x00\x00\x10\xb1\x02\x00\x04\x00\x10\x00data\xf0\xff\xff\xff",
            ),
        ];
        for (rate, channels, format, data, bytes) in cases {
            assert_eq!(
                &head(rate, channels, format, data),
                bytes,
                "{rate} {channels} {format:?} {data}"
            );
        }
    }
}
