//! 「曲の情報」 of an export: the title, the artist and the picture, written
//! into a finished file of the work place before it is moved. An mp3 holds an ID3v2 tag and
//! a flac Vorbis comments and a picture block (lofty 0.25.5); a wav a RIFF INFO list that
//! meloet writes itself (the title and the artist: a wav holds no picture).

use std::fs::OpenOptions;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::Path;

use lofty::config::WriteOptions;
use lofty::picture::{MimeType, Picture, PictureInformation, PictureType};
use lofty::tag::{Accessor, Tag, TagExt, TagType};
use meloet_protocol::{EXPORT_PICTURE_MAX_BYTES, ExportFormat};

use crate::info::{ExportPicture, PictureKind, PictureProblem, SongInfo};

/// Reads the picture at `path` for 「絵」: a png or a jpg of at most
/// `EXPORT_PICTURE_MAX_BYTES`. It reads up to that many bytes: not on a thread that must
/// not wait.
pub fn read_picture(path: &Path) -> Result<ExportPicture, PictureProblem> {
    let name = (path.file_name()).map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    let file = std::fs::File::open(path).map_err(|_| PictureProblem::Unreadable)?;
    let mut data = Vec::new();
    // One byte more than may be taken: a file that grows while it is read is too large too.
    (file.take(EXPORT_PICTURE_MAX_BYTES + 1))
        .read_to_end(&mut data)
        .map_err(|_| PictureProblem::Unreadable)?;
    if data.len() as u64 > EXPORT_PICTURE_MAX_BYTES {
        return Err(PictureProblem::TooLarge);
    }
    let kind = if PictureInformation::from_png(&data).is_ok() {
        PictureKind::Png
    } else if PictureInformation::from_jpeg(&data).is_ok() {
        PictureKind::Jpeg
    } else {
        return Err(PictureProblem::Unreadable);
    };
    Ok(ExportPicture {
        name,
        kind,
        data: data.into(),
    })
}

fn tag_failed(e: impl std::fmt::Display) -> io::Error {
    io::Error::other(format!("song information: {e}"))
}

/// The tag of `info` as `kind`; a RIFF INFO list (a wav) holds no picture.
fn tag_of(kind: TagType, info: &SongInfo) -> Tag {
    let mut tag = Tag::new(kind);
    if !info.title.trim().is_empty() {
        tag.set_title(info.title.clone());
    }
    if !info.artist.trim().is_empty() {
        tag.set_artist(info.artist.clone());
    }
    if let Some(picture) = info.picture.as_ref().filter(|_| kind != TagType::RiffInfo) {
        let mime = match picture.kind {
            PictureKind::Png => MimeType::Png,
            PictureKind::Jpeg => MimeType::Jpeg,
        };
        tag.push_picture(
            Picture::unchecked(picture.data.to_vec())
                .pic_type(PictureType::CoverFront)
                .mime_type(mime)
                .build(),
        );
    }
    tag
}

/// Writes `info` into the finished file at `path`, which is of `format`. Nothing is written
/// for empty information.
pub fn write(path: &Path, format: ExportFormat, info: &SongInfo) -> io::Result<()> {
    if info.is_empty() {
        return Ok(());
    }
    let kind = match format {
        ExportFormat::Mp3 => TagType::Id3v2,
        ExportFormat::Flac => TagType::VorbisComments,
        ExportFormat::Wav => TagType::RiffInfo,
        // A MIDI file has no tag: the song's name is in its first track.
        ExportFormat::Midi => return Ok(()),
    };
    if kind == TagType::RiffInfo {
        return append_riff_info(path, &riff_info_list(info)?);
    }
    let tag = tag_of(kind, info);
    (tag.save_to_path(path, WriteOptions::default())).map_err(tag_failed)?;
    meloet_os::fs::sync_file(path)
}

/// The bytes a text of a wav's RIFF INFO list is written as on this PC: on Windows in the
/// PC's ANSI code page when that holds the text exactly (File Explorer reads the list so),
/// else, and on Linux, UTF-8.
pub fn info_text(text: &str) -> Vec<u8> {
    crate::os::info_text(text)
}

/// The RIFF INFO list of the title (`INAM`) and the artist (`IART`) that are not blank, each
/// text as [`info_text`] gives it, ended by a 0 and padded to an even length: the bytes lofty
/// 0.25.5 makes of UTF-8 texts. Empty when there is nothing to say.
fn riff_info_list(info: &SongInfo) -> io::Result<Vec<u8>> {
    let mut list = Vec::new();
    for (key, text) in [(b"INAM", &info.title), (b"IART", &info.artist)] {
        if text.trim().is_empty() {
            continue;
        }
        if list.is_empty() {
            list.extend_from_slice(b"LIST\0\0\0\0INFO");
        }
        let bytes = info_text(text);
        let size = u32::try_from(bytes.len() + 1).map_err(|_| tag_failed("text too long"))?;
        list.extend_from_slice(key);
        list.extend_from_slice(&size.to_le_bytes());
        list.extend_from_slice(&bytes);
        list.push(0);
        if size % 2 == 1 {
            list.push(0);
        }
    }
    if !list.is_empty() {
        let size = u32::try_from(list.len() - 8).map_err(|_| tag_failed("text too long"))?;
        list[4..8].copy_from_slice(&size.to_le_bytes());
    }
    Ok(list)
}

/// A RIFF INFO list after the data of a wav as [`crate::wav::wav_head`] writes it,
/// and the RIFF size made to count it. lofty's own way of putting a list in reads the whole
/// file into memory, and writes its texts in UTF-8 only.
fn append_riff_info(path: &Path, list: &[u8]) -> io::Result<()> {
    if list.is_empty() {
        return Ok(());
    }
    let mut file = OpenOptions::new().read(true).write(true).open(path)?;
    let mut head = [0u8; 12];
    file.read_exact(&mut head)?;
    if &head[..4] != b"RIFF" || &head[8..] != b"WAVE" {
        return Err(tag_failed("not a wav"));
    }
    let riff = u32::from_le_bytes([head[4], head[5], head[6], head[7]]);
    let end = file.seek(SeekFrom::End(0))?;
    // A wav too long to say its length (`u32::MAX`) gets no list.
    let Some(grown) = (u64::from(riff) + list.len() as u64)
        .try_into()
        .ok()
        .filter(|_| u64::from(riff) + 8 == end)
        .filter(|g: &u32| *g < u32::MAX)
    else {
        return Ok(());
    };
    file.write_all(list)?;
    file.seek(SeekFrom::Start(4))?;
    file.write_all(&u32::to_le_bytes(grown))?;
    file.sync_all()
}

#[cfg(test)]
mod tests;
