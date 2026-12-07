//! meloet's folders on this PC. On Linux they follow the XDG base directory specification:
//! `$XDG_CONFIG_HOME/meloet` (else `~/.config/meloet`), `$XDG_DATA_HOME/meloet` (else
//! `~/.local/share/meloet`), `$XDG_CACHE_HOME/meloet` (else `~/.cache/meloet`),
//! `$XDG_STATE_HOME/meloet` (else `~/.local/state/meloet`). A variable that is not an
//! absolute path is passed over, and a folder is never a relative path: it would move with
//! the current folder. On Windows they are in the known folders of the user: `meloet` in
//! roaming app data for the settings; `meloet` in local app data for the data, with the
//! folders `cache` and `state` in it; local app data is also the runtime folder. `None`: this
//! PC gives no such folder (no home folder, or an OS that is not supported yet).

use std::path::PathBuf;

/// meloet's settings.
pub fn config_dir() -> Option<PathBuf> {
    crate::imp::dirs::config_dir()
}

/// What meloet keeps for the person and does not make again: the sound pack, copies of
/// sound files.
pub fn data_dir() -> Option<PathBuf> {
    crate::imp::dirs::data_dir()
}

/// What can be made again: the plugin scan, the peaks of audio files.
pub fn cache_dir() -> Option<PathBuf> {
    crate::imp::dirs::cache_dir()
}

/// What outlives a run but is no setting: the recovery file.
pub fn state_dir() -> Option<PathBuf> {
    crate::imp::dirs::state_dir()
}

/// The PC's folder for the running programs of this user (`$XDG_RUNTIME_DIR` on Linux), not
/// a folder of meloet's own: meloet's sockets go in its `meloet` folder.
pub fn runtime_dir() -> Option<PathBuf> {
    crate::imp::dirs::runtime_dir()
}

/// The person's home folder.
pub fn home_dir() -> Option<PathBuf> {
    crate::imp::dirs::home_dir()
}

/// The person's music folder, as the desktop names it.
pub fn music_dir() -> Option<PathBuf> {
    crate::imp::dirs::music_dir()
}

/// The person's documents folder, as the desktop names it (on Windows where it is now, moved
/// by the person or by OneDrive included).
pub fn documents_dir() -> Option<PathBuf> {
    crate::imp::dirs::documents_dir()
}

/// Where programs keep what is this user's and follows them to their other PCs (roaming app
/// data, `%APPDATA%`, on Windows). `None` on Linux.
pub fn roaming_app_data_dir() -> Option<PathBuf> {
    crate::imp::dirs::roaming_app_data_dir()
}

/// Where programs keep data for every user of the PC (`%ProgramData%` on Windows). `None` on
/// Linux.
pub fn program_data_dir() -> Option<PathBuf> {
    crate::imp::dirs::program_data_dir()
}

/// Where the programs of every user put the parts they share (`Common Files` of the 64-bit
/// Program Files on Windows), whether the folder is there or not. `None` on Linux, which has
/// no such folder.
pub fn common_files_dir() -> Option<PathBuf> {
    crate::imp::dirs::common_files_dir()
}

/// The same for the programs of this user only (`<local app data>\Programs\Common` on
/// Windows), whether the folder is there or not. `None` on Linux.
pub fn user_common_files_dir() -> Option<PathBuf> {
    crate::imp::dirs::user_common_files_dir()
}

/// meloet's own Wine prefix, which the Windows plugins it runs under Wine are installed in
/// (`wine` in [`data_dir`]), whether it is there or not. `None` on Windows, which runs its
/// plugins without Wine.
pub fn wine_prefix_dir() -> Option<PathBuf> {
    crate::imp::dirs::wine_prefix_dir()
}
