//! SFZ files (「SFZ の音色を読む」; docs/architecture.md 27-25).
//!
//! An SFZ file is text with the sample files beside it. 「SFZ を足す…」 (`ShelfCommand::AddSfz`)
//! copies the file and the samples it names into meloet, as an SF2 file is copied, and the
//! shelf lists it under 「あとから入れたもの」 (`LibraryView::sfz`). A track plays it as
//! `SoundView::Sfz`; a song names it by its file name. What the file says and this meloet does
//! not follow is listed with it (`SfzView::skipped`).

use serde::{Deserialize, Serialize};

/// The most opcode names `SfzView::skipped` lists; `skipped_kinds` counts them all.
pub const SFZ_SKIPPED_SHOWN: u32 = 24;

/// An SFZ file that was added, by the name of the file ("Upright Piano.sfz"), which is also
/// what a song names it by.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct SfzView {
    pub file: String,
    /// The file's name without ".sfz": the row's name.
    pub name: String,
    /// A drum kit: the drum piano roll and its rows are the keys it has.
    pub kit: bool,
    /// Regions that sound.
    pub regions: u32,
    /// Regions left out: they sound only after a key switch, a controller or a legato note,
    /// which this meloet does not follow, or their sample file was not found.
    pub left_out: u32,
    /// Opcodes and headers the file has and this meloet does not follow, numbers written N
    /// ("cutoff", "amp_velcurve_N", "<effect>"), in the order of their names, at most
    /// `SFZ_SKIPPED_SHOWN`.
    pub skipped: Vec<String>,
    /// How many different ones in all.
    pub skipped_kinds: u32,
    /// What its copy in meloet takes on the disk.
    pub bytes: u64,
}

/// Why an SFZ file was not added, or does not sound.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum SfzProblem {
    /// Not an SFZ file, or one that could not be read.
    NotSfz,
    /// No region has a sample file that is there.
    NoSamples,
    /// More than meloet takes: `max_mb` of samples in memory, or more on the disk, regions or
    /// sample files than it reads.
    TooBig { max_mb: u32 },
    /// The disk has no room for the copy.
    DiskFull { needed_bytes: u64 },
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::{
        Command, FileDropView, LibraryView, MissingRef, MissingView, ShelfCommand, SoundName,
        SoundRef, SoundView, StandIn, StatusMessage,
    };

    fn both_ways<T>(v: T, json: serde_json::Value)
    where
        T: Serialize + for<'de> Deserialize<'de> + PartialEq + std::fmt::Debug,
    {
        assert_eq!(serde_json::to_value(&v).unwrap(), json);
        assert_eq!(serde_json::from_value::<T>(json).unwrap(), v);
    }

    #[test]
    fn the_views() {
        both_ways(
            SfzView {
                file: "Upright.sfz".into(),
                name: "Upright".into(),
                kit: false,
                regions: 120,
                left_out: 2,
                skipped: vec!["cutoff".into(), "<effect>".into()],
                skipped_kinds: 2,
                bytes: 1_000_000,
            },
            json!({"file": "Upright.sfz", "name": "Upright", "kit": false, "regions": 120,
                   "leftOut": 2, "skipped": ["cutoff", "<effect>"], "skippedKinds": 2,
                   "bytes": 1_000_000}),
        );
        both_ways(
            SoundRef::Sfz {
                file: "Kit.sfz".into(),
            },
            json!({"kind": "sfz", "file": "Kit.sfz"}),
        );
        both_ways(
            SoundView::Sfz {
                file: "Kit.sfz".into(),
                name: "Kit".into(),
                kit: true,
            },
            json!({"kind": "sfz", "file": "Kit.sfz", "name": "Kit", "kit": true}),
        );
        both_ways(
            SoundName::Sfz {
                name: "Kit".into(),
                file: "Kit.sfz".into(),
            },
            json!({"kind": "sfz", "name": "Kit", "file": "Kit.sfz"}),
        );
        both_ways(StandIn::SfzMissing, json!("sfzMissing"));
        both_ways(
            MissingView::Sfz {
                file: "Kit.sfz".into(),
                tracks: 2,
            },
            json!({"kind": "sfz", "file": "Kit.sfz", "tracks": 2}),
        );
        both_ways(
            MissingRef::Sfz {
                file: "Kit.sfz".into(),
            },
            json!({"kind": "sfz", "file": "Kit.sfz"}),
        );
        // A library and a drop of an older meloet read with none.
        let mut old = serde_json::to_value(LibraryView::default()).unwrap();
        let fields = old.as_object_mut().unwrap();
        assert!(fields.remove("sfz").is_some() && fields.remove("openedSfz").is_some());
        let old: LibraryView = serde_json::from_value(old).unwrap();
        assert!(old.sfz.is_empty() && old.opened_sfz.is_none());
        let old: FileDropView = serde_json::from_value(
            json!({"name": "a.sfz", "addable": true, "files": 1, "sf2": 0, "audio": 0}),
        )
        .unwrap();
        assert_eq!(old.sfz, 0);
    }

    #[test]
    fn the_commands_and_the_messages() {
        both_ways(
            Command::Shelf(ShelfCommand::AddSfz),
            json!({"type": "addSfz"}),
        );
        both_ways(
            StatusMessage::SfzAdded {
                file: "Kit.sfz".into(),
                regions: 40,
                skipped: 3,
            },
            json!({"id": "sfzAdded", "file": "Kit.sfz", "regions": 40, "skipped": 3}),
        );
        both_ways(
            StatusMessage::SfzNotAdded {
                file: "Kit.sfz".into(),
                problem: SfzProblem::TooBig { max_mb: 2048 },
            },
            json!({"id": "sfzNotAdded", "file": "Kit.sfz",
                   "problem": {"kind": "tooBig", "maxMb": 2048}}),
        );
        both_ways(
            StatusMessage::SfzNotAdded {
                file: "Kit.sfz".into(),
                problem: SfzProblem::DiskFull {
                    needed_bytes: 5_000,
                },
            },
            json!({"id": "sfzNotAdded", "file": "Kit.sfz",
                   "problem": {"kind": "diskFull", "neededBytes": 5_000}}),
        );
        both_ways(
            StatusMessage::SfzMissing {
                file: "Kit.sfz".into(),
                tracks: 1,
            },
            json!({"id": "sfzMissing", "file": "Kit.sfz", "tracks": 1}),
        );
        both_ways(
            StatusMessage::SfzUnplayable {
                file: "Kit.sfz".into(),
                problem: SfzProblem::NoSamples,
            },
            json!({"id": "sfzUnplayable", "file": "Kit.sfz", "problem": {"kind": "noSamples"}}),
        );
        both_ways(StatusMessage::SfzDragging, json!({"id": "sfzDragging"}));
    }
}
