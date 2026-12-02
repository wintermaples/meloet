//! The pickers are GTK's `FileChooserNative`: GTK already comes with Tauri, so nothing is
//! added, and GTK picks between its own window and the desktop portal.

use std::cell::RefCell;
use std::path::PathBuf;

use gtk::prelude::*;
use tauri::WebviewWindow;

use crate::pcwindow::Pick;

/// The ending of the files the SF2 window offers.
const SF2_EXTENSION: &str = "sf2";
/// The endings of the pictures the window for 「絵」 offers (png or jpg; the file's bytes decide).
const PICTURE_EXTENSIONS: [&str; 3] = ["png", "jpg", "jpeg"];
/// The endings of the standard MIDI files the window for 「MIDI を読みこむ…」 offers.
const MIDI_EXTENSIONS: [&str; 2] = ["mid", "midi"];
/// The ending of the files the SFZ window offers.
const SFZ_EXTENSION: &str = "sfz";

/// The patterns of a filter that takes files with these endings, in small and in capital
/// letters.
fn patterns(endings: &[&str]) -> Vec<String> {
    (endings.iter())
        .flat_map(|e| [format!("*.{e}"), format!("*.{}", e.to_uppercase())])
        .collect()
}

thread_local! {
    // A native dialog is not a widget: nothing else keeps it alive until it answers.
    static SHOWN: RefCell<Option<gtk::FileChooserNative>> = const { RefCell::new(None) };
}

/// Main thread only. `answer` gets the paths chosen (one, but for `Pick::Audio` with
/// `many`), or none when the window was put away.
pub fn pick(
    window: &WebviewWindow,
    pick: Pick,
    title: &'static str,
    folder: Option<PathBuf>,
    answer: impl FnOnce(Vec<PathBuf>) + 'static,
) {
    let action = match pick {
        Pick::SongFile
        | Pick::Sf2
        | Pick::Audio { .. }
        | Pick::Picture
        | Pick::Reference
        | Pick::SettingsImport
        | Pick::Midi
        | Pick::Sfz => gtk::FileChooserAction::Open,
        Pick::Folder | Pick::PluginPlace | Pick::ExportFolder | Pick::MaterialFolder => {
            gtk::FileChooserAction::SelectFolder
        }
        Pick::SaveAs { .. } | Pick::ExportFile { .. } | Pick::SettingsExport { .. } => {
            gtk::FileChooserAction::Save
        }
    };
    let parent = window.gtk_window().ok();
    let dialog = gtk::FileChooserNative::new(Some(title), parent.as_ref(), action, None, None);
    dialog.set_modal(true);
    if let Some(folder) = folder {
        dialog.set_current_folder(folder);
    }
    if let Pick::SaveAs { name } = &pick {
        dialog.set_current_name(name);
        // Nothing is written over: the song gets a new folder, " 2" when the name is taken.
        dialog.set_do_overwrite_confirmation(false);
    }
    if let Pick::ExportFile { name } | Pick::SettingsExport { name } = &pick {
        dialog.set_current_name(name);
        dialog.set_do_overwrite_confirmation(true);
    }
    if pick == Pick::SettingsImport {
        let filter = gtk::FileFilter::new();
        let ending = meloet_core::settings_file::EXTENSION;
        for pattern in patterns(&[ending]) {
            filter.add_pattern(&pattern);
        }
        filter.set_name(Some(&format!("*.{ending}")));
        dialog.add_filter(filter);
    }
    if pick == Pick::SongFile {
        let filter = gtk::FileFilter::new();
        let ending = meloet_core::songfile::EXTENSION;
        for pattern in patterns(&[ending]) {
            filter.add_pattern(&pattern);
        }
        filter.set_name(Some(&format!("*.{ending}")));
        dialog.add_filter(filter);
    }
    if pick == Pick::Sf2 {
        // Only SF2 files, and SFZ files, can be chosen, whatever case their ending is
        // written in.
        let filter = gtk::FileFilter::new();
        for pattern in patterns(&[SF2_EXTENSION, SFZ_EXTENSION]) {
            filter.add_pattern(&pattern);
        }
        filter.set_name(Some(&format!("*.{SF2_EXTENSION} *.{SFZ_EXTENSION}")));
        dialog.add_filter(filter);
    }
    if pick == Pick::Sfz {
        let filter = gtk::FileFilter::new();
        for pattern in patterns(&[SFZ_EXTENSION]) {
            filter.add_pattern(&pattern);
        }
        filter.set_name(Some(&format!("*.{SFZ_EXTENSION}")));
        dialog.add_filter(filter);
    }
    if let Pick::Audio { many } = pick {
        // The files that read as audio (spec 3 「読めるファイル」).
        let endings = meloet_protocol::AUDIO_EXTENSIONS;
        let filter = gtk::FileFilter::new();
        for pattern in patterns(&endings) {
            filter.add_pattern(&pattern);
        }
        filter.set_name(Some(&endings.map(|e| format!("*.{e}")).join(" ")));
        dialog.add_filter(filter);
        dialog.set_select_multiple(many);
    }
    if pick == Pick::Reference {
        // wav, flac, mp3 and ogg (spec 3): the audio files that read.
        let endings = meloet_protocol::AUDIO_EXTENSIONS;
        let filter = gtk::FileFilter::new();
        for pattern in patterns(&endings) {
            filter.add_pattern(&pattern);
        }
        filter.set_name(Some(&endings.map(|e| format!("*.{e}")).join(" ")));
        dialog.add_filter(filter);
    }
    if pick == Pick::Picture {
        let filter = gtk::FileFilter::new();
        for pattern in patterns(&PICTURE_EXTENSIONS) {
            filter.add_pattern(&pattern);
        }
        filter.set_name(Some(
            &PICTURE_EXTENSIONS.map(|e| format!("*.{e}")).join(" "),
        ));
        dialog.add_filter(filter);
    }
    if pick == Pick::Midi {
        let filter = gtk::FileFilter::new();
        for pattern in patterns(&MIDI_EXTENSIONS) {
            filter.add_pattern(&pattern);
        }
        filter.set_name(Some(&MIDI_EXTENSIONS.map(|e| format!("*.{e}")).join(" ")));
        dialog.add_filter(filter);
    }
    let answer = RefCell::new(Some(answer));
    dialog.connect_response(move |dialog, response| {
        let paths = match response {
            gtk::ResponseType::Accept => dialog.filenames(),
            _ => Vec::new(),
        };
        if let Some(answer) = answer.borrow_mut().take() {
            answer(paths);
        }
        SHOWN.with(|s| s.borrow_mut().take());
    });
    dialog.show();
    #[cfg(feature = "dev-hooks")]
    super::devhooks::after_pc_window(title);
    SHOWN.with(|s| *s.borrow_mut() = Some(dialog));
}

/// Shows `path` in the PC's file manager, picked out in its folder: the freedesktop
/// `org.freedesktop.FileManager1.ShowItems`, or else `xdg-open` on the folder. Does not wait.
pub fn show_file(path: PathBuf) {
    let shown = std::thread::Builder::new()
        .name("meloet-show-file".into())
        .spawn(move || {
            if let Err(e) = show_items(&path) {
                eprintln!("meloet: the file manager did not show the file ({e}); trying xdg-open");
                let folder = path.parent().unwrap_or(&path);
                match std::process::Command::new("xdg-open").arg(folder).status() {
                    Ok(s) if s.success() => {}
                    Ok(s) => eprintln!("meloet: xdg-open ended with {s}"),
                    Err(e) => eprintln!("meloet: cannot run xdg-open: {e}"),
                }
            }
        });
    if let Err(e) = shown {
        eprintln!("meloet: cannot start showing the file: {e}");
    }
}

fn show_items(path: &std::path::Path) -> Result<(), dbus::Error> {
    use gio::prelude::FileExt;

    let uri = gio::File::for_path(path).uri().to_string();
    let conn = dbus::blocking::Connection::new_session()?;
    let proxy = conn.with_proxy(
        "org.freedesktop.FileManager1",
        "/org/freedesktop/FileManager1",
        std::time::Duration::from_secs(10),
    );
    proxy.method_call(
        "org.freedesktop.FileManager1",
        "ShowItems",
        (vec![uri], String::new()),
    )
}

/// Opens `url` in the PC's browser with `xdg-open`. Only `https://`. Does not wait.
pub fn open_url(url: String) {
    if !url.starts_with("https://") {
        eprintln!("meloet: not opening {url:?}: not an https address");
        return;
    }
    xdg_open("meloet-open-url", url.into());
}

/// Opens `path` with the PC's own app for that kind of file, with `xdg-open`. Does not wait.
pub fn open_file(path: PathBuf) {
    xdg_open("meloet-open-file", path.into());
}

fn xdg_open(thread: &str, what: std::ffi::OsString) {
    let opened = std::thread::Builder::new()
        .name(thread.into())
        .spawn(
            move || match std::process::Command::new("xdg-open").arg(&what).status() {
                Ok(s) if s.success() => {}
                Ok(s) => eprintln!("meloet: xdg-open {what:?} ended with {s}"),
                Err(e) => eprintln!("meloet: cannot run xdg-open: {e}"),
            },
        );
    if let Err(e) = opened {
        eprintln!("meloet: cannot start xdg-open: {e}");
    }
}
