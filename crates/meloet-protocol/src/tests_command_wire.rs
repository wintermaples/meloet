//! The wire of `Command` holds still: the members of its TypeScript union (each intent's name,
//! fields and their types) and the JSON of intents, read and written back.

use std::collections::BTreeMap;

use ts_rs::{Config, TS, TypeVisitor};

use super::*;

/// Every member of the union as `ui/src/bridge/generated/Command.ts` declares it, sorted.
const MEMBERS: &str = include_str!("../tests/fixtures/command-wire.txt");
const MEMBERS_PATH: &str = "crates/meloet-protocol/tests/fixtures/command-wire.txt";

fn cfg() -> Config {
    Config::new().with_large_int("number")
}

/// The declarations of the types a type names, by their TypeScript names.
struct Named<'a> {
    cfg: &'a Config,
    decls: BTreeMap<String, String>,
}

impl TypeVisitor for Named<'_> {
    fn visit<T: TS + 'static + ?Sized>(&mut self) {
        if T::output_path().is_some() {
            self.decls.insert(T::ident(self.cfg), T::decl(self.cfg));
        }
    }
}

/// `a | b | …` cut at the bars that are not inside brackets or quotes.
fn union_parts(union: &str) -> Vec<&str> {
    let (mut parts, mut depth, mut quoted, mut from) = (Vec::new(), 0i32, false, 0);
    for (at, ch) in union.char_indices() {
        match ch {
            '"' => quoted = !quoted,
            _ if quoted => {}
            '{' | '[' | '(' | '<' => depth += 1,
            '}' | ']' | ')' | '>' => depth -= 1,
            '|' if depth == 0 => {
                parts.push(union[from..at].trim());
                from = at + 1;
            }
            _ => {}
        }
    }
    parts.push(union[from..].trim());
    parts
}

/// The members of the union `decl` declares (`type X = …;`); a member that is the name of
/// another type (a feature's own enum) gives that type's members.
fn members_of(decl: &str, named: &BTreeMap<String, String>, out: &mut Vec<String>) {
    let union = (decl.split_once(" = "))
        .and_then(|(_, union)| union.strip_suffix(';'))
        .unwrap_or_else(|| panic!("not a type declaration: {decl}"));
    for part in union_parts(union) {
        if part.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            let inner = (named.get(part)).unwrap_or_else(|| panic!("`{part}` is not declared"));
            members_of(inner, named, out);
        } else {
            out.push(part.to_owned());
        }
    }
}

/// The intent's name: the `"type"` of a member.
fn intent_name(member: &str) -> &str {
    (member.strip_prefix("{ \"type\": \""))
        .and_then(|rest| rest.split('"').next())
        .unwrap_or_else(|| panic!("a member with no \"type\" first: {member}"))
}

/// The wire is the screen's: a change here is a change of the contract (`PROTOCOL_VERSION`), of
/// `macros.json` and of the Python tools that write intents. And no two members may have one
/// name: the screen could not say which it sends, and an untagged enum would take the first.
#[test]
fn command_wire_is_unchanged() {
    let cfg = cfg();
    let mut named = Named {
        cfg: &cfg,
        decls: BTreeMap::new(),
    };
    Command::visit_dependencies(&mut named);
    let mut now = Vec::new();
    members_of(&Command::decl(&cfg), &named.decls, &mut now);

    let mut seen: BTreeMap<&str, usize> = BTreeMap::new();
    for member in &now {
        *seen.entry(intent_name(member)).or_default() += 1;
    }
    let twice: Vec<&str> = (seen.iter())
        .filter(|&(_, &n)| n > 1)
        .map(|(&name, _)| name)
        .collect();
    assert!(twice.is_empty(), "intents named twice: {twice:?}");

    now.sort();
    let mut kept: Vec<&str> = MEMBERS.lines().filter(|l| !l.is_empty()).collect();
    kept.sort();
    let gone: Vec<&&str> = kept
        .iter()
        .filter(|m| !now.iter().any(|n| n == **m))
        .collect();
    let new: Vec<&String> = now.iter().filter(|n| !kept.contains(&n.as_str())).collect();
    assert!(
        gone.is_empty() && new.is_empty() && now.len() == kept.len(),
        "the wire of Command changed.\nno longer there:\n{}\nnew:\n{}\nWhen this is meant, \
         raise PROTOCOL_VERSION and put the new list in {MEMBERS_PATH}, one member a line.",
        gone.iter()
            .map(|m| format!("  {m}"))
            .collect::<Vec<_>>()
            .join("\n"),
        new.iter()
            .map(|m| format!("  {m}"))
            .collect::<Vec<_>>()
            .join("\n"),
    );
}

/// Intents as the screen sends them, and the JSON Rust writes back when it is not the same
/// text. At least two of each feature; the 60 Hz ones among them.
const INTENTS: &[(&str, Option<&str>)] = &[
    // notes
    (
        r#"{"type":"moveNotes","take":7,"notes":[0,2],"ticks":480,"keys":-1,"copy":false}"#,
        None,
    ),
    (
        r#"{"type":"selectNotes","take":7,"notes":[1,3],"mode":"toggle"}"#,
        None,
    ),
    (
        r#"{"type":"audition","keys":[60,64,67],"velocity":100}"#,
        None,
    ),
    (
        r#"{"type":"addNote","take":null,"start":0,"length":960,"key":60,"velocity":100}"#,
        None,
    ),
    // workspace
    (
        r#"{"type":"setViewport","width":1280.0,"height":800.5}"#,
        None,
    ),
    (r#"{"type":"toggleBand","band":"pianoRoll"}"#, None),
    (r#"{"type":"back"}"#, None),
    (r#"{"type":"foldRightPanels"}"#, None),
    // timeline
    (r#"{"type":"setTempo","bpm":96.5}"#, None),
    (
        r#"{"type":"moveTempoPoint","tick":7680,"toTick":15360,"bpm":120.0}"#,
        None,
    ),
    (r#"{"type":"addMarker","name":"サビ","tick":null}"#, None),
    // audio
    (r#"{"type":"clearComp","clip":4}"#, None),
    (
        r#"{"type":"addLevelPoint","clip":4,"tick":1920,"db":-3.0}"#,
        None,
    ),
    // shelf
    (
        r#"{"type":"openShelf","mode":{"kind":"replace","track":2}}"#,
        None,
    ),
    (r#"{"type":"shelfSelect","instrument":"grandPiano"}"#, None),
    (r#"{"type":"shelfConfirm"}"#, None),
    // mixer
    (
        r#"{"type":"setGain","strip":{"kind":"track","id":3},"db":-6.0,"commit":true}"#,
        None,
    ),
    (
        r#"{"type":"setPan","strip":{"kind":"master"},"pan":-20,"commit":false}"#,
        None,
    ),
    (
        r#"{"type":"setSend","track":3,"bus":"b","db":null,"commit":true}"#,
        None,
    ),
    (r#"{"type":"cancelMixPreview"}"#, None),
    // tracks
    (r#"{"type":"renameTrack","track":2,"name":"ベース"}"#, None),
    (r#"{"type":"deleteTrack","track":2}"#, None),
    (r#"{"type":"addVocalTrack"}"#, None),
    // arrange
    (
        r#"{"type":"moveClips","clips":[1,5],"ticks":-1920,"tracks":1,"copy":true}"#,
        None,
    ),
    (
        r#"{"type":"selectClips","clips":[],"mode":"replace"}"#,
        None,
    ),
    (r#"{"type":"splitClips"}"#, None),
    // effects
    (
        r#"{"type":"setParam","insert":{"strip":{"kind":"return","bus":"a"},"slot":1},"effect":"compressor","param":0,"value":-30.0,"commit":false}"#,
        None,
    ),
    (
        r#"{"type":"toggleBypass","insert":{"strip":{"kind":"folder","id":9},"slot":3}}"#,
        None,
    ),
    // song
    (r#"{"type":"undo"}"#, None),
    (r#"{"type":"saveSong"}"#, None),
    (r#"{"type":"historyJump","index":12,"step":40}"#, None),
    // plugins
    (r#"{"type":"rescanPlugins"}"#, None),
    (
        r#"{"type":"openPluginWindow","slot":{"kind":"instrument","track":1}}"#,
        None,
    ),
    (
        r#"{"type":"placePluginDrop","drop":2,"track":null,"tick":7680}"#,
        None,
    ),
    (
        r#"{"type":"setStartupCommand","id":1,"line":"license-helper","wine":false,"waitS":5}"#,
        None,
    ),
    // transport
    (r#"{"type":"playStop"}"#, None),
    (r#"{"type":"locate","tick":30720}"#, None),
    (r#"{"type":"setLoop","fromBar":4,"toBar":8}"#, None),
    // automation
    (
        r#"{"type":"addAutoPoint","lane":2,"tick":3840,"value":null}"#,
        None,
    ),
    (
        r#"{"type":"deleteAutoPoints","lane":2,"points":[0,4]}"#,
        None,
    ),
    // keys
    (
        r#"{"type":"typedKey","note":60,"down":true,"tUs":123456789012}"#,
        None,
    ),
    (
        r#"{"type":"learnKnob","target":{"kind":"send","track":3,"bus":"a"}}"#,
        None,
    ),
    // ai
    (
        r#"{"type":"hearProposal","proposal":3,"parts":[0,1]}"#,
        None,
    ),
    (r#"{"type":"pointForAi","note":"ここを明るく"}"#, None),
    // export
    (r#"{"type":"openExport"}"#, None),
    (r#"{"type":"cancelExport"}"#, None),
    // The tag after the fields.
    (
        r#"{"strip":{"kind":"track","id":3},"db":-6.0,"commit":true,"type":"setGain"}"#,
        Some(r#"{"type":"setGain","strip":{"kind":"track","id":3},"db":-6.0,"commit":true}"#),
    ),
    // Fields this meloet does not know are not read.
    (
        r#"{"type":"playStop","later":1}"#,
        Some(r#"{"type":"playStop"}"#),
    ),
    (
        r#"{"type":"locate","tick":0,"later":{"a":[1]}}"#,
        Some(r#"{"type":"locate","tick":0}"#),
    ),
    // A field left out that has a default, and one that is an `Option`.
    (
        r#"{"type":"rejectValue","field":"velocity","kept":"あ"}"#,
        Some(r#"{"type":"rejectValue","field":"velocity","kept":"あ","range":null}"#),
    ),
    (
        r#"{"type":"setGain","strip":{"kind":"master"},"commit":true}"#,
        Some(r#"{"type":"setGain","strip":{"kind":"master"},"db":null,"commit":true}"#),
    ),
    // A whole number where the field is a decimal.
    (
        r#"{"type":"setTempo","bpm":120}"#,
        Some(r#"{"type":"setTempo","bpm":120.0}"#),
    ),
];

/// What does not read today, and must not read after.
const NOT_INTENTS: &[&str] = &[
    // `copy` has no default.
    r#"{"type":"moveNotes","take":7,"notes":[0,2],"ticks":480,"keys":-1}"#,
    r#"{"type":"setGian","strip":{"kind":"master"},"db":null,"commit":true}"#,
    r#"{"type":"setGain","strip":{"kind":"master"},"db":null}"#,
    r#"{"type":"setGain","strip":{"kind":"master"},"db":"-6","commit":true}"#,
    r#"{"strip":{"kind":"master"},"db":null,"commit":true}"#,
    r#""playStop""#,
];

/// As Tauri reads `send`'s argument (from a `serde_json::Value`), as `MELOET_PIPE` reads a line
/// (from text), and as `macros.rs` reads a step (from a `Value` it edited).
#[test]
fn command_json_round_trips() {
    for &(sent, written) in INTENTS {
        let from_text: Command =
            serde_json::from_str(sent).unwrap_or_else(|e| panic!("{sent} does not read: {e}"));
        let value: serde_json::Value = serde_json::from_str(sent).unwrap();
        let from_value: Command = serde_json::from_value(value)
            .unwrap_or_else(|e| panic!("{sent} does not read as a value: {e}"));
        assert_eq!(from_text, from_value, "{sent}");
        let back = serde_json::to_string(&from_text).unwrap();
        assert_eq!(
            back,
            written.unwrap_or(sent),
            "{sent} is written back otherwise"
        );
        let again: Command =
            serde_json::from_value(serde_json::to_value(&from_text).unwrap()).unwrap();
        assert_eq!(again, from_text, "{sent}");
    }
    for &sent in NOT_INTENTS {
        assert!(
            serde_json::from_str::<Command>(sent).is_err(),
            "{sent} reads"
        );
        let value: serde_json::Value = serde_json::from_str(sent).unwrap();
        assert!(
            serde_json::from_value::<Command>(value).is_err(),
            "{sent} reads as a value"
        );
    }
}

/// `Command` is read by the feature whose enum has the intent's `type`, found in the names serde
/// reads in each feature's enum: those must be every name of the wire, each in one feature only.
#[test]
fn every_intent_name_is_in_one_feature() {
    let features = command::feature_names();
    for (feature, names) in &features {
        assert!(!names.is_empty(), "{feature} reads no name");
    }
    let mut all: Vec<&str> = features
        .iter()
        .flat_map(|(_, names)| names.iter().copied())
        .collect();
    let count = all.len();
    all.sort_unstable();
    all.dedup();
    assert_eq!(all.len(), count, "a name is in two features");
    let mut wire: Vec<&str> = (MEMBERS.lines())
        .filter(|l| !l.is_empty())
        .map(intent_name)
        .collect();
    wire.sort_unstable();
    assert_eq!(all, wire);
}

fn read_text(text: &str) -> Result<Command, String> {
    serde_json::from_str(text).map_err(|e| e.to_string())
}

fn read_value(text: &str) -> Result<Command, String> {
    let value: serde_json::Value = serde_json::from_str(text).unwrap();
    serde_json::from_value(value).map_err(|e| e.to_string())
}

/// An intent is found by its `type` wherever the key stands, and one that does not read says
/// what is wrong: from text (`MELOET_PIPE`) and from a `serde_json::Value` (the screen's `send`,
/// macros). Text adds where in the line.
#[test]
fn an_intent_that_does_not_read_says_why() {
    let gain = r#"{"type":"setGain","strip":{"kind":"master"},"db":null,"commit":true}"#;
    let last = r#"{"strip":{"kind":"master"},"db":null,"commit":true,"type":"setGain"}"#;
    let set_gain = Command::Mixer(MixerCommand::SetGain {
        strip: StripRef::Master,
        db: None,
        commit: true,
    });
    for read in [read_text as fn(&str) -> Result<Command, String>, read_value] {
        assert_eq!(read(gain), Ok(set_gain.clone()));
        assert_eq!(read(last), Ok(set_gain.clone()));

        let unknown =
            read(r#"{"type":"setGian","strip":{"kind":"master"},"db":null,"commit":true}"#);
        let unknown = unknown.unwrap_err();
        assert!(
            unknown.starts_with("no intent is named `setGian`"),
            "{unknown}"
        );

        let short = read(r#"{"type":"setGain","strip":{"kind":"master"},"db":null}"#);
        let short = short.unwrap_err();
        assert!(
            short.starts_with("`setGain`: ") && short.contains("`commit`"),
            "{short}"
        );

        let wrong = read(r#"{"type":"setGain","strip":{"kind":"master"},"db":"-6","commit":true}"#);
        let wrong = wrong.unwrap_err();
        assert!(
            wrong.starts_with("`setGain`: ") && wrong.contains("\"-6\""),
            "{wrong}"
        );

        for text in [
            r#"{"strip":{"kind":"master"}}"#,
            r#""playStop""#,
            r#"{"type":true}"#,
            r#"{"type":7}"#,
        ] {
            let none = read(text).unwrap_err();
            assert!(none.starts_with("not an intent: "), "{text}: {none}");
        }
    }
    assert_eq!(
        read_value(r#"{"type":"setGian"}"#),
        Err("no intent is named `setGian`".to_owned())
    );
}
