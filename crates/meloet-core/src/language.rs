//! 「ことば / Language」 before the person chose one: the PC's language.

use meloet_protocol::Language;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
use linux as os;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows as os;

/// The language of the PC as the locale variables say it, in the order that decides the
/// language of messages: `LC_ALL`, then `LC_MESSAGES`, then `LANG` (an empty one is passed
/// over). Japanese when it starts with `ja`, English otherwise (also when none is set).
pub fn of_locale(lc_all: Option<&str>, lc_messages: Option<&str>, lang: Option<&str>) -> Language {
    let first = [lc_all, lc_messages, lang]
        .into_iter()
        .flatten()
        .find(|v| !v.is_empty());
    match first {
        Some(v) if v.starts_with("ja") => Language::Ja,
        _ => Language::En,
    }
}

/// The language of this PC: [`of_locale`] of this process's locale variables; on Windows of
/// the person's first display language, else their locale.
pub fn of_pc() -> Language {
    os::of_pc()
}

/// The language the names of new songs and tracks are made in.
pub fn names(language: Language) -> meloet_model::Language {
    match language {
        Language::Ja => meloet_model::Language::Ja,
        Language::En => meloet_model::Language::En,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_variable_set_decides() {
        let ja = Some("ja_JP.UTF-8");
        let en = Some("en_US.UTF-8");
        assert_eq!(of_locale(ja, None, None), Language::Ja);
        assert_eq!(of_locale(None, ja, en), Language::Ja);
        assert_eq!(of_locale(None, None, ja), Language::Ja);
        assert_eq!(of_locale(en, ja, ja), Language::En);
        assert_eq!(of_locale(None, en, ja), Language::En);
        assert_eq!(of_locale(Some(""), Some(""), ja), Language::Ja);
        assert_eq!(of_locale(Some("ja"), None, None), Language::Ja);
        assert_eq!(of_locale(Some("C"), None, ja), Language::En);
        assert_eq!(of_locale(Some("fr_FR.UTF-8"), None, None), Language::En);
        assert_eq!(of_locale(None, None, None), Language::En);
    }
}
