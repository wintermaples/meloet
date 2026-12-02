use serde::{Deserialize, Serialize};

use crate::ExportChange;

/// Screen → Rust: the intents of `Command::Export`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum ExportCommand {
    // Writing the song out (protocol 26; spec 3, 34-B; docs/architecture.md 22-20). None of
    // these is a step: the song does not change.
    /// 「書き出し…」 of the menu 「ファイル」 and Mod Shift E: the dialog opens
    /// (`ExportView::dialog`) with what was chosen last in this run, and Rust starts on
    /// 「書き出す前のたしかめ」. Not while counting in or recording, and not while an export
    /// runs.
    OpenExport,
    /// 「閉じる」, 「やめる」 and Esc in the dialog: it closes, and what the check wrote so
    /// far is thrown away. While the dialog asks before writing over files
    /// (`ExportDialogView::replace`), only the question goes and the dialog stays.
    CloseExport,
    /// A choice of the dialog.
    SetExport { change: ExportChange },
    /// 「えらぶ…」: Rust shows the PC's window for saving a file (for 「トラックごと」 the one
    /// for choosing a folder). `ExportDialogView::place` follows.
    ChooseExportPlace,
    /// 「書き出す」, 「このまま書き出す」 and Enter in the dialog: it closes and the export
    /// runs (`ExportView::run`); what the check wrote already is kept and used. Only with
    /// `ExportDialogView::can_export`. When files it would write are there already, the
    /// dialog stays and asks first (`ExportDialogView::replace`); sent again while it asks,
    /// it writes over them.
    StartExport,
    /// 「やめる」 of the status line: the export stops and what it wrote is taken away
    /// (`ExportRunView::Cancelled`).
    CancelExport,
    /// 「フォルダをひらく」: the PC's file manager shows what the last export wrote. Only
    /// with `ExportRunView::Done`.
    ShowExported,
    /// 「PC のプレーヤーで聞く」: the PC opens the file the last export wrote with its own
    /// player. Only with `ExportRunView::Done` of one file.
    PlayExported,
    /// 「ファイル ▸ ほかのソフトへ渡す…」: `OpenExport` with 「範囲」 set to
    /// `ExportRange::Handoff` (`crate::handoff`). Not while counting in or recording, and not
    /// while an export runs.
    OpenHandoff,
    /// 「ファイル ▸ 箱に詰める…」: `OpenExport` with 「範囲」 set to `ExportRange::Pack`
    /// (`crate::export_pack`), as `OpenHandoff`.
    OpenPack,
}
