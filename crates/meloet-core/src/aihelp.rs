//! The AI help record as the screen, the AI link and an export are given it (round 14 N7;
//! docs/architecture.md 27-40): the counts of `meloet_model::made::record`, and the note on
//! the use of AI made of them. The note is in the language of the screen, as the files of the
//! hand-off package are; its parts follow the roles the places a song is published at ask
//! about: lyrics, vocals, performance, production.

use std::path::{Path, PathBuf};

use meloet_model::made::{Counts, Record, ValueKind, record};
use meloet_model::{Doc, Language};
use meloet_protocol::{AiCounts, AiRecordTrack, AiRecordView, AiValueGroup, AiValueKind};

fn counts(c: &Counts) -> AiCounts {
    AiCounts {
        person: c.person,
        ai: c.ai,
        ai_edited: c.ai_edited,
        person_ai_edited: c.person_ai_edited,
    }
}

/// The record of `doc`, counted, with its note in `language`.
pub fn record_view(doc: &Doc, language: Language) -> AiRecordView {
    let r = record(doc);
    AiRecordView {
        tracks: (r.tracks.iter())
            .map(|t| AiRecordTrack {
                track: t.track.0,
                vocal: t.vocal,
                notes: counts(&t.notes),
                clips: counts(&t.clips),
                lanes: counts(&t.lanes),
            })
            .collect(),
        notes: counts(&r.notes),
        vocal_clips: counts(&r.vocal_clips),
        lyrics: counts(&r.lyrics),
        lanes: counts(&r.lanes),
        effects: counts(&r.effects),
        values: (r.values.iter())
            .map(|g| AiValueGroup {
                kind: match g.kind {
                    ValueKind::Volume => AiValueKind::Volume,
                    ValueKind::Pan => AiValueKind::Pan,
                    ValueKind::Send => AiValueKind::Send,
                    ValueKind::Effect(kind) => AiValueKind::Effect {
                        effect: crate::play::mixer::effect_kind(kind),
                    },
                    ValueKind::Instrument => AiValueKind::Instrument,
                    ValueKind::Tempo => AiValueKind::Tempo,
                    ValueKind::Meter => AiValueKind::Meter,
                },
                ai: g.ai,
                ai_edited: g.ai_edited,
            })
            .collect(),
        text: note_text(&doc.name, &r, language),
    }
}

/// The words of the note, in one language.
struct Words {
    /// The heading, around the song's name.
    head: [&'static str; 2],
    from: &'static str,
    roles: [&'static str; 4],
    /// Between a role and what is said of it.
    of: &'static str,
    no_ai: &'static str,
    /// There is nothing of the role in the song: no lyric line, no vocal clip, no note.
    none: [&'static str; 3],
    /// Around the parts of a role the AI link had a hand in.
    with_ai: [&'static str; 2],
    /// Between the parts.
    and: &'static str,
    /// What a role counts, around the number of all of them.
    all: [[&'static str; 2]; 3],
    /// Around a number: written by the AI, written by the AI and changed by a person, made
    /// by a person and changed by the AI; of lyric lines, vocal clips and notes.
    parts: [[[&'static str; 2]; 3]; 3],
    /// Around a number, of production: values the AI set, values it set and a person
    /// changed, effects it put in, automation lanes it wrote or changed.
    production: [[&'static str; 2]; 4],
    foot: &'static str,
    /// The file beside one exported file, after that file's name without its ending.
    beside: &'static str,
    /// The file in the folder of several exported files.
    in_folder: &'static str,
}

fn words(language: Language) -> Words {
    match language {
        Language::Ja => Words {
            head: ["AI の使い方（「", "」）"],
            from: "meloet が、曲の中の記録から書きました。",
            roles: ["作詞", "歌", "演奏", "制作"],
            of: "：",
            no_ai: "AI は使っていません。",
            none: [
                "歌詞はありません。",
                "歌はありません。",
                "ノートはありません。",
            ],
            with_ai: ["AI の助けを使いました（", "）。"],
            and: "、",
            all: [
                ["歌詞 ", " 行のうち"],
                ["歌のクリップ ", " 個のうち"],
                ["ノート ", " 個のうち"],
            ],
            parts: [
                [
                    ["AI が書いた行 ", ""],
                    ["AI が書いて人が直した行 ", ""],
                    ["人が書いて AI が直した行 ", ""],
                ],
                [
                    ["AI が入れたクリップ ", ""],
                    ["AI が入れて人が直したクリップ ", ""],
                    ["人が録って AI が直したクリップ ", ""],
                ],
                [
                    ["AI が書いた音 ", ""],
                    ["AI が書いて人が直した音 ", ""],
                    ["人が作って AI が直した音 ", ""],
                ],
            ],
            production: [
                ["AI が決めた値 ", ""],
                ["AI が決めて人が直した値 ", ""],
                ["AI が入れたエフェクト ", ""],
                ["AI が書いたオートメーション ", ""],
            ],
            foot: "「AI」は AI リンクから入った変更、「人」は画面と鍵盤からの変更です。",
            beside: "（AI の使い方）",
            in_folder: "AI の使い方",
        },
        Language::En => Words {
            head: ["Use of AI (\"", "\")"],
            from: "Written by meloet from the record kept in the song.",
            roles: ["Lyrics", "Vocals", "Performance", "Production"],
            of: ": ",
            no_ai: "No AI was used.",
            none: [
                "There are no lyrics.",
                "There are no vocals.",
                "There are no notes.",
            ],
            with_ai: ["AI helped (", ")."],
            and: ", ",
            all: [
                ["of ", " lyric lines"],
                ["of ", " vocal clips"],
                ["of ", " notes"],
            ],
            parts: [
                [
                    ["", " written by AI"],
                    ["", " written by AI and changed by a person"],
                    ["", " written by a person and changed by AI"],
                ],
                [
                    ["", " put in by AI"],
                    ["", " put in by AI and changed by a person"],
                    ["", " recorded by a person and changed by AI"],
                ],
                [
                    ["", " written by AI"],
                    ["", " written by AI and changed by a person"],
                    ["", " made by a person and changed by AI"],
                ],
            ],
            production: [
                ["", " values set by AI"],
                ["", " values set by AI and changed by a person"],
                ["", " effects put in by AI"],
                ["", " automation lanes written by AI"],
            ],
            foot: "\"AI\" is a change that came through the AI link; \"a person\" is a change from the screen or the keyboard.",
            beside: " (AI use)",
            in_folder: "AI use",
        },
    }
}

fn around(pair: [&str; 2], number: u32) -> String {
    format!("{}{number}{}", pair[0], pair[1])
}

/// The note on the use of AI of a song named `name`: a heading, a line for each role, and
/// what the words mean. Lines end with "\n".
pub fn note_text(name: &str, r: &Record, language: Language) -> String {
    let w = words(language);
    let mut out = format!("{}{name}{}\n{}\n\n", w.head[0], w.head[1], w.from);
    let counted = [&r.lyrics, &r.vocal_clips, &r.notes];
    for (i, c) in counted.into_iter().enumerate() {
        let said = if c.total() == 0 {
            w.none[i].to_owned()
        } else if c.with_ai() == 0 {
            w.no_ai.to_owned()
        } else {
            let mut parts = vec![around(w.all[i], c.total())];
            for (pair, n) in (w.parts[i].into_iter()).zip([c.ai, c.ai_edited, c.person_ai_edited]) {
                if n > 0 {
                    parts.push(around(pair, n));
                }
            }
            format!("{}{}{}", w.with_ai[0], parts.join(w.and), w.with_ai[1])
        };
        out.push_str(&format!("{}{}{said}\n", w.roles[i], w.of));
    }
    let (set, changed) = r.value_counts();
    let production = [set, changed, r.effects.with_ai(), r.lanes.with_ai()];
    let parts: Vec<String> = (w.production.into_iter().zip(production))
        .filter(|(_, n)| *n > 0)
        .map(|(pair, n)| around(pair, n))
        .collect();
    let said = match parts.is_empty() {
        true => w.no_ai.to_owned(),
        false => format!("{}{}{}", w.with_ai[0], parts.join(w.and), w.with_ai[1]),
    };
    out.push_str(&format!("{}{}{said}\n\n{}\n", w.roles[3], w.of, w.foot));
    out
}

/// Where the note of an export goes. `shown`: the one file the export wrote, the first of
/// several, or the folder it made. Beside one file it is named after it; with several it
/// is one file in their folder.
pub fn note_path(shown: &Path, several: bool, language: Language) -> PathBuf {
    let w = words(language);
    if shown.is_dir() {
        return shown.join(format!("{}.txt", w.in_folder));
    }
    let dir = shown.parent().unwrap_or(Path::new("."));
    match (several, shown.file_stem()) {
        (false, Some(stem)) => dir.join(format!("{}{}.txt", stem.to_string_lossy(), w.beside)),
        _ => dir.join(format!("{}.txt", w.in_folder)),
    }
}

/// Writes the note whole or not at all: beside its place first, then put there.
pub fn write_note(path: &Path, text: &str) -> std::io::Result<()> {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let temporary = path.with_file_name(format!(".{name}.tmp"));
    std::fs::write(&temporary, text)?;
    std::fs::rename(&temporary, path)
}

#[cfg(test)]
mod tests;
