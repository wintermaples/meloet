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

fn titled(title: &str, artist: &str) -> SongInfo {
    SongInfo {
        title: title.into(),
        artist: artist.into(),
        picture: None,
    }
}

#[test]
fn the_info_list_holds_each_text_ended_by_a_0_and_padded_to_even() {
    let list = riff_info_list(&titled("ab", "abc")).unwrap();
    let mut want = b"LIST".to_vec();
    want.extend(28u32.to_le_bytes());
    want.extend(b"INFO");
    want.extend(b"INAM\x03\0\0\0ab\0\0");
    want.extend(b"IART\x04\0\0\0abc\0");
    assert_eq!(list, want);

    let only_title = riff_info_list(&titled("Song", " ")).unwrap();
    assert_eq!(&only_title[12..16], b"INAM");
    assert_eq!(only_title.len(), 12 + 8 + 6);
    assert!(riff_info_list(&titled("", "  ")).unwrap().is_empty());
    assert!(riff_info_list(&SongInfo::default()).unwrap().is_empty());
}

#[test]
fn texts_written_as_utf8_make_the_list_lofty_makes() {
    use lofty::config::WriteOptions;
    use lofty::tag::{TagExt, TagType};
    let cases = [
        titled("First song", "me"),
        titled("ab", "abc"),
        titled("Song", ""),
        titled("", "Someone"),
        titled("はじめての曲 - ベース", "わたし"),
        titled("Café", "Señor"),
    ];
    let mut compared = 0;
    for info in &cases {
        let utf8 = |t: &str| info_text(t) == t.as_bytes();
        if !(utf8(&info.title) && utf8(&info.artist)) {
            continue;
        }
        let mut lofty = Vec::new();
        (tag_of(TagType::RiffInfo, info).dump_to(&mut lofty, WriteOptions::default())).unwrap();
        assert_eq!(riff_info_list(info).unwrap(), lofty, "{info:?}");
        compared += 1;
    }
    assert!(compared >= 4, "{compared}");
}

#[test]
fn a_wav_holds_its_title_and_artist_as_this_pc_writes_them_after_its_audio() {
    use lofty::file::TaggedFileExt;
    use lofty::tag::{Accessor, TagType};
    let dir = temp_dir("export-tags-wav-text");
    let path = dir.join("a.wav");
    for (title, artist) in [
        ("はじめての曲", "わたし"),
        ("Song 1", "Café"),
        ("曲🎹", "me"),
    ] {
        written(&path, ExportFormat::Wav);
        let before = std::fs::read(&path).unwrap();
        write(&path, ExportFormat::Wav, &titled(title, artist)).unwrap();
        let now = std::fs::read(&path).unwrap();

        assert_eq!(
            crate::test_help::riff_info(&path).unwrap(),
            [(*b"INAM", info_text(title)), (*b"IART", info_text(artist))]
        );
        assert_eq!(now[..4], before[..4]);
        assert_eq!(now[8..before.len()], before[8..], "the audio is as it was");
        let list = riff_info_list(&titled(title, artist)).unwrap();
        assert_eq!(now[before.len()..], list[..]);

        // Other readers still read the file; lofty reads texts only as UTF-8.
        let file = lofty::read_from_path(&path).unwrap();
        if info_text(title) == title.as_bytes() {
            let tag = file.tag(TagType::RiffInfo).unwrap();
            assert_eq!(tag.title().as_deref(), Some(title));
        }
    }
    let _ = std::fs::remove_dir_all(dir);
}
