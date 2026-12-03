use std::ffi::OsString;
use std::path::Path;

pub(super) fn var(name: &str) -> Option<OsString> {
    var_in(name, |name| std::env::var_os(name))
}

/// `HOME` when it is an absolute path (an empty or a relative one is none), and `LV2_PATH` as
/// it is (its parts that are not absolute are passed over where it is split).
fn var_in(name: &str, env: impl Fn(&str) -> Option<OsString>) -> Option<OsString> {
    match name {
        "HOME" => env(name).filter(|home| Path::new(home).is_absolute()),
        "LV2_PATH" => env(name),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::ffi::OsStringExt;

    use super::*;

    fn read(name: &str, home: Option<&[u8]>, lv2: Option<&[u8]>) -> Option<OsString> {
        var_in(name, |name| {
            let value = match name {
                "HOME" => home,
                "LV2_PATH" => lv2,
                _ => Some(b"/elsewhere".as_slice()),
            };
            value.map(|v| OsString::from_vec(v.to_vec()))
        })
    }

    #[test]
    fn a_home_that_is_not_an_absolute_path_is_none() {
        let os = |v: &[u8]| Some(OsString::from_vec(v.to_vec()));
        assert_eq!(read("HOME", Some(b"/home/me"), None), os(b"/home/me"));
        assert_eq!(
            read("HOME", Some(b"/home/\xff"), None),
            os(b"/home/\xff"),
            "not text"
        );
        assert_eq!(read("HOME", Some(b""), None), None, "empty");
        assert_eq!(read("HOME", Some(b"me"), None), None, "relative");
        assert_eq!(read("HOME", None, None), None, "unset");
    }

    #[test]
    fn the_plugin_path_is_as_it_is_and_other_names_are_none() {
        let os = |v: &[u8]| Some(OsString::from_vec(v.to_vec()));
        assert_eq!(read("LV2_PATH", None, Some(b"/a:b")), os(b"/a:b"));
        assert_eq!(read("LV2_PATH", None, Some(b"")), os(b""));
        assert_eq!(read("LV2_PATH", None, None), None);
        assert_eq!(read("XDG_DATA_HOME", None, None), None);
    }
}
