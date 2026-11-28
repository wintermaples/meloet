//! Lyric lines along the song (round 13, V1): a text at a tick, which lasts until the next
//! line (the last one [`LAST_LINE_BARS`] bars). A tick has one line at most. Each change is
//! one step.

use std::sync::Arc;

use crate::edit::{Edit, EditError, Ids, MAX_TICK};
use crate::history::StepKind;
use crate::song::Doc;
use crate::tempo_map::TempoMap;

/// A line has at most this many characters.
pub const LYRIC_CHARS_MAX: usize = 80;
/// The last line lasts this many bars.
pub const LAST_LINE_BARS: u64 = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct LyricId(pub u32);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lyric {
    pub id: LyricId,
    pub tick: u64,
    /// As [`lyric_text`] keeps it.
    pub text: String,
}

/// The text as a line keeps it: control characters as spaces, without the spaces around it,
/// and at most [`LYRIC_CHARS_MAX`] characters. `None` when nothing is left.
pub fn lyric_text(text: &str) -> Option<String> {
    let spaced: String = (text.chars())
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let kept: String = spaced.trim().chars().take(LYRIC_CHARS_MAX).collect();
    let kept = kept.trim_end();
    (!kept.is_empty()).then(|| kept.to_owned())
}

impl Doc {
    pub fn lyric(&self, id: LyricId) -> Option<&Lyric> {
        self.lyrics.iter().find(|l| l.id == id)
    }
}

fn with_lyrics(doc: &Doc, mut lyrics: Vec<Lyric>, step: StepKind) -> Edit {
    lyrics.sort_by_key(|l| l.tick);
    debug_assert!(lyrics.windows(2).all(|w| w[0].tick < w[1].tick));
    Edit {
        doc: Doc {
            lyrics: Arc::new(lyrics),
            ..doc.clone()
        },
        step,
    }
}

fn index_of(doc: &Doc, id: LyricId) -> Result<usize, EditError> {
    (doc.lyrics.iter())
        .position(|l| l.id == id)
        .ok_or(EditError::NoSuchPoint)
}

/// A new line at `tick`. `Unchanged` for a text with nothing in it or a tick that has a line
/// already. Returns the edit and the line's id.
pub fn add_lyric(doc: &Doc, tick: u64, text: &str) -> Result<(Edit, LyricId), EditError> {
    let text = lyric_text(text).ok_or(EditError::Unchanged)?;
    if tick > MAX_TICK {
        return Err(EditError::OffTheSong);
    }
    if doc.lyrics.iter().any(|l| l.tick == tick) {
        return Err(EditError::Unchanged);
    }
    let mut ids = Ids(doc.next_id);
    let id = LyricId(ids.next()?);
    let mut lyrics = Vec::clone(&doc.lyrics);
    lyrics.push(Lyric { id, tick, text });
    let mut edit = with_lyrics(doc, lyrics, StepKind::WriteLyric { lyric: id });
    edit.doc.next_id = ids.0;
    Ok((edit, id))
}

/// A text with nothing in it, or the text the line has, is `Unchanged`.
pub fn set_lyric(doc: &Doc, id: LyricId, text: &str) -> Result<Edit, EditError> {
    let i = index_of(doc, id)?;
    let text = lyric_text(text).ok_or(EditError::Unchanged)?;
    if doc.lyrics[i].text == text {
        return Err(EditError::Unchanged);
    }
    let mut lyrics = Vec::clone(&doc.lyrics);
    lyrics[i].text = text;
    Ok(with_lyrics(doc, lyrics, StepKind::EditLyric { lyric: id }))
}

/// A line that was at `tick` is gone; the `Doc` before the step has it.
pub fn move_lyric(doc: &Doc, id: LyricId, tick: u64) -> Result<Edit, EditError> {
    let i = index_of(doc, id)?;
    if doc.lyrics[i].tick == tick {
        return Err(EditError::Unchanged);
    }
    if tick > MAX_TICK {
        return Err(EditError::OffTheSong);
    }
    let mut lyrics = Vec::clone(&doc.lyrics);
    lyrics[i].tick = tick;
    lyrics.retain(|l| l.id == id || l.tick != tick);
    Ok(with_lyrics(doc, lyrics, StepKind::MoveLyric { lyric: id }))
}

pub fn delete_lyric(doc: &Doc, id: LyricId) -> Result<Edit, EditError> {
    let i = index_of(doc, id)?;
    let mut lyrics = Vec::clone(&doc.lyrics);
    lyrics.remove(i);
    Ok(with_lyrics(
        doc,
        lyrics,
        StepKind::DeleteLyric { lyric: id },
    ))
}

/// 「歌詞を貼る」: each line of `text` that is not empty, one bar apart from the head of the bar
/// `tick` is in. A line that was at one of those ticks is gone. `Unchanged` when no line is
/// left; `OffTheSong` when the last would be past [`MAX_TICK`]. Returns the edit and the ids
/// of the new lines, in order.
pub fn paste_lyrics(doc: &Doc, tick: u64, text: &str) -> Result<(Edit, Vec<LyricId>), EditError> {
    let texts: Vec<String> = text.lines().filter_map(lyric_text).collect();
    if texts.is_empty() {
        return Err(EditError::Unchanged);
    }
    let map = TempoMap::new(&doc.timeline);
    let first = map.meter_at(tick.min(MAX_TICK)).bar;
    let mut ids = Ids(doc.next_id);
    let mut added = Vec::with_capacity(texts.len());
    for (k, text) in texts.into_iter().enumerate() {
        let bar = (first.checked_add(k as u64)).ok_or(EditError::OffTheSong)?;
        let at = map.tick_of_bar(bar);
        if at > MAX_TICK {
            return Err(EditError::OffTheSong);
        }
        added.push(Lyric {
            id: LyricId(ids.next()?),
            tick: at,
            text,
        });
    }
    let mut lyrics: Vec<Lyric> = (doc.lyrics.iter())
        .filter(|l| !added.iter().any(|a| a.tick == l.tick))
        .cloned()
        .collect();
    let new: Vec<LyricId> = added.iter().map(|l| l.id).collect();
    let count = added.len();
    lyrics.extend(added);
    let mut edit = with_lyrics(doc, lyrics, StepKind::PasteLyrics { count });
    edit.doc.next_id = ids.0;
    Ok((edit, new))
}

#[cfg(test)]
mod tests;
