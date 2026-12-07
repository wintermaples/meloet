//! A Linux path as Wine's Windows side names it.
//!
//! The path is read as text with `/` between its parts, whatever the OS this runs on, so the
//! same answers come on Windows too (where such a path is not absolute to [`Path`]).

use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WinPathError {
    /// Not an absolute path (it does not start with `/`).
    Relative,
    /// Not UTF-8.
    NotText,
    /// A part of it holds a `\`, which a Windows path cannot hold in a name.
    Backslash,
}

impl std::fmt::Display for WinPathError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            WinPathError::Relative => "not an absolute path",
            WinPathError::NotText => "not UTF-8",
            WinPathError::Backslash => "a name holds a backslash",
        })
    }
}

impl std::error::Error for WinPathError {}

/// The Windows path under Wine of `path`: inside `drive_c` (the prefix's `drive_c` folder)
/// on `C:`, anywhere else on `Z:` (Wine's drive of the whole Linux tree). Empty parts and `.`
/// parts are left out, so trailing and doubled slashes do not matter; `..` is kept as it is.
/// `drive_c` must be absolute and UTF-8 as `path` must.
pub fn to_windows(path: &Path, drive_c: Option<&Path>) -> Result<String, WinPathError> {
    let parts = parts(path)?;
    if let Some(drive_c) = drive_c {
        let base = parts_of(drive_c)?;
        if parts.len() >= base.len() && parts[..base.len()] == base[..] {
            return Ok(join("C:", &parts[base.len()..]));
        }
    }
    Ok(join("Z:", &parts))
}

fn parts(path: &Path) -> Result<Vec<&str>, WinPathError> {
    let parts = parts_of(path)?;
    if parts.iter().any(|part| part.contains('\\')) {
        return Err(WinPathError::Backslash);
    }
    Ok(parts)
}

fn parts_of(path: &Path) -> Result<Vec<&str>, WinPathError> {
    let text = path.to_str().ok_or(WinPathError::NotText)?;
    if !text.starts_with('/') {
        return Err(WinPathError::Relative);
    }
    Ok(text
        .split('/')
        .filter(|part| !part.is_empty() && *part != ".")
        .collect())
}

fn join(drive: &str, parts: &[&str]) -> String {
    let mut out =
        String::with_capacity(drive.len() + 1 + parts.iter().map(|p| p.len() + 1).sum::<usize>());
    out.push_str(drive);
    out.push('\\');
    out.push_str(&parts.join("\\"));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const DRIVE_C: &str = "/home/someone/.local/share/meloet/wine/drive_c";

    fn win(path: &str) -> Result<String, WinPathError> {
        to_windows(Path::new(path), Some(Path::new(DRIVE_C)))
    }

    #[test]
    fn inside_drive_c_is_on_c() {
        assert_eq!(
            win(&format!(
                "{DRIVE_C}/Program Files/Common Files/VST3/Surge XT.vst3"
            ))
            .unwrap(),
            r"C:\Program Files\Common Files\VST3\Surge XT.vst3"
        );
        assert_eq!(win(DRIVE_C).unwrap(), r"C:\");
        assert_eq!(win(&format!("{DRIVE_C}/")).unwrap(), r"C:\");
    }

    #[test]
    fn anywhere_else_is_on_z() {
        assert_eq!(win("/proc/1234/fd/17").unwrap(), r"Z:\proc\1234\fd\17");
        assert_eq!(win("/").unwrap(), r"Z:\");
        assert_eq!(
            to_windows(Path::new("/usr/lib/meloet/meloet-plughost.exe"), None).unwrap(),
            r"Z:\usr\lib\meloet\meloet-plughost.exe"
        );
    }

    #[test]
    fn a_folder_that_only_starts_with_the_same_letters_is_not_drive_c() {
        assert_eq!(
            win(&format!("{DRIVE_C}c/x")).unwrap(),
            r"Z:\home\someone\.local\share\meloet\wine\drive_cc\x"
        );
        assert_eq!(
            to_windows(Path::new("/x/drive_cc"), Some(Path::new("/x/drive_c"))).unwrap(),
            r"Z:\x\drive_cc"
        );
    }

    #[test]
    fn trailing_doubled_and_dot_slashes_do_not_matter() {
        assert_eq!(
            win("/run/user/1000/meloet/wine-x/").unwrap(),
            r"Z:\run\user\1000\meloet\wine-x"
        );
        assert_eq!(win("//run//user/./1000").unwrap(), r"Z:\run\user\1000");
        assert_eq!(
            to_windows(Path::new("/x/drive_c/a"), Some(Path::new("/x//drive_c/"))).unwrap(),
            r"C:\a"
        );
    }

    #[test]
    fn japanese_spaces_and_quotes_stay_as_they_are() {
        assert_eq!(
            win("/home/someone/音楽/My Plugins/O'Brien's Synth.vst3").unwrap(),
            r"Z:\home\someone\音楽\My Plugins\O'Brien's Synth.vst3"
        );
        assert_eq!(
            win(&format!(
                "{DRIVE_C}/users/someone/AppData/Local/Programs/Common/VST3/ピアノ 1.vst3"
            ))
            .unwrap(),
            r"C:\users\someone\AppData\Local\Programs\Common\VST3\ピアノ 1.vst3"
        );
    }

    #[test]
    fn a_long_path_is_kept_whole() {
        let parts: Vec<String> = (0..40).map(|i| format!("folder number {i:02}")).collect();
        let path = format!("/{}", parts.join("/"));
        let got = win(&path).unwrap();
        assert!(got.len() > 260);
        assert_eq!(got, format!(r"Z:\{}", parts.join("\\")));
    }

    #[test]
    fn a_relative_path_is_an_error() {
        assert_eq!(win("relative/path"), Err(WinPathError::Relative));
        assert_eq!(win(""), Err(WinPathError::Relative));
        assert_eq!(
            to_windows(Path::new("/x"), Some(Path::new("drive_c"))),
            Err(WinPathError::Relative)
        );
    }

    #[test]
    fn a_backslash_in_a_name_is_an_error() {
        assert_eq!(win(r"/tmp/a\b"), Err(WinPathError::Backslash));
    }

    #[cfg(unix)]
    #[test]
    fn a_path_that_is_not_utf8_is_an_error() {
        use std::ffi::OsStr;
        use std::os::unix::ffi::OsStrExt;
        let path = Path::new(OsStr::from_bytes(b"/tmp/\xff\xfe"));
        assert_eq!(to_windows(path, None), Err(WinPathError::NotText));
        assert_eq!(
            to_windows(Path::new("/tmp"), Some(path)),
            Err(WinPathError::NotText)
        );
    }

    #[cfg(windows)]
    #[test]
    fn a_path_that_is_not_text_on_windows_is_an_error() {
        use std::ffi::OsString;
        use std::os::windows::ffi::OsStringExt;
        let mut wide: Vec<u16> = "/tmp/".encode_utf16().collect();
        wide.push(0xd800);
        let path = OsString::from_wide(&wide);
        assert_eq!(
            to_windows(Path::new(&path), None),
            Err(WinPathError::NotText)
        );
    }
}
