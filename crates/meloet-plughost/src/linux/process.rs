//! This process as a whole.

/// First of all, on the main thread: nothing to do on Linux.
pub fn begin() {}

/// For tests that crash this process on purpose: no core file, no crash report.
#[cfg(any(test, feature = "dev-hooks"))]
pub fn no_dump() {
    // SAFETY: a plain call.
    unsafe { libc::prctl(libc::PR_SET_DUMPABLE, 0) };
}

/// Ends the process with `code` without running what the libraries registered for the end of
/// the process.
pub fn end(code: i32) -> ! {
    // SAFETY: a plain call.
    unsafe { libc::_exit(code) }
}
