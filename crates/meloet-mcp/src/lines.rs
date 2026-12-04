//! One message a line, read with a limit. Each stream has one reader for as long as it is
//! read, so nothing it has taken in ahead is lost.

use std::io::{self, BufRead};

use serde_json::Value;

/// The limit in MiB, as rmcp 3.11 (`DEFAULT_MAX_LINE_LENGTH`) takes a line on meloet's side.
pub const MAX_LINE_MIB: usize = 16;
/// A longer line is thrown away whole. rmcp counts the newline in its limit, so a line this
/// reader takes is one rmcp takes too.
pub const MAX_LINE: usize = (MAX_LINE_MIB << 20) - 1;
/// What is kept of a line that was too long: enough to find the message's `id`.
pub const HEAD: usize = 4 << 10;

#[derive(Debug, PartialEq, Eq)]
pub enum Line {
    Text(String),
    /// Longer than the limit: its first [`HEAD`] bytes.
    TooLong(Vec<u8>),
    /// Not UTF-8: skipped.
    Skipped,
    End,
}

pub fn read_line(reader: &mut impl BufRead, max: usize) -> io::Result<Line> {
    let mut buf = Vec::new();
    let mut too_long = false;
    loop {
        let available = match reader.fill_buf() {
            Ok(b) => b,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        };
        if available.is_empty() {
            return Ok(match (buf.is_empty(), too_long) {
                (true, false) => Line::End,
                (_, true) => Line::TooLong(buf),
                (false, false) => text(buf),
            });
        }
        let (part, used, ended) = match available.iter().position(|&b| b == b'\n') {
            Some(i) => (&available[..i], i + 1, true),
            None => (available, available.len(), false),
        };
        if !too_long && buf.len() + part.len() > max {
            too_long = true;
            buf = buf[..buf.len().min(HEAD)].to_vec();
        }
        if too_long {
            let room = HEAD.saturating_sub(buf.len());
            buf.extend_from_slice(&part[..part.len().min(room)]);
        } else {
            buf.extend_from_slice(part);
        }
        reader.consume(used);
        if ended {
            return Ok(if too_long {
                Line::TooLong(buf)
            } else {
                text(buf)
            });
        }
    }
}

fn text(mut buf: Vec<u8>) -> Line {
    if buf.last() == Some(&b'\r') {
        buf.pop();
    }
    String::from_utf8(buf).map_or(Line::Skipped, Line::Text)
}

/// The `id` of the JSON-RPC message whose line starts with `head`: a number or a string,
/// read only when the head holds it whole as a key of the outer object.
pub fn id_in(head: &[u8]) -> Option<Value> {
    let mut at = space(head, 0);
    if head.get(at) != Some(&b'{') {
        return None;
    }
    at += 1;
    loop {
        at = space(head, at);
        let key = (at, string_end(head, at)?);
        at = space(head, key.1);
        if head.get(at) != Some(&b':') {
            return None;
        }
        at = space(head, at + 1);
        let end = value_end(head, at)?;
        if &head[key.0..key.1] == b"\"id\"" {
            let id: Value = serde_json::from_slice(&head[at..end]).ok()?;
            return (id.is_number() || id.is_string()).then_some(id);
        }
        at = space(head, end);
        if head.get(at) != Some(&b',') {
            return None;
        }
        at += 1;
    }
}

fn space(text: &[u8], mut at: usize) -> usize {
    while text.get(at).is_some_and(u8::is_ascii_whitespace) {
        at += 1;
    }
    at
}

/// Where the string that starts at `at` ends (after its closing quote).
fn string_end(text: &[u8], at: usize) -> Option<usize> {
    if text.get(at) != Some(&b'"') {
        return None;
    }
    let mut i = at + 1;
    loop {
        match text.get(i)? {
            b'\\' => i += 2,
            b'"' => return Some(i + 1),
            _ => i += 1,
        }
    }
}

/// Where the value that starts at `at` ends; `None` when the text ends first.
fn value_end(text: &[u8], at: usize) -> Option<usize> {
    match text.get(at)? {
        b'"' => string_end(text, at),
        b'{' | b'[' => {
            let mut depth = 0usize;
            let mut i = at;
            loop {
                match text.get(i)? {
                    b'"' => {
                        i = string_end(text, i)?;
                        continue;
                    }
                    b'{' | b'[' => depth += 1,
                    b'}' | b']' => {
                        depth = depth.checked_sub(1)?;
                        if depth == 0 {
                            return Some(i + 1);
                        }
                    }
                    _ => {}
                }
                i += 1;
            }
        }
        _ => {
            let len = (text[at..].iter())
                .position(|b| matches!(b, b',' | b'}' | b']') || b.is_ascii_whitespace())?;
            Some(at + len)
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn lines_come_whole_and_in_order() {
        let mut r = io::BufReader::with_capacity(4, &b"{\"a\":1}\r\n{\"b\":2}\nlast"[..]);
        assert_eq!(
            read_line(&mut r, 100).unwrap(),
            Line::Text("{\"a\":1}".into())
        );
        assert_eq!(
            read_line(&mut r, 100).unwrap(),
            Line::Text("{\"b\":2}".into())
        );
        assert_eq!(read_line(&mut r, 100).unwrap(), Line::Text("last".into()));
        assert_eq!(read_line(&mut r, 100).unwrap(), Line::End);
    }

    #[test]
    fn a_long_line_is_skipped_and_the_next_one_read() {
        let mut input = vec![b'x'; 50];
        input.extend_from_slice(b"\nok\n");
        let mut r = io::BufReader::with_capacity(8, &input[..]);
        assert_eq!(
            read_line(&mut r, 20).unwrap(),
            Line::TooLong(vec![b'x'; 50])
        );
        assert_eq!(read_line(&mut r, 20).unwrap(), Line::Text("ok".into()));
        assert_eq!(read_line(&mut r, 20).unwrap(), Line::End);
    }

    #[test]
    fn a_long_line_keeps_its_head_only() {
        let mut input = b"{\"id\":".to_vec();
        input.extend(std::iter::repeat_n(b'7', 3 * HEAD));
        let line = input.clone();
        input.extend_from_slice(b"\nok");
        let mut r = io::BufReader::with_capacity(100, &input[..]);
        assert_eq!(
            read_line(&mut r, HEAD).unwrap(),
            Line::TooLong(line[..HEAD].to_vec())
        );
        assert_eq!(read_line(&mut r, HEAD).unwrap(), Line::Text("ok".into()));
        // The stream ends inside a long line.
        let mut r = io::BufReader::new(&line[..]);
        assert_eq!(
            read_line(&mut r, 10).unwrap(),
            Line::TooLong(line[..HEAD].to_vec())
        );
    }

    #[test]
    fn the_id_is_found_only_whole_and_at_the_top() {
        let id = |head: &str| id_in(head.as_bytes());
        assert_eq!(id(r#"{"jsonrpc":"2.0","id":7,"method":"#), Some(json!(7)));
        assert_eq!(id(r#" { "id" : "a\"b" , "#), Some(json!("a\"b")));
        assert_eq!(
            id(r#"{"jsonrpc":"2.0","method":"x","params":{"id":1},"id":-3}"#),
            Some(json!(-3))
        );
        assert_eq!(id(r#"{"params":{"id":1,"a":[1,{"id":2}]},"id":"#), None);
        assert_eq!(id(r#"{"params":{"id":1,"a":"AAAA"#), None);
        assert_eq!(id(r#"{"jsonrpc":"2.0","id":12"#), None);
        assert_eq!(id(r#"{"id":null,"#), None);
        assert_eq!(id(r#"{"id":{"a":1},"#), None);
        assert_eq!(id(r#"["id",1]"#), None);
        assert_eq!(id(""), None);
    }

    #[test]
    fn not_utf8_is_skipped() {
        let mut r = io::BufReader::new(&b"\xff\xfe\nok\n"[..]);
        assert_eq!(read_line(&mut r, 20).unwrap(), Line::Skipped);
        assert_eq!(read_line(&mut r, 20).unwrap(), Line::Text("ok".into()));
    }
}
