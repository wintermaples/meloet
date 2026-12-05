//! A VST3 bundle's `moduleinfo.json` (`Contents/Resources/moduleinfo.json`; some older
//! bundles have it in `Contents`): what the module's factory says of its classes, read without
//! loading the module. The SDK writes it in the style of JSON5, with a comma after the last
//! item of a list; comments and such commas are taken out and the rest is read as JSON. A file
//! in any other style of JSON5 does not read, and the module is loaded as if there were none.

use std::path::Path;

use meloet_plugin::PluginKey;
use serde_json::Value;

use super::AUDIO_MODULE_CLASS;

const PLACES: [&str; 2] = [
    "Contents/Resources/moduleinfo.json",
    "Contents/moduleinfo.json",
];

/// What the file says of one Audio Module Class; what it does not say is `None`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Class {
    /// As [`PluginKey::id`] writes it.
    pub id: String,
    pub name: Option<String>,
    pub vendor: Option<String>,
    pub version: Option<String>,
    /// "Sub Categories", a list or one text with `|` between the words.
    pub sub_categories: Option<Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ModuleInfo {
    /// "Factory Info"'s, for a class that names none.
    pub vendor: Option<String>,
    /// The Audio Module Classes, in the file's order.
    pub classes: Vec<Class>,
}

/// The bundle's file, when it has one that reads and names an id for each of its Audio Module
/// Classes.
pub(super) fn read(bundle: &Path) -> Option<ModuleInfo> {
    let bytes = PLACES
        .iter()
        .find_map(|at| std::fs::read(bundle.join(at)).ok())?;
    parse(&bytes)
}

fn parse(bytes: &[u8]) -> Option<ModuleInfo> {
    let text = std::str::from_utf8(bytes).ok()?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let info: Value = serde_json::from_str(&plain_json(text)).ok()?;
    let text_of = |value: &Value, name: &str| Some(value.get(name)?.as_str()?.to_owned());
    let mut classes = Vec::new();
    for class in info.get("Classes")?.as_array()? {
        if class.get("Category")?.as_str()? != AUDIO_MODULE_CLASS {
            continue;
        }
        let key = PluginKey::vst3(class.get("CID")?.as_str()?).ok()?;
        classes.push(Class {
            id: key.id().to_owned(),
            name: text_of(class, "Name"),
            vendor: text_of(class, "Vendor"),
            version: text_of(class, "Version"),
            sub_categories: match class.get("Sub Categories") {
                Some(Value::String(words)) => Some(vec![words.clone()]),
                Some(Value::Array(words)) => words
                    .iter()
                    .map(|word| Some(word.as_str()?.to_owned()))
                    .collect(),
                _ => None,
            },
        });
    }
    let vendor = info.get("Factory Info").and_then(|f| text_of(f, "Vendor"));
    Some(ModuleInfo { vendor, classes })
}

/// The text as plain JSON: comments, and a comma after the last item of a list or an object,
/// are taken out; strings stay as they are.
fn plain_json(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    // The comma written last, while nothing but blanks and comments has come after it.
    let mut comma: Option<usize> = None;
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                comma = None;
                out.push(c);
                while let Some(c) = chars.next() {
                    out.push(c);
                    match c {
                        '\\' => out.extend(chars.next()),
                        '"' => break,
                        _ => {}
                    }
                }
            }
            '/' if chars.peek() == Some(&'/') => while chars.next_if(|&c| c != '\n').is_some() {},
            '/' if chars.peek() == Some(&'*') => {
                chars.next();
                let mut last = ' ';
                for c in chars.by_ref() {
                    if last == '*' && c == '/' {
                        break;
                    }
                    last = c;
                }
                out.push(' ');
            }
            ',' => {
                comma = Some(out.len());
                out.push(c);
            }
            '}' | ']' => {
                if let Some(at) = comma.take() {
                    out.remove(at);
                }
                out.push(c);
            }
            c if c.is_whitespace() => out.push(c),
            c => {
                comma = None;
                out.push(c);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// As the SDK's `moduleinfotool` writes one: a comma after every last item.
    const WRITTEN: &str = r#"{
  "Name": "Täst Plugins",
  "Version": "1.2.3",
  "Factory Info": {
    "Vendor": "meloet tests",
    "URL": "https://example.org/a//b",
    "E-Mail": "mailto:tests@example.org",
    "Flags": {
      "Unicode": true,
      "Classes Discardable": false,
      "Component Non Discardable": false,
    },
  },
  "Compatibility": [
  ],
  "Classes": [
    {
      "CID": "6D656C6F65742D746573742D76737433",
      "Category": "Audio Module Class",
      "Name": "Täst \"Halb\" ウィンドウ",
      "Vendor": "",
      "Version": "1.2.3",
      "SDKVersion": "VST 3.8.0",
      "Sub Categories": [
        "Fx",
        "Dynamics",
      ],
      "Class Flags": 1,
      "Cardinality": 2147483647,
      "Snapshots": [
      ],
    },
    {
      "CID": "00000000000000000000000000000002",
      "Category": "Component Controller Class",
      "Name": "Täst Controller",
    },
    {
      "CID": "00000000000000000000000000000003",
      "Category": "Audio Module Class",
      "Name": "Täst Synth",
      "Vendor": "Someone Else",
      "Sub Categories": "Instrument|Synth",
    },
  ],
}
"#;

    #[test]
    fn a_file_as_the_sdk_writes_it_reads() {
        let info = parse(WRITTEN.as_bytes()).unwrap();
        assert_eq!(info.vendor.as_deref(), Some("meloet tests"));
        assert_eq!(
            info.classes,
            [
                Class {
                    id: "6D656C6F65742D746573742D76737433".into(),
                    name: Some("Täst \"Halb\" ウィンドウ".into()),
                    vendor: Some(String::new()),
                    version: Some("1.2.3".into()),
                    sub_categories: Some(vec!["Fx".into(), "Dynamics".into()]),
                },
                Class {
                    id: "00000000000000000000000000000003".into(),
                    name: Some("Täst Synth".into()),
                    vendor: Some("Someone Else".into()),
                    version: None,
                    sub_categories: Some(vec!["Instrument|Synth".into()]),
                },
            ]
        );
    }

    #[test]
    fn comments_and_last_commas_are_taken_out_and_strings_stay() {
        let text =
            "// a file\n{ \"a\": [1, 2, /* two */ ], \"b\": \"x, ]\", /* c */ \"c\": \"//\",\n}";
        let json: Value = serde_json::from_str(&plain_json(text)).unwrap();
        assert_eq!(
            json,
            serde_json::json!({ "a": [1, 2], "b": "x, ]", "c": "//" })
        );
        let with_bom = format!("\u{feff}{WRITTEN}");
        assert!(parse(with_bom.as_bytes()).is_some());
    }

    #[test]
    fn what_does_not_read_is_none_and_what_is_not_said_is_none() {
        // Other styles of JSON5, and text that is not JSON.
        for text in [
            "{ Classes: [] }",
            "{ 'Classes': [] }",
            "{ \"Classes\": [",
            "",
            "\u{ff}",
        ] {
            assert_eq!(parse(text.as_bytes()), None, "{text}");
        }
        assert_eq!(parse(&[0xff, b'{', b'}']), None);
        assert_eq!(parse(b"{}"), None, "no classes");
        let no_id = r#"{ "Classes": [ { "Category": "Audio Module Class", "Name": "x" } ] }"#;
        assert_eq!(parse(no_id.as_bytes()), None);
        let bad_id = r#"{ "Classes": [ { "CID": "XYZ", "Category": "Audio Module Class" } ] }"#;
        assert_eq!(parse(bad_id.as_bytes()), None);
        let bare = r#"{ "Classes": [ { "CID": "00000000000000000000000000000004",
            "Category": "Audio Module Class", "Sub Categories": [ "Fx", 3 ] } ] }"#;
        assert_eq!(
            parse(bare.as_bytes()).unwrap(),
            ModuleInfo {
                vendor: None,
                classes: vec![Class {
                    id: "00000000000000000000000000000004".into(),
                    name: None,
                    vendor: None,
                    version: None,
                    sub_categories: None,
                }],
            }
        );
    }

    #[test]
    fn the_file_is_found_in_either_place() {
        let dir = meloet_testkit::temp_dir("moduleinfo");
        let bundle = dir.join("Täst.vst3");
        assert_eq!(read(&bundle), None);
        std::fs::create_dir_all(bundle.join("Contents/Resources")).unwrap();
        std::fs::write(bundle.join("Contents/moduleinfo.json"), WRITTEN).unwrap();
        assert_eq!(read(&bundle).unwrap().classes.len(), 2);
        let one = WRITTEN.replace("Täst Synth", "Neu");
        std::fs::write(bundle.join("Contents/Resources/moduleinfo.json"), one).unwrap();
        let read = read(&bundle).unwrap();
        assert_eq!(
            read.classes[1].name.as_deref(),
            Some("Neu"),
            "Resources first"
        );
    }
}
