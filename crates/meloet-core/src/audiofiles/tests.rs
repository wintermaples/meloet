use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

use meloet_model::{AudioId, AudioSource};

use super::decode::{self, Decoder, Facts, Unread, facts};
use super::keeper::{AudioNews, Brought, Finding, Keeper, SourceState};
use super::wav::WavPcm;
use super::*;
use crate::peaks::read_peaks_head;
use crate::settings::temp_dir;

/// The files of `tests/fixtures` (made by `make.sh` there).
fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

/// What `make.sh` made the fixtures from: 1 second at 44100 Hz, stereo. Left a 441 Hz sine
/// at 0.25 with a click at frame 22050, right the sine at half the size.
fn click_frame(i: usize) -> [f32; 2] {
    let s = 0.25 * (std::f32::consts::TAU * 441.0 * i as f32 / 44_100.0).sin();
    [if i == 22_050 { 0.9 } else { s }, s * 0.5]
}

/// Writes a wav of plain samples: 16 or 24 bits, or 32-bit float.
pub(crate) use meloet_testkit::write_wav;

/// `click.wav` as `make.sh` writes it.
pub(crate) fn write_click_wav(path: &Path) {
    write_wav(path, 44_100, 2, 16, 44_100, |i, c| click_frame(i)[c]);
}

pub(crate) fn decode_all(path: &Path) -> (u32, u8, Vec<f32>) {
    let mut decoder = Decoder::open(path).unwrap();
    let mut all = Vec::new();
    let mut count = 0;
    while let Some((channels, block)) = decoder.next_block().unwrap() {
        count = channels;
        all.extend_from_slice(block);
    }
    (decoder.sample_rate(), count, all)
}

/// The frame where the left channel is largest.
fn loudest(interleaved: &[f32], channels: usize) -> usize {
    (0..interleaved.len() / channels)
        .max_by(|&a, &b| {
            interleaved[a * channels]
                .abs()
                .total_cmp(&interleaved[b * channels].abs())
        })
        .unwrap()
}

#[test]
fn by_the_ending_of_the_name() {
    for name in ["ドラム.wav", "a.MP3", "b.Flac", "/tmp/x/声.ogg"] {
        assert!(looks_like_audio(Path::new(name)), "{name}");
    }
    for name in [
        "声.aac",
        "FluidR3_GM.sf2",
        "wav",
        "曲.meloet",
        "x.wav.txt",
        "",
    ] {
        assert!(!looks_like_audio(Path::new(name)), "{name}");
    }
}

#[test]
fn the_four_kinds_decode_to_the_same_second() {
    let dir = temp_dir("audio-kinds");
    let wav = dir.join("click.wav");
    write_click_wav(&wav);
    // A file with its head whole says how long it is, to the frame: the silence an mp3 or
    // ogg encoder puts in front and behind is cut off (the tag of lame and of ffmpeg says
    // how much).
    for (path, bits, exact) in [
        (wav.clone(), Some(16), true),
        (fixture("click.flac"), Some(16), true),
        (fixture("click.mp3"), None, false),
        (fixture("click-ffmpeg.mp3"), None, false),
        (fixture("click.ogg"), None, false),
    ] {
        let f = facts(&path).unwrap();
        assert_eq!(
            f,
            Facts {
                frames: 44_100,
                sample_rate: 44_100,
                channels: 2,
                bits
            },
            "{}",
            path.display()
        );
        let (rate, channels, all) = decode_all(&path);
        assert_eq!((rate, channels, all.len()), (44_100, 2, 88_200));
        assert_eq!(loudest(&all, 2), 22_050, "{}", path.display());
        if exact {
            for i in [0, 1, 100, 22_049, 22_050, 44_099] {
                let want = click_frame(i);
                assert!((all[2 * i] - want[0]).abs() < 1e-4, "{i}");
                assert!((all[2 * i + 1] - want[1]).abs() < 1e-4, "{i}");
            }
        } else {
            // The right channel is the plain sine at 0.125.
            let worst = (2_000..42_000)
                .map(|i| (all[2 * i + 1] - click_frame(i)[1]).abs())
                .fold(0.0, f32::max);
            assert!(worst < 0.02, "{}: {worst}", path.display());
        }
    }
}

/// What was measured for docs/architecture.md 22-18 A2: an mp3 without the tag keeps the
/// silence of the encoder and of the decoder in front.
#[test]
fn an_mp3_without_its_tag_starts_1105_frames_late() {
    let path = fixture("click-notag.mp3");
    let f = facts(&path).unwrap();
    let (_, _, all) = decode_all(&path);
    // 40 mp3 frames of 1152.
    assert_eq!((f.frames, all.len()), (46_080, 92_160));
    assert_eq!(loudest(&all, 2), 22_050 + 1_105);
}

#[test]
fn what_is_not_audio_does_not_read() {
    let dir = temp_dir("audio-not");
    let text = dir.join("声.wav");
    std::fs::write(&text, "これは音ではありません").unwrap();
    let why = |path: &Path| facts(path).unwrap_err().why;
    // A kind meloet reads by its ending is broken; another kind is not audio it reads.
    assert_eq!(why(&text), Unread::Broken);
    let other = dir.join("声.aac");
    std::fs::write(&other, "これは音ではありません").unwrap();
    assert_eq!(why(&other), Unread::NotAudio);
    let empty = dir.join("空.wav");
    write_wav(&empty, 48_000, 1, 16, 0, |_, _| 0.0);
    assert_eq!(why(&empty), Unread::Broken);
    let many = dir.join("5.1.wav");
    write_wav(&many, 48_000, 6, 16, 100, |_, _| 0.0);
    assert_eq!(why(&many), Unread::TooManyChannels);
    let three = dir.join("3.wav");
    write_wav(&three, 48_000, 3, 24, 100, |_, _| 0.0);
    assert_eq!(why(&three), Unread::TooManyChannels);
    assert_eq!(why(&dir.join("ない.mp3")), Unread::Broken);
}

#[test]
fn a_rate_no_sound_file_has_is_broken() {
    let dir = temp_dir("audio-rate");
    for rate in [4_294_967_291u32, 1, 999, 768_001] {
        let path = dir.join(format!("{rate}.wav"));
        write_wav(&path, 48_000, 1, 16, 1000, |_, _| 0.0);
        let mut bytes = std::fs::read(&path).unwrap();
        bytes[24..28].copy_from_slice(&rate.to_le_bytes());
        bytes[28..32].copy_from_slice(&rate.wrapping_mul(2).to_le_bytes());
        std::fs::write(&path, bytes).unwrap();
        assert!(WavPcm::open(&path).is_err(), "{rate}");
        let why = |e: decode::ReadError| e.why;
        assert_eq!(
            facts(&path).map_err(why).err(),
            Some(Unread::Broken),
            "{rate}"
        );
        let opened = Decoder::open(&path).map(|_| ()).map_err(why);
        assert_eq!(opened, Err(Unread::Broken), "{rate}");
        assert!(resample::Resample::new(rate, 48_000, 1).is_err(), "{rate}");
        assert!(resample::Resample::new(48_000, rate, 1).is_err(), "{rate}");
    }
    for rate in [1_000u32, 8_000, 44_100, 768_000] {
        let path = dir.join(format!("{rate}.wav"));
        write_wav(&path, rate, 1, 16, 1000, |_, _| 0.0);
        assert_eq!(facts(&path).unwrap().sample_rate, rate);
        assert_eq!(Decoder::open(&path).unwrap().sample_rate(), rate);
    }
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_wav_is_read_a_stretch_at_a_time_in_every_kind_of_sample() {
    let dir = temp_dir("audio-wav");
    let value = |i: usize, c: usize| ((i * 7 + c * 3) % 200) as f32 / 100.0 - 1.0;
    for (bits, step) in [(16, 1.0 / 32_767.0), (24, 1.0 / 8_388_607.0), (32, 0.0)] {
        let path = dir.join(format!("{bits}.wav"));
        write_wav(&path, 48_000, 2, bits, 1_000, value);
        let mut wav = WavPcm::open(&path).unwrap();
        assert_eq!(
            (wav.channels(), wav.frames(), wav.sample_rate(), wav.bits()),
            (2, 1_000, 48_000, bits as u8)
        );
        let mut out = [0.0f32; 20];
        assert_eq!(wav.read(995, &mut out).unwrap(), 5);
        for (k, got) in out[..10].iter().enumerate() {
            let want = value(995 + k / 2, k % 2);
            assert!(
                (got - want).abs() <= step + 4e-5,
                "{bits} bits, {k}: {got} {want}"
            );
        }
        assert_eq!(wav.read(1_000, &mut out).unwrap(), 0);
        assert_eq!(wav.read(0, &mut out).unwrap(), 10);
        // The decoder gives the same samples.
        let (_, _, all) = decode_all(&path);
        assert_eq!(all.len(), 2_000);
        assert!((all[0] - out[0]).abs() <= 4e-5 && (all[19] - out[19]).abs() <= 4e-5);
    }
    // A recording that ended early says "as long as the file" and is read to its end.
    let cut = dir.join("cut.wav");
    write_wav(&cut, 48_000, 1, 16, 300, value);
    let mut bytes = std::fs::read(&cut).unwrap();
    bytes[4..8].copy_from_slice(&u32::MAX.to_le_bytes());
    bytes[40..44].copy_from_slice(&u32::MAX.to_le_bytes());
    bytes.truncate(44 + 2 * 250);
    std::fs::write(&cut, bytes).unwrap();
    assert_eq!(WavPcm::open(&cut).unwrap().frames(), 250);
    assert_eq!(facts(&cut).unwrap().frames, 250);
    assert!(WavPcm::open(&fixture("click.flac")).is_err());
}

/// Eight samples (four stereo frames) that integers of `bits` bits and f32 both hold
/// exactly: full scale both ways, the smallest step, halves and quarters.
fn exact_values(bits: u32) -> [f32; 8] {
    let tiny = 2f32.powi(1 - bits.min(24) as i32);
    [0.5, -1.0, tiny, 1.0 - tiny, -0.25, 0.0, 0.125, -tiny]
}

/// Samples as integers of `bits` bits, each at the top of `container` bits, little- or
/// big-endian.
fn int_bytes(values: &[f32], bits: u32, container: u32, big_endian: bool) -> Vec<u8> {
    let bytes = (container / 8) as usize;
    let top = 1i64 << (bits - 1);
    let mut out = Vec::new();
    for &v in values {
        let n = ((f64::from(v) * top as f64) as i64).clamp(-top, top - 1);
        let mut sample = (n << (container - bits)).to_le_bytes()[..bytes].to_vec();
        if big_endian {
            sample.reverse();
        }
        out.extend(sample);
    }
    out
}

/// A wav of `data` as the file has it: the plain head (`valid` `None`) of `tag` 1 (integers)
/// or 3 (float), or a `WAVE_FORMAT_EXTENSIBLE` one whose sub-format is `tag`.
fn wav_of(
    path: &Path,
    rate: u32,
    channels: u16,
    container: u16,
    tag: u16,
    valid: Option<u16>,
    data: &[u8],
) {
    let block = channels * container / 8;
    let mut fmt = Vec::new();
    fmt.extend((if valid.is_some() { 0xFFFE } else { tag }).to_le_bytes());
    fmt.extend(channels.to_le_bytes());
    fmt.extend(rate.to_le_bytes());
    fmt.extend((rate * u32::from(block)).to_le_bytes());
    fmt.extend(block.to_le_bytes());
    fmt.extend(container.to_le_bytes());
    if let Some(valid) = valid {
        fmt.extend(22u16.to_le_bytes());
        fmt.extend(valid.to_le_bytes());
        fmt.extend((if channels == 1 { 4u32 } else { 3 }).to_le_bytes());
        fmt.extend(tag.to_le_bytes());
        fmt.extend([
            0x00, 0x00, 0x00, 0x00, 0x10, 0x00, 0x80, 0x00, 0x00, 0xAA, 0x00, 0x38, 0x9B, 0x71,
        ]);
    }
    let mut out = b"RIFF".to_vec();
    out.extend((4 + 8 + fmt.len() as u32 + 8 + data.len() as u32).to_le_bytes());
    out.extend(b"WAVEfmt ");
    out.extend((fmt.len() as u32).to_le_bytes());
    out.extend(fmt);
    out.extend(b"data");
    out.extend((data.len() as u32).to_le_bytes());
    out.extend(data);
    std::fs::write(path, out).unwrap();
}

/// A whole number of Hz as the 80-bit float of an AIFF head.
fn extended(rate: u32) -> [u8; 10] {
    let e = 31 - rate.leading_zeros();
    let mut out = [0u8; 10];
    out[..2].copy_from_slice(&(16_383 + e as u16).to_be_bytes());
    out[2..].copy_from_slice(&(u64::from(rate) << (63 - e)).to_be_bytes());
    out
}

/// An AIFF file of `data` as the file has it; `compression` `Some` makes it an AIFF-C of
/// that kind.
pub(crate) fn aiff_of(
    path: &Path,
    rate: u32,
    channels: u16,
    bits: u16,
    compression: Option<&[u8; 4]>,
    data: &[u8],
) {
    let frames = data.len() as u32 / (u32::from(channels) * u32::from(bits.div_ceil(8)));
    let mut comm = Vec::new();
    comm.extend(channels.to_be_bytes());
    comm.extend(frames.to_be_bytes());
    comm.extend(bits.to_be_bytes());
    comm.extend(extended(rate));
    let mut chunks = Vec::new();
    if let Some(kind) = compression {
        // The version chunk every AIFF-C has, and the kind's name as an empty string.
        chunks.extend(b"FVER");
        chunks.extend(4u32.to_be_bytes());
        chunks.extend(0xA280_5140u32.to_be_bytes());
        comm.extend(kind);
        comm.extend([0, 0]);
    }
    chunks.extend(b"COMM");
    chunks.extend((comm.len() as u32).to_be_bytes());
    chunks.extend(comm);
    chunks.extend(b"SSND");
    chunks.extend((8 + data.len() as u32).to_be_bytes());
    chunks.extend([0; 8]);
    chunks.extend(data);
    if data.len() % 2 == 1 {
        chunks.push(0);
    }
    let mut out = b"FORM".to_vec();
    out.extend((4 + chunks.len() as u32).to_be_bytes());
    out.extend(if compression.is_some() {
        b"AIFC"
    } else {
        b"AIFF"
    });
    out.extend(chunks);
    std::fs::write(path, out).unwrap();
}

#[test]
fn wavs_of_24_and_32_bits_and_with_the_extensible_head_read_sample_for_sample() {
    let dir = temp_dir("audio-wav-kinds");
    let floats = [0.25f32, -0.75, 1.5, 0.001, -1.0, 0.0, 0.5, -0.125];
    let float_bytes: Vec<u8> = floats.iter().flat_map(|v| v.to_le_bytes()).collect();
    // (name, the bits of a sample in the file, tag, valid bits of the extensible head)
    let cases = [
        (
            "int32",
            32,
            1,
            None,
            int_bytes(&exact_values(32), 32, 32, false),
            exact_values(32),
        ),
        ("float32", 32, 3, None, float_bytes.clone(), floats),
        (
            "ext24",
            24,
            1,
            Some(24),
            int_bytes(&exact_values(24), 24, 24, false),
            exact_values(24),
        ),
        (
            "ext24in32",
            32,
            1,
            Some(24),
            int_bytes(&exact_values(24), 24, 32, false),
            exact_values(24),
        ),
        (
            "ext32",
            32,
            1,
            Some(32),
            int_bytes(&exact_values(32), 32, 32, false),
            exact_values(32),
        ),
        ("extfloat32", 32, 3, Some(32), float_bytes, floats),
    ];
    for (name, container, tag, valid, data, want) in cases {
        let path = dir.join(format!("{name}.wav"));
        wav_of(&path, 48_000, 2, container, tag, valid, &data);
        let mut wav = WavPcm::open(&path).expect(name);
        // The bits that hold sound: what the file row shows.
        let shown = valid.unwrap_or(container) as u8;
        assert_eq!(
            (wav.channels(), wav.frames(), wav.sample_rate()),
            (2, 4, 48_000),
            "{name}"
        );
        assert_eq!(
            (wav.bits(), wav.valid_bits()),
            (container as u8, shown),
            "{name}"
        );
        let mut out = [9.0f32; 8];
        assert_eq!(wav.read(0, &mut out).unwrap(), 4, "{name}");
        assert_eq!(out, want, "{name}");
        let mut later = [9.0f32; 4];
        assert_eq!(wav.read(2, &mut later).unwrap(), 2, "{name}");
        assert_eq!(later, want[4..], "{name}");
        assert_eq!(
            facts(&path).unwrap(),
            Facts {
                frames: 4,
                sample_rate: 48_000,
                channels: 2,
                bits: Some(shown)
            },
            "{name}"
        );
        // symphonia reads them the same, for when a wav is decoded (a reference, a sample).
        let (rate, channels, all) = decode_all(&path);
        assert_eq!((rate, channels), (48_000, 2), "{name}");
        assert_eq!(all, want, "{name}");
    }
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_wav_of_24_bits_in_32_bit_containers_is_brought_in_as_24_bits() {
    let root = temp_dir("audio-24in32");
    let file = root.join("ギター.wav");
    let data = int_bytes(&exact_values(24), 24, 32, false);
    wav_of(&file, 48_000, 2, 32, 1, Some(24), &data);
    let store = Arc::new(store(&root));
    let (keeper, rx) = keeper(&store);
    keeper.bring(1, vec![file], Vec::new());
    let AudioNews::Brought { ticket: 1, files } = next(&rx) else {
        panic!("not the answer to the bring");
    };
    let [Brought::In(brought)] = &files[..] else {
        panic!("{files:?}");
    };
    assert_eq!(
        (brought.audio.frames, brought.audio.bits),
        (4, Some(24)),
        "the file row shows 「24 ビット」"
    );
    drop(keeper);
    let _ = std::fs::remove_dir_all(root);
}

/// Valid bits the song file has no word for are brought in as the container's: a song that
/// keeps them opens again (`meloet_songfile::AUDIO_BITS`).
#[test]
fn a_wav_of_20_bits_in_24_or_12_in_16_is_brought_in_with_the_bits_of_its_containers() {
    let root = temp_dir("audio-odd-bits");
    let store = Arc::new(store(&root));
    let (keeper, rx) = keeper(&store);
    for (valid, container) in [(20u16, 24u16), (12, 16)] {
        let file = root.join(format!("{valid}in{container}.wav"));
        let values = exact_values(u32::from(valid));
        let data = int_bytes(&values, valid.into(), container.into(), false);
        wav_of(&file, 48_000, 2, container, 1, Some(valid), &data);
        let mut wav = WavPcm::open(&file).expect("read as it is");
        assert_eq!(
            (wav.bits(), wav.valid_bits()),
            (container as u8, container as u8)
        );
        let mut out = [9.0f32; 8];
        assert_eq!(wav.read(0, &mut out).unwrap(), 4);
        assert_eq!(out, values, "{valid} in {container}");
        let bits = Some(container as u8);
        assert_eq!(facts(&file).unwrap().bits, bits, "{valid} in {container}");

        keeper.bring(u64::from(valid), vec![file], Vec::new());
        let AudioNews::Brought { files, .. } = next(&rx) else {
            panic!("not the answer to the bring");
        };
        let [Brought::In(brought)] = &files[..] else {
            panic!("{files:?}");
        };
        assert_eq!(brought.audio.bits, bits, "{valid} in {container}");
    }
    drop(keeper);
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn an_aiff_reads_as_a_wav_does() {
    let dir = temp_dir("audio-aiff");
    for name in ["a.aif", "B.AIFF", "/tmp/x/声.Aif", "c.aifc", "D.AIFC"] {
        assert!(looks_like_audio(Path::new(name)), "{name}");
    }
    let floats = [0.25f32, -0.75, 1.5, 0.001, -1.0, 0.0, 0.5, -0.125];
    let float_bytes: Vec<u8> = floats.iter().flat_map(|v| v.to_be_bytes()).collect();
    let sowt = int_bytes(&exact_values(16), 16, 16, false);
    // (name, rate, bits, AIFF-C kind, the samples as the file has them, what they read as)
    let cases = [
        (
            "16.aif",
            44_100,
            16,
            None,
            int_bytes(&exact_values(16), 16, 16, true),
            exact_values(16),
        ),
        (
            "24.aiff",
            48_000,
            24,
            None,
            int_bytes(&exact_values(24), 24, 24, true),
            exact_values(24),
        ),
        (
            "32.aif",
            96_000,
            32,
            None,
            int_bytes(&exact_values(32), 32, 32, true),
            exact_values(32),
        ),
        (
            "c-none-24.aif",
            44_100,
            24,
            Some(b"NONE"),
            int_bytes(&exact_values(24), 24, 24, true),
            exact_values(24),
        ),
        (
            "c-sowt-16.aifc",
            22_050,
            16,
            Some(b"sowt"),
            sowt,
            exact_values(16),
        ),
        (
            "c-fl32.AIFC",
            48_000,
            32,
            Some(b"fl32"),
            float_bytes,
            floats,
        ),
    ];
    for (name, rate, bits, kind, data, want) in cases {
        let path = dir.join(name);
        aiff_of(&path, rate, 2, bits, kind, &data);
        assert!(WavPcm::open(&path).is_err(), "{name}");
        assert_eq!(
            facts(&path).unwrap(),
            Facts {
                frames: 4,
                sample_rate: rate,
                channels: 2,
                bits: Some(bits as u8)
            },
            "{name}"
        );
        let (got_rate, channels, all) = decode_all(&path);
        assert_eq!((got_rate, channels), (rate, 2), "{name}");
        assert_eq!(all, want, "{name}");
    }
    // A mono one.
    let mono = dir.join("mono.aif");
    aiff_of(
        &mono,
        44_100,
        1,
        16,
        None,
        &int_bytes(&exact_values(16), 16, 16, true),
    );
    assert_eq!(facts(&mono).unwrap().frames, 8);
    assert_eq!(decode_all(&mono).2, exact_values(16));
    // A compressed kind is not read; by its ending it is a kind meloet reads.
    for name in ["ima4.aif", "ima4.aifc"] {
        let ima = dir.join(name);
        aiff_of(&ima, 44_100, 2, 16, Some(b"ima4"), &[0; 68]);
        assert_eq!(facts(&ima).unwrap_err().why, Unread::Broken, "{name}");
    }
    let _ = std::fs::remove_dir_all(dir);
}

fn store(root: &Path) -> AudioStore {
    AudioStore::new(Some(root.join("state"))).with_cache(Some(root.join("cache")))
}

fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .map(|entries| {
            entries
                .flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names
}

#[test]
fn a_file_is_copied_under_its_name_and_a_second_one_gets_a_number() {
    let root = temp_dir("audio-bring");
    let store = store(&root);
    let work = store.work_dir().unwrap();
    let from = root.join("from");
    std::fs::create_dir_all(from.join("b")).unwrap();
    let first = from.join("ドラム.wav");
    write_wav(&first, 48_000, 1, 16, 100, |i, _| i as f32 / 100.0);
    let other = from.join("b").join("ドラム.wav");
    write_wav(&other, 48_000, 1, 16, 100, |i, _| -(i as f32) / 100.0);

    let before = std::fs::read(&first).unwrap();
    let (name, sha) = store.bring_in(&first, &[]).unwrap();
    assert_eq!(name, "ドラム.wav");
    assert_eq!(sha, sha256_of(&first).unwrap());
    // The copy holds the same bytes, and the file itself is as it was.
    assert_eq!(std::fs::read(work.join(&name)).unwrap(), before);
    assert_eq!(std::fs::read(&first).unwrap(), before);
    // The same file again: the copy that is there is used.
    assert_eq!(store.bring_in(&first, &[]).unwrap().0, "ドラム.wav");
    assert_eq!(names(&work), ["ドラム.wav"]);
    // Another file of the same name.
    let (second, sha2) = store.bring_in(&other, &[]).unwrap();
    assert_eq!(second, "ドラム 2.wav");
    assert_ne!(sha, sha2);
    assert_eq!(store.bring_in(&other, &[]).unwrap().0, "ドラム 2.wav");
    // A name the song's table has for a file that is not found is not given either.
    let third = from.join("声.mp3");
    std::fs::write(&third, b"x").unwrap();
    let taken = ["声.mp3".to_owned(), "声 2.mp3".to_owned()];
    assert_eq!(store.bring_in(&third, &taken).unwrap().0, "声 3.mp3");
    assert_eq!(names(&work), ["ドラム 2.wav", "ドラム.wav", "声 3.mp3"]);
    // A file of that name in the song's folder counts as well.
    let song = root.join("songs/曲");
    std::fs::create_dir_all(song.join(SONG_AUDIO)).unwrap();
    std::fs::copy(&other, song.join(SONG_AUDIO).join("歌.wav")).unwrap();
    store.set_song_dir(Some(song.clone()));
    let fourth = from.join("歌.wav");
    std::fs::copy(&first, &fourth).unwrap();
    assert_eq!(store.bring_in(&fourth, &[]).unwrap().0, "歌 2.wav");
    assert_eq!(
        store.find("歌.wav"),
        Some(song.join(SONG_AUDIO).join("歌.wav"))
    );
    assert_eq!(store.find("歌 2.wav"), Some(work.join("歌 2.wav")));
    assert_eq!(store.find("../歌.wav"), None);
    assert_eq!(store.find("ない.wav"), None);
}

#[test]
fn a_file_named_like_a_device_is_copied_under_a_name_that_is_not_one() {
    let root = temp_dir("audio-bring-device");
    let store = store(&root);
    let work = store.work_dir().unwrap();
    let from = root.join("from");
    std::fs::create_dir_all(&from).unwrap();
    // Only NUL is a device inside a folder on Windows 11, so these are plain files there.
    let mut brought = Vec::new();
    for name in ["Aux.wav", "con.wav", "COM1.wav", "aux.bus.wav"] {
        std::fs::write(from.join(name), name).unwrap();
        let (copy, _) = store.bring_in(&from.join(name), &[]).unwrap();
        assert_eq!(std::fs::read(work.join(&copy)).unwrap(), name.as_bytes());
        assert_eq!(store.find(&copy), Some(work.join(&copy)));
        brought.push(copy);
    }
    let expected = if cfg!(windows) {
        ["Aux_.wav", "con_.wav", "COM1_.wav", "aux_.bus.wav"]
    } else {
        ["Aux.wav", "con.wav", "COM1.wav", "aux.bus.wav"]
    };
    assert_eq!(brought, expected);
}

/// Every file of `names` is whole in one of the places the song looks in.
fn all_found(store: &AudioStore, names: &[String], bytes: &[Vec<u8>]) {
    for (name, want) in names.iter().zip(bytes) {
        let path = store
            .find(name)
            .unwrap_or_else(|| panic!("{name} is found nowhere"));
        assert_eq!(&std::fs::read(path).unwrap(), want, "{name}");
    }
}

#[test]
fn a_save_moves_the_audio_into_the_folder_and_a_save_cut_short_loses_nothing() {
    let root = temp_dir("audio-settle");
    let store = store(&root);
    let work = store.work_dir().unwrap();
    std::fs::create_dir_all(&work).unwrap();
    let names: Vec<String> = ["歌 5.wav", "ドラム.mp3", "ベース.ogg"]
        .map(String::from)
        .to_vec();
    let bytes: Vec<Vec<u8>> = (0..3u8).map(|i| vec![i; 5_000 + usize::from(i)]).collect();
    for (name, bytes) in names.iter().zip(&bytes) {
        std::fs::write(work.join(name), bytes).unwrap();
    }
    // What only the history names stays in the work place.
    std::fs::write(work.join("取り消した歌 9.wav"), b"undone").unwrap();
    let song = root.join("songs/はじめての曲");
    std::fs::create_dir_all(&song).unwrap();
    let audio = song.join(SONG_AUDIO);

    // Cut short before the first file, and after the first: wherever it stops, every file
    // is whole in one of the two places.
    assert!(store.settle_until(&song, &names, 0, &mut |_| {}).is_err());
    all_found(&store, &names, &bytes);
    assert!(store.settle_until(&song, &names, 1, &mut |_| {}).is_err());
    assert_eq!(super::tests::names(&audio), ["歌 5.wav"]);
    all_found(&store, &names, &bytes);
    // A name listed twice, a name that is no plain name and one that is found nowhere.
    let mut asked = names.clone();
    asked.extend(["歌 5.wav", "../x.wav", "ない.wav"].map(String::from));
    store.settle(&song, &asked, &mut |_| {}).unwrap();
    assert_eq!(
        super::tests::names(&audio),
        ["ドラム.mp3", "ベース.ogg", "歌 5.wav"]
    );
    assert_eq!(super::tests::names(&work), ["取り消した歌 9.wav"]);
    all_found(&store, &names, &bytes);
    store.song_moved(song.clone());
    assert_eq!(store.find("歌 5.wav"), Some(audio.join("歌 5.wav")));
    assert_eq!(
        store.find("取り消した歌 9.wav"),
        Some(work.join("取り消した歌 9.wav"))
    );
    // Again: nothing to do.
    store.settle(&song, &names, &mut |_| {}).unwrap();

    // A save under another name copies; the folder before is left as it is, and stays a
    // place to look in for what only the history names.
    std::fs::write(audio.join("前の歌 2.wav"), b"only the history").unwrap();
    let copy = root.join("songs/別の名前");
    std::fs::create_dir_all(&copy).unwrap();
    std::fs::write(work.join("新しい歌 11.wav"), b"new").unwrap();
    let mut saved = names.clone();
    saved.push("新しい歌 11.wav".into());
    store.settle(&copy, &saved, &mut |_| {}).unwrap();
    assert_eq!(
        super::tests::names(&copy.join(SONG_AUDIO)),
        ["ドラム.mp3", "ベース.ogg", "新しい歌 11.wav", "歌 5.wav"]
    );
    assert_eq!(
        super::tests::names(&audio),
        ["ドラム.mp3", "ベース.ogg", "前の歌 2.wav", "歌 5.wav"]
    );
    store.song_moved(copy.clone());
    assert_eq!(
        store.find("歌 5.wav"),
        Some(copy.join(SONG_AUDIO).join("歌 5.wav"))
    );
    assert_eq!(store.find("前の歌 2.wav"), Some(audio.join("前の歌 2.wav")));
    // Undone and saved again: the file comes over from the folder before.
    saved.push("前の歌 2.wav".into());
    store.settle(&copy, &saved, &mut |_| {}).unwrap();
    assert!(copy.join(SONG_AUDIO).join("前の歌 2.wav").is_file());
    assert!(audio.join("前の歌 2.wav").is_file());

    // Another song: the folders of the one before are no place to look in.
    store.set_song_dir(None);
    assert_eq!(store.find("歌 5.wav"), None);
    // The work place is emptied of files, and of nothing else.
    std::fs::create_dir_all(work.join("sub")).unwrap();
    store.clear_work();
    assert_eq!(super::tests::names(&work), ["sub"]);
    assert_eq!(super::tests::names(&audio).len(), 4);
}

#[test]
fn a_song_written_over_another_clashes_with_its_audio_of_these_names_that_is_not_the_same() {
    let root = temp_dir("audio-clash");
    let store = store(&root);
    let work = store.work_dir().unwrap();
    std::fs::create_dir_all(&work).unwrap();
    std::fs::write(work.join("歌 1.wav"), b"mine").unwrap();
    let names = vec!["歌 1.wav".to_owned()];
    let other = root.join("songs/夏の曲");
    std::fs::create_dir_all(&other).unwrap();
    assert!(!store.clashes(&other, &names), "no audio folder there");
    let audio = other.join(SONG_AUDIO);
    std::fs::create_dir_all(&audio).unwrap();
    // Files of other names are left as they are.
    std::fs::write(audio.join("ドラム.wav"), b"theirs").unwrap();
    assert!(!store.clashes(&other, &names));
    // The song's own file there (saved there before).
    std::fs::write(audio.join("歌 1.wav"), b"mine").unwrap();
    assert!(!store.clashes(&other, &names));
    // Other bytes, of the same length and of another.
    std::fs::write(audio.join("歌 1.wav"), b"them").unwrap();
    assert!(store.clashes(&other, &names));
    std::fs::write(audio.join("歌 1.wav"), b"theirs").unwrap();
    assert!(store.clashes(&other, &names));
    // A name the song has no file of: theirs would be played where the song is silent.
    std::fs::remove_file(audio.join("歌 1.wav")).unwrap();
    std::fs::write(audio.join("声 3.wav"), b"theirs").unwrap();
    assert!(!store.clashes(&other, &names));
    assert!(store.clashes(&other, &["声 3.wav".to_owned()]));
    // A file only the history names, in the work place, counts too.
    std::fs::write(work.join("ドラム.wav"), b"undone").unwrap();
    assert!(store.clashes(&other, &names));
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn a_save_says_how_far_it_is_at_most_four_times_a_second() {
    let mut said = Vec::new();
    let mut tell = |s: Settling| said.push(s);
    let mut teller = SettlingTeller {
        tell: &mut tell,
        now: Settling {
            done: 0,
            total: 2,
            done_bytes: 0,
            total_bytes: 300,
        },
        // A quarter of a second has gone by.
        told: Instant::now() - SETTLING_EVERY,
    };
    teller.bytes(100);
    // Not again so soon.
    teller.bytes(50);
    // A file moved by a rename counts all of its bytes when it is in place.
    teller.file_done(200, 150);
    teller.told = Instant::now() - SETTLING_EVERY;
    teller.file_done(100, 0);
    let at = |done, done_bytes| Settling {
        done,
        total: 2,
        done_bytes,
        total_bytes: 300,
    };
    assert_eq!(said, [at(0, 100), at(2, 300)]);

    // Quick work says nothing.
    let root = temp_dir("audio-settling");
    let store = store(&root);
    let work = store.work_dir().unwrap();
    std::fs::create_dir_all(&work).unwrap();
    std::fs::write(work.join("歌 1.wav"), b"a").unwrap();
    let mut said = 0;
    let song = root.join("曲");
    std::fs::create_dir_all(&song).unwrap();
    (store.settle(&song, &["歌 1.wav".to_owned()], &mut |_| said += 1)).unwrap();
    assert_eq!(said, 0);
    assert!(song.join(SONG_AUDIO).join("歌 1.wav").is_file());
}

#[test]
fn a_move_across_file_systems_is_a_copy_that_is_whole_before_the_original_goes() {
    let root = temp_dir("audio-move");
    let (from, to) = (root.join("a.wav"), root.join("b.wav"));
    std::fs::write(&from, vec![7u8; 100_000]).unwrap();
    move_file(&from, &to, true, &mut |_| {}).unwrap();
    assert!(!from.exists());
    assert_eq!(std::fs::read(&to).unwrap(), vec![7u8; 100_000]);
    assert_eq!(names(&root), ["b.wav"]);
    // The copy cannot be made: the original stays.
    let nowhere = root.join("no/such/folder/c.wav");
    assert!(move_file(&to, &nowhere, true, &mut |_| {}).is_err());
    assert!(to.is_file());
}

fn source(id: u32, file: &ImportedFile) -> Arc<AudioSource> {
    Arc::new(AudioSource {
        id: AudioId(id),
        uid: file.audio.uid,
        file: file.audio.file.clone(),
        frames: file.audio.frames,
        sample_rate: file.audio.sample_rate,
        channels: file.audio.channels,
        bits: file.audio.bits,
        sha256: Some(file.sha256),
    })
}

type ImportedFile = meloet_model::ImportedAudio;

fn next(rx: &Receiver<AudioNews>) -> AudioNews {
    rx.recv_timeout(Duration::from_secs(60))
        .expect("the audio thread answers")
}

fn keeper(store: &Arc<AudioStore>) -> (Keeper, Receiver<AudioNews>) {
    let (tx, rx) = mpsc::channel();
    let keeper = Keeper::spawn(store.clone(), move |news| {
        let _ = tx.send(news);
    })
    .unwrap();
    (keeper, rx)
}

#[test]
fn files_are_brought_in_made_ready_and_played_at_the_rate_of_the_engine() {
    let root = temp_dir("audio-keeper");
    let store = Arc::new(store(&root));
    let (keeper, rx) = keeper(&store);
    let from = root.join("from");
    std::fs::create_dir_all(&from).unwrap();
    let wav = from.join("click.wav");
    write_click_wav(&wav);
    let straight = from.join("48k.wav");
    write_wav(&straight, 48_000, 1, 24, 48_000, |i, _| {
        if i == 24_000 { 0.9 } else { 0.0 }
    });
    let text = from.join("声.wav");
    std::fs::write(&text, "音ではない").unwrap();
    let paths = vec![
        wav,
        fixture("click.flac"),
        fixture("click.mp3"),
        fixture("click.ogg"),
        text,
        straight,
    ];
    keeper.bring(7, paths, Vec::new());
    let AudioNews::Brought { ticket: 7, files } = next(&rx) else {
        panic!("not the answer to the bring");
    };
    assert_eq!(files.len(), 6);
    assert_eq!(
        files[4],
        Brought::Unreadable("声.wav".into(), decode::Unread::Broken)
    );
    let read: Vec<ImportedFile> = (files.into_iter())
        .filter_map(|f| match f {
            Brought::In(file) => Some(file),
            Brought::Unreadable(..) => None,
        })
        .collect();
    assert_eq!(
        read.iter()
            .map(|f| (f.audio.file.as_str(), f.name.as_str()))
            .collect::<Vec<_>>(),
        [
            ("click.wav", "click"),
            ("click.flac", "click"),
            ("click.mp3", "click"),
            ("click.ogg", "click"),
            ("48k.wav", "48k")
        ]
    );
    let work = store.work_dir().unwrap();
    assert_eq!(
        names(&work),
        [
            "48k.wav",
            "click.flac",
            "click.mp3",
            "click.ogg",
            "click.wav"
        ]
    );
    for f in &read[..4] {
        assert_eq!(
            (f.audio.frames, f.audio.sample_rate, f.audio.channels),
            (44_100, 44_100, 2)
        );
        assert_eq!(f.sha256, sha256_of(&work.join(&f.audio.file)).unwrap());
    }
    // The same bytes get the same key, other bytes another.
    assert_ne!(read[0].audio.uid, read[1].audio.uid);

    let sources: Vec<Arc<AudioSource>> = read
        .iter()
        .enumerate()
        .map(|(i, f)| source(10 + i as u32, f))
        .collect();
    let table = sources.iter().map(|s| (s.uid, s.file.clone())).collect();
    store.set_sources(table);
    // Nothing plays yet but the wav that is at the rate already.
    for (i, s) in sources.iter().enumerate() {
        assert_eq!(store.open(&s.uid, 48_000).is_some(), i == 4, "{}", s.file);
    }
    let before = store.generation();
    keeper.watch(3, sources.clone(), Some(48_000));
    let mut done = 0;
    let mut growing = 0;
    while done < 5 {
        match next(&rx) {
            AudioNews::States { serial, states } => {
                assert_eq!(serial, 3);
                let want: Vec<_> = (sources.iter().enumerate())
                    .map(|(i, s)| {
                        (
                            s.uid,
                            if i == 4 {
                                SourceState::Ready
                            } else {
                                SourceState::Loading
                            },
                        )
                    })
                    .collect();
                assert_eq!(states, want);
            }
            AudioNews::Peaks { .. } => growing += 1,
            AudioNews::Progress { percent, .. } => assert!(percent <= 99),
            AudioNews::Done { ok, .. } => {
                assert!(ok);
                done += 1;
            }
            other => panic!("{other:?}"),
        }
    }
    assert_eq!(growing, 5);
    assert!(store.generation() > before);
    // Every file plays at 48 kHz now: one second, the click in its middle.
    for s in &sources {
        let mut pcm = store
            .open(&s.uid, 48_000)
            .unwrap_or_else(|| panic!("{}", s.file));
        assert_eq!(pcm.frames(), 48_000, "{}", s.file);
        let channels = usize::from(pcm.channels());
        assert_eq!(channels, usize::from(s.channels));
        let mut all = vec![0.0f32; 48_000 * channels];
        assert_eq!(pcm.read(0, &mut all).unwrap(), 48_000);
        assert_eq!(loudest(&all, channels), 24_000, "{}", s.file);
        // Their peaks are those of the file as it is, in its own frames.
        let head = read_peaks_head(&store.peaks_path(&s.uid).unwrap()).unwrap();
        assert_eq!(
            (head.frames, head.channels),
            (s.frames, s.channels),
            "{}",
            s.file
        );
        assert_eq!(head.counts[0], s.frames.div_ceil(256) as u32);
    }
    assert_eq!(names(&root.join("cache/audio")).len(), 4);
    // At the rate of the files themselves the wav plays as it is; the others were not
    // made for that rate.
    assert!(store.open(&sources[0].uid, 44_100).is_some());
    assert!(store.open(&sources[2].uid, 44_100).is_none());
    assert!(store.open(&[0; 16], 48_000).is_none());

    // Asked again: everything is ready, and nothing is made twice.
    keeper.watch(4, sources.clone(), Some(48_000));
    let AudioNews::States { states, .. } = next(&rx) else {
        panic!("not the states");
    };
    assert!(states.iter().all(|(_, state)| *state == SourceState::Ready));

    // A file that is gone is missing, and is found again from another place.
    std::fs::remove_file(work.join("click.ogg")).unwrap();
    keeper.watch(5, sources.clone(), Some(48_000));
    let AudioNews::States { states, .. } = next(&rx) else {
        panic!("not the states");
    };
    assert_eq!(states[3], (sources[3].uid, SourceState::Missing));
    assert!(store.open(&sources[3].uid, 48_000).is_none());
    // Not that audio: another rate.
    keeper.find(sources[3].clone(), work.join("48k.wav"));
    assert_eq!(
        next(&rx),
        AudioNews::Found {
            audio: 13,
            file: "48k.wav".into(),
            found: Finding::Mismatch
        }
    );
    keeper.find(sources[3].clone(), fixture("click.ogg"));
    assert_eq!(
        next(&rx),
        AudioNews::Found {
            audio: 13,
            file: "click.ogg".into(),
            found: Finding::Taken
        }
    );
    assert!(store.open(&sources[3].uid, 48_000).is_some());

    // With the work place emptied nothing is found; without a stream nothing is made.
    store.clear_work();
    keeper.watch(6, sources, None);
    let AudioNews::States { states, .. } = next(&rx) else {
        panic!("not the states");
    };
    assert!(
        states
            .iter()
            .all(|(_, state)| *state == SourceState::Missing)
    );
    assert!(names(&work).is_empty());
}

#[test]
fn a_long_file_says_how_far_it_is_and_work_for_a_song_that_is_gone_is_given_up() {
    let root = temp_dir("audio-long");
    let store = Arc::new(store(&root));
    // A release build makes the four minutes ready faster than it says how far it is twice.
    let (tx, rx) = mpsc::channel();
    let tell = move |news| {
        let _ = tx.send(news);
    };
    let keeper = Keeper::spawn_paused(store.clone(), Duration::from_micros(150), tell).unwrap();
    let from = root.join("from");
    std::fs::create_dir_all(&from).unwrap();
    // Four minutes at 44.1 kHz.
    let long = from.join("long.wav");
    write_wav(&long, 44_100, 1, 16, 240 * 44_100, |i, _| {
        ((i % 100) as f32 - 50.0) / 100.0
    });
    keeper.bring(1, vec![long], Vec::new());
    let AudioNews::Brought { files, .. } = next(&rx) else {
        panic!("not the answer to the bring");
    };
    let Brought::In(file) = &files[0] else {
        panic!("the file reads");
    };
    let long = source(1, file);
    keeper.watch(1, vec![long.clone()], Some(48_000));
    let mut percents = Vec::new();
    let started = std::time::Instant::now();
    loop {
        match next(&rx) {
            AudioNews::Progress { percent, .. } => {
                percents.push((percent, started.elapsed()));
                if percents.len() == 2 {
                    break;
                }
            }
            AudioNews::Done { .. } => panic!("done before it said how far it is"),
            _ => {}
        }
    }
    // Going up, and no more often than a few times a second.
    assert!(percents[0].0 < percents[1].0);
    assert!(percents[1].1 - percents[0].1 >= Duration::from_millis(200));
    // Another song: the work is given up, and the half-made file is gone.
    keeper.watch(2, Vec::new(), Some(48_000));
    loop {
        if let AudioNews::States { serial: 2, states } = next(&rx) {
            assert!(states.is_empty());
            break;
        }
    }
    assert!(names(&root.join("cache/audio")).is_empty());
    assert!(store.open(&long.uid, 48_000).is_none());
}

/// Not a measurement, only the order of it (run alone: `cargo test -p meloet-core --lib
/// how_long -- --ignored --nocapture`): what bringing in a five-minute mp3 costs. The mp3
/// is made here with ffmpeg.
#[test]
#[ignore = "needs ffmpeg, and prints times"]
fn how_long_a_five_minute_mp3_takes() {
    let root = temp_dir("audio-time");
    let mp3 = root.join("five.mp3");
    let made = std::process::Command::new("ffmpeg")
        .args(["-loglevel", "error", "-y", "-f", "lavfi", "-i"])
        .arg("anoisesrc=d=300:c=pink:r=44100:a=0.3")
        .args(["-ac", "2", "-c:a", "libmp3lame", "-b:a", "192k"])
        .arg(&mp3)
        .status()
        .expect("ffmpeg runs");
    assert!(made.success());
    let store = Arc::new(store(&root));
    let (keeper, rx) = keeper(&store);
    let started = std::time::Instant::now();
    keeper.bring(1, vec![mp3], Vec::new());
    let AudioNews::Brought { files, .. } = next(&rx) else {
        panic!("not the answer to the bring");
    };
    eprintln!("copied, hashed and counted in {:?}", started.elapsed());
    let Brought::In(file) = &files[0] else {
        panic!("the file reads");
    };
    assert_eq!(file.audio.frames, 300 * 44_100);
    let started = std::time::Instant::now();
    keeper.watch(1, vec![source(1, file)], Some(48_000));
    let mut told = 0;
    loop {
        match next(&rx) {
            AudioNews::Progress { .. } => told += 1,
            AudioNews::Done { ok, .. } => {
                assert!(ok);
                break;
            }
            _ => {}
        }
    }
    eprintln!(
        "decoded, resampled to 48 kHz and peaks made in {:?} ({told} percents told)",
        started.elapsed()
    );
}

#[test]
fn a_found_file_with_other_contents_is_made_ready_again_from_itself() {
    let root = temp_dir("audio-found-other");
    let store = Arc::new(store(&root));
    let (keeper, rx) = keeper(&store);
    let ogg = fixture("click.ogg");
    let source = Arc::new(AudioSource {
        id: AudioId(13),
        uid: [7; 16],
        file: "声.ogg".into(),
        frames: 44_100,
        sample_rate: 44_100,
        channels: 2,
        bits: None,
        sha256: Some(sha256_of(&ogg).unwrap()),
    });
    store.set_sources(vec![(source.uid, source.file.clone())]);
    // What was made from the file before it went missing, and what another file has.
    let made = |uid: &[u8; 16], rate: u32| {
        let path = store.cache_path(uid, rate).unwrap();
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        write_wav(&path, rate, 2, 32, 480, |_, _| 0.5);
        path
    };
    let decoded = [made(&source.uid, 48_000), made(&source.uid, 96_000)];
    let other = made(&[8; 16], 48_000);
    let peaks = store.peaks_path(&source.uid).unwrap();
    std::fs::create_dir_all(peaks.parent().unwrap()).unwrap();
    std::fs::write(&peaks, b"old peaks").unwrap();
    let found = |path: &Path| {
        keeper.find(source.clone(), path.to_owned());
        let AudioNews::Found { found, .. } = next(&rx) else {
            panic!("not found");
        };
        found
    };

    // The same bytes: what was made from them is still theirs.
    assert_eq!(found(&ogg), Finding::Taken);
    assert!(decoded.iter().all(|p| p.is_file()) && peaks.is_file());
    assert!(store.take_redone().is_empty());
    assert_eq!(
        store.playable(&source.uid, &source.file, 48_000),
        Playable::Ready
    );

    // Other bytes at the same rate and channels: made again from the file found.
    let work = store.work_dir().unwrap();
    std::fs::remove_file(work.join(&source.file)).unwrap();
    assert_eq!(found(&fixture("click.mp3")), Finding::Taken);
    assert!(decoded.iter().all(|p| !p.exists()) && !peaks.exists());
    assert!(other.is_file());
    // The core lets go of the audio made for its clips.
    assert_eq!(store.take_redone(), [source.uid]);
    assert!(store.take_redone().is_empty());
    assert_eq!(
        store.playable(&source.uid, &source.file, 48_000),
        Playable::NeedsCache(work.join(&source.file))
    );
}

#[test]
fn a_file_that_cannot_be_copied_in_says_so() {
    let root = temp_dir("audio-not-copied");
    // No state folder: no work place.
    let store = Arc::new(AudioStore::new(None).with_cache(Some(root.join("cache"))));
    let (keeper, rx) = keeper(&store);
    keeper.bring(
        1,
        vec![fixture("click.ogg"), root.join("ない.mp3")],
        Vec::new(),
    );
    let AudioNews::Brought { files, .. } = next(&rx) else {
        panic!("not brought");
    };
    assert_eq!(
        files,
        [
            Brought::Unreadable("click.ogg".into(), Unread::NotCopied),
            Brought::Unreadable("ない.mp3".into(), Unread::Broken)
        ]
    );
    let source = Arc::new(AudioSource {
        id: AudioId(13),
        uid: [7; 16],
        file: "声.ogg".into(),
        frames: 44_100,
        sample_rate: 44_100,
        channels: 2,
        bits: None,
        sha256: None,
    });
    keeper.find(source, fixture("click.ogg"));
    assert_eq!(
        next(&rx),
        AudioNews::Found {
            audio: 13,
            file: "click.ogg".into(),
            found: Finding::NotCopied
        }
    );
}

/// A file of the work place as a source of the song, its numbers as [`facts`] gives them.
fn work_source(store: &AudioStore, name: &str, uid: u8) -> Arc<AudioSource> {
    let path = store.work_dir().unwrap().join(name);
    let facts = facts(&path).unwrap();
    let source = Arc::new(AudioSource {
        id: AudioId(u32::from(uid)),
        uid: [uid; 16],
        file: name.into(),
        frames: facts.frames,
        sample_rate: facts.sample_rate,
        channels: facts.channels,
        bits: facts.bits,
        sha256: None,
    });
    store.set_sources(vec![(source.uid, source.file.clone())]);
    source
}

/// Watches `source` at `rate` until it is done: whether it was made ready.
fn made_ready(store: &Arc<AudioStore>, source: &Arc<AudioSource>, rate: u32) -> bool {
    let (keeper, rx) = keeper(store);
    keeper.watch(1, vec![source.clone()], Some(rate));
    loop {
        if let AudioNews::Done { ok, .. } = next(&rx) {
            return ok;
        }
    }
}

#[test]
fn a_file_whose_peaks_cannot_be_kept_still_plays() {
    let root = temp_dir("audio-no-peaks");
    let store = Arc::new(store(&root));
    // The folder of the peaks cannot be made: a file has its name.
    std::fs::create_dir_all(root.join("cache")).unwrap();
    std::fs::write(root.join("cache").join(CACHE_PEAKS), b"not a folder").unwrap();
    let work = store.work_dir().unwrap();
    std::fs::create_dir_all(&work).unwrap();
    write_click_wav(&work.join("click.wav"));
    let source = work_source(&store, "click.wav", 3);
    assert!(made_ready(&store, &source, 48_000));
    assert!(store.open(&source.uid, 48_000).is_some());
}

#[test]
fn nothing_is_left_in_the_cache_when_the_resampler_cannot_be_made() {
    let root = temp_dir("audio-no-resampler");
    let store = Arc::new(store(&root));
    let work = store.work_dir().unwrap();
    std::fs::create_dir_all(&work).unwrap();
    std::fs::copy(fixture("click.flac"), work.join("click.flac")).unwrap();
    let source = work_source(&store, "click.flac", 5);
    // No resampler goes to a rate of 0.
    assert!(!made_ready(&store, &source, 0));
    assert_eq!(
        names(&root.join("cache").join(CACHE_AUDIO)),
        [] as [String; 0]
    );
}

#[test]
fn a_flac_that_holds_less_than_its_head_says_gets_its_peaks_once() {
    let root = temp_dir("audio-short-flac");
    let store = Arc::new(store(&root));
    let work = store.work_dir().unwrap();
    std::fs::create_dir_all(&work).unwrap();
    // click.flac with a head that says 1000 frames more: the frames of STREAMINFO are
    // the low 36 bits of bytes 18 to 25.
    let mut bytes = std::fs::read(fixture("click.flac")).unwrap();
    let word = u64::from_be_bytes(bytes[18..26].try_into().unwrap());
    assert_eq!(word & 0xF_FFFF_FFFF, 44_100);
    bytes[18..26].copy_from_slice(&(word + 1_000).to_be_bytes());
    std::fs::write(work.join("short.flac"), bytes).unwrap();
    let source = work_source(&store, "short.flac", 6);
    assert_eq!(source.frames, 45_100);
    assert!(made_ready(&store, &source, 44_100));
    assert_eq!(decode_all(&work.join("short.flac")).2.len(), 2 * 44_100);

    // The next start: the file is ready, and its peaks are not made again.
    let (keeper, rx) = keeper(&store);
    keeper.watch(2, vec![source.clone()], Some(44_100));
    keeper.measure(3, Vec::new());
    let mut made = Vec::new();
    loop {
        match next(&rx) {
            AudioNews::States { states, .. } => {
                assert_eq!(states, [(source.uid, SourceState::Ready)]);
            }
            AudioNews::Measured { .. } => break,
            other => made.push(other),
        }
    }
    assert!(made.is_empty(), "{made:?}");
}

#[test]
fn a_save_removes_what_a_save_cut_short_left_in_the_folder() {
    let root = temp_dir("audio-left-parts");
    let store = store(&root);
    let song = root.join("songs/曲");
    let audio = song.join(SONG_AUDIO);
    std::fs::create_dir_all(&audio).unwrap();
    let hour_ago = SystemTime::now() - Duration::from_secs(3_600);
    let put = |name: &str, old: bool| {
        let path = audio.join(name);
        std::fs::write(&path, b"x").unwrap();
        if old {
            let file = std::fs::File::options().write(true).open(&path).unwrap();
            file.set_modified(hour_ago).unwrap();
        }
    };
    put("歌 1.wav.part", true);
    put("ドラム.MP3.part", true);
    // One being written now, one meloet does not name so, and an audio file.
    put("歌 2.wav.part", false);
    put("メモ.txt.part", true);
    put("歌 3.wav", true);
    store.settle(&song, &[], &mut |_| {}).unwrap();
    assert_eq!(
        names(&audio),
        ["メモ.txt.part", "歌 2.wav.part", "歌 3.wav"]
    );
}

#[cfg(target_os = "linux")]
#[test]
fn a_file_brought_in_never_takes_the_place_of_one_that_has_its_name() {
    let root = temp_dir("audio-bring-link");
    let store = store(&root);
    let work = store.work_dir().unwrap();
    std::fs::create_dir_all(&work).unwrap();
    // The name is there, and is not a file the song finds: a link to nothing.
    std::os::unix::fs::symlink(root.join("nowhere"), work.join("ドラム.wav")).unwrap();
    let from = root.join("ドラム.wav");
    write_wav(&from, 48_000, 1, 16, 100, |i, _| i as f32 / 100.0);
    assert_eq!(store.bring_in(&from, &[]).unwrap().0, "ドラム 2.wav");
    let link = work.join("ドラム.wav").symlink_metadata().unwrap();
    assert!(link.file_type().is_symlink());
    assert_eq!(names(&work), ["ドラム 2.wav", "ドラム.wav"]);
}

/// A file deep in folders of Japanese names with spaces, past the 260 UTF-16 units of a path
/// in the old Win32 calls, with meloet's own folders and the song's as deep: it is brought in,
/// made ready at another rate, and moved into the song's folder.
#[cfg(windows)]
#[test]
fn a_file_deep_in_folders_of_japanese_names_is_brought_in_made_ready_and_saved() {
    use std::os::windows::ffi::OsStrExt;
    let root = temp_dir("audio-deep");
    let deep = |top: &str| {
        let mut dir = root.join(top);
        while dir.as_os_str().encode_wide().count() < 300 {
            dir.push("とても長い名前のフォルダ 0123456789");
        }
        std::fs::create_dir_all(&dir).unwrap();
        dir
    };
    let file = deep("音 の 素材").join("ドラム ループ.wav");
    write_click_wav(&file);
    let store = Arc::new(store(&deep("meloet の 場所")));
    let (keeper, rx) = keeper(&store);
    keeper.bring(1, vec![file.clone()], Vec::new());
    let AudioNews::Brought { ticket: 1, files } = next(&rx) else {
        panic!("not the answer to the bring");
    };
    let [Brought::In(brought)] = &files[..] else {
        panic!("{files:?}");
    };
    assert_eq!(brought.audio.file, "ドラム ループ.wav");
    assert_eq!(brought.sha256, sha256_of(&file).unwrap());
    let sources = vec![source(1, brought)];
    store.set_sources(vec![(brought.audio.uid, brought.audio.file.clone())]);
    keeper.watch(2, sources.clone(), Some(48_000));
    loop {
        match next(&rx) {
            AudioNews::Done { ok, .. } => break assert!(ok),
            AudioNews::States { .. } | AudioNews::Peaks { .. } | AudioNews::Progress { .. } => {}
            other => panic!("{other:?}"),
        }
    }
    let mut pcm = store.open(&brought.audio.uid, 48_000).unwrap();
    let mut all = vec![0.0f32; 48_000 * 2];
    assert_eq!(pcm.read(0, &mut all).unwrap(), 48_000);
    assert_eq!(loudest(&all, 2), 24_000);
    assert!(read_peaks_head(&store.peaks_path(&brought.audio.uid).unwrap()).is_ok());

    let song = deep("曲 の フォルダ").join("はじめて の 曲");
    std::fs::create_dir_all(&song).unwrap();
    let names = [brought.audio.file.clone()];
    store.settle(&song, &names, &mut |_| {}).unwrap();
    store.song_moved(song.clone());
    let real = |p: &Path| std::fs::canonicalize(p).unwrap();
    let kept = store.find(&names[0]).unwrap();
    assert_eq!(real(&kept), real(&song.join(SONG_AUDIO).join(&names[0])));
    assert_eq!(std::fs::read(&kept).unwrap(), std::fs::read(&file).unwrap());
    assert_eq!(decode_all(&kept), decode_all(&file));
}
