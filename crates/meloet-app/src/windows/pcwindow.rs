//! The pickers are the common item dialog (`IFileOpenDialog`, `IFileSaveDialog`), each on a
//! thread of its own in a single-threaded apartment and owned by the main window, which Windows
//! keeps disabled while it is up. Its modal loop does not run on the main thread: tao holds back
//! every event that comes while one of its callbacks runs (tao 0.37.2
//! `event_loop/runner.rs`, `send_event`), and Tauri hands the page its Channel messages through
//! those events, so the page would stand still until the window was put away.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::{OsStr, OsString};
use std::os::windows::ffi::OsStringExt;
use std::path::{Component, Path, PathBuf, Prefix};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

use tauri::WebviewWindow;
use webview2_com::Microsoft::Web::WebView2::Win32::{
    ICoreWebView2Controller, ICoreWebView2Controller3,
};
use windows::Win32::Foundation::{ERROR_CANCELLED, HWND};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoCreateInstance,
    CoInitializeEx, CoTaskMemFree, CoUninitialize,
};
use windows::Win32::UI::Shell::Common::{COMDLG_FILTERSPEC, ITEMIDLIST};
use windows::Win32::UI::Shell::{
    FILEOPENDIALOGOPTIONS, FOS_ALLOWMULTISELECT, FOS_FORCEFILESYSTEM, FOS_OVERWRITEPROMPT,
    FOS_PICKFOLDERS, FileOpenDialog, FileSaveDialog, IFileDialog, IFileOpenDialog, IFileSaveDialog,
    ILFree, IShellItem, SEE_MASK_NOASYNC, SHCreateItemFromParsingName, SHELLEXECUTEINFOW,
    SHOpenFolderAndSelectItems, SHParseDisplayName, SIGDN_FILESYSPATH, ShellExecuteExW,
};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{HRESULT, HSTRING, Interface, PCWSTR};

use crate::pcwindow::{Pick, file_type};

#[derive(Debug, PartialEq, Eq)]
enum Kind {
    Open {
        many: bool,
    },
    Folder,
    /// `ask`: the window asks before a file that is there is written over.
    Save {
        name: String,
        ask: bool,
    },
}

fn kind(pick: &Pick) -> Kind {
    match pick {
        Pick::SongFile
        | Pick::Sf2
        | Pick::Picture
        | Pick::Reference
        | Pick::SettingsImport
        | Pick::Midi
        | Pick::Sfz => Kind::Open { many: false },
        Pick::Audio { many } => Kind::Open { many: *many },
        Pick::Folder | Pick::PluginPlace | Pick::ExportFolder | Pick::MaterialFolder => {
            Kind::Folder
        }
        // The window asks nothing: meloet asks itself before a song is written over, and a
        // name taken by anything else gets " 2".
        Pick::SaveAs { name } => Kind::Save {
            name: name.clone(),
            ask: false,
        },
        Pick::ExportFile { name } | Pick::SettingsExport { name } => Kind::Save {
            name: name.clone(),
            ask: true,
        },
    }
}

/// What the dialog is given of the kind of file `pick` offers: the name in its type box, the
/// patterns (`*.sf2;*.sfz`) and the ending a save puts on a name typed without one. A save
/// window with no type leaves its type box empty. Windows compares endings whatever case they
/// are written in.
fn dialog_type(pick: &Pick) -> Option<(String, String, Option<&'static str>)> {
    let file_type = file_type(pick)?;
    let spec = if file_type.endings.is_empty() {
        "*.*".to_owned()
    } else {
        let patterns: Vec<String> = (file_type.endings.iter())
            .map(|e| format!("*.{e}"))
            .collect();
        patterns.join(";")
    };
    Some((file_type.name, spec, file_type.default))
}

/// The dialog's own options (`GetOptions`) with what `kind` needs: only files of the file
/// system, several files, folders, the question before writing over.
fn options(kind: &Kind, own: FILEOPENDIALOGOPTIONS) -> FILEOPENDIALOGOPTIONS {
    let options = own | FOS_FORCEFILESYSTEM;
    match kind {
        Kind::Open { many: true } => options | FOS_ALLOWMULTISELECT,
        Kind::Open { many: false } => options,
        Kind::Folder => options | FOS_PICKFOLDERS,
        Kind::Save { ask: true, .. } => options | FOS_OVERWRITEPROMPT,
        Kind::Save { ask: false, .. } => options & !FOS_OVERWRITEPROMPT,
    }
}

/// `path` as the shell parses it: without the `\\?\` of a whole path (`\\?\UNC\` gives back
/// the `\\` of a share), which the shell's own names do not have.
fn shell_path(path: &Path) -> PathBuf {
    let mut components = path.components();
    let Some(Component::Prefix(prefix)) = components.next() else {
        return path.to_path_buf();
    };
    let start = match prefix.kind() {
        Prefix::VerbatimDisk(letter) => format!("{}:", char::from(letter)),
        Prefix::VerbatimUNC(server, share) => {
            format!(
                r"\\{}\{}",
                server.to_string_lossy(),
                share.to_string_lossy()
            )
        }
        _ => return path.to_path_buf(),
    };
    let mut plain = PathBuf::from(start);
    // `push` of a root after a disk gives `C:\`.
    for component in components {
        plain.push(component.as_os_str());
    }
    plain
}

type Answer = Box<dyn FnOnce(Vec<PathBuf>)>;

thread_local! {
    // The answers of the windows that are up, by number. Only the main thread has them: an
    // answer need not be sent to another thread.
    static WAITING: RefCell<HashMap<u64, Answer>> = RefCell::new(HashMap::new());
}

/// Main thread only. `answer` gets the paths chosen (one, but for `Pick::Audio` with
/// `many`), or none when the window was put away, on the main thread.
pub fn pick(
    window: &WebviewWindow,
    pick: Pick,
    title: &'static str,
    folder: Option<PathBuf>,
    answer: impl FnOnce(Vec<PathBuf>) + 'static,
) {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let id = NEXT.fetch_add(1, Relaxed);
    WAITING.with(|w| w.borrow_mut().insert(id, Box::new(answer)));
    // A window's handle is a name the system knows on every thread.
    let owner = window.hwnd().ok().map(|hwnd| hwnd.0 as isize);
    let back = window.clone();
    let shown = std::thread::Builder::new()
        .name("meloet-pc-window".into())
        .spawn(move || {
            let paths = show(&pick, title, folder.as_deref(), owner).unwrap_or_else(|e| {
                eprintln!("meloet: the PC's window {title:?} failed: {e}");
                Vec::new()
            });
            if let Err(e) = back.run_on_main_thread(move || give(id, paths)) {
                eprintln!("meloet: cannot hand over what the PC's window picked: {e}");
            }
        });
    match shown {
        Ok(_) => {
            #[cfg(feature = "dev-hooks")]
            super::devhooks::after_pc_window(title);
        }
        Err(e) => {
            eprintln!("meloet: cannot start the PC's window: {e}");
            give(id, Vec::new());
        }
    }
}

/// Main thread only.
fn give(id: u64, paths: Vec<PathBuf>) {
    let answer = WAITING.with(|w| w.borrow_mut().remove(&id));
    if let Some(answer) = answer {
        answer(paths);
    }
}

/// COM for this thread, in a single-threaded apartment, as the shell's windows need it.
/// Dropped after everything of COM the thread made.
pub(super) struct Com;

impl Com {
    pub(super) fn enter() -> windows::core::Result<Com> {
        // SAFETY: no pointer is given; each success, `S_FALSE` too, is matched by the drop.
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) }.ok()?;
        Ok(Com)
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        // SAFETY: matches the `CoInitializeEx` of `enter`, on the same thread.
        unsafe { CoUninitialize() };
    }
}

/// Shows the window and waits for it. Not on the main thread.
fn show(
    pick: &Pick,
    title: &str,
    folder: Option<&Path>,
    owner: Option<isize>,
) -> windows::core::Result<Vec<PathBuf>> {
    let _com = Com::enter()?;
    let kind = kind(pick);
    let title = HSTRING::from(title);
    // What the dialog is given lives until it answers.
    let file_type = dialog_type(pick).map(|(name, spec, default)| {
        let default = default.map(HSTRING::from);
        (HSTRING::from(name), HSTRING::from(spec), default)
    });
    let start = folder.map(|folder| HSTRING::from(shell_path(folder).as_path()));
    // SAFETY: COM calls on the thread that entered COM; every pointer given is a string above,
    // which lives until the dialog is dropped.
    unsafe {
        let (dialog, open): (IFileDialog, Option<IFileOpenDialog>) = match &kind {
            Kind::Save { .. } => {
                let save: IFileSaveDialog =
                    CoCreateInstance(&FileSaveDialog, None, CLSCTX_INPROC_SERVER)?;
                (save.into(), None)
            }
            Kind::Open { .. } | Kind::Folder => {
                let open: IFileOpenDialog =
                    CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
                (open.clone().into(), Some(open))
            }
        };
        dialog.SetOptions(options(&kind, dialog.GetOptions()?))?;
        dialog.SetTitle(&title)?;
        if let Some((name, spec, default)) = &file_type {
            let types = [COMDLG_FILTERSPEC {
                pszName: PCWSTR(name.as_ptr()),
                pszSpec: PCWSTR(spec.as_ptr()),
            }];
            dialog.SetFileTypes(&types)?;
            if let Some(default) = default {
                dialog.SetDefaultExtension(default)?;
            }
        }
        if let Some(start) = &start {
            // A folder the shell does not know leaves the window where it opens by itself.
            if let Ok(item) = SHCreateItemFromParsingName::<_, _, IShellItem>(start, None) {
                dialog.SetFolder(&item)?;
            }
        }
        if let Kind::Save { name, .. } = &kind {
            dialog.SetFileName(&HSTRING::from(name.as_str()))?;
        }
        let owner = owner.map(|hwnd| HWND(hwnd as *mut core::ffi::c_void));
        match dialog.Show(owner) {
            Ok(()) => {}
            Err(e) if e.code() == HRESULT::from_win32(ERROR_CANCELLED.0) => return Ok(Vec::new()),
            Err(e) => return Err(e),
        }
        match open {
            Some(open) => {
                let items = open.GetResults()?;
                (0..items.GetCount()?)
                    .map(|i| file_path(&items.GetItemAt(i)?))
                    .collect()
            }
            None => Ok(vec![file_path(&dialog.GetResult()?)?]),
        }
    }
}

/// # Safety
/// On a thread that entered COM.
unsafe fn file_path(item: &IShellItem) -> windows::core::Result<PathBuf> {
    // SAFETY: as the caller says; the name is the shell's, given back once read.
    unsafe {
        let name = item.GetDisplayName(SIGDN_FILESYSPATH)?;
        let path = PathBuf::from(OsString::from_wide(name.as_wide()));
        CoTaskMemFree(Some(name.0 as *const core::ffi::c_void));
        Ok(path)
    }
}

fn spawn(thread: &str, work: impl FnOnce() + Send + 'static) {
    if let Err(e) = std::thread::Builder::new().name(thread.into()).spawn(work) {
        eprintln!("meloet: cannot start {thread}: {e}");
    }
}

/// Shows `path` in File Explorer, picked out in its folder (`SHOpenFolderAndSelectItems`), or
/// else opens the folder. Does not wait.
pub fn show_file(path: PathBuf) {
    spawn("meloet-show-file", move || {
        if let Err(e) = select_in_folder(&path) {
            eprintln!("meloet: File Explorer did not show the file ({e}); opening its folder");
            let folder = path.parent().unwrap_or(&path);
            if let Err(e) = shell_open(shell_path(folder).as_os_str()) {
                eprintln!("meloet: cannot open the folder: {e}");
            }
        }
    });
}

fn select_in_folder(path: &Path) -> windows::core::Result<()> {
    let _com = Com::enter()?;
    let name = HSTRING::from(shell_path(path).as_path());
    // SAFETY: COM entered on this thread; the item list the shell makes is freed here once.
    unsafe {
        let mut item: *mut ITEMIDLIST = std::ptr::null_mut();
        SHParseDisplayName(&name, None, &mut item, 0, None)?;
        // With no items of the folder, the list names the one item to pick out in its folder.
        let shown = SHOpenFolderAndSelectItems(item, None, 0);
        ILFree(Some(item));
        shown
    }
}

/// How many physical px make a px of the page in `window`: WebView2's rasterization scale (the
/// monitor's scale, and the text size the person set where WebView2 counts it) times its zoom.
/// `None` when it cannot be read. Main thread only, where `with_webview` runs before it
/// returns.
pub fn page_scale(window: &WebviewWindow) -> Option<f64> {
    let (read, scale) = std::sync::mpsc::channel();
    let asked = window.with_webview(move |platform| {
        // SAFETY: COM calls on the main thread, which Tauri hands the web view to.
        let _ = read.send(unsafe { scale_of(&platform.controller()) }.ok());
    });
    asked.ok()?;
    (scale.try_recv().ok().flatten()).filter(|scale| scale.is_finite() && *scale > 0.0)
}

/// # Safety
/// On the thread the controller was made on.
unsafe fn scale_of(controller: &ICoreWebView2Controller) -> windows::core::Result<f64> {
    let (mut raster, mut zoom) = (1.0, 1.0);
    // SAFETY: as the caller says; both write one f64 of this function.
    unsafe {
        (controller.cast::<ICoreWebView2Controller3>()?).RasterizationScale(&mut raster)?;
        controller.ZoomFactor(&mut zoom)?;
    }
    Ok(raster * zoom)
}

/// Whether `url` may be given to the PC's browser: `https://` only, as on Linux, and nothing
/// that would end the address in the command line Windows makes for the browser (`"`, spaces,
/// control characters; an address has them percent-encoded).
fn url_allowed(url: &str) -> bool {
    url.starts_with("https://")
        && !url
            .chars()
            .any(|c| c == '"' || c.is_whitespace() || c.is_control())
}

/// Opens `url` in the PC's browser. Only `https://`. Does not wait.
pub fn open_url(url: String) {
    if !url_allowed(&url) {
        eprintln!("meloet: not opening {url:?}: not an https address");
        return;
    }
    spawn("meloet-open-url", move || {
        if let Err(e) = shell_open(OsStr::new(&url)) {
            eprintln!("meloet: cannot open {url:?}: {e}");
        }
    });
}

/// Opens `path` with the PC's own app for that kind of file. Does not wait.
pub fn open_file(path: PathBuf) {
    spawn("meloet-open-file", move || {
        if let Err(e) = shell_open(shell_path(&path).as_os_str()) {
            eprintln!("meloet: cannot open {}: {e}", path.display());
        }
    });
}

/// The shell's default action for `what` (a file, a folder or an address), as a double
/// click does it: `ShellExecuteExW` with the whole wide string, no command line made here.
fn shell_open(what: &OsStr) -> windows::core::Result<()> {
    let _com = Com::enter()?;
    let file = HSTRING::from(what);
    let mut info = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        // The thread ends right after: the shell finishes before it answers.
        fMask: SEE_MASK_NOASYNC,
        lpFile: PCWSTR(file.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    // SAFETY: COM entered on this thread; `info` and the string it names live through the call.
    unsafe { ShellExecuteExW(&mut info) }
}

#[cfg(test)]
mod tests {
    use meloet_protocol::Language;

    use super::*;

    #[test]
    fn each_window_gives_the_dialog_a_named_type() {
        let types = |pick: Pick| dialog_type(&pick);
        let open = |name: &str, spec: &str| Some((name.to_string(), spec.to_string(), None));
        let save = |name: &str, spec: &str, default| {
            Some((name.to_string(), spec.to_string(), Some(default)))
        };
        assert_eq!(types(Pick::SongFile), open("*.meloet", "*.meloet"));
        assert_eq!(
            types(Pick::SaveAs { name: "曲".into() }),
            save("*.meloet", "*.meloet", "meloet")
        );
        assert_eq!(types(Pick::SettingsImport), open("*.json", "*.json"));
        assert_eq!(
            types(Pick::SettingsExport { name: "a".into() }),
            save("*.json", "*.json", "json")
        );
        assert_eq!(
            types(Pick::Sf2),
            open("*.sf2 *.sfz *.nki", "*.sf2;*.sfz;*.nki")
        );
        assert_eq!(types(Pick::Sfz), open("*.sfz *.nki", "*.sfz;*.nki"));
        let audio = open(
            "*.wav *.mp3 *.flac *.ogg *.aif *.aiff *.aifc",
            "*.wav;*.mp3;*.flac;*.ogg;*.aif;*.aiff;*.aifc",
        );
        assert_eq!(types(Pick::Audio { many: true }), audio);
        assert_eq!(types(Pick::Reference), audio);
        assert_eq!(
            types(Pick::Picture),
            open("*.png *.jpg *.jpeg", "*.png;*.jpg;*.jpeg")
        );
        assert_eq!(types(Pick::Midi), open("*.mid *.midi", "*.mid;*.midi"));
        let export = |name: &str| types(Pick::ExportFile { name: name.into() });
        assert_eq!(export("曲.flac"), save("*.flac", "*.flac", "flac"));
        assert_eq!(export("曲.mid"), save("*.mid", "*.mid", "mid"));
        assert_eq!(export("曲（渡す用）"), open("*.*", "*.*"));
        for pick in [
            Pick::Folder,
            Pick::PluginPlace,
            Pick::ExportFolder,
            Pick::MaterialFolder,
        ] {
            assert_eq!(types(pick), None);
        }
    }

    /// What `show` gives `SetTitle`: the title's own text as UTF-16, whole and ended by a 0,
    /// for every window in both languages.
    #[test]
    fn every_title_reaches_the_dialog_as_its_text() {
        let every = [
            Pick::SongFile,
            Pick::Folder,
            Pick::PluginPlace,
            Pick::SaveAs { name: "曲".into() },
            Pick::Sf2,
            Pick::Audio { many: true },
            Pick::ExportFile {
                name: "曲.wav".into(),
            },
            Pick::ExportFile {
                name: "曲（渡す用）".into(),
            },
            Pick::ExportFolder,
            Pick::Picture,
            Pick::Reference,
            Pick::SettingsExport {
                name: "meloet-settings.json".into(),
            },
            Pick::SettingsImport,
            Pick::Midi,
            Pick::MaterialFolder,
            Pick::Sfz,
        ];
        for language in [Language::Ja, Language::En] {
            for pick in &every {
                let text = crate::pcwindow::title(pick, language);
                let given = HSTRING::from(text);
                let wide: Vec<u16> = text.encode_utf16().collect();
                assert!(!wide.is_empty(), "{pick:?}");
                assert_eq!(&*given, &wide[..], "{pick:?}");
                // SAFETY: `given` lives here; its buffer holds one more u16, the ending 0.
                let ended = unsafe { *given.as_ptr().add(wide.len()) };
                assert_eq!(ended, 0, "{pick:?}");
                assert_eq!(given.to_string_lossy(), text);
            }
        }
        let export = |name: &str| {
            let pick = Pick::ExportFile { name: name.into() };
            crate::pcwindow::title(&pick, Language::Ja)
        };
        assert_eq!(export("曲.wav"), "書き出す");
        assert_eq!(export("曲（渡す用）"), "書き出す");
    }

    #[test]
    fn the_kind_of_window() {
        assert_eq!(kind(&Pick::SongFile), Kind::Open { many: false });
        assert_eq!(kind(&Pick::Audio { many: true }), Kind::Open { many: true });
        assert_eq!(
            kind(&Pick::Audio { many: false }),
            Kind::Open { many: false }
        );
        for pick in [
            Pick::Folder,
            Pick::PluginPlace,
            Pick::ExportFolder,
            Pick::MaterialFolder,
        ] {
            assert_eq!(kind(&pick), Kind::Folder);
        }
        let save = |name: &str, ask| Kind::Save {
            name: name.into(),
            ask,
        };
        assert_eq!(kind(&Pick::SaveAs { name: "曲".into() }), save("曲", false));
        assert_eq!(
            kind(&Pick::ExportFile {
                name: "曲.wav".into()
            }),
            save("曲.wav", true)
        );
        assert_eq!(
            kind(&Pick::SettingsExport {
                name: "a.json".into()
            }),
            save("a.json", true)
        );
    }

    #[test]
    fn options_for_each_kind() {
        // What a new open dialog and a new save dialog say of themselves.
        let open = FILEOPENDIALOGOPTIONS(0x1808);
        let save = FILEOPENDIALOGOPTIONS(0x880a);
        let has = |o: FILEOPENDIALOGOPTIONS, f| o.contains(f);
        let single = options(&Kind::Open { many: false }, open);
        assert!(has(single, FOS_FORCEFILESYSTEM | open) && !has(single, FOS_ALLOWMULTISELECT));
        assert!(has(
            options(&Kind::Open { many: true }, open),
            FOS_ALLOWMULTISELECT
        ));
        assert!(has(options(&Kind::Folder, open), FOS_PICKFOLDERS));
        let asks = |ask| {
            let kind = Kind::Save {
                name: "a".into(),
                ask,
            };
            has(options(&kind, save), FOS_OVERWRITEPROMPT)
        };
        assert!(asks(true));
        assert!(!asks(false));
        assert!(has(
            options(
                &Kind::Save {
                    name: "a".into(),
                    ask: false
                },
                save
            ),
            FOS_FORCEFILESYSTEM | FILEOPENDIALOGOPTIONS(0x8808)
        ));
    }

    #[test]
    fn paths_the_shell_reads() {
        let plain = |p: &str| shell_path(Path::new(p));
        assert_eq!(
            plain(r"\\?\C:\曲\a b&c%d.wav"),
            PathBuf::from(r"C:\曲\a b&c%d.wav")
        );
        assert_eq!(plain(r"\\?\C:\"), PathBuf::from(r"C:\"));
        assert_eq!(
            plain(r"\\?\UNC\server\share\曲\a.wav"),
            PathBuf::from(r"\\server\share\曲\a.wav")
        );
        assert_eq!(plain(r"C:\Users\あ\曲"), PathBuf::from(r"C:\Users\あ\曲"));
        assert_eq!(
            plain(r"\\server\share\a"),
            PathBuf::from(r"\\server\share\a")
        );
        assert_eq!(plain(r"\\?\Volume{1}\a"), PathBuf::from(r"\\?\Volume{1}\a"));
        let long = format!(r"C:\{}\a.wav", "長い名前".repeat(80));
        assert_eq!(plain(&format!(r"\\?\{long}")), PathBuf::from(&long));
    }

    #[test]
    fn only_whole_https_addresses_are_opened() {
        assert!(url_allowed("https://meloet.dev/guide/ja/"));
        assert!(url_allowed("https://github.com/a/b/releases/tag/v0.9.0"));
        assert!(url_allowed("https://a.example/%E6%9B%B2?x=1&y=%22"));
        for refused in [
            "http://a.example/",
            "file:///C:/Windows/notepad.exe",
            r"C:\Windows\notepad.exe",
            "HTTPS://a.example/",
            "https://a.example/\" --flag",
            "https://a.example/ b",
            "https://a.example/\n",
            "",
        ] {
            assert!(!url_allowed(refused), "{refused:?}");
        }
    }

    #[test]
    #[ignore = "opens two File Explorer windows, which a person closes"]
    fn explorer_shows_a_file_and_opens_a_folder() {
        let folder = meloet_testkit::temp_dir("explorer").join("曲 & 100% の 素材");
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join("ドラム キック&1%.wav");
        std::fs::write(&file, b"RIFF").unwrap();
        let whole = std::path::absolute(&file).unwrap();
        let verbatim = PathBuf::from(format!(r"\\?\{}", whole.display()));
        select_in_folder(&verbatim).unwrap();
        shell_open(shell_path(&folder).as_os_str()).unwrap();
        // Explorer reads the folder after the calls answer.
        std::thread::sleep(std::time::Duration::from_secs(3));
    }

    #[test]
    #[ignore = "opens the PC's open window, which a person puts away"]
    fn a_real_window() {
        let folder = std::env::temp_dir();
        let picked = show(
            &Pick::Audio { many: true },
            "ひらく",
            Some(folder.as_path()),
            None,
        );
        eprintln!("picked: {picked:?}");
        assert!(picked.is_ok());
    }

    #[test]
    #[ignore = "opens the PC's save window, which a person puts away"]
    fn a_real_save_window() {
        let folder = std::env::temp_dir();
        let picked = show(
            &Pick::SaveAs { name: "曲".into() },
            "名前をつけて保存",
            Some(folder.as_path()),
            None,
        );
        eprintln!("picked: {picked:?}");
        assert!(picked.is_ok());
    }
}
