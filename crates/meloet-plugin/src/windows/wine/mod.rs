//! The side of a host process that runs under Wine (`crate::wine`).

pub(crate) mod channel;
pub(crate) mod shm;
pub(crate) mod wake;

use std::ffi::{CStr, c_char};
use std::path::PathBuf;
use std::sync::OnceLock;

use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows_sys::Win32::System::Memory::{GetProcessHeap, HeapFree};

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

/// Wine's own `wine_get_unix_file_name` of its `kernel32.dll`: the Unix path of a Windows
/// path, NUL-terminated, in a block of the process heap the caller frees; null when there is
/// none.
type UnixFileName = unsafe extern "C" fn(*const u16) -> *mut c_char;

fn unix_file_name() -> Option<UnixFileName> {
    static FOUND: OnceLock<Option<UnixFileName>> = OnceLock::new();
    *FOUND.get_or_init(|| {
        let name = wide("kernel32.dll");
        // SAFETY: a NUL-terminated name; the module is in every process and is only looked
        // for.
        let kernel32 = unsafe { GetModuleHandleW(name.as_ptr()) };
        if kernel32.is_null() {
            return None;
        }
        // SAFETY: a module of this process and a NUL-terminated name.
        let found =
            unsafe { GetProcAddress(kernel32, c"wine_get_unix_file_name".as_ptr().cast()) }?;
        // SAFETY: Wine declares it `char * CDECL wine_get_unix_file_name( LPCWSTR dos )`.
        Some(unsafe {
            std::mem::transmute::<unsafe extern "system" fn() -> isize, UnixFileName>(found)
        })
    })
}

/// Whether this Wine can say the Unix path of a Windows path ([`unix_path`]).
pub fn has_unix_paths() -> bool {
    unix_file_name().is_some()
}

/// The Unix path Wine gives the Windows path `windows` (NUL-terminated UTF-16). `None` on
/// Windows, when Wine has no Unix path for it, and when that path is not UTF-8.
pub fn unix_path(windows: &[u16]) -> Option<PathBuf> {
    if windows.last() != Some(&0) {
        return None;
    }
    let get = unix_file_name()?;
    // SAFETY: Wine's function with a NUL-terminated wide string that lives through the call.
    let text = unsafe { get(windows.as_ptr()) };
    if text.is_null() {
        return None;
    }
    // SAFETY: a NUL-terminated string Wine made; read before it is freed.
    let path = String::from_utf8(unsafe { CStr::from_ptr(text) }.to_bytes().to_vec()).ok();
    // SAFETY: the block came from the process heap, and is not used after.
    unsafe { HeapFree(GetProcessHeap(), 0, text.cast()) };
    path.map(PathBuf::from)
}
