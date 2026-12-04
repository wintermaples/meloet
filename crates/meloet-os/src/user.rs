//! The user this process runs as.

/// The number of the user this process runs as (on Linux, the effective uid; on Windows, 32
/// bits of the user's SID): what [`crate::fs::private_dir`] and the owner of a socket's peer
/// are compared with. Where the OS has no such number yet, `u32::MAX`, which no user has.
pub fn id() -> u32 {
    crate::imp::user::id()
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
