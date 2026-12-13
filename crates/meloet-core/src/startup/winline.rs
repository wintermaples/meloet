//! A Windows command line as the program it starts reads it: the rules of Microsoft's C startup
//! code ("Parsing C command-line arguments", Microsoft Learn), which `CommandLineToArgvW`
//! follows too. Wine is given the arguments one by one and writes the command line of the
//! Windows process from them again.

use std::iter::repeat_n;

/// The arguments of `line`, the program first. The program's name ends at the first space or
/// tab outside double quotes, and its quotes are left out; no backslash means anything in it.
/// In the other arguments a pair of double quotes inside quotes is one double quote, and
/// backslashes count only right before a double quote: two of them are one backslash, and an
/// odd one left makes the quote a literal one.
pub(crate) fn windows_args(line: &str) -> Vec<String> {
    let mut chars = line.trim_start_matches([' ', '\t']).chars().peekable();
    if chars.peek().is_none() {
        return Vec::new();
    }
    let mut program = String::new();
    let mut quoted = false;
    while let Some(&c) = chars.peek() {
        match c {
            '"' => quoted = !quoted,
            ' ' | '\t' if !quoted => break,
            c => program.push(c),
        }
        chars.next();
    }
    let mut args = vec![program];
    loop {
        while matches!(chars.peek(), Some(' ' | '\t')) {
            chars.next();
        }
        if chars.peek().is_none() {
            return args;
        }
        let mut arg = String::new();
        let mut quoted = false;
        while let Some(&c) = chars.peek() {
            match c {
                ' ' | '\t' if !quoted => break,
                '\\' => {
                    let mut slashes = 0;
                    while chars.peek() == Some(&'\\') {
                        slashes += 1;
                        chars.next();
                    }
                    if chars.peek() == Some(&'"') {
                        arg.extend(repeat_n('\\', slashes / 2));
                        if slashes % 2 == 1 {
                            arg.push('"');
                            chars.next();
                        }
                    } else {
                        arg.extend(repeat_n('\\', slashes));
                    }
                    continue;
                }
                '"' => {
                    chars.next();
                    if quoted && chars.peek() == Some(&'"') {
                        arg.push('"');
                        chars.next();
                    } else {
                        quoted = !quoted;
                    }
                    continue;
                }
                c => arg.push(c),
            }
            chars.next();
        }
        args.push(arg);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_in_quotes_and_its_arguments() {
        assert_eq!(
            windows_args(r#""C:\Program Files\UJAM\UJAM\UJAM.exe" --disable-gpu"#),
            [r"C:\Program Files\UJAM\UJAM\UJAM.exe", "--disable-gpu"]
        );
        assert_eq!(
            windows_args(r#"  C:\"Program Files"\x\y.exe   a	b  "#),
            [r"C:\Program Files\x\y.exe", "a", "b"]
        );
        // The name ends at a space outside quotes, as Windows reads it.
        assert_eq!(
            windows_args(r"C:\Program Files\x.exe"),
            [r"C:\Program", r"Files\x.exe"]
        );
        // No backslash means anything in the program's name.
        assert_eq!(windows_args(r#""C:\dir\\" x"#), [r"C:\dir\\", "x"]);
        assert_eq!(windows_args("notepad"), ["notepad"]);
        assert!(windows_args(" \t ").is_empty());
        assert_eq!(windows_args(r#"x.exe "" a"#), ["x.exe", "", "a"]);
    }

    /// The table of "Parsing C command-line arguments" (Microsoft Learn).
    #[test]
    fn the_examples_of_microsofts_rules() {
        for (line, expected) in [
            (r#""a b c" d e"#, vec!["a b c", "d", "e"]),
            (r#""ab\"c" "\\" d"#, vec![r#"ab"c"#, r"\", "d"]),
            (r#"a\\\b d"e f"g h"#, vec![r"a\\\b", "de fg", "h"]),
            (r#"a\\\"b c d"#, vec![r#"a\"b"#, "c", "d"]),
            (r#"a\\\\"b c" d e"#, vec![r"a\\b c", "d", "e"]),
            (r#"a"b"" c d"#, vec![r#"ab" c d"#]),
        ] {
            let args = windows_args(&format!("prog {line}"));
            assert_eq!(args[0], "prog");
            assert_eq!(args[1..], expected, "{line}");
        }
    }
}
