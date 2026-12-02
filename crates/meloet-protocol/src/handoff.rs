//! The hand-off package (「ほかの DAW へ渡すひと組を書き出す」;
//! docs/architecture.md 27-35).
//!
//! 「ファイル ▸ ほかのソフトへ渡す…」 (`ExportCommand::OpenHandoff`) opens the export dialog with
//! 「範囲」 at `ExportRange::Handoff`. The dialog's check renders each track as
//! 「トラックごと」 does (its 「マスター」 choice too); 「書き出す」 writes one new folder
//! (`ExportDialogView::place`, ending in "/"): a wav of each track from the head of the song,
//! all of one length, a MIDI file of the keys tracks, the tempo map as a MIDI file and as a
//! table, the lyrics and the list of the tracks. The folder is made beside its place and put
//! there whole; a folder that has files already is asked about first
//! (`ExportDialogView::replace`, one entry: the folder), and then only files of the same names
//! are written over. When the disk has too little room the check, or the run, fails with
//! `ExportFailure::NoRoom`. The run ends as one of 「トラックごと」 does:
//! `ExportRunView::Done` with `file` the folder's name, `files` the count of files written,
//! `place` the folder, and no waveform. Nothing of it is a step.

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::{Command, ExportChange, ExportCommand, ExportFailure, ExportRange};

    fn both_ways<T>(v: T, json: serde_json::Value)
    where
        T: serde::Serialize + for<'de> serde::Deserialize<'de> + PartialEq + std::fmt::Debug,
    {
        assert_eq!(serde_json::to_value(&v).unwrap(), json);
        assert_eq!(serde_json::from_value::<T>(json).unwrap(), v);
    }

    #[test]
    fn the_shapes() {
        both_ways(ExportRange::Handoff, json!("handoff"));
        both_ways(
            ExportFailure::NoRoom { need_mb: 1200 },
            json!({"kind": "noRoom", "needMb": 1200}),
        );
        both_ways(
            Command::Export(ExportCommand::OpenHandoff),
            json!({"type": "openHandoff"}),
        );
        both_ways(
            Command::Export(ExportCommand::SetExport {
                change: ExportChange::Range {
                    range: ExportRange::Handoff,
                },
            }),
            json!({"type": "setExport", "change": {"kind": "range", "range": "handoff"}}),
        );
    }
}
