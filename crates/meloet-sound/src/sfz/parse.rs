//! SFZ text into headers and opcodes, in the order of the file: comments taken out, `#define`
//! names put in, `#include` files read in their place.

/// What the text says, in its order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Item {
    /// `<region>` is `Header("region")`.
    Header(String),
    Opcode {
        name: String,
        value: String,
    },
}

/// Reads an included file by the name the text gives it; `None` when it cannot be read.
pub(super) trait Includes {
    fn read(&mut self, name: &str) -> Option<String>;

    /// Whether the files included so far are more than an SFZ file may include.
    fn too_much(&self) -> bool {
        false
    }
}

/// How deep `#include` may go: a file that includes itself stops here.
const MAX_DEPTH: usize = 8;
/// The longest `#define` value: real ones are a word, a number or a short path.
const MAX_DEFINE_BYTES: usize = 64 << 10;
/// The text `#define` names may put in, in all: four times the longest file, far more than
/// `MAX_REGIONS` regions take.
const MAX_PUT_IN_BYTES: usize = 4 * super::MAX_TEXT_BYTES as usize;

pub(super) struct Parser<'a> {
    includes: &'a mut dyn Includes,
    /// `$NAME` and its text, longest names first.
    defines: Vec<(String, String)>,
    pub items: Vec<Item>,
    /// Included files that could not be read, by the name the text gives.
    pub unread: Vec<String>,
    /// The bytes of the lines `#define` names were put in.
    grown: usize,
    /// More text than an SFZ file may make: the reading stopped.
    pub too_big: bool,
}

impl<'a> Parser<'a> {
    pub fn new(includes: &'a mut dyn Includes) -> Parser<'a> {
        Parser {
            includes,
            defines: Vec::new(),
            items: Vec::new(),
            unread: Vec::new(),
            grown: 0,
            too_big: false,
        }
    }

    pub fn text(&mut self, text: &str) {
        self.text_at(text, 0);
    }

    fn text_at(&mut self, text: &str, depth: usize) {
        for line in without_block_comments(text).lines() {
            if self.too_big {
                return;
            }
            let line = match line.find("//") {
                Some(at) => &line[..at],
                None => line,
            };
            let trimmed = line.trim_start();
            if let Some(rest) = trimmed.strip_prefix("#define") {
                self.define(rest);
                continue;
            }
            if let Some(rest) = trimmed.strip_prefix("#include") {
                let name = rest.trim().trim_matches('"').trim();
                if name.is_empty() {
                    continue;
                }
                let name = self.put_in(name);
                match (depth < MAX_DEPTH)
                    .then(|| self.includes.read(&name))
                    .flatten()
                {
                    Some(included) => self.text_at(&included, depth + 1),
                    None if self.includes.too_much() => self.too_big = true,
                    None => self.unread.push(name),
                }
                continue;
            }
            let line = self.put_in(line);
            self.line(&line);
        }
    }

    /// `#define $NAME value`: the value is one word, as ARIA and sfizz read it; the rest of
    /// the line is read as any other.
    fn define(&mut self, rest: &str) {
        let rest = rest.trim();
        let (name, after) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
        let after = after.trim_start();
        let (value, more) = after.split_once(char::is_whitespace).unwrap_or((after, ""));
        if !name.starts_with('$') || name.len() < 2 {
            return;
        }
        let value = self.put_in(value);
        if value.len() > MAX_DEFINE_BYTES {
            self.too_big = true;
        }
        if self.too_big {
            return;
        }
        self.defines.retain(|(n, _)| n != name);
        self.defines.push((name.to_owned(), value));
        self.defines.sort_by_key(|d| std::cmp::Reverse(d.0.len()));
        let more = self.put_in(more);
        self.line(&more);
    }

    /// The text with every `$NAME` that was defined put in; nothing, and the file too big, once
    /// the text put in would pass `MAX_PUT_IN_BYTES`.
    fn put_in(&mut self, text: &str) -> String {
        if !text.contains('$') {
            return text.to_owned();
        }
        let left = MAX_PUT_IN_BYTES.saturating_sub(self.grown);
        let mut out = String::with_capacity(text.len());
        let mut rest = text;
        while let Some(at) = rest.find('$') {
            out.push_str(&rest[..at]);
            rest = &rest[at..];
            match self
                .defines
                .iter()
                .find(|(n, _)| rest.starts_with(n.as_str()))
            {
                Some((name, value)) => {
                    if out.len() + value.len() > left {
                        self.too_big = true;
                        return String::new();
                    }
                    out.push_str(value);
                    rest = &rest[name.len()..];
                }
                None => {
                    out.push('$');
                    rest = &rest[1..];
                }
            }
        }
        out.push_str(rest);
        self.grown += out.len();
        out
    }

    /// One line: headers and opcodes. A value goes on to the next opcode, header or the end
    /// of the line, so a sample's name may have spaces in it.
    fn line(&mut self, line: &str) {
        let bytes = line.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i].is_ascii_whitespace() {
                i += 1;
                continue;
            }
            if bytes[i] == b'<' {
                match line[i..].find('>') {
                    Some(end) => {
                        let name = line[i + 1..i + end].trim().to_ascii_lowercase();
                        self.items.push(Item::Header(name));
                        i += end + 1;
                    }
                    None => return,
                }
                continue;
            }
            let name_end = i + name_length(&bytes[i..]);
            if name_end == i || bytes.get(name_end) != Some(&b'=') {
                // Not an opcode: go on after the next space.
                while i < bytes.len() && !bytes[i].is_ascii_whitespace() {
                    i += 1;
                }
                continue;
            }
            let start = name_end + 1;
            let end = value_end(bytes, start);
            self.items.push(Item::Opcode {
                name: line[i..name_end].to_owned(),
                value: line[start..end].trim().to_owned(),
            });
            i = end;
        }
    }
}

fn name_length(bytes: &[u8]) -> usize {
    bytes
        .iter()
        .take_while(|b| b.is_ascii_alphanumeric() || **b == b'_')
        .count()
}

/// Where the value that starts at `start` ends: at a `<`, or at the space before the next
/// `name=`, or at the end of the line.
fn value_end(bytes: &[u8], start: usize) -> usize {
    let mut p = start;
    while p < bytes.len() {
        if bytes[p] == b'<' {
            return p;
        }
        if bytes[p].is_ascii_whitespace() {
            let mut q = p;
            while q < bytes.len() && bytes[q].is_ascii_whitespace() {
                q += 1;
            }
            let n = name_length(&bytes[q..]);
            if q == bytes.len() || (n > 0 && bytes.get(q + n) == Some(&b'=')) {
                return p;
            }
            p = q;
            continue;
        }
        p += 1;
    }
    bytes.len()
}

/// The text with every `/* ... */` taken out; the line ends inside one are kept, so line
/// comments still end where they did.
fn without_block_comments(text: &str) -> std::borrow::Cow<'_, str> {
    if !text.contains("/*") {
        return std::borrow::Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find("/*") {
        // A `/*` after `//` on its line is part of the line comment.
        let line_start = rest[..at].rfind('\n').map_or(0, |n| n + 1);
        if rest[line_start..at].contains("//") {
            let line_end = rest[at..].find('\n').map_or(rest.len(), |n| at + n);
            out.push_str(&rest[..line_end]);
            rest = &rest[line_end..];
            continue;
        }
        out.push_str(&rest[..at]);
        match rest[at + 2..].find("*/") {
            Some(end) => {
                let inside = &rest[at + 2..at + 2 + end];
                out.extend(inside.chars().filter(|c| *c == '\n'));
                out.push(' ');
                rest = &rest[at + 2 + end + 2..];
            }
            None => {
                rest = "";
            }
        }
    }
    out.push_str(rest);
    std::borrow::Cow::Owned(out)
}

/// A key as SFZ writes it: a number, or a note name with its octave (`c4` is 60, `c#4` and
/// `db4` are 61). An octave far out stops at the ends of `i32`, out of every key's range.
pub(super) fn key(value: &str) -> Option<i32> {
    let value = value.trim();
    if let Ok(n) = value.parse::<i32>() {
        return Some(n);
    }
    let mut chars = value.chars();
    let base = match chars.next()?.to_ascii_lowercase() {
        'c' => 0,
        'd' => 2,
        'e' => 4,
        'f' => 5,
        'g' => 7,
        'a' => 9,
        'b' => 11,
        _ => return None,
    };
    let rest = chars.as_str();
    let (shift, octave) = if let Some(o) = rest.strip_prefix('#') {
        (1, o)
    } else if let Some(o) = rest.strip_prefix('b').filter(|o| !o.is_empty()) {
        (-1, o)
    } else {
        (0, rest)
    };
    let octave: i32 = octave.parse().ok()?;
    Some(
        octave
            .saturating_add(1)
            .saturating_mul(12)
            .saturating_add(base + shift),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    struct None_;
    impl Includes for None_ {
        fn read(&mut self, _name: &str) -> Option<String> {
            None
        }
    }

    struct Files(Vec<(&'static str, &'static str)>);
    impl Includes for Files {
        fn read(&mut self, name: &str) -> Option<String> {
            self.0
                .iter()
                .find(|(n, _)| *n == name)
                .map(|(_, t)| t.to_string())
        }
    }

    fn items(text: &str) -> Vec<Item> {
        let mut none = None_;
        let mut p = Parser::new(&mut none);
        p.text(text);
        p.items
    }

    fn op(name: &str, value: &str) -> Item {
        Item::Opcode {
            name: name.into(),
            value: value.into(),
        }
    }

    fn header(name: &str) -> Item {
        Item::Header(name.into())
    }

    #[test]
    fn headers_and_opcodes_on_one_line_and_on_many() {
        assert_eq!(
            items("<group> lovel=1 hivel=64\n<region>sample=a.wav key=60 <region> sample=b.wav"),
            vec![
                header("group"),
                op("lovel", "1"),
                op("hivel", "64"),
                header("region"),
                op("sample", "a.wav"),
                op("key", "60"),
                header("region"),
                op("sample", "b.wav"),
            ]
        );
    }

    #[test]
    fn a_sample_name_may_have_spaces_and_backslashes() {
        assert_eq!(
            items("<region> sample=Piano Samples\\C 4 soft.wav   lokey=59 hikey=61  "),
            vec![
                header("region"),
                op("sample", "Piano Samples\\C 4 soft.wav"),
                op("lokey", "59"),
                op("hikey", "61"),
            ]
        );
    }

    #[test]
    fn comments_are_left_out() {
        let text = "// a line\n<region> /* inside\n a block */ sample=a.wav // after\n\
                    key=60 /* x */ pan=-30\n// <region> sample=no.wav /*\n<region> sample=c.wav";
        assert_eq!(
            items(text),
            vec![
                header("region"),
                op("sample", "a.wav"),
                op("key", "60"),
                op("pan", "-30"),
                header("region"),
                op("sample", "c.wav"),
            ]
        );
    }

    #[test]
    fn defines_are_put_in_longest_first() {
        let text = "#define $KEY 60\n#define $KEYHI 72\n#define $DIR samples/$KEY\n\
                    <region> sample=$DIR/a.wav lokey=$KEY hikey=$KEYHI $UNKNOWN=1";
        assert_eq!(
            items(text),
            vec![
                header("region"),
                op("sample", "samples/60/a.wav"),
                op("lokey", "60"),
                op("hikey", "72 $UNKNOWN=1"),
            ]
        );
    }

    #[test]
    fn includes_are_read_in_their_place_and_not_for_ever() {
        let mut files = Files(vec![
            (
                "parts/keys.sfzh",
                "<region> sample=k.wav\n#include \"parts/keys.sfzh\"",
            ),
            ("$X.sfzh", "<region> sample=never.wav"),
        ]);
        let mut p = Parser::new(&mut files);
        p.text("#define $X parts/keys\n<group> volume=-3\n#include \"$X.sfzh\"\n#include \"gone.sfzh\"");
        let regions = p.items.iter().filter(|i| **i == header("region")).count();
        assert_eq!(regions, MAX_DEPTH);
        assert_eq!(p.items[0], header("group"));
        assert_eq!(
            p.unread,
            vec!["parts/keys.sfzh".to_string(), "gone.sfzh".to_string()]
        );
    }

    #[test]
    fn note_names() {
        assert_eq!(key("c4"), Some(60));
        assert_eq!(key("C4"), Some(60));
        assert_eq!(key("c#4"), Some(61));
        assert_eq!(key("db4"), Some(61));
        assert_eq!(key("b3"), Some(59));
        assert_eq!(key("a-1"), Some(9));
        assert_eq!(key("c-1"), Some(0));
        assert_eq!(key("g9"), Some(127));
        assert_eq!(key("36"), Some(36));
        assert_eq!(key("h4"), None);
        assert_eq!(key("b"), None);
    }
}
