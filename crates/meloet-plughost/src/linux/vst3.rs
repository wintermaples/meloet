//! VST3 as Linux has it: a bundle's library is a shared object, and a plugin's view goes into
//! an X11 window (`crate::window`) and lives on the run loop (`super::runloop`).

use std::ffi::{CString, c_void};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use meloet_plugin::EditorKind;
use vst3::ComPtr;
use vst3::Steinberg::{
    IPlugView, IPlugViewTrait, IPluginFactory, kPlatformTypeX11EmbedWindowID, kResultTrue, tresult,
};

/// The kind of window of a view that goes into the windows made here.
pub const EMBEDDED: EditorKind = EditorKind::X11;

/// What is said of a view that does not.
pub const NOT_EMBEDDED: &str = "the view does not go into an X11 window";

/// The library of a bundle: `Contents/<arch>-linux/<the bundle's name>.so`.
pub fn library(bundle: &Path) -> Result<PathBuf, String> {
    let stem = bundle.file_stem().ok_or("a bundle without a name")?;
    let mut file = stem.to_os_string();
    file.push(".so");
    Ok(bundle
        .join("Contents")
        .join(format!("{}-linux", std::env::consts::ARCH))
        .join(file))
}

/// Loads the bundle's library and asks it for its factory, which may be null. The library
/// stays loaded until the process ends.
///
/// # Safety
/// Loading a plugin's library runs its code; that is what this process is for.
pub unsafe fn factory(bundle: &Path) -> Result<*mut IPluginFactory, String> {
    let path = library(bundle)?;
    let c_path = CString::new(path.as_os_str().as_bytes()).map_err(|e| e.to_string())?;
    // SAFETY: as the caller says. The symbols are the ones VST3 names, with the signatures
    // VST3 gives them.
    unsafe {
        let handle = libc::dlopen(c_path.as_ptr(), libc::RTLD_LAZY | libc::RTLD_LOCAL);
        if handle.is_null() {
            let why = libc::dlerror();
            let why = if why.is_null() {
                String::new()
            } else {
                std::ffi::CStr::from_ptr(why).to_string_lossy().into_owned()
            };
            return Err(format!("dlopen {}: {why}", path.display()));
        }
        let entry = libc::dlsym(handle, c"ModuleEntry".as_ptr());
        if !entry.is_null() {
            let entry: unsafe extern "C" fn(*mut c_void) -> bool = std::mem::transmute(entry);
            if !entry(handle) {
                return Err("ModuleEntry said no".into());
            }
        }
        let get = libc::dlsym(handle, c"GetPluginFactory".as_ptr());
        if get.is_null() {
            return Err("no GetPluginFactory".into());
        }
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
    unsafe { view.isPlatformTypeSupported(kPlatformTypeX11EmbedWindowID) == kResultTrue }
}

/// Puts the view into the window `parent` made here.
///
/// # Safety
/// As for [`embeds`], with its frame set.
pub unsafe fn attach(view: &ComPtr<IPlugView>, parent: u32) -> tresult {
    // SAFETY: as the caller says.
    unsafe {
        view.attached(
            parent as usize as *mut c_void,
            kPlatformTypeX11EmbedWindowID,
        )
    }
}
