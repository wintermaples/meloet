//! 「曲の情報」 of an export as the rules keep it: the title, the artist and the picture
//! chosen. [`crate::export::tags`] reads the picture and writes them into the files.

use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PictureKind {
    Png,
    Jpeg,
}

/// A picture chosen for 「絵」, as it was read when it was chosen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportPicture {
    /// The file's name without its folder: what the dialog shows.
    pub name: String,
    pub kind: PictureKind,
    pub data: Arc<[u8]>,
}

/// Why a picture that was chosen is not taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PictureProblem {
    /// More than `EXPORT_PICTURE_MAX_BYTES`.
    TooLarge,
    /// Not a png or a jpg whose head reads, or the file does not read.
    Unreadable,
}

/// What the files of an export say of themselves. Empty text is not written.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SongInfo {
    pub title: String,
    pub artist: String,
    pub picture: Option<ExportPicture>,
}

impl SongInfo {
    /// For the file of one track of 「トラックごと」: 「題名 - トラックの名前」.
    pub fn for_track(&self, track: &str) -> SongInfo {
        let title = match (self.title.trim(), track.trim()) {
            ("", track) => track.to_owned(),
            (title, "") => title.to_owned(),
            (title, track) => format!("{title} - {track}"),
        };
        SongInfo {
            title,
            ..self.clone()
        }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.title.trim().is_empty() && self.artist.trim().is_empty() && self.picture.is_none()
    }
}
