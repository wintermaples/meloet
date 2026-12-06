use std::fs::{File, Metadata, OpenOptions};
use std::io;
use std::path::Path;

use windows_sys::Win32::Foundation::SYSTEMTIME;
use windows_sys::Win32::System::SystemInformation::GetLocalTime;

/// A new file to write. An error when anything is at `path`. Only this user (and the system and
/// the administrators) may read it: it takes the protected list of the private folder it is
/// made in, which is where every caller makes it. This user owns it, also when meloet runs
/// elevated, whose files would belong to the Administrators group and never be cleaned.
pub(crate) fn create_private(path: &Path) -> io::Result<File> {
    let file = OpenOptions::new().write(true).create_new(true).open(path)?;
    let _ = meloet_os::user::own(path);
    Ok(file)
}

/// Makes the folder `dir`, with the list of the private folder it is made in and this user as
/// its owner, as [`create_private`]. An error when anything is at `dir`.
pub(crate) fn create_private_dir(dir: &Path) -> io::Result<()> {
    std::fs::create_dir(dir)?;
    let _ = meloet_os::user::own(dir);
    Ok(())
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
