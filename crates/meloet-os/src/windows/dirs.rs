use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;

use windows_sys::Win32::System::Com::CoTaskMemFree;
use windows_sys::Win32::UI::Shell::{
    FOLDERID_Documents, FOLDERID_LocalAppData, FOLDERID_Music, FOLDERID_Profile,
    FOLDERID_ProgramData, FOLDERID_ProgramFilesCommon, FOLDERID_RoamingAppData,
    FOLDERID_UserProgramFilesCommon, KF_FLAG_DEFAULT, KF_FLAG_DONT_VERIFY, KNOWN_FOLDER_FLAG,
    SHGetKnownFolderPath,
};
use windows_sys::core::{GUID, PWSTR};

const MELOET: &str = "meloet";

/// Settings follow the person to another PC of theirs: roaming app data.
pub(crate) fn config_dir() -> Option<PathBuf> {
    Some(known(&FOLDERID_RoamingAppData)?.join(MELOET))
}

/// `<local app data>\meloet`, which also holds the cache, the state and the sockets; the
/// names the data goes under (`sounds`, `sf2`) are none of theirs.
pub(crate) fn data_dir() -> Option<PathBuf> {
    Some(known(&FOLDERID_LocalAppData)?.join(MELOET))
}

pub(crate) fn cache_dir() -> Option<PathBuf> {
    Some(data_dir()?.join("cache"))
}

pub(crate) fn state_dir() -> Option<PathBuf> {
    Some(data_dir()?.join("state"))
}

/// Windows has no folder of its own for the running programs of a user; local app data stands
/// for it, so meloet's sockets are in `<local app data>\meloet`.
pub(crate) fn runtime_dir() -> Option<PathBuf> {
    known(&FOLDERID_LocalAppData)
}

pub(crate) fn home_dir() -> Option<PathBuf> {
    known(&FOLDERID_Profile)
}

pub(crate) fn music_dir() -> Option<PathBuf> {
    known(&FOLDERID_Music)
}

pub(crate) fn documents_dir() -> Option<PathBuf> {
    known(&FOLDERID_Documents)
}

pub(crate) fn roaming_app_data_dir() -> Option<PathBuf> {
    known(&FOLDERID_RoamingAppData)
}

pub(crate) fn program_data_dir() -> Option<PathBuf> {
    known(&FOLDERID_ProgramData)
}

/// For a 64-bit program this is the 64-bit `Common Files`.
pub(crate) fn common_files_dir() -> Option<PathBuf> {
    named(&FOLDERID_ProgramFilesCommon, KF_FLAG_DONT_VERIFY)
}

pub(crate) fn user_common_files_dir() -> Option<PathBuf> {
    named(&FOLDERID_UserProgramFilesCommon, KF_FLAG_DONT_VERIFY)
}

pub(crate) fn wine_prefix_dir() -> Option<PathBuf> {
    None
}

/// The folder as Windows has it now for this user (moved by the person or by OneDrive
/// included). `None` when it is not there.
fn known(id: &GUID) -> Option<PathBuf> {
    named(id, KF_FLAG_DEFAULT)
}

/// The folder Windows names for `id`; with `KF_FLAG_DONT_VERIFY` also one that is not there.
fn named(id: &GUID, flags: KNOWN_FOLDER_FLAG) -> Option<PathBuf> {
    let mut path: PWSTR = std::ptr::null_mut();
    // SAFETY: `id` is a live GUID and `path` a writable pointer; a null token is this user.
    let result = unsafe { SHGetKnownFolderPath(id, flags as u32, std::ptr::null_mut(), &mut path) };
    let found = (result >= 0 && !path.is_null()).then(|| {
        // SAFETY: on success `path` is a NUL-terminated wide string Windows gave, alive until
        // it is freed below.
        unsafe {
            let len = (0..).take_while(|&i| *path.add(i) != 0).count();
            OsString::from_wide(std::slice::from_raw_parts(path, len))
        }
    });
    // SAFETY: what SHGetKnownFolderPath gave (null included) is freed once, whether it
    // succeeded or not, and not read after.
    unsafe { CoTaskMemFree(path as *const std::ffi::c_void) };
    found.map(PathBuf::from).filter(|p| p.is_absolute())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_folder_is_an_absolute_path_of_its_own() {
        let mut all = vec![
            ("config", config_dir()),
            ("data", data_dir()),
            ("cache", cache_dir()),
            ("state", state_dir()),
            ("runtime", runtime_dir()),
            ("home", home_dir()),
        ];
        // A PC may have no music folder (the person took it away): `None` then.
        if let Some(music) = music_dir() {
            assert!(music.is_dir(), "{}", music.display());
            all.push(("music", Some(music)));
        }
        let all: Vec<(&str, PathBuf)> = (all.into_iter())
            .map(|(name, dir)| (name, dir.unwrap_or_else(|| panic!("no {name} folder"))))
            .collect();
        for (name, dir) in &all {
            assert!(dir.is_absolute(), "{name}: {}", dir.display());
        }
        for (i, (a, one)) in all.iter().enumerate() {
            for (b, other) in &all[i + 1..] {
                assert_ne!(one, other, "{a} and {b}");
            }
        }
        // meloet's own folders are made by those who use them, in folders that are there.
        for (name, dir) in &all[..2] {
            assert!(dir.parent().unwrap().is_dir(), "{name}");
        }
        for (name, dir) in &all[4..] {
            assert!(dir.is_dir(), "{name}");
        }
    }

    /// The sockets go in `<runtime>\meloet`, the data folder, beside the cache and the state.
    #[test]
    fn the_sockets_are_in_the_data_folder_beside_the_cache_and_the_state() {
        let sockets = runtime_dir().unwrap().join(MELOET);
        assert_eq!(data_dir(), Some(sockets.clone()));
        for dir in [cache_dir(), state_dir()] {
            assert_eq!(dir.unwrap().parent(), Some(sockets.as_path()));
        }
        assert!(!config_dir().unwrap().starts_with(&sockets));
    }

    /// The shared parts' folders are given even when they are not there (a PC with no
    /// program of this user's own has no `Programs\Common`).
    #[test]
    fn the_folders_of_shared_parts_are_where_the_session_names_them() {
        let real = |p: PathBuf| std::fs::canonicalize(&p).unwrap_or(p);
        let common = common_files_dir().unwrap();
        if let Some(named) = std::env::var_os("CommonProgramFiles") {
            assert_eq!(real(common), real(PathBuf::from(named)));
        }
        let user = user_common_files_dir().unwrap();
        assert!(user.is_absolute());
        assert_eq!(
            user.parent().map(|p| real(p.to_path_buf())),
            Some(real(runtime_dir().unwrap().join("Programs")))
        );
    }

    /// The same folders as the environment of the person's session names (which may give
    /// them in short 8.3 names).
    #[test]
    fn the_folders_are_those_the_session_names() {
        let real = |p: PathBuf| std::fs::canonicalize(&p).unwrap_or(p);
        let var = |name: &str| std::env::var_os(name).map(|v| real(PathBuf::from(v)));
        let parent = |d: Option<PathBuf>| real(d.unwrap().parent().unwrap().to_path_buf());
        if let Some(app_data) = var("APPDATA") {
            assert_eq!(parent(config_dir()), app_data);
            assert_eq!(roaming_app_data_dir().map(real), Some(app_data));
        }
        if let Some(program_data) = var("ProgramData") {
            assert_eq!(program_data_dir().map(real), Some(program_data));
        }
        // The person may have moved it (OneDrive does), or taken it away.
        if let Some(documents) = documents_dir() {
            assert!(documents.is_dir(), "{}", documents.display());
        }
        if let Some(local) = var("LOCALAPPDATA") {
            assert_eq!(runtime_dir().map(real), Some(local));
        }
        if let Some(profile) = var("USERPROFILE") {
            assert_eq!(home_dir().map(real), Some(profile));
        }
    }
}
