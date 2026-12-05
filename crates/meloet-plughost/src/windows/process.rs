//! This process as a whole.

use windows_sys::Win32::System::Diagnostics::Debug::{
    SEM_FAILCRITICALERRORS, SEM_NOGPFAULTERRORBOX, SEM_NOOPENFILEERRORBOX, SetErrorMode,
};
use windows_sys::Win32::System::Ole::OleInitialize;
use windows_sys::Win32::System::Threading::{GetCurrentProcess, TerminateProcess};
use windows_sys::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
};

/// First of all, on the main thread, before any plugin is loaded:
///
/// - Windows shows no box of its own for this process: not for a library a plugin needs and
///   does not find (the loader would wait for a click, and the scan for its time limit), and
///   not for a crash, which meloet tells itself.
/// - Windows' sizes are pixels of each monitor (per-monitor awareness, version 2), so that a
///   plugin's window is drawn sharp at any scale and moves between monitors of different
///   scales; plugins are told the scale (`IPlugViewContentScaleSupport`). Set here rather than
///   in a manifest: it is one call before any window, and this program has nothing else a
///   manifest would say.
/// - The main thread is a single-threaded COM apartment with OLE (drag and drop, the
///   clipboard), as a plugin's window expects of the thread it lives on.
pub fn begin() {
    // SAFETY: plain calls, before any other thread of this process uses COM or makes a
    // window. A failure leaves Windows' defaults, which still work.
    unsafe {
        SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX | SEM_NOOPENFILEERRORBOX);
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        OleInitialize(std::ptr::null());
    }
}

/// For tests that crash this process on purpose: [`begin`] already asks Windows for no crash
/// box.
#[cfg(any(test, feature = "dev-hooks"))]
pub fn no_dump() {}

/// Ends the process with `code` without running what the libraries registered for the end of
/// the process (their `DllMain` and their C runtime's end handlers).
pub fn end(code: i32) -> ! {
    // SAFETY: ends this process at once; nothing after it runs.
    unsafe { TerminateProcess(GetCurrentProcess(), code as u32) };
    std::process::abort()
}
