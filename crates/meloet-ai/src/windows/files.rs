use std::fs::{File, Metadata, OpenOptions};
use std::io;
use std::path::Path;

use windows_sys::Win32::Foundation::SYSTEMTIME;
use windows_sys::Win32::System::SystemInformation::GetLocalTime;

/// A new file to write. An error when anything is at `path`. Only this user (and the system and
/// the administrators) may read it: it takes the protected list of the private folder it is
/// made in, which is where every caller makes it.
pub(crate) fn create_private(path: &Path) -> io::Result<File> {
    OpenOptions::new().write(true).create_new(true).open(path)
}

/// Makes the folder `dir`, with the list of the private folder it is made in, as
/// [`create_private`]. An error when anything is at `dir`.
pub(crate) fn create_private_dir(dir: &Path) -> io::Result<()> {
    std::fs::create_dir(dir)
}

/// The user a file belongs to (a link itself, not followed).
pub(crate) fn owner(path: &Path, _: &Metadata) -> Option<u32> {
    meloet_os::fs::owner(path).ok()
}

/// "20261123-142501", in the PC's own time.
pub(crate) fn local_time() -> String {
    let mut now = SYSTEMTIME::default();
    // SAFETY: `now` is writable; GetLocalTime cannot fail.
    unsafe { GetLocalTime(&mut now) };
    format!(
        "{:04}{:02}{:02}-{:02}{:02}{:02}",
        now.wYear, now.wMonth, now.wDay, now.wHour, now.wMinute, now.wSecond
    )
}
