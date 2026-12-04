use std::path::Path;

/// Writes `text` to `path`, a table of Rust's answers that the screen's tests read, unless the
/// file already holds the same text or one whose numbers differ only in their last digits.
/// The C library behind `sin`, `cos` and `powf` rounds those digits differently on each OS, so
/// the committed table stays as the OS that wrote it left it.
pub fn write_table(path: &Path, text: &str) {
    if let Ok(old) = std::fs::read_to_string(path)
        && nearly_same(&old, text)
    {
        return;
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    std::fs::write(path, text).unwrap();
}

#[derive(PartialEq, Debug)]
enum Piece<'a> {
    Text(&'a str),
    Number(&'a str),
}

fn nearly_same(a: &str, b: &str) -> bool {
    let (a, b) = (pieces(a), pieces(b));
    a.len() == b.len()
        && a.iter().zip(&b).all(|pair| match pair {
            (Piece::Text(x), Piece::Text(y)) => x == y,
            (Piece::Number(x), Piece::Number(y)) => x == y || numbers_close(x, y),
            _ => false,
        })
}

fn numbers_close(a: &str, b: &str) -> bool {
    let (Ok(a), Ok(b)) = (a.parse::<f64>(), b.parse::<f64>()) else {
        return false;
    };
    (a - b).abs() <= 1e-13 + 1e-12 * a.abs().max(b.abs())
}

/// Splits `text` into JSON numbers and the text between them.
fn pieces(text: &str) -> Vec<Piece<'_>> {
    let bytes = text.as_bytes();
    let digit = |i: usize| bytes.get(i).is_some_and(u8::is_ascii_digit);
    let digits_from = |mut i: usize| {
        while digit(i) {
            i += 1;
        }
        i
    };
    let mut out = Vec::new();
    let mut text_start = 0;
    let mut i = 0;
    while i < bytes.len() {
        let start = i;
        let first = if bytes[i] == b'-' { i + 1 } else { i };
        if !digit(first) {
            i += 1;
            continue;
        }
        let mut end = digits_from(first);
        if bytes.get(end) == Some(&b'.') && digit(end + 1) {
            end = digits_from(end + 1);
        }
        if matches!(bytes.get(end), Some(b'e' | b'E')) {
            let sign = usize::from(matches!(bytes.get(end + 1), Some(b'+' | b'-')));
            if digit(end + 1 + sign) {
                end = digits_from(end + 1 + sign);
            }
        }
        if text_start < start {
            out.push(Piece::Text(&text[text_start..start]));
        }
        out.push(Piece::Number(&text[start..end]));
        text_start = end;
        i = end;
    }
    if text_start < bytes.len() {
        out.push(Piece::Text(&text[text_start..]));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::temp_dir;

    const TABLE: &str = "{\"note\":\"bar 2\",\"xs\":[0.1,-2.5e-7,0.30000000000000004,1E+3]}\n";

    fn written_over(old: Option<&str>, new: &str) -> String {
        let path = temp_dir("table").join("sub/table.json");
        if let Some(old) = old {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, old).unwrap();
        }
        write_table(&path, new);
        std::fs::read_to_string(&path).unwrap()
    }

    #[test]
    fn splits_numbers_from_the_text_between_them() {
        assert_eq!(
            pieces("[-1.5e-3,x2, -]"),
            vec![
                Piece::Text("["),
                Piece::Number("-1.5e-3"),
                Piece::Text(",x"),
                Piece::Number("2"),
                Piece::Text(", -]"),
            ]
        );
    }

    #[test]
    fn the_same_text_is_left_alone() {
        assert_eq!(written_over(Some(TABLE), TABLE), TABLE);
    }

    #[test]
    fn numbers_that_differ_in_their_last_digits_are_left_alone() {
        let new = TABLE
            .replace("0.30000000000000004", "0.3")
            .replace("-2.5e-7", "-2.5000000000000004e-7");
        assert_eq!(written_over(Some(TABLE), &new), TABLE);
    }

    #[test]
    fn a_number_that_moved_is_written() {
        let new = TABLE.replace("0.1", "0.2");
        assert_eq!(written_over(Some(TABLE), &new), new);
    }

    #[test]
    fn other_text_is_written() {
        let new = TABLE.replace("bar 2", "bar 2 ");
        assert_eq!(written_over(Some(TABLE), &new), new);
    }

    #[test]
    fn another_count_of_numbers_is_written() {
        let new = TABLE.replace("1E+3]", "1E+3,4]");
        assert_eq!(written_over(Some(TABLE), &new), new);
    }

    #[test]
    fn a_missing_file_is_written_with_its_folder() {
        assert_eq!(written_over(None, TABLE), TABLE);
    }
}
