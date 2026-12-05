//! VST3 as Windows has it: a bundle's library is a DLL, and a plugin's view goes into a
//! window made here (`crate::window`) and lives on the window messages of the main thread.
//!
//! A module is loaded as the SDK's `module_win32.cpp` loads one: a bundle folder's library is
//! `Contents\x86_64-win\<the bundle's name>`, a single `.vst3` file is the library itself;
//! `InitDll` is called when the library has it (and the module is given up when it says no),
//! then `GetPluginFactory`. Unlike the SDK the library's own folder is searched first for the
//! libraries it needs (`LOAD_WITH_ALTERED_SEARCH_PATH`), so a plugin finds what lies beside
//! it. `ExitDll` is never called: the library stays loaded until the process ends, and the
//! process ends without running what libraries keep for their end (`super::process::end`).

use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use meloet_plugin::EditorKind;
use vst3::ComPtr;
use vst3::Steinberg::{
    IPlugView, IPlugViewContentScaleSupport, IPlugViewContentScaleSupportTrait, IPlugViewTrait,
    IPluginFactory, kPlatformTypeHWND, kResultTrue, tresult,
};
use windows_sys::Win32::Foundation::{FreeLibrary, HMODULE};
use windows_sys::Win32::System::LibraryLoader::{
    GetProcAddress, LOAD_WITH_ALTERED_SEARCH_PATH, LoadLibraryExW,
};

use super::window::{hwnd, scale_of};

/// The kind of window of a view that goes into the windows made here (named after X11, where
/// it was first: docs/architecture.md chapter 10).
pub const EMBEDDED: EditorKind = EditorKind::X11;

/// What is said of a view that does not.
pub const NOT_EMBEDDED: &str = "the view does not go into a window (HWND)";

/// The folder of a bundle that holds the library for this processor.
#[cfg(target_arch = "x86_64")]
const ARCH: &str = "x86_64-win";
#[cfg(target_arch = "aarch64")]
const ARCH: &str = "arm64-win";

/// A path is given to Windows as it is up to this length; a longer one is given whole
/// (`\\?\`), which needs no setting of the PC.
const SHORT_PATH: usize = 248;

/// The library of a bundle: in a bundle folder the file of the same name in
/// `Contents\<ARCH>`, else the file itself (the single-file form).
pub fn library(bundle: &Path) -> Result<PathBuf, String> {
    if !bundle.is_dir() {
        return Ok(bundle.to_path_buf());
    }
    let name = bundle.file_name().ok_or("a bundle without a name")?;
    Ok(bundle.join("Contents").join(ARCH).join(name))
}

/// The NUL-terminated wide path Windows is given for `path`: absolute, and whole (`\\?\`,
/// `\\?\UNC\`) when it is long.
fn wide_path(path: &Path) -> Result<Vec<u16>, String> {
    let path = std::path::absolute(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let text: Vec<u16> = path.as_os_str().encode_wide().collect();
    let whole = |prefix: &str, rest: &[u16]| -> Vec<u16> {
        prefix.encode_utf16().chain(rest.iter().copied()).collect()
    };
    let backslash = u16::from(b'\\');
    let mut wide =
        if text.len() < SHORT_PATH || text.starts_with(&[backslash, backslash, u16::from(b'?')]) {
            text
        } else if text.starts_with(&[backslash, backslash]) {
            whole(r"\\?\UNC\", &text[2..])
        } else {
            whole(r"\\?\", &text)
        };
    wide.push(0);
    Ok(wide)
}

/// Loads the bundle's library and asks it for its factory, which may be null. The library
/// stays loaded until the process ends.
///
/// # Safety
/// Loading a plugin's library runs its code; that is what this process is for.
pub unsafe fn factory(bundle: &Path) -> Result<*mut IPluginFactory, String> {
    let path = library(bundle)?;
    let wide = wide_path(&path)?;
    // SAFETY: as the caller says. The symbols are the ones VST3 names, with the signatures
    // VST3 gives them (`bool PLUGIN_API InitDll ()`, `IPluginFactory* PLUGIN_API
    // GetPluginFactory ()`).
    unsafe {
        let module: HMODULE = LoadLibraryExW(
            wide.as_ptr(),
            std::ptr::null_mut(),
            LOAD_WITH_ALTERED_SEARCH_PATH,
        );
        if module.is_null() {
            let why = std::io::Error::last_os_error();
            return Err(format!("LoadLibrary {}: {why}", path.display()));
        }
        if let Some(init) = GetProcAddress(module, c"InitDll".as_ptr().cast()) {
            let init: unsafe extern "system" fn() -> bool = std::mem::transmute(init);
            if !init() {
                FreeLibrary(module);
                return Err("InitDll said no".into());
            }
        }
        let Some(get) = GetProcAddress(module, c"GetPluginFactory".as_ptr().cast()) else {
            return Err("no GetPluginFactory".into());
        };
        let get: unsafe extern "system" fn() -> *mut IPluginFactory = std::mem::transmute(get);
        Ok(get())
    }
}

/// Whether the view goes into the windows made here.
///
/// # Safety
/// On the main thread, with a live view.
pub unsafe fn embeds(view: &ComPtr<IPlugView>) -> bool {
    // SAFETY: as the caller says.
    unsafe { view.isPlatformTypeSupported(kPlatformTypeHWND) == kResultTrue }
}

/// Tells the view the scale of its window (1.0 at 96 dots per inch); a plugin that takes it
/// asks for the size of its view at that scale (`IPlugFrame::resizeView`) or gives it from
/// `getSize`.
///
/// # Safety
/// As for [`embeds`].
pub unsafe fn tell_scale(view: &ComPtr<IPlugView>, scale: f32) {
    if let Some(scaled) = view.cast::<IPlugViewContentScaleSupport>() {
        // SAFETY: as the caller says.
        unsafe { scaled.setContentScaleFactor(scale) };
    }
}

/// Puts the view into the window `parent` made here, after telling it the window's scale
/// (VST3 lets the host tell it before or after `attached`; before, the size the view gives
/// next is already the one of that scale).
///
/// # Safety
/// As for [`embeds`], with its frame set.
pub unsafe fn attach(view: &ComPtr<IPlugView>, parent: u32) -> tresult {
    let window = hwnd(parent);
    // SAFETY: as the caller says; `window` is a window made here.
    unsafe {
        tell_scale(view, scale_of(window));
        view.attached(window, kPlatformTypeHWND)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(wide: &[u16]) -> String {
        String::from_utf16(&wide[..wide.len() - 1]).unwrap()
    }

    #[test]
    fn a_bundle_folders_library_is_inside_it_and_a_file_is_its_own() {
        let dir = meloet_testkit::temp_dir("vst3-bundle");
        let bundle = dir.join("Täst Plugin.vst3");
        std::fs::create_dir_all(&bundle).unwrap();
        assert_eq!(
            library(&bundle).unwrap(),
            bundle.join(r"Contents\x86_64-win\Täst Plugin.vst3")
        );
        let file = dir.join("Single.vst3");
        assert_eq!(library(&file).unwrap(), file);
    }

    #[test]
    fn a_long_path_is_given_whole() {
        let short = Path::new(r"C:\Program Files\Common Files\VST3\a.vst3");
        assert_eq!(
            text(&wide_path(short).unwrap()),
            short.display().to_string()
        );
        let long = format!(r"C:\{}\a.vst3", "ü".repeat(260));
        assert_eq!(
            text(&wide_path(Path::new(&long)).unwrap()),
            format!(r"\\?\{long}")
        );
        let shared = format!(r"\\server\share\{}\a.vst3", "x".repeat(260));
        assert_eq!(
            text(&wide_path(Path::new(&shared)).unwrap()),
            format!(r"\\?\UNC\server\share\{}\a.vst3", "x".repeat(260))
        );
        let already = format!(r"\\?\C:\{}", "x".repeat(300));
        assert_eq!(text(&wide_path(Path::new(&already)).unwrap()), already);
    }
}
