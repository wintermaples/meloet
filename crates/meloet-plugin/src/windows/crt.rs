//! The descriptors 0, 1 and 2 of the C runtimes already in this process.
//!
//! A C runtime takes the standard handles as its descriptors 0 to 2 once, when it starts
//! (`initialize_stdio_handles_nolock` of the UCRT, `lowio/ioinit.cpp`), and a plugin's
//! `printf` writes to its descriptor 1 whatever the standard handle is later. The runtimes
//! that are in the process before [`super::launch::take_stdio`] replaces the standard handles
//! are pointed at the new handles here, as Linux points the descriptors with `dup2`: Windows'
//! own `msvcrt.dll` (brought in by `advapi32.dll`), which MinGW-built plugins use, and the
//! one plugins built with Visual C++ 2015 or later share (`ucrtbase.dll`) when it is there
//! already (Rust's own, in a program not built with `+crt-static`). A runtime that starts
//! later (`ucrtbase.dll` with the first plugin that needs it, one linked into a plugin) takes
//! the new standard handles by itself. A runtime linked into this program is Rust's alone,
//! and Rust writes through the standard handles.
//!
//! Pointing a descriptor elsewhere closes the handle it had, which is a handle meloet handed
//! over (the control channel, the memory, the scan's channel) and which both runtimes hold.
//! So those handles are protected from closing while it is done: both runtimes let go of the
//! handle without closing it, nothing is closed twice, and the handle stays this process's.
//! (Under a debugger each refused close is reported as an exception, which can be passed.)

use std::ffi::c_int;
use std::ptr::null_mut;

use windows_sys::Win32::Foundation::{
    CloseHandle, DUPLICATE_SAME_ACCESS, DuplicateHandle, HANDLE, HANDLE_FLAG_INHERIT,
    HANDLE_FLAG_PROTECT_FROM_CLOSE, SetHandleInformation,
};
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows_sys::Win32::System::Threading::GetCurrentProcess;

use super::wide;

/// The runtimes that start with this process.
const RUNTIMES: [&str; 2] = ["ucrtbase.dll", "msvcrt.dll"];

/// What a runtime's descriptor holds when it has no handle (`_NO_CONSOLE_FILENO`) or none
/// that is valid.
const NO_HANDLE: [isize; 2] = [-2, -1];

/// What `GetProcAddress` finds.
type Found = unsafe extern "system" fn() -> isize;
type Dup2 = unsafe extern "C" fn(c_int, c_int) -> c_int;
type OpenOsfhandle = unsafe extern "C" fn(isize, c_int) -> c_int;
type Close = unsafe extern "C" fn(c_int) -> c_int;
type GetOsfhandle = unsafe extern "C" fn(c_int) -> isize;

struct Runtime {
    dup2: Dup2,
    open_osfhandle: OpenOsfhandle,
    close: Close,
    get_osfhandle: GetOsfhandle,
}

impl Runtime {
    /// The runtime `name` when it is in this process already; nothing is loaded.
    fn find(name: &str) -> Option<Runtime> {
        let name = wide(name);
        // SAFETY: a NUL-terminated name; the module is not loaded, only looked for.
        let module = unsafe { GetModuleHandleW(name.as_ptr()) };
        if module.is_null() {
            return None;
        }
        // SAFETY: a module of this process, which stays loaded (a C runtime is never let
        // go of); the names are the runtime's own functions, with these signatures.
        unsafe {
            let get = |symbol: &std::ffi::CStr| GetProcAddress(module, symbol.as_ptr().cast());
            Some(Runtime {
                dup2: std::mem::transmute::<Found, Dup2>(get(c"_dup2")?),
                open_osfhandle: std::mem::transmute::<Found, OpenOsfhandle>(get(
                    c"_open_osfhandle",
                )?),
                close: std::mem::transmute::<Found, Close>(get(c"_close")?),
                get_osfhandle: std::mem::transmute::<Found, GetOsfhandle>(get(c"_get_osfhandle")?),
            })
        }
    }

    /// Points the descriptor `fd` at a copy of `handle` that no child inherits.
    fn point(&self, fd: c_int, handle: HANDLE) {
        let Some(copy) = copy_of(handle) else {
            return;
        };
        // SAFETY: the runtime's own functions on a copy that only the runtime owns from here
        // on: `_close` of the descriptor made for it closes it.
        unsafe {
            let made = (self.open_osfhandle)(copy as isize, 0);
            if made < 0 {
                CloseHandle(copy);
                return;
            }
            (self.dup2)(made, fd);
            (self.close)(made);
            let now = (self.get_osfhandle)(fd);
            if !NO_HANDLE.contains(&now) {
                SetHandleInformation(now as HANDLE, HANDLE_FLAG_INHERIT, 0);
            }
        }
    }
}

fn copy_of(handle: HANDLE) -> Option<HANDLE> {
    let mut copy = null_mut();
    // SAFETY: a live handle of this process; the copy is not inheritable.
    let made = unsafe {
        DuplicateHandle(
            GetCurrentProcess(),
            handle,
            GetCurrentProcess(),
            &mut copy,
            0,
            0,
            DUPLICATE_SAME_ACCESS,
        )
    };
    (made != 0).then_some(copy)
}

/// Points descriptor 0 of every runtime of [`RUNTIMES`] at `input` and 1 and 2 at `output`;
/// `handed` are the standard handles the process started with, which stay open.
pub(crate) fn point(handed: &[HANDLE], input: HANDLE, output: HANDLE) {
    let protect = |on: bool| {
        for &handle in handed {
            // SAFETY: a live handle of this process; only its flag changes.
            unsafe {
                SetHandleInformation(
                    handle,
                    HANDLE_FLAG_PROTECT_FROM_CLOSE,
                    if on {
                        HANDLE_FLAG_PROTECT_FROM_CLOSE
                    } else {
                        0
                    },
                )
            };
        }
    };
    protect(true);
    for runtime in RUNTIMES.iter().filter_map(|name| Runtime::find(name)) {
        runtime.point(0, input);
        runtime.point(1, output);
        runtime.point(2, output);
    }
    protect(false);
}
