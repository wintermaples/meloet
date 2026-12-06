//! What the tests of this crate and of the crates using it build on. Tests only.

use crate::info::{ExportPicture, PictureKind};

/// The head of a picture of 16 × 16 of `kind`, as much as the tags need of it, and
/// `rest` bytes after it.
pub(crate) fn picture_bytes(kind: PictureKind, rest: usize) -> Vec<u8> {
    let mut bytes = match kind {
        PictureKind::Png => {
            let mut b = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
            b.extend([0, 0, 0, 13]);
            b.extend(b"IHDR");
            b.extend(16u32.to_be_bytes());
            b.extend(16u32.to_be_bytes());
            b.extend([8, 2, 0, 0, 0]);
            b.extend([0x90, 0x91, 0x68, 0x36]);
            b
        }
        PictureKind::Jpeg => {
            let mut b = vec![0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10];
            b.extend(b"JFIF\0");
            b.extend([1, 1, 0, 0, 1, 0, 1, 0, 0]);
            b.extend([0xFF, 0xC0, 0x00, 0x11, 8, 0, 16, 0, 16, 3]);
            b.extend([1, 0x22, 0, 2, 0x11, 1, 3, 0x11, 1]);
            b.extend([0xFF, 0xDA, 0x00, 0x0C]);
            b
        }
    };
    bytes.resize(bytes.len() + rest, 0);
    bytes
}

/// A picture as [`crate::tags::read_picture`] gives it, for the tests of the export.
pub fn picture(kind: PictureKind) -> ExportPicture {
    ExportPicture {
        name: match kind {
            PictureKind::Png => "表紙.png".into(),
            PictureKind::Jpeg => "表紙.jpg".into(),
        },
        kind,
        data: picture_bytes(kind, 64).into(),
    }
}

/// The items of the RIFF INFO list of the wav at `path`: each one's four letters and its text
/// as written, without the 0 that ends it. `None` when the file's chunks do not add up to its
/// length and its RIFF size, or it has no such list.
pub fn riff_info(path: &std::path::Path) -> Option<Vec<([u8; 4], Vec<u8>)>> {
    let bytes = std::fs::read(path).ok()?;
    let word = |at: usize| -> Option<u32> {
        Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
    };
    if bytes.get(..4)? != b"RIFF" || bytes.get(8..12)? != b"WAVE" {
        return None;
    }
    if usize::try_from(word(4)?).ok()? + 8 != bytes.len() {
        return None;
    }
    let chunks = |from: usize, to: usize| -> Option<Vec<([u8; 4], std::ops::Range<usize>)>> {
        let mut found = Vec::new();
        let mut at = from;
        while at < to {
            let id: [u8; 4] = bytes.get(at..at + 4)?.try_into().ok()?;
            let size = usize::try_from(word(at + 4)?).ok()?;
            let body = at + 8..at + 8 + size;
            if body.end > to {
                return None;
            }
            found.push((id, body.clone()));
            at = body.end + size % 2;
        }
        (at == to).then_some(found)
    };
    let (_, list) = (chunks(12, bytes.len())?.into_iter()).find(|(id, body)| {
        id == b"LIST" && bytes.get(body.start..body.start + 4) == Some(b"INFO")
    })?;
    let items = chunks(list.start + 4, list.end)?;
    Some(
        (items.into_iter())
            .map(|(id, body)| {
                let text = &bytes[body];
                (id, text.strip_suffix(&[0]).unwrap_or(text).to_vec())
            })
            .collect(),
    )
}

#[cfg(test)]
pub(crate) use meloet_testkit::temp_dir;
