//! The 「コード」 lane for the AI link: chords at beats, the song's key changes at
//! bars, the tracks that follow the chords, and chords read from a track's notes. Chords are
//! written as text such as "Am7"; slash chords and sixths are not in meloet.

use meloet_core::ai::{AiAsk, AiSong};
use meloet_model::chords::{ChordQuality, can_follow, chord_spans};
use meloet_model::{ChordId, KeyChangeId, ScaleMode, TempoMap, TrackId};
use meloet_protocol as p;
use meloet_protocol::{Command, TimelineCommand, TimelineRef};
use rmcp::model::CallToolResult;
use rmcp::{
    ErrorData as McpError, handler::server::wrapper::Parameters, schemars, tool, tool_router,
};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{Tools, done, done_value, failed, track_of};
use crate::song::{self, Place};
use crate::trackref::{TrackRef, id_text};

/// Chords one `write_chords` or `delete_chords` takes.
const MAX_CHORDS: usize = 256;

const NOTES: [&str; 12] = [
    "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
];

/// The suffixes, in the order of `ChordQuality::ALL`, as the answers write them.
fn suffix(q: ChordQuality) -> &'static str {
    match q {
        ChordQuality::Major => "",
        ChordQuality::Minor => "m",
        ChordQuality::Seventh => "7",
        ChordQuality::MajorSeventh => "maj7",
        ChordQuality::MinorSeventh => "m7",
        ChordQuality::Sus4 => "sus4",
        ChordQuality::Sus2 => "sus2",
        ChordQuality::Dim => "dim",
        ChordQuality::Aug => "aug",
        ChordQuality::HalfDim => "m7b5",
        ChordQuality::DimSeventh => "dim7",
        ChordQuality::Add9 => "add9",
    }
}

fn protocol_quality(q: ChordQuality) -> p::ChordQuality {
    match q {
        ChordQuality::Major => p::ChordQuality::Major,
        ChordQuality::Minor => p::ChordQuality::Minor,
        ChordQuality::Seventh => p::ChordQuality::Seventh,
        ChordQuality::MajorSeventh => p::ChordQuality::MajorSeventh,
        ChordQuality::MinorSeventh => p::ChordQuality::MinorSeventh,
        ChordQuality::Sus4 => p::ChordQuality::Sus4,
        ChordQuality::Sus2 => p::ChordQuality::Sus2,
        ChordQuality::Dim => p::ChordQuality::Dim,
        ChordQuality::Aug => p::ChordQuality::Aug,
        ChordQuality::HalfDim => p::ChordQuality::HalfDim,
        ChordQuality::DimSeventh => p::ChordQuality::DimSeventh,
        ChordQuality::Add9 => p::ChordQuality::Add9,
    }
}

const CHORD_FORMS: &str = "a chord is a root C to B (with # or b) and one of: nothing (major), \
    m, 7, maj7, m7, sus4, sus2, dim, aug, m7b5, dim7, add9 — like \"C\", \"F#m\", \"Bbmaj7\"";

/// The root at the head of `text` (0 is C) and what follows it.
fn root_of(text: &str) -> Option<(u8, &str)> {
    let mut chars = text.chars();
    let letter = chars.next()?.to_ascii_uppercase();
    let base: i32 = match letter {
        'C' => 0,
        'D' => 2,
        'E' => 4,
        'F' => 5,
        'G' => 7,
        'A' => 9,
        'B' => 11,
        _ => return None,
    };
    let rest = chars.as_str();
    let (shift, rest) = match rest.chars().next() {
        Some('#' | '♯') => (1, &rest[rest.chars().next()?.len_utf8()..]),
        Some('♭') => (-1, &rest['♭'.len_utf8()..]),
        // "b" after the letter is a flat, not a chord's word ("Bb", "Ebm7").
        Some('b') => (-1, &rest[1..]),
        _ => (0, rest),
    };
    Some(((base + shift).rem_euclid(12) as u8, rest))
}

/// "Am7" and the like.
pub(super) fn parse_chord(text: &str) -> Result<p::ChordName, String> {
    let text = text.trim();
    if text.contains('/') {
        return Err(format!(
            "\"{text}\": meloet has no slash chords; write the chord without its bass"
        ));
    }
    let bad = || format!("\"{text}\" is not a chord: {CHORD_FORMS}");
    let (root, rest) = root_of(text).ok_or_else(bad)?;
    let quality = match rest {
        "" | "M" | "maj" | "major" => ChordQuality::Major,
        "m" | "min" | "-" | "minor" => ChordQuality::Minor,
        "7" | "dom7" => ChordQuality::Seventh,
        "maj7" | "M7" | "Maj7" | "Δ" | "Δ7" | "ma7" => ChordQuality::MajorSeventh,
        "m7" | "min7" | "-7" => ChordQuality::MinorSeventh,
        "sus4" | "sus" => ChordQuality::Sus4,
        "sus2" => ChordQuality::Sus2,
        "dim" | "°" | "o" => ChordQuality::Dim,
        "aug" | "+" => ChordQuality::Aug,
        "m7b5" | "m7(b5)" | "m7-5" | "ø" | "ø7" | "m7♭5" => ChordQuality::HalfDim,
        "dim7" | "°7" | "o7" => ChordQuality::DimSeventh,
        "add9" => ChordQuality::Add9,
        _ => return Err(bad()),
    };
    Ok(p::ChordName {
        root,
        quality: protocol_quality(quality),
    })
}

fn chord_text(root: u8, quality: ChordQuality) -> String {
    format!("{}{}", NOTES[usize::from(root % 12)], suffix(quality))
}

const MODES: [(&str, ScaleMode, p::ScaleMode); 9] = [
    ("major", ScaleMode::Major, p::ScaleMode::Major),
    ("minor", ScaleMode::Minor, p::ScaleMode::Minor),
    (
        "harmonic_minor",
        ScaleMode::HarmonicMinor,
        p::ScaleMode::HarmonicMinor,
    ),
    (
        "melodic_minor",
        ScaleMode::MelodicMinor,
        p::ScaleMode::MelodicMinor,
    ),
    (
        "major_pentatonic",
        ScaleMode::MajorPentatonic,
        p::ScaleMode::MajorPentatonic,
    ),
    (
        "minor_pentatonic",
        ScaleMode::MinorPentatonic,
        p::ScaleMode::MinorPentatonic,
    ),
    ("blues", ScaleMode::Blues, p::ScaleMode::Blues),
    ("dorian", ScaleMode::Dorian, p::ScaleMode::Dorian),
    (
        "mixolydian",
        ScaleMode::Mixolydian,
        p::ScaleMode::Mixolydian,
    ),
];

/// "A minor", "C major", "Am", "D dorian".
pub(super) fn parse_key(text: &str) -> Result<p::KeyName, String> {
    let text = text.trim();
    let bad = || {
        format!(
            "\"{text}\" is not a key: write a root and a scale, like \"A minor\" or \"Eb major\" \
             (scales: {})",
            MODES.map(|m| m.0).join(", ")
        )
    };
    let (root, rest) = root_of(text).ok_or_else(bad)?;
    let rest = rest.trim().to_lowercase().replace([' ', '-'], "_");
    let mode = match rest.as_str() {
        "" | "maj" => p::ScaleMode::Major,
        "m" | "min" => p::ScaleMode::Minor,
        other => MODES.iter().find(|m| m.0 == other).ok_or_else(bad)?.2,
    };
    Ok(p::KeyName { root, mode })
}

fn key_text(root: u8, mode: ScaleMode) -> String {
    let name = MODES.iter().find(|m| m.1 == mode).map_or("major", |m| m.0);
    format!("{} {name}", NOTES[usize::from(root % 12)])
}

/// The head of the beat `tick` is in.
fn beat_head(map: &TempoMap, tick: u64) -> u64 {
    let at = map.meter_at(tick);
    let per_beat = at.meter.ticks_per_beat();
    at.bar_tick + (tick - at.bar_tick) / per_beat * per_beat
}

fn chords_value(read: &AiSong, from: u64, to: u64) -> Value {
    let doc = &read.song.doc;
    let map = TempoMap::new(&doc.timeline);
    let chords: Vec<Value> = (chord_spans(doc, &map).into_iter())
        .filter(|s| s.end > from && s.tick < to)
        .map(|s| {
            json!({
                "id": s.id.0,
                "chord": chord_text(s.chord.root(), s.chord.quality),
                "start": song::place(&map, s.tick),
                "until": song::place(&map, s.end),
            })
        })
        .collect();
    let keys: Vec<Value> = (doc.chords.keys.iter())
        .map(|k| {
            json!({
                "id": k.id.0,
                "key": key_text(k.key.root(), k.key.mode),
                "start": song::place(&map, k.tick),
            })
        })
        .collect();
    let followers: Vec<(usize, TrackId)> = (doc.tracks.iter().enumerate())
        .filter(|(_, t)| doc.chords.followers.contains(&t.id))
        .map(|(i, t)| (i + 1, t.id))
        .collect();
    json!({
        "chords": chords,
        "key_changes": keys,
        "following_tracks": followers.iter().map(|f| f.0).collect::<Vec<_>>(),
        "following_track_ids": followers.iter().map(|f| id_text(f.1)).collect::<Vec<_>>(),
    })
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
pub struct ChordsArgs {
    /// Only chords that sound from here on.
    #[serde(default)]
    pub from: Option<Place>,
    /// Only chords that sound before here.
    #[serde(default)]
    pub to: Option<Place>,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
pub struct ChordAtArg {
    /// A place in the beat; the chord goes to the head of that beat.
    pub at: Place,
    /// Like "C", "Am7", "F#m", "Bbmaj7", "Gsus4", "Bm7b5".
    #[schemars(length(min = 1, max = 16))]
    pub chord: String,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
pub struct WriteChordsArgs {
    /// 1 to 256 chords. A beat that has a chord gets the new one in its place.
    #[schemars(length(min = 1, max = 256))]
    pub chords: Vec<ChordAtArg>,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
pub struct MoveChordArgs {
    pub id: u32,
    /// Where it goes, exactly. A chord there goes.
    pub to: Place,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
pub struct DeleteChordsArgs {
    /// The chords' ids from get_chords. Give these, or `from` and `to`.
    #[serde(default)]
    #[schemars(length(min = 1, max = 256))]
    pub ids: Option<Vec<u32>>,
    /// The chords that start from here on…
    #[serde(default)]
    pub from: Option<Place>,
    /// …and before here.
    #[serde(default)]
    pub to: Option<Place>,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
pub struct KeyChangeArgs {
    /// A place in the bar; the key change goes to the head of that bar.
    pub at: Place,
    /// Like "A minor", "Eb major", "D dorian".
    #[schemars(length(min = 1, max = 32))]
    pub key: String,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
pub struct IdArgs {
    pub id: u32,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
pub struct ReadChordsArgs {
    /// A keys track that is not drums (number or id).
    pub track: TrackRef,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
pub struct FollowArgs {
    /// A keys track that is not drums (number or id).
    pub track: TrackRef,
    pub on: bool,
}

fn place(map: &TempoMap, place: &Place) -> Result<u64, CallToolResult> {
    place.tick(map).map_err(failed)
}

#[tool_router(router = chords_router, vis = "pub(super)")]
impl Tools {
    /// The chord lane: each chord (id, text like "Am7", where it starts and `until` the
    /// next), the song's key changes, and the tracks that follow the chords (their notes move
    /// with a changed chord).
    #[tool(annotations(title = "Get chords", read_only_hint = true, open_world_hint = false))]
    async fn get_chords(
        &self,
        Parameters(a): Parameters<ChordsArgs>,
    ) -> Result<CallToolResult, McpError> {
        check!(self.allowed());
        let read = check!(self.read().await);
        let map = TempoMap::new(&read.song.doc.timeline);
        let from = match &a.from {
            Some(p) => check!(place(&map, p)),
            None => 0,
        };
        let to = match &a.to {
            Some(p) => check!(place(&map, p)),
            None => u64::MAX,
        };
        let value = chords_value(&read, from, to);
        let count = value["chords"].as_array().map_or(0, Vec::len);
        Ok(done(format!("{count} chord(s).\n{value}"), value))
    }

    /// Writes chords into the chord lane, all as ONE undo step: each at the head of its
    /// beat; a beat with a chord gets the new one (the notes of following tracks move with
    /// it). Answers the chords from the first to the last written.
    #[tool(annotations(
        title = "Write chords",
        read_only_hint = false,
        destructive_hint = false,
        idempotent_hint = true,
        open_world_hint = false
    ))]
    async fn write_chords(
        &self,
        Parameters(a): Parameters<WriteChordsArgs>,
    ) -> Result<CallToolResult, McpError> {
        check!(self.allowed());
        if a.chords.is_empty() || a.chords.len() > MAX_CHORDS {
            return Ok(failed(format!("give 1 to {MAX_CHORDS} chords")));
        }
        let read = check!(self.read().await);
        let doc = &read.song.doc;
        let map = TempoMap::new(&doc.timeline);
        let mut wanted: Vec<(u64, p::ChordName)> = Vec::with_capacity(a.chords.len());
        for c in &a.chords {
            let tick = beat_head(&map, check!(place(&map, &c.at)));
            let chord = check!(parse_chord(&c.chord).map_err(failed));
            wanted.retain(|w| w.0 != tick);
            wanted.push((tick, chord));
        }
        let asks: Vec<AiAsk> = (wanted.iter())
            .filter_map(|&(tick, chord)| {
                let screen = match doc.chords.chords.iter().find(|c| c.tick == tick) {
                    Some(c)
                        if c.chord.root() == chord.root
                            && protocol_quality(c.chord.quality) == chord.quality =>
                    {
                        return None;
                    }
                    Some(c) => Command::Timeline(TimelineCommand::SetChord { id: c.id.0, chord }),
                    None => Command::Timeline(TimelineCommand::AddChord { tick, chord }),
                };
                Some(AiAsk::Screen(screen))
            })
            .collect();
        if asks.is_empty() {
            return Ok(self.no_change().await);
        }
        let (first, last) = (
            wanted.iter().map(|w| w.0).min(),
            wanted.iter().map(|w| w.0).max(),
        );
        let (d, changed) = check!(self.as_one_step("write the chords", asks).await);
        let after = check!(self.read().await);
        let mut value = done_value(&d);
        let (from, to) = (first.unwrap_or(0), last.unwrap_or(0) + 1);
        value["written"] = json!(changed);
        value["chords"] = chords_value(&after, from, to)["chords"].clone();
        Ok(done(
            format!("Done: write {changed} chord(s) as one step.\n{value}"),
            value,
        ))
    }

    /// Moves a chord to another place, as one undo step; a chord there goes. The notes of
    /// following tracks whose chord changed move.
    #[tool(annotations(
        title = "Move chord",
        read_only_hint = false,
        destructive_hint = false,
        idempotent_hint = true,
        open_world_hint = false
    ))]
    async fn move_chord(
        &self,
        Parameters(a): Parameters<MoveChordArgs>,
    ) -> Result<CallToolResult, McpError> {
        check!(self.allowed());
        let read = check!(self.read().await);
        let map = TempoMap::new(&read.song.doc.timeline);
        let tick = check!(place(&map, &a.to));
        let Some(c) = read.song.doc.chord_mark(ChordId(a.id)) else {
            return Ok(no_chord(a.id));
        };
        if c.tick == tick {
            return Ok(self.no_change().await);
        }
        Ok(self
            .screen(Command::Timeline(TimelineCommand::MoveChord {
                id: a.id,
                tick,
            }))
            .await)
    }

    /// Deletes chords (by id, or those starting in a range), all as ONE undo step. The notes
    /// of following tracks whose chord changed move.
    #[tool(annotations(
        title = "Delete chords",
        read_only_hint = false,
        destructive_hint = true,
        idempotent_hint = false,
        open_world_hint = false
    ))]
    async fn delete_chords(
        &self,
        Parameters(a): Parameters<DeleteChordsArgs>,
    ) -> Result<CallToolResult, McpError> {
        check!(self.allowed());
        let read = check!(self.read().await);
        let doc = &read.song.doc;
        let map = TempoMap::new(&doc.timeline);
        let ids: Vec<u32> = match (a.ids, &a.from, &a.to) {
            (Some(ids), None, None) => {
                if ids.is_empty() || ids.len() > MAX_CHORDS {
                    return Ok(failed(format!("give 1 to {MAX_CHORDS} ids")));
                }
                if let Some(&gone) = ids
                    .iter()
                    .find(|&&id| doc.chord_mark(ChordId(id)).is_none())
                {
                    return Ok(no_chord(gone));
                }
                ids
            }
            (None, Some(from), Some(to)) => {
                let (from, to) = (check!(place(&map, from)), check!(place(&map, to)));
                (doc.chords.chords.iter())
                    .filter(|c| c.tick >= from && c.tick < to)
                    .map(|c| c.id.0)
                    .collect()
            }
            _ => return Ok(failed("give `ids`, or `from` and `to`")),
        };
        if ids.is_empty() {
            return Ok(self.no_change().await);
        }
        let asks = (ids.iter())
            .map(|&id| {
                AiAsk::Screen(Command::Timeline(TimelineCommand::DeleteTimeline {
                    target: TimelineRef::Chord { id },
                }))
            })
            .collect();
        let (d, changed) = check!(self.as_one_step("delete the chords", asks).await);
        let mut value = done_value(&d);
        value["deleted"] = json!(changed);
        Ok(done(
            format!("Done: delete {changed} chord(s) as one step.\n{value}"),
            value,
        ))
    }

    /// Sets the song's key from the head of a bar on (the chord lane's key change; a bar
    /// that has one gets the new key), as one undo step.
    #[tool(annotations(
        title = "Set key change",
        read_only_hint = false,
        destructive_hint = false,
        idempotent_hint = true,
        open_world_hint = false
    ))]
    async fn set_key_change(
        &self,
        Parameters(a): Parameters<KeyChangeArgs>,
    ) -> Result<CallToolResult, McpError> {
        check!(self.allowed());
        let key = check!(parse_key(&a.key).map_err(failed));
        let read = check!(self.read().await);
        let doc = &read.song.doc;
        let map = TempoMap::new(&doc.timeline);
        let tick = check!(place(&map, &a.at));
        let head = map.meter_at(tick).bar_tick;
        let command = match doc.chords.keys.iter().find(|k| k.tick == head) {
            Some(k) if k.key.root() == key.root && Some(k.key.mode) == model_mode(key.mode) => {
                return Ok(self.no_change().await);
            }
            Some(k) => Command::Timeline(TimelineCommand::SetKeyChange { id: k.id.0, key }),
            None => Command::Timeline(TimelineCommand::AddKeyChange { tick, key }),
        };
        let d = check!(self.ask_screen(command).await);
        let after = check!(self.read().await);
        let mut value = done_value(&d);
        let made = after.song.doc.chords.keys.iter().find(|k| k.tick == head);
        value["id"] = json!(made.map(|k| k.id.0));
        value["key"] = json!(made.map(|k| key_text(k.key.root(), k.key.mode)));
        value["start"] = song::place(&map, head);
        Ok(done(format!("Done: set the key.\n{value}"), value))
    }

    /// Deletes a key change of the chord lane, as one undo step.
    #[tool(annotations(
        title = "Delete key change",
        read_only_hint = false,
        destructive_hint = true,
        idempotent_hint = false,
        open_world_hint = false
    ))]
    async fn delete_key_change(
        &self,
        Parameters(a): Parameters<IdArgs>,
    ) -> Result<CallToolResult, McpError> {
        check!(self.allowed());
        let read = check!(self.read().await);
        if read.song.doc.key_change(KeyChangeId(a.id)).is_none() {
            return Ok(failed(format!(
                "there is no key change {}; call get_chords",
                a.id
            )));
        }
        let target = TimelineRef::KeyChange { id: a.id };
        Ok(self
            .screen(Command::Timeline(TimelineCommand::DeleteTimeline {
                target,
            }))
            .await)
    }

    /// Reads the chords of a keys track's notes into the chord lane, over the bars its notes
    /// are in (chords there are replaced), as one undo step. Answers the chords read.
    #[tool(annotations(
        title = "Read chords from notes",
        read_only_hint = false,
        destructive_hint = true,
        idempotent_hint = false,
        open_world_hint = false
    ))]
    async fn read_chords(
        &self,
        Parameters(a): Parameters<ReadChordsArgs>,
    ) -> Result<CallToolResult, McpError> {
        check!(self.allowed());
        let read = check!(self.read().await);
        let t = check!(track_of(&read, a.track));
        if !can_follow(&read.song.doc, t.id) {
            return Ok(failed(
                "chords are read only from a keys track that is not drums",
            ));
        }
        let d = check!(
            self.ask_screen(Command::Timeline(TimelineCommand::ReadChords {
                track: t.id.0
            }))
            .await
        );
        let after = check!(self.read().await);
        let mut value = done_value(&d);
        value["chords"] = chords_value(&after, 0, u64::MAX)["chords"].clone();
        Ok(done(format!("Done: read the chords.\n{value}"), value))
    }

    /// Makes a keys track follow the chord lane, or not, as one undo step: while it follows,
    /// changing a chord moves its notes under that chord to the new chord.
    #[tool(annotations(
        title = "Set follow chords",
        read_only_hint = false,
        destructive_hint = false,
        idempotent_hint = true,
        open_world_hint = false
    ))]
    async fn set_follow_chords(
        &self,
        Parameters(a): Parameters<FollowArgs>,
    ) -> Result<CallToolResult, McpError> {
        check!(self.allowed());
        let read = check!(self.read().await);
        let doc = &read.song.doc;
        let t = check!(track_of(&read, a.track));
        if doc.chords.followers.contains(&t.id) == a.on {
            return Ok(self.no_change().await);
        }
        if a.on && !can_follow(doc, t.id) {
            return Ok(failed(
                "only a keys track that is not drums can follow the chords",
            ));
        }
        let command = Command::Timeline(TimelineCommand::SetFollowChords {
            track: t.id.0,
            on: a.on,
        });
        Ok(self.screen(command).await)
    }
}

fn model_mode(mode: p::ScaleMode) -> Option<ScaleMode> {
    MODES.iter().find(|m| m.2 == mode).map(|m| m.1)
}

fn no_chord(id: u32) -> CallToolResult {
    failed(format!("there is no chord {id}; call get_chords"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chords_are_read_from_text_and_written_back() {
        for (text, root, q) in [
            ("C", 0, ChordQuality::Major),
            ("Am7", 9, ChordQuality::MinorSeventh),
            ("F#m", 6, ChordQuality::Minor),
            ("Bbmaj7", 10, ChordQuality::MajorSeventh),
            ("Ebm7", 3, ChordQuality::MinorSeventh),
            ("Gsus4", 7, ChordQuality::Sus4),
            ("Bm7b5", 11, ChordQuality::HalfDim),
            ("Cb", 11, ChordQuality::Major),
            ("B#dim7", 0, ChordQuality::DimSeventh),
            (" E7 ", 4, ChordQuality::Seventh),
            ("Dadd9", 2, ChordQuality::Add9),
            ("A+", 9, ChordQuality::Aug),
        ] {
            let c = parse_chord(text).unwrap();
            assert_eq!((c.root, c.quality), (root, protocol_quality(q)), "{text}");
        }
        assert_eq!(chord_text(9, ChordQuality::MinorSeventh), "Am7");
        assert_eq!(chord_text(10, ChordQuality::MajorSeventh), "A#maj7");
        for q in ChordQuality::ALL {
            let text = chord_text(1, q);
            let c = parse_chord(&text).unwrap();
            assert_eq!((c.root, c.quality), (1, protocol_quality(q)), "{text}");
        }
        assert!(parse_chord("C/E").unwrap_err().contains("slash"));
        for bad in ["", "H", "Cm9", "C6", "x7"] {
            assert!(parse_chord(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn keys_are_read_from_text() {
        let k = parse_key("A minor").unwrap();
        assert_eq!((k.root, k.mode), (9, p::ScaleMode::Minor));
        let k = parse_key("Eb major").unwrap();
        assert_eq!((k.root, k.mode), (3, p::ScaleMode::Major));
        let k = parse_key("Am").unwrap();
        assert_eq!((k.root, k.mode), (9, p::ScaleMode::Minor));
        let k = parse_key("d Dorian").unwrap();
        assert_eq!((k.root, k.mode), (2, p::ScaleMode::Dorian));
        let k = parse_key("F# harmonic minor").unwrap();
        assert_eq!((k.root, k.mode), (6, p::ScaleMode::HarmonicMinor));
        assert_eq!(key_text(9, ScaleMode::Minor), "A minor");
        assert!(parse_key("A lydian").is_err());
    }
}
