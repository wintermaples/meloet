//! Round 13 V1 in the song file (still version 7): `"lyrics": [{"tick": 7680, "text":
//! "あしたのそらへ"}]`, in the order of tick, left out when the song has no lines. Lines have no
//! ids in the file: they get new ones when the song is read. A line that is not understood (not
//! a tick and a text, a tick past the song's limit, a text with nothing in it) is skipped, and
//! so is a second line at a tick; a text is kept as a line keeps it (cut at
//! `LYRIC_CHARS_MAX` characters). A meloet of version 7 that does not know the field skips it.

use meloet_model::lyrics::lyric_text;
use meloet_model::{Doc, Lyric, LyricId, MAX_TICK};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
struct LyricFile {
    tick: u64,
    text: String,
}

pub(super) fn lyrics_file(doc: &Doc) -> Vec<serde_json::Value> {
    (doc.lyrics.iter())
        .map(|l| {
            let file = LyricFile {
                tick: l.tick,
                text: l.text.clone(),
            };
            serde_json::to_value(file).expect("a lyric line always serializes")
        })
        .collect()
}

/// The lines, with ids from `next_id`. `None` only when the ids ran out.
pub(super) fn lyrics_of(values: Vec<serde_json::Value>, next_id: &mut u32) -> Option<Vec<Lyric>> {
    let mut lyrics: Vec<Lyric> = Vec::with_capacity(values.len());
    for value in values {
        let Ok(file) = serde_json::from_value::<LyricFile>(value) else {
            continue;
        };
        let Some(text) = lyric_text(&file.text) else {
            continue;
        };
        if file.tick > MAX_TICK || lyrics.iter().any(|l| l.tick == file.tick) {
            continue;
        }
        lyrics.push(Lyric {
            id: LyricId(*next_id),
            tick: file.tick,
            text,
        });
        *next_id = next_id.checked_add(1)?;
    }
    lyrics.sort_by_key(|l| l.tick);
    Some(lyrics)
}

#[cfg(test)]
mod tests {
    use meloet_model::Song;
    use serde_json::json;

    use super::super::{decode, encode, save};
    use super::*;

    const BAR: u64 = 4 * meloet_model::TICKS_PER_QUARTER;

    fn with_lines() -> Song {
        let song = Song::new_default();
        let doc = &song.doc;
        let (e, _) = meloet_model::lyrics::add_lyric(doc, 0, "きみのこえがとどくまで").unwrap();
        let (e, _) = meloet_model::lyrics::add_lyric(&e.doc, 2 * BAR, "あしたのそらへ").unwrap();
        Song { doc: e.doc, ..song }
    }

    fn texts(song: &Song) -> Vec<(u64, String)> {
        (song.doc.lyrics.iter())
            .map(|l| (l.tick, l.text.clone()))
            .collect()
    }

    #[test]
    fn lines_come_back_after_a_save_and_an_open() {
        let song = with_lines();
        let dir = std::env::temp_dir().join(format!("meloet-r13v1-lyrics-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("歌詞.meloet");
        save(&path, &song).unwrap();
        let back = super::super::read(&path).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(texts(&back), texts(&song));
        // New ids, none of them given to anything else.
        assert!(back.doc.lyrics.iter().all(|l| l.id.0 >= song.doc.next_id));
        assert!(back.doc.lyrics.iter().all(|l| l.id.0 < back.doc.next_id));
        let json: serde_json::Value = serde_json::from_slice(&encode(&song)).unwrap();
        assert_eq!(
            json["song"]["lyrics"],
            json!([{"tick": 0, "text": "きみのこえがとどくまで"},
                   {"tick": 2 * BAR, "text": "あしたのそらへ"}])
        );
    }

    #[test]
    fn a_song_without_lines_has_no_field() {
        let song = Song::new_default();
        let bytes = encode(&song);
        let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(json["song"].get("lyrics"), None);
        assert!(decode(&bytes).unwrap().doc.lyrics.is_empty());
    }

    #[test]
    fn what_is_not_understood_is_skipped() {
        let mut next = 40;
        let lines = lyrics_of(
            vec![
                json!({"tick": 7680, "text": "あしたのそらへ"}),
                json!({"tick": 0, "text": "  きみのこえが\t"}),
                json!({"tick": 7680, "text": "ふたつめ"}),
                json!({"tick": 1920, "text": "   "}),
                json!({"tick": 3840}),
                json!("ことば"),
                json!({"tick": MAX_TICK + 1, "text": "とおく"}),
                json!({"tick": 3840, "text": "あ".repeat(100)}),
            ],
            &mut next,
        )
        .unwrap();
        let seen: Vec<(u32, u64, usize)> = (lines.iter())
            .map(|l| (l.id.0, l.tick, l.text.chars().count()))
            .collect();
        assert_eq!(seen, [(41, 0, 6), (42, 3840, 80), (40, 7680, 7)]);
        assert_eq!(lines[0].text, "きみのこえが");
        assert_eq!(next, 43);
        let mut full = u32::MAX;
        assert_eq!(
            lyrics_of(vec![json!({"tick": 0, "text": "a"})], &mut full),
            None
        );
    }
}
