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

/// The ending of the files the SF2 window offers.
const SF2_EXTENSION: &str = "sf2";
/// The endings of the pictures the window for 「絵」 offers (png or jpg; the file's bytes decide).
const PICTURE_EXTENSIONS: [&str; 3] = ["png", "jpg", "jpeg"];
/// The endings of the standard MIDI files the window for 「MIDI を読みこむ…」 offers.
const MIDI_EXTENSIONS: [&str; 2] = ["mid", "midi"];
/// The ending of the files the SFZ window offers.
const SFZ_EXTENSION: &str = "sfz";
/// The ending of a Kontakt instrument, which the SF2 and SFZ windows offer too: one picked is
/// not read, and the status line says so (spec 7 A-36).
const KONTAKT_EXTENSION: &str = "nki";

/// The one kind of file a window offers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileType {
    /// What the window's type box says: the patterns themselves (`*.sf2 *.sfz`), as there is
    /// no wording for the kinds of file.
    pub name: String,
    /// The endings, without a dot. Empty: every file (`*.*`).
    pub endings: Vec<&'static str>,
    /// A save window's: the ending a name typed without one gets. GTK's save window puts no
    /// ending on a name, so only Windows reads it.
    #[cfg_attr(target_os = "linux", allow(dead_code))]
    pub default: Option<&'static str>,
}

impl FileType {
    fn of(endings: Vec<&'static str>, default: Option<&'static str>) -> FileType {
        let name = if endings.is_empty() {
            "*.*".to_owned()
        } else {
            let patterns: Vec<String> = endings.iter().map(|e| format!("*.{e}")).collect();
            patterns.join(" ")
        };
        FileType {
            name,
            endings,
            default,
        }
    }
}

/// The kind of file the window of `pick` offers; `None` for a folder window.
pub fn file_type(pick: &Pick) -> Option<FileType> {
    let open = |endings: Vec<&'static str>| Some(FileType::of(endings, None));
    let save = |ending: &'static str| Some(FileType::of(vec![ending], Some(ending)));
    match pick {
        Pick::SettingsImport => open(vec![meloet_core::settings_file::EXTENSION]),
        Pick::SongFile => open(vec![meloet_songfile::EXTENSION]),
        // Only SF2 files, and SFZ files, can be chosen (and Kontakt's, to be told of).
        Pick::Sf2 => open(vec![SF2_EXTENSION, SFZ_EXTENSION, KONTAKT_EXTENSION]),
        Pick::Sfz => open(vec![SFZ_EXTENSION, KONTAKT_EXTENSION]),
        // The files that read as audio (spec 3 「読めるファイル」).
        Pick::Audio { .. } | Pick::Reference => open(meloet_protocol::AUDIO_EXTENSIONS.to_vec()),
        Pick::Picture => open(PICTURE_EXTENSIONS.to_vec()),
        Pick::Midi => open(MIDI_EXTENSIONS.to_vec()),
        Pick::SaveAs { .. } => save(meloet_songfile::EXTENSION),
        Pick::SettingsExport { .. } => save(meloet_core::settings_file::EXTENSION),
        Pick::ExportFile { name } => {
            // The name filled in ends with the format's ending; for 「ほかのソフトへ渡す」 and
            // 「箱詰め」 it names the folder that is made, which gets no ending.
            let ending = (meloet_protocol::ExportFormat::ALL.iter())
                .map(|f| f.extension())
                .find(|e| {
                    let lower = name.to_lowercase();
                    lower.len() > e.len() + 1 && lower.ends_with(&format!(".{e}"))
                });
            match ending {
                Some(ending) => save(ending),
                None => Some(FileType::of(Vec::new(), None)),
            }
        }
        Pick::Folder | Pick::PluginPlace | Pick::ExportFolder | Pick::MaterialFolder => None,
    }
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

    /// Every window but a folder window, one of each kind.
    fn file_windows() -> Vec<Pick> {
        vec![
            Pick::SongFile,
            Pick::SaveAs { name: "曲".into() },
            Pick::Sf2,
            Pick::Audio { many: true },
            Pick::Audio { many: false },
            Pick::ExportFile {
                name: "曲.wav".into(),
            },
            Pick::ExportFile {
                name: "曲（渡す用）".into(),
            },
            Pick::Picture,
            Pick::Reference,
            Pick::SettingsExport {
                name: "meloet-settings.json".into(),
            },
            Pick::SettingsImport,
            Pick::Midi,
            Pick::Sfz,
        ]
    }

    #[test]
    fn each_window_names_the_files_it_offers() {
        let named = |pick: Pick| file_type(&pick).map(|t| t.name);
        let name = |n: &str| Some(n.to_owned());
        assert_eq!(named(Pick::SongFile), name("*.meloet"));
        assert_eq!(named(Pick::SaveAs { name: "a".into() }), name("*.meloet"));
        assert_eq!(named(Pick::SettingsImport), name("*.json"));
        let settings = Pick::SettingsExport { name: "a".into() };
        assert_eq!(named(settings), name("*.json"));
        assert_eq!(named(Pick::Sf2), name("*.sf2 *.sfz *.nki"));
        assert_eq!(named(Pick::Sfz), name("*.sfz *.nki"));
        let audio = name("*.wav *.mp3 *.flac *.ogg *.aif *.aiff *.aifc");
        assert_eq!(named(Pick::Audio { many: true }), audio);
        assert_eq!(named(Pick::Reference), audio);
        assert_eq!(named(Pick::Picture), name("*.png *.jpg *.jpeg"));
        assert_eq!(named(Pick::Midi), name("*.mid *.midi"));
        for (file, type_name) in [
            ("曲.wav", "*.wav"),
            ("曲.flac", "*.flac"),
            ("曲.mp3", "*.mp3"),
            ("曲.mid", "*.mid"),
            ("デモ v1.2.WAV", "*.wav"),
            ("曲（渡す用）", "*.*"),
            ("Song (packed)", "*.*"),
            ("v1.2", "*.*"),
            (".wav", "*.*"),
        ] {
            let pick = Pick::ExportFile { name: file.into() };
            assert_eq!(named(pick), name(type_name), "{file}");
        }
        for pick in [
            Pick::Folder,
            Pick::PluginPlace,
            Pick::ExportFolder,
            Pick::MaterialFolder,
        ] {
            assert_eq!(file_type(&pick), None);
        }
    }

    #[test]
    fn the_types_are_whole() {
        for pick in file_windows() {
            let t = file_type(&pick).unwrap();
            assert!(!t.name.is_empty(), "{pick:?}");
            for e in &t.endings {
                assert!(
                    !e.is_empty() && !e.contains(['.', '*', ';', ' ']),
                    "{pick:?}"
                );
            }
            if let Some(default) = t.default {
                assert!(t.endings.contains(&default), "{pick:?}");
            }
        }
    }

    #[test]
    fn a_save_window_puts_the_ending_on_a_name_typed_without_one() {
        let default = |pick: Pick| file_type(&pick).and_then(|t| t.default);
        assert_eq!(default(Pick::SaveAs { name: "曲".into() }), Some("meloet"));
        let settings = Pick::SettingsExport { name: "a".into() };
        assert_eq!(default(settings), Some("json"));
        for (file, ending) in [("曲.wav", "wav"), ("曲.flac", "flac"), ("曲.mp3", "mp3")] {
            let pick = Pick::ExportFile { name: file.into() };
            assert_eq!(default(pick), Some(ending));
        }
        // A folder's name, which is made as it is typed.
        let folder = Pick::ExportFile {
            name: "曲（渡す用）".into(),
        };
        assert_eq!(default(folder), None);
        for pick in [Pick::SongFile, Pick::Sf2, Pick::Midi, Pick::Picture] {
            assert_eq!(default(pick), None);
        }
    }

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
