use std::path::Path;

use meloet_protocol::{EXPORT_PICTURE_MAX_BYTES, ExportFormat, RecordFormat};

use super::*;
use crate::sink::{self, SinkSpec};
use crate::test_help::{picture_bytes, temp_dir};

#[test]
fn a_png_or_a_jpg_up_to_5_mib_is_taken_and_anything_else_is_not() {
    let dir = temp_dir("export-picture");
    let at = |name: &str, bytes: &[u8]| {
        let path = dir.join(name);
        std::fs::write(&path, bytes).unwrap();
        path
    };
    let png = at("表紙.png", &picture_bytes(PictureKind::Png, 100));
    let taken = read_picture(&png).unwrap();
    assert_eq!(
        (taken.name.as_str(), taken.kind, taken.data.len()),
        ("表紙.png", PictureKind::Png, 133)
    );
    // The ending does not decide: the bytes do.
    let jpg = at("photo.PNG", &picture_bytes(PictureKind::Jpeg, 10));
    assert_eq!(read_picture(&jpg).unwrap().kind, PictureKind::Jpeg);

    let head = picture_bytes(PictureKind::Png, 0).len();
    let max = EXPORT_PICTURE_MAX_BYTES as usize;
    let just = at("just.png", &picture_bytes(PictureKind::Png, max - head));
    assert_eq!(read_picture(&just).unwrap().data.len(), max);
    let over = at("over.png", &picture_bytes(PictureKind::Png, max - head + 1));
    assert_eq!(read_picture(&over), Err(PictureProblem::TooLarge));

    let gif = at("a.gif", b"GIF89a\x10\x00\x10\x00\x00\x00\x00");
    assert_eq!(read_picture(&gif), Err(PictureProblem::Unreadable));
    let cut = at("cut.png", &picture_bytes(PictureKind::Png, 0)[..12]);
    assert_eq!(read_picture(&cut), Err(PictureProblem::Unreadable));
    let empty = at("empty.jpg", b"");
    assert_eq!(read_picture(&empty), Err(PictureProblem::Unreadable));
    assert_eq!(
        read_picture(&dir.join("gone.png")),
        Err(PictureProblem::Unreadable)
    );
    assert_eq!(read_picture(&dir), Err(PictureProblem::Unreadable));
    let _ = std::fs::remove_dir_all(dir);
}
#[test]
fn a_track_of_tracks_is_titled_after_the_song() {
    let info = SongInfo {
        title: "はじめての曲".into(),
        artist: "わたし".into(),
        picture: None,
    };
    assert_eq!(info.for_track("ベース").title, "はじめての曲 - ベース");
    assert_eq!(info.for_track("ベース").artist, "わたし");
    let untitled = SongInfo {
        title: " ".into(),
        ..info.clone()
    };
    assert_eq!(untitled.for_track("ベース").title, "ベース");
    assert_eq!(info.for_track("").title, "はじめての曲");
}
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
#[test]
fn nothing_is_written_for_no_information() {
    let dir = temp_dir("export-tags-none");
    for (name, format) in [("a.wav", ExportFormat::Wav), ("a.flac", ExportFormat::Flac)] {
        let path = dir.join(name);
        written(&path, format);
        let before = std::fs::read(&path).unwrap();
        let blank = SongInfo {
            title: "  ".into(),
            ..SongInfo::default()
        };
        write(&path, format, &blank).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), before);
    }
    let _ = std::fs::remove_dir_all(dir);
}
