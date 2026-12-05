use std::ffi::OsString;

/// `HOME` is the person's profile folder, which the screen shows as "~". Nothing else is
/// read: the usual places come from Windows' known folders, not from variables.
pub(super) fn var(name: &str) -> Option<OsString> {
    match name {
        "HOME" => meloet_os::dirs::home_dir().map(OsString::from),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn home_is_the_profile_folder_and_nothing_else_is_read() {
        let home = var("HOME").expect("a profile folder");
        assert!(std::path::Path::new(&home).is_absolute());
        assert_eq!(var("LV2_PATH"), None);
        assert_eq!(var("PATH"), None);
    }
}
