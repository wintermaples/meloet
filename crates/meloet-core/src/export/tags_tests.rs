use std::path::Path;

use lofty::file::TaggedFileExt;
use lofty::tag::{Accessor, TagType};
use meloet_export::info::{ExportPicture, PictureKind, SongInfo};
use meloet_export::sink::{self, SinkSpec};
use meloet_export::tags::write;
use meloet_export::test_help::picture;
use meloet_protocol::{ExportFormat, RecordFormat};

use crate::audiofiles::decode::Decoder;
use crate::audiofiles::wav::WavPcm;
use crate::pcm::PcmFile;
use crate::settings::temp_dir;

fn spec(format: ExportFormat) -> SinkSpec {
    SinkSpec {
        format,
        sample_rate: 48_000,
        channels: 2,
        bits: RecordFormat::Bits24,
        mp3_kbps: meloet_protocol::EXPORT_MP3_DEFAULT_KBPS,
    }
}

fn audio() -> Vec<f32> {
    (0..2 * 10_000)
        .map(|i| ((i / 2) as f32 * 0.03).sin() * 0.5)
        .collect()
}

fn written(path: &Path, format: ExportFormat) {
    let mut out = sink::create(path, spec(format)).unwrap();
    out.write(&audio()).unwrap();
    out.finish().unwrap();
}
fn decoded(path: &Path) -> Vec<f32> {
    let mut file = Decoder::open(path).unwrap();
    let mut out = Vec::new();
    while let Some((_, block)) = file.next_block().unwrap() {
        out.extend_from_slice(block);
    }
    out
}
fn info(picture: Option<ExportPicture>) -> SongInfo {
    SongInfo {
        title: "はじめての曲".into(),
        artist: "わたし".into(),
        picture,
    }
}
#[test]
fn a_flac_says_its_title_artist_and_picture_and_holds_the_same_samples() {
    let dir = temp_dir("export-tags-flac");
    let path = dir.join("a.flac");
    written(&path, ExportFormat::Flac);
    let before = decoded(&path);
    let picture = picture(PictureKind::Jpeg);
    write(&path, ExportFormat::Flac, &info(Some(picture.clone()))).unwrap();

    let file = lofty::read_from_path(&path).unwrap();
    let tag = file.tag(TagType::VorbisComments).unwrap();
    assert_eq!(tag.title().as_deref(), Some("はじめての曲"));
    assert_eq!(tag.artist().as_deref(), Some("わたし"));
    assert_eq!(tag.pictures().len(), 1);
    assert_eq!(tag.pictures()[0].data(), &picture.data[..]);
    assert_eq!(decoded(&path), before);
    assert_eq!(Decoder::open(&path).unwrap().header_frames(), Some(10_000));
    let _ = std::fs::remove_dir_all(dir);
}
#[test]
fn a_wav_says_its_title_and_artist_and_holds_the_same_samples() {
    let dir = temp_dir("export-tags-wav");
    let path = dir.join("a.wav");
    written(&path, ExportFormat::Wav);
    let bytes = std::fs::read(&path).unwrap();
    // A picture is not for a wav.
    write(
        &path,
        ExportFormat::Wav,
        &info(Some(picture(PictureKind::Png))),
    )
    .unwrap();

    // On Windows the texts may be in the PC's code page (meloet_export::tags::info_text).
    assert_eq!(
        meloet_export::test_help::riff_info(&path).unwrap(),
        [
            (*b"INAM", meloet_export::tags::info_text("はじめての曲")),
            (*b"IART", meloet_export::tags::info_text("わたし")),
        ]
    );
    let file = lofty::read_from_path(&path).unwrap();
    assert!(file.tags().iter().all(|t| t.pictures().is_empty()));
    // The audio is as it was, and the list comes after it.
    let now = std::fs::read(&path).unwrap();
    assert!(now.len() > bytes.len());
    assert_eq!(now[8..bytes.len()], bytes[8..]);
    let riff = u32::from_le_bytes(now[4..8].try_into().unwrap());
    assert_eq!(u64::from(riff) + 8, now.len() as u64);
    let mut wav = WavPcm::open(&path).unwrap();
    assert_eq!(wav.frames(), 10_000);
    let mut samples = vec![0.0; 20_000];
    wav.read(0, &mut samples).unwrap();
    assert_eq!(samples, decoded(&path));
    let _ = std::fs::remove_dir_all(dir);
}
