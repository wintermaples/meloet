//! The side of a host process that runs under Wine (`crate::wine`).

pub(crate) mod channel;
pub(crate) mod shm;
pub(crate) mod wake;

use std::ffi::{CStr, c_char};
use std::sync::OnceLock;

use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};

use super::wide;

/// Wine's own `wine_get_version` of its `ntdll.dll`, which Windows' has not.
type GetVersion = unsafe extern "C" fn() -> *const c_char;

fn get_version() -> Option<GetVersion> {
    let name = wide("ntdll.dll");
    // SAFETY: a NUL-terminated name; the module is in every process and is only looked for.
    let ntdll = unsafe { GetModuleHandleW(name.as_ptr()) };
    if ntdll.is_null() {
        return None;
    }
    // SAFETY: a module of this process and a NUL-terminated name.
    let found = unsafe { GetProcAddress(ntdll, c"wine_get_version".as_ptr().cast()) }?;
    // SAFETY: Wine declares it `const char *wine_get_version(void)`.
    Some(unsafe { std::mem::transmute::<unsafe extern "system" fn() -> isize, GetVersion>(found) })
}

/// Whether this process runs under Wine.
pub fn is_wine() -> bool {
    static FOUND: OnceLock<bool> = OnceLock::new();
    *FOUND.get_or_init(|| get_version().is_some())
}

/// The version of the Wine this process runs under, as Wine names it ("11.0"); `None` on
/// Windows.
pub fn wine_version() -> Option<String> {
    let get = get_version()?;
    // SAFETY: Wine's function, which takes nothing and returns a static string or null.
    let text = unsafe { get() };
    if text.is_null() {
        return None;
    }
    // SAFETY: a NUL-terminated string that lives as long as the process.
    Some(
        unsafe { CStr::from_ptr(text) }
            .to_string_lossy()
            .into_owned(),
    )
}
