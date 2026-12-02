use std::io;
use std::path::Path;

pub(super) fn close_dir(_: &Path) -> io::Result<()> {
    Err(meloet_os::unsupported())
}
