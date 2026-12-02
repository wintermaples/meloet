use serde::{Deserialize, Serialize};

use crate::SongAnswer;

/// Screen → Rust: the intents of `Command::Song`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum SongCommand {
    Undo,
    Redo,
    /// Mod N and the song menu. Asks first when there are unsaved changes.
    NewSong,
    /// Mod O and the song menu. Asks first when there are unsaved changes, then Rust shows the
    /// PC's open window.
    OpenSong,
    /// Mod S and the song menu. The first save goes to the song folder without asking.
    SaveSong,
    /// A button of the song dialog. `dialog` is `SongDialogView::id`; an answer to a dialog that
    /// is no longer up, or that the dialog has no button for, is dropped. Esc stays `Back`,
    /// which is "やめる" while a song dialog is up.
    AnswerSongDialog {
        dialog: u32,
        answer: SongAnswer,
    },
    /// Mod Shift S and the file menu. Rust shows the PC's save window, titled
    /// "名前をつけて保存", with the song's name filled in. The folder `<name>/<name>.meloet` is made
    /// where the user chose, and the song takes that name. Cancelling the window changes
    /// nothing.
    SaveSongAs,
    /// Mod Q and "meloet を終わる": the same as closing the window (asks first when there are
    /// unsaved changes).
    Quit,
    /// "戻さない" on the recovery hint: back to the song as last saved, as one step.
    DiscardRecovered,
    /// "ファイルの場所をひらく" on the hint about a recovery file that did not read.
    ShowRecoveryFile,
    /// 「ここまで戻す」 and Enter on a row of the history band (spec 3, Y19): row `index`
    /// becomes 「いまここ」, by undoing or redoing as many steps as it takes. `step` is the
    /// row's `HistoryRow::step`; when row `index` is another step by now, nothing happens.
    /// Nothing either when row `index` is 「いまここ」 already. Not while counting in or
    /// recording, as undo.
    HistoryJump {
        index: u32,
        step: u64,
    },
    /// A row of 「最近ひらいた曲 ▸」: opens that song (`RecentSong::id`) as 「ひらく…」 does,
    /// asking first when there are unsaved changes.
    OpenRecent {
        id: u32,
    },
    /// 「一覧を消す」: `AppState::recent` becomes empty.
    ClearRecent,
    /// 「ファイル ▸ MIDI を読みこむ…」: the PC's open window for a standard MIDI file (.mid,
    /// .midi); the file goes in at bar 1 as `Event::FileDrop` of a MIDI file does at its bar:
    /// a keys track for each track of the file (for each channel of a track that has several,
    /// as format 0 files do), channel 10 a drum kit, a General MIDI program the nearest
    /// built-in sound (else the grand piano), one step 「MIDI を読みこむ」. When the file's
    /// tempo or meter differ from the song's there, `WorkspaceView::midi_ask` asks first.
    /// `StatusMessage::MidiImported`, `MidiUnreadable`, `MidiNoNotes`, `MidiTooManyNotes` or
    /// `TooManyTracks`. Nothing while counting in or recording.
    ImportMidi,
    /// The answer to `WorkspaceView::midi_ask` of this `ask`: bring the file in, with the
    /// file's tempos and meters in place of the song's from where it goes (`take_timeline`),
    /// or keeping the song's. Both are the same one step.
    AnswerMidiImport {
        ask: u32,
        take_timeline: bool,
    },
    /// 「やめる」 or Esc on `WorkspaceView::midi_ask` (`WorkspaceCommand::Back` too): nothing goes in.
    CancelMidiImport,
    /// 「雛形から新しい曲 ▸」: as `NewSong` (asking first about what is unsaved), the new song
    /// being the template's.
    NewSongFromTemplate {
        id: u32,
    },
    // Macros made from the history (`macros`). Keeping and deleting are no
    // steps.
    /// 「型にする」: the steps of the history whose `HistoryRow::step` are `steps` are kept as
    /// a macro under `name` (the spaces at its ends taken off, at most `MACRO_NAME_MAX`
    /// characters), in the order of the history, then `StatusMessage::MacroKept`. Nothing
    /// is kept, and `StatusMessage::MacroNotKept` says so, when a step is gone or cannot be
    /// part of a macro (`HistoryRow::no_macro`), or when there are none or more than
    /// `MACRO_STEPS_MAX`; `StatusMessage::MacroNameTaken` when a macro has that name.
    KeepMacro {
        steps: Vec<u64>,
        name: String,
    },
    /// Does the macro's steps, in their order, each to what is selected when its turn comes
    /// (`MacroOn`). One step (`StepName::RunMacro`). Before anything: `MacroNeeds` and
    /// nothing when what it is done to is not selected. A step that changes nothing is
    /// passed over and `MacroRan::done` counts the others; but when a step that makes
    /// what the next ones are done to (a copy) cannot be made, everything is taken back
    /// (`MacroStopped`). Not while counting in or recording.
    RunMacro {
        name: String,
    },
    DeleteMacro {
        name: String,
    },
}
