use std::ffi::OsString;
use std::os::unix::ffi::OsStringExt;
use std::path::Path;

pub(super) fn var(name: &str) -> Option<OsString> {
    var_in(name, |name| std::env::var_os(name))
}

/// `HOME` when it is an absolute path (an empty or a relative one is none), `LV2_PATH` as it is
/// (its parts that are not absolute are passed over where it is split), and `USER` (the name
/// of the user's folder in a Wine prefix) without what comes before a `/` or a `\`, as Wine
/// reads it.
fn var_in(name: &str, env: impl Fn(&str) -> Option<OsString>) -> Option<OsString> {
    match name {
        "HOME" => env(name).filter(|home| Path::new(home).is_absolute()),
        "LV2_PATH" => env(name),
        "USER" => {
            let user = env(name)?.into_vec();
            let start = user.iter().rposition(|b| *b == b'/' || *b == b'\\');
            Some(OsString::from_vec(
                user[start.map_or(0, |at| at + 1)..].to_vec(),
            ))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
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

    #[test]
    fn the_user_is_the_last_part_of_its_name() {
        let user = |v: Option<&[u8]>| {
            var_in("USER", |name| {
                (name == "USER").then(|| v.map(|v| OsString::from_vec(v.to_vec())))?
            })
        };
        let os = |v: &[u8]| Some(OsString::from_vec(v.to_vec()));
        assert_eq!(user(Some(b"me")), os(b"me"));
        assert_eq!(user(Some(b"dom/me")), os(b"me"));
        assert_eq!(user(Some(b"dom\\me")), os(b"me"));
        assert_eq!(user(Some(b"")), os(b""));
        assert_eq!(user(None), None);
    }
}
