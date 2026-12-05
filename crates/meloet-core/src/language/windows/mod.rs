use meloet_protocol::Language;
use windows_sys::Win32::Globalization::{
    GetUserDefaultLocaleName, GetUserPreferredUILanguages, MUI_LANGUAGE_NAME,
};
use windows_sys::Win32::System::SystemServices::LOCALE_NAME_MAX_LENGTH;

pub(super) fn of_pc() -> Language {
    of_names(
        first_display_language().as_deref(),
        user_locale().as_deref(),
    )
}

/// The first of the display languages the person chose (`ja-JP`), else the user's locale
/// (`ja-JP`), read as Linux reads its variables: Japanese when it starts with `ja`.
fn of_names(display: Option<&str>, locale: Option<&str>) -> Language {
    super::of_locale(display, None, locale)
}

/// The first of the user's display languages, in the order of the PC's settings.
fn first_display_language() -> Option<String> {
    let (mut count, mut len) = (0u32, 0u32);
    // SAFETY: a size query: no buffer, and both numbers are writable.
    let sized = unsafe {
        GetUserPreferredUILanguages(
            MUI_LANGUAGE_NAME,
            &mut count,
            std::ptr::null_mut(),
            &mut len,
        )
    };
    if sized == 0 || len == 0 {
        return None;
    }
    let mut list = vec![0u16; len as usize];
    // SAFETY: `list` holds `len` writable units.
    let read = unsafe {
        GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut count, list.as_mut_ptr(), &mut len)
    };
    if read == 0 {
        return None;
    }
    first_of(&list)
}

/// The first name of a list of names that each end with a NUL.
fn first_of(list: &[u16]) -> Option<String> {
    let first = list.split(|&unit| unit == 0).next()?;
    String::from_utf16(first)
        .ok()
        .filter(|name| !name.is_empty())
}

fn user_locale() -> Option<String> {
    let mut name = [0u16; LOCALE_NAME_MAX_LENGTH as usize];
    // SAFETY: `name` holds as many writable units as said.
    let len = unsafe { GetUserDefaultLocaleName(name.as_mut_ptr(), name.len() as i32) };
    // The length counts the NUL; 0 is a failure.
    let len = usize::try_from(len).ok()?.checked_sub(1)?;
    String::from_utf16(name.get(..len)?)
        .ok()
        .filter(|name| !name.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    #[test]
    fn the_first_display_language_decides_then_the_locale() {
        assert_eq!(of_names(Some("ja-JP"), Some("en-US")), Language::Ja);
        assert_eq!(of_names(Some("en-US"), Some("ja-JP")), Language::En);
        assert_eq!(of_names(Some("ja"), None), Language::Ja);
        assert_eq!(of_names(None, Some("ja-JP")), Language::Ja);
        assert_eq!(of_names(Some(""), Some("ja-JP")), Language::Ja, "empty");
        assert_eq!(of_names(Some("fr-FR"), Some("ja-JP")), Language::En);
        assert_eq!(of_names(None, None), Language::En, "none read");
    }

    #[test]
    fn the_first_name_of_the_list() {
        assert_eq!(first_of(&wide("ja-JP\0en-US\0\0")), Some("ja-JP".into()));
        assert_eq!(first_of(&wide("en-US\0\0")), Some("en-US".into()));
        assert_eq!(first_of(&wide("\0\0")), None);
        assert_eq!(first_of(&[]), None);
        assert_eq!(first_of(&[0xd800, 0]), None, "not text");
    }

    /// What this PC says: one of the two, whatever its settings.
    #[test]
    fn this_pc_has_a_language() {
        let read = (first_display_language(), user_locale());
        eprintln!("display language and locale: {read:?}; {:?}", of_pc());
        assert!(read.0.is_some() || read.1.is_some(), "{read:?}");
    }
}
