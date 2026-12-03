//! The PC's own windows to pick a song file or a folder, and its file manager.

use std::path::PathBuf;

use meloet_protocol::Language;
use tauri::WebviewWindow;

pub use crate::os::pcwindow::{open_file, open_url, show_file};

// The shell shows these windows, not the screen, so their titles cannot come from
// ui/src/text/ja.ts. The words are spec 6 「PC のファイルの窓の題」 (ui/tests/text/text.test.ts reads them here).
pub const OPEN_TITLE: &str = "ひらく";
pub const FOLDER_TITLE: &str = "場所をえらぶ";
// The owner's decision; not in spec 6 yet.
pub const SAVE_AS_TITLE: &str = "名前をつけて保存";
// Spec 3 「PC の保存の窓の題（94-79）」.
pub const EXPORT_TITLE: &str = "書き出す";
pub const EXPORT_FOLDER_TITLE: &str = "書き出すフォルダをえらぶ";
// The same titles when the screen is English.
pub const OPEN_TITLE_EN: &str = "Open";
pub const FOLDER_TITLE_EN: &str = "Choose a folder";
pub const SAVE_AS_TITLE_EN: &str = "Save as";
pub const EXPORT_TITLE_EN: &str = "Export";
pub const EXPORT_FOLDER_TITLE_EN: &str = "Choose a folder to export to";

/// The title of the window of `pick`, in the language of the screen.
pub fn title(pick: &Pick, language: Language) -> &'static str {
    let (ja, en) = match pick {
        Pick::SongFile
        | Pick::Sf2
        | Pick::Audio { .. }
        | Pick::Picture
        | Pick::Reference
        | Pick::SettingsImport
        | Pick::Midi
        | Pick::Sfz => (OPEN_TITLE, OPEN_TITLE_EN),
        Pick::Folder | Pick::PluginPlace | Pick::MaterialFolder => (FOLDER_TITLE, FOLDER_TITLE_EN),
        Pick::ExportFolder => (EXPORT_FOLDER_TITLE, EXPORT_FOLDER_TITLE_EN),
        Pick::SaveAs { .. } => (SAVE_AS_TITLE, SAVE_AS_TITLE_EN),
        Pick::ExportFile { .. } | Pick::SettingsExport { .. } => (EXPORT_TITLE, EXPORT_TITLE_EN),
    };
    match language {
        Language::Ja => ja,
        Language::En => en,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pick {
    SongFile,
    Folder,
    /// The folder window again, for a place to look for plugins in (spec 7 A-16: the
    /// same title).
    PluginPlace,
    /// The save window, with the song's name filled in.
    SaveAs {
        name: String,
    },
    /// The open window again, for an SF2 file to add to the shelf (spec 6 has one title for
    /// opening: 「ひらく」).
    Sf2,
    /// The open window again, for audio files to bring into the song or to take for one
    /// that is missing (the same title). `many`: more than one may be chosen.
    Audio {
        many: bool,
    },
    /// The save window again, for the file an export is written to. The file is written
    /// over, so the window asks.
    ExportFile {
        name: String,
    },
    /// The folder window again, for where the files of 「トラックごと」 go.
    ExportFolder,
    /// The open window again, for the picture of an export's 「曲の情報」.
    Picture,
    /// The open window again, for the file of 「参考曲」: one of the audio files that read.
    Reference,
    /// The save window again, for 「設定を書き出す…」. The file is written over, so the
    /// window asks.
    SettingsExport {
        name: String,
    },
    /// The open window again, for 「設定を読み込む…」: the `.json` files.
    SettingsImport,
    /// The open window again, for 「MIDI を読みこむ…」: the `.mid` and `.midi` files.
    Midi,
    /// The folder window again, for a folder of the shelf's materials (the same title).
    MaterialFolder,
    /// The open window again, for an SFZ file to add to the shelf.
    Sfz,
}

/// Main thread only. `answer` gets the paths chosen (more than one only for `Pick::Audio`
/// with `many`), or none when the window was put away. `language`: the screen's.
pub fn pick(
    window: &WebviewWindow,
    pick: Pick,
    language: Language,
    folder: Option<PathBuf>,
    answer: impl FnOnce(Vec<PathBuf>) + 'static,
) {
    let title = title(&pick, language);
    crate::os::pcwindow::pick(window, pick, title, folder, answer);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_titles_follow_the_language_of_the_screen() {
        let picks = [
            Pick::SongFile,
            Pick::Folder,
            Pick::SaveAs { name: "a".into() },
            Pick::ExportFile { name: "a".into() },
            Pick::ExportFolder,
            Pick::Picture,
        ];
        let ja = picks.clone().map(|p| title(&p, Language::Ja));
        let en = picks.map(|p| title(&p, Language::En));
        assert_eq!(
            ja,
            [
                "ひらく",
                "場所をえらぶ",
                "名前をつけて保存",
                "書き出す",
                "書き出すフォルダをえらぶ",
                "ひらく"
            ]
        );
        assert_eq!(
            en,
            [
                "Open",
                "Choose a folder",
                "Save as",
                "Export",
                "Choose a folder to export to",
                "Open"
            ]
        );
    }
}
