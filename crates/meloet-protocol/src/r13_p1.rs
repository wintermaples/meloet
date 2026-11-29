//! Round 13 P1, folders: tracks under a folder row in the arrange, and a bus strip of the
//! mixer that their sound goes through to the master.

use serde::{Deserialize, Serialize};

use crate::{OutputRef, SlotsView};

/// A folder (`SongView::folders`, in the order of their rows). Its row is right above the
/// first of its tracks, which come right after one another in `SongView::tracks`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct FolderView {
    /// Commands name the folder by it; `StripRef::Folder` too.
    pub id: u32,
    pub name: String,
    /// `TrackView::id`, in the order of `SongView::tracks`. Never empty.
    pub tracks: Vec<u32>,
    /// ▸: its tracks are not shown, and its row shows their clips thin (`FoldFolder`; not a
    /// step).
    pub folded: bool,
    /// Saved with the song (`ToggleFolderMute`): its tracks do not play, and the bus is
    /// silent.
    pub muted: bool,
    /// Every track of it is soloed (`ToggleFolderSolo`).
    pub soloed: bool,
    /// The bus strip's fader, as `TrackView::gain_db`.
    pub gain_db: Option<f32>,
    pub pan: i8,
    pub slots: SlotsView,
    // round 14 M1
    /// Where the bus goes after its fader: the master, or the bus of another folder
    /// (`Command::SetFolderOutput`).
    pub output: OutputRef,
    /// The folders this bus cannot go to: itself, and those whose sound comes to it, so
    /// that it would get its own sound back. The screen shows them disabled.
    pub output_blocked: Vec<u32>,
}

/// What a folder is called in a row of the history band: its name when the step was made.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct FolderRef {
    pub name: String,
}

/// At most this many folders in a song: 「フォルダにまとめる」 is disabled at this count.
pub const MAX_FOLDERS: usize = 16;

#[cfg(test)]
mod tests;
