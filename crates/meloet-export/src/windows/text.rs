use windows_sys::Win32::Globalization::{
    CP_UTF8, GetACP, MB_ERR_INVALID_CHARS, MultiByteToWideChar, WC_NO_BEST_FIT_CHARS,
    WideCharToMultiByte,
};
use windows_sys::core::BOOL;

/// A text of a wav's RIFF INFO list: in the PC's ANSI code page, which File Explorer reads
/// these texts in, when that holds the text exactly; else UTF-8.
pub(crate) fn info_text(text: &str) -> Vec<u8> {
    // SAFETY: no arguments.
    info_text_in(unsafe { GetACP() }, text)
}

/// [`info_text`] on a PC whose ANSI code page is `code_page`.
fn info_text_in(code_page: u32, text: &str) -> Vec<u8> {
    if code_page == CP_UTF8 {
        return text.as_bytes().to_vec();
    }
    exactly_in(code_page, text).unwrap_or_else(|| text.as_bytes().to_vec())
}

/// `text` in `code_page` when it comes back from there as the same text: no character
/// replaced by the code page's default one or by a look-alike (best fit).
fn exactly_in(code_page: u32, text: &str) -> Option<Vec<u8>> {
    if text.is_empty() {
        return Some(Vec::new());
    }
    let wide: Vec<u16> = text.encode_utf16().collect();
    let units = i32::try_from(wide.len()).ok()?;
    let mut defaulted: BOOL = 0;
    // SAFETY: a size query: `wide` holds `units` units, no buffer is given, `defaulted` is
    // writable.
    let size = unsafe {
        WideCharToMultiByte(
            code_page,
            WC_NO_BEST_FIT_CHARS,
            wide.as_ptr(),
            units,
            std::ptr::null_mut(),
            0,
            std::ptr::null(),
            &mut defaulted,
        )
    };
    if size <= 0 || defaulted != 0 {
        return None;
    }
    let mut bytes = vec![0u8; usize::try_from(size).ok()?];
    // SAFETY: `bytes` holds `size` writable bytes; the rest as above.
    let written = unsafe {
        WideCharToMultiByte(
            code_page,
            WC_NO_BEST_FIT_CHARS,
            wide.as_ptr(),
            units,
            bytes.as_mut_ptr(),
            size,
            std::ptr::null(),
            &mut defaulted,
        )
    };
    if written != size || defaulted != 0 {
        return None;
    }
    (from_code_page(code_page, &bytes)? == wide).then_some(bytes)
}

/// `bytes` of `code_page` as UTF-16; `None` when they are not all characters of it.
fn from_code_page(code_page: u32, bytes: &[u8]) -> Option<Vec<u16>> {
    let len = i32::try_from(bytes.len()).ok()?;
    // SAFETY: a size query: `bytes` holds `len` bytes, no buffer is given.
    let units = unsafe {
        MultiByteToWideChar(
            code_page,
            MB_ERR_INVALID_CHARS,
            bytes.as_ptr(),
            len,
            std::ptr::null_mut(),
            0,
        )
    };
    if units <= 0 {
        return None;
    }
    let mut wide = vec![0u16; usize::try_from(units).ok()?];
    // SAFETY: `wide` holds `units` writable units.
    let read = unsafe {
        MultiByteToWideChar(
            code_page,
            MB_ERR_INVALID_CHARS,
            bytes.as_ptr(),
            len,
            wide.as_mut_ptr(),
            units,
        )
    };
    (read == units).then_some(wide)
}

#[cfg(test)]
mod tests {
    use super::*;

    const JAPANESE: u32 = 932;
    const WESTERN: u32 = 1252;

    fn back(code_page: u32, bytes: &[u8]) -> String {
        String::from_utf16(&from_code_page(code_page, bytes).unwrap()).unwrap()
    }

    #[test]
    fn ascii_is_the_same_bytes_in_every_code_page() {
        let text = "First song 1 (mix)";
        for code_page in [JAPANESE, WESTERN, CP_UTF8] {
            assert_eq!(
                info_text_in(code_page, text),
                text.as_bytes(),
                "{code_page}"
            );
        }
        assert_eq!(info_text(text), text.as_bytes());
        assert_eq!(info_text_in(JAPANESE, ""), b"");
        assert_eq!(info_text(""), b"");
    }

    #[test]
    fn japanese_is_written_in_932_and_comes_back() {
        let title = "はじめての曲";
        let bytes = info_text_in(JAPANESE, title);
        assert_eq!(
            bytes,
            [
                0x82, 0xCD, 0x82, 0xB6, 0x82, 0xDF, 0x82, 0xC4, 0x82, 0xCC, 0x8B, 0xC8
            ]
        );
        assert_eq!(back(JAPANESE, &bytes), title);
        let mixed = "曲 2 ～ ﾋﾟｱﾉ";
        assert_eq!(back(JAPANESE, &info_text_in(JAPANESE, mixed)), mixed);
    }

    #[test]
    fn a_character_932_does_not_hold_leaves_the_text_in_utf8() {
        for text in ["はじめての曲🎹", "Café ♪ 曲", "한국어 노래", "〜"] {
            assert_eq!(info_text_in(JAPANESE, text), text.as_bytes(), "{text}");
        }
    }

    #[test]
    fn in_1252_a_western_title_is_one_byte_a_letter_and_japanese_stays_utf8() {
        assert_eq!(info_text_in(WESTERN, "Café"), b"Caf\xE9");
        assert_eq!(info_text_in(WESTERN, "Señor €5"), b"Se\xF1or \x805");
        assert_eq!(back(WESTERN, b"Caf\xE9"), "Café");
        for text in ["はじめての曲", "∞", "Ā", "Café 🎹"] {
            assert_eq!(info_text_in(WESTERN, text), text.as_bytes(), "{text}");
        }
    }

    #[test]
    fn utf8_as_the_pcs_code_page_is_utf8() {
        for text in ["はじめての曲", "Café", "🎹"] {
            assert_eq!(info_text_in(CP_UTF8, text), text.as_bytes());
        }
    }

    #[test]
    fn this_pc_writes_by_its_own_code_page() {
        // SAFETY: no arguments.
        let code_page = unsafe { GetACP() };
        for text in ["はじめての曲", "Café", "曲🎹", "わたし"] {
            assert_eq!(
                info_text(text),
                info_text_in(code_page, text),
                "{code_page}"
            );
        }
    }
}
