//! The user this process runs as.

/// The number of the user this process runs as (on Linux, the effective uid; on Windows, 32
/// bits of the user's SID): what [`crate::fs::private_dir`] and the owner of a socket's peer
/// are compared with. Where the OS has no such number yet, `u32::MAX`, which no user has.
pub fn id() -> u32 {
    crate::imp::user::id()
}

/// Windows: the SID of the user this process runs as, as bytes; `None` when it cannot be read.
#[cfg(windows)]
pub fn sid() -> Option<&'static [u8]> {
    crate::imp::user::sid()
}

/// Windows: the text of this user's SID (`S-1-5-21-…`), for the names of objects that are this
/// user's; `None` when it cannot be read.
#[cfg(windows)]
pub fn sid_text() -> Option<&'static str> {
    crate::imp::user::sid_text()
}

/// Windows: the text of a whole SID given as bytes (`S-1-5-21-…`); an error when the bytes are
/// not one.
#[cfg(windows)]
pub fn sid_text_of(sid: &[u8]) -> std::io::Result<String> {
    crate::imp::user::text_of(sid)
}

/// Windows: the SID of a token's user, as bytes (a token opened with `TOKEN_QUERY`).
#[cfg(windows)]
pub fn token_sid(token: std::os::windows::io::BorrowedHandle<'_>) -> std::io::Result<Vec<u8>> {
    crate::imp::user::token_sid(token)
}

/// Windows: the SID of the owner of a kernel object (a pipe, an event …), as bytes; the handle
/// must have the right to read its owner.
#[cfg(windows)]
pub fn owner_of(object: std::os::windows::io::BorrowedHandle<'_>) -> std::io::Result<Vec<u8>> {
    crate::imp::user::owner_of(object)
}

/// Windows: the attributes to make a named object with that only this user may open (this
/// user owns it and is the only one let in, with every right; no child inherits the handle).
/// They point at a descriptor that lives as long as the process.
#[cfg(windows)]
pub fn only_this_user() -> std::io::Result<windows_sys::Win32::Security::SECURITY_ATTRIBUTES> {
    crate::imp::user::only_this_user()
}

/// Windows: [`only_this_user`], and a mandatory label that refuses a process of this user at a
/// lower integrity level than this one (or than medium, when this one is higher) everything,
/// even an open asking only to read or for no right at all, which an object without a label
/// lets it make.
#[cfg(windows)]
pub fn only_this_user_not_lower()
-> std::io::Result<windows_sys::Win32::Security::SECURITY_ATTRIBUTES> {
    crate::imp::user::only_this_user_not_lower()
}

/// Windows: makes this user the owner of what is at `path` (a link itself, not followed). What
/// an elevated process makes belongs to the Administrators group otherwise.
#[cfg(windows)]
pub fn own(path: &std::path::Path) -> std::io::Result<()> {
    crate::imp::user::own(path)
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    #[test]
    fn the_user_is_the_owner_of_what_it_makes() {
        use std::os::unix::fs::MetadataExt;
        let dir = std::env::temp_dir().join(format!("oscrate-user-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(std::fs::metadata(&dir).unwrap().uid(), super::id());
        let _ = std::fs::remove_dir_all(dir);
    }
}
