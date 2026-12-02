use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

/// Only the owner of the folder `dir` may enter it from now on (0700).
pub(super) fn close_dir(dir: &Path) -> io::Result<()> {
    std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))
}
