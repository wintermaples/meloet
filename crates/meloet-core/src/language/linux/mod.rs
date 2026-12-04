use std::ffi::OsString;

use meloet_protocol::Language;

pub(super) fn of_pc() -> Language {
    of_env(|name| std::env::var_os(name))
}

/// A variable that is not text counts as not set.
fn of_env(env: impl Fn(&str) -> Option<OsString>) -> Language {
    let var = |name| env(name).and_then(|v| v.into_string().ok());
    super::of_locale(
        var("LC_ALL").as_deref(),
        var("LC_MESSAGES").as_deref(),
        var("LANG").as_deref(),
    )
}

#[cfg(test)]
mod tests {
    use std::os::unix::ffi::OsStringExt;

    use super::*;

    fn of(lc_all: Option<&[u8]>, lc_messages: Option<&[u8]>, lang: Option<&[u8]>) -> Language {
        of_env(|name| {
            let value = match name {
                "LC_ALL" => lc_all,
                "LC_MESSAGES" => lc_messages,
                "LANG" => lang,
                _ => Some(b"ja_JP.UTF-8".as_slice()),
            };
            value.map(|v| OsString::from_vec(v.to_vec()))
        })
    }

    #[test]
    fn the_locale_variables_are_read_in_their_order() {
        let (ja, en) = (
            Some(b"ja_JP.UTF-8".as_slice()),
            Some(b"en_US.UTF-8".as_slice()),
        );
        assert_eq!(of(None, None, ja), Language::Ja);
        assert_eq!(of(en, None, ja), Language::En);
        assert_eq!(of(None, ja, en), Language::Ja);
        assert_eq!(of(Some(b""), None, ja), Language::Ja, "empty");
        assert_eq!(of(Some(b"ja_JP.\xff"), None, en), Language::En, "not text");
        assert_eq!(of(None, None, None), Language::En, "unset");
    }
}
