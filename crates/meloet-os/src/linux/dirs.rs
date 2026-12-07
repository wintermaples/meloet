use std::ffi::OsString;
use std::path::PathBuf;

const MELOET: &str = "meloet";

pub(crate) fn config_dir() -> Option<PathBuf> {
    meloet_in("XDG_CONFIG_HOME", ".config")
}

pub(crate) fn data_dir() -> Option<PathBuf> {
    meloet_in("XDG_DATA_HOME", ".local/share")
}

pub(crate) fn cache_dir() -> Option<PathBuf> {
    meloet_in("XDG_CACHE_HOME", ".cache")
}

pub(crate) fn state_dir() -> Option<PathBuf> {
    meloet_in("XDG_STATE_HOME", ".local/state")
}

pub(crate) fn runtime_dir() -> Option<PathBuf> {
    absolute(std::env::var_os("XDG_RUNTIME_DIR"))
}

/// `$HOME` when it is set, else the home folder of this user in the user database.
pub(crate) fn home_dir() -> Option<PathBuf> {
    dirs::home_dir().filter(|h| h.is_absolute())
}

/// The desktop's `XDG_MUSIC_DIR`, which may be `$HOME/…` with a home that is not absolute.
pub(crate) fn music_dir() -> Option<PathBuf> {
    absolute(dirs::audio_dir().map(PathBuf::into_os_string))
}

/// The desktop's `XDG_DOCUMENTS_DIR`, as `music_dir`.
pub(crate) fn documents_dir() -> Option<PathBuf> {
    absolute(dirs::document_dir().map(PathBuf::into_os_string))
}

pub(crate) fn roaming_app_data_dir() -> Option<PathBuf> {
    None
}

pub(crate) fn program_data_dir() -> Option<PathBuf> {
    None
}

pub(crate) fn common_files_dir() -> Option<PathBuf> {
    None
}

pub(crate) fn user_common_files_dir() -> Option<PathBuf> {
    None
}

pub(crate) fn wine_prefix_dir() -> Option<PathBuf> {
    Some(data_dir()?.join("wine"))
}

fn meloet_in(variable: &str, in_home: &str) -> Option<PathBuf> {
    Some(base(std::env::var_os(variable), home_dir(), in_home)?.join(MELOET))
}

/// The base directory specification's rule: the variable when it is an absolute path, else
/// `in_home` in the home folder.
fn base(variable: Option<OsString>, home: Option<PathBuf>, in_home: &str) -> Option<PathBuf> {
    absolute(variable).or_else(|| absolute(Some(home?.join(in_home).into_os_string())))
}

fn absolute(path: Option<OsString>) -> Option<PathBuf> {
    path.map(PathBuf::from).filter(|p| p.is_absolute())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base_of(variable: Option<&str>, home: Option<&str>) -> Option<PathBuf> {
        base(
            variable.map(OsString::from),
            home.map(PathBuf::from),
            ".cache",
        )
    }

    #[test]
    fn a_base_folder_follows_the_specification() {
        let some = |p: &str| Some(PathBuf::from(p));
        assert_eq!(base_of(Some("/x"), Some("/h")), some("/x"));
        assert_eq!(base_of(Some("/x"), None), some("/x"));
        assert_eq!(base_of(None, Some("/h")), some("/h/.cache"));
        assert_eq!(base_of(Some(""), Some("/h")), some("/h/.cache"), "empty");
        assert_eq!(
            base_of(Some("rel"), Some("/h")),
            some("/h/.cache"),
            "relative"
        );
        assert_eq!(base_of(None, Some("rel")), None, "a relative home");
        assert_eq!(base_of(Some("rel"), Some("")), None);
        assert_eq!(base_of(None, None), None);
    }

    #[test]
    fn a_folder_that_is_not_an_absolute_path_is_none() {
        let of = |v: Option<&str>| absolute(v.map(OsString::from));
        let run = PathBuf::from("/run/user/1000");
        assert_eq!(of(Some("/run/user/1000")), Some(run));
        assert_eq!(of(Some("")), None, "empty");
        assert_eq!(of(Some("run/user/1000")), None, "relative");
        assert_eq!(of(None), None, "unset");
    }

    #[test]
    fn meloet_has_a_folder_of_its_own_in_each() {
        let home = home_dir();
        let var = |name: &str| absolute(std::env::var_os(name));
        let expect = |name: &str, in_home: &str| {
            (var(name).or_else(|| Some(home.clone()?.join(in_home)))).map(|d| d.join(MELOET))
        };
        assert_eq!(config_dir(), expect("XDG_CONFIG_HOME", ".config"));
        assert_eq!(data_dir(), expect("XDG_DATA_HOME", ".local/share"));
        assert_eq!(cache_dir(), expect("XDG_CACHE_HOME", ".cache"));
        assert_eq!(state_dir(), expect("XDG_STATE_HOME", ".local/state"));
        assert_eq!(runtime_dir(), var("XDG_RUNTIME_DIR"));
        assert_eq!(
            wine_prefix_dir(),
            expect("XDG_DATA_HOME", ".local/share").map(|d| d.join("wine"))
        );
    }

    /// The `dirs` crate reads the same variables by the same rule (it only lets a relative
    /// home through).
    #[test]
    fn the_folders_are_those_of_the_dirs_crate() {
        let absolute = |d: Option<PathBuf>| d.filter(|d| d.is_absolute());
        let meloet = |d: Option<PathBuf>| absolute(d).map(|d| d.join(MELOET));
        assert_eq!(config_dir(), meloet(dirs::config_dir()));
        assert_eq!(data_dir(), meloet(dirs::data_dir()));
        assert_eq!(cache_dir(), meloet(dirs::cache_dir()));
        assert_eq!(state_dir(), meloet(dirs::state_dir()));
        assert_eq!(runtime_dir(), dirs::runtime_dir());
        assert_eq!(home_dir(), absolute(dirs::home_dir()));
        assert_eq!(music_dir(), absolute(dirs::audio_dir()));
        assert_eq!(documents_dir(), absolute(dirs::document_dir()));
    }
}
