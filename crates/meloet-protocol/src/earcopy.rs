//! 「耳コピ」, the ear-copy desk of the piano roll (docs/architecture.md 27-32).
//!
//! The part of the song under the loop's range, of the reference or of a vocal track's audio
//! clips, is heard slower with its pitch kept, with all of its sound or only the low or the
//! middle part, and the notes found in it are shown in the piano roll at their places in the
//! song. A press on one writes it as a note (`NotesCommand::AddNote`, one step). Listening only:
//! the desk changes nothing in the song, nothing of it is a step or is saved.

use serde::{Deserialize, Serialize};

/// The slowest the desk plays, in percent of the speed of the song.
pub const EAR_SPEED_LEAST: u8 = 50;
pub const EAR_SPEED_MOST: u8 = 100;
/// The speed when meloet starts.
pub const EAR_SPEED_START: u8 = 75;
/// The longest part the desk takes, in seconds of the song.
pub const EAR_MOST_S: u32 = 30;

/// What the desk listens to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum EarSource {
    /// 「参考曲」: its file from the song's head, as the toggle plays it.
    Reference,
    /// The audio clips of a vocal track (`TrackView::id`), as the song plays them, before its
    /// fader and effects.
    Track { id: u32 },
}

/// What of the sound is heard and looked at.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum EarFocus {
    /// All of it.
    All,
    /// Under 300 Hz: a bass line.
    Low,
    /// 200 Hz to 3 kHz: a melody.
    Middle,
}

/// One of the sources the desk offers, with the name its list shows: the reference's file
/// name, or the track's name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct EarSourceView {
    pub source: EarSource,
    pub name: String,
}

/// One note found, from `start` to `end` in ticks of the song. `cents`: its pitch as a MIDI
/// note number times 100 (6900 is A4); the note written is the nearest key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct EarNoteView {
    pub start: u64,
    pub end: u64,
    pub cents: i32,
}

/// Where the desk is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum EarState {
    /// The song has neither a reference nor a vocal track with audio.
    NoSource,
    /// The song has no loop range.
    NoRange,
    /// The loop's range is longer than `EAR_MOST_S` seconds.
    TooLong,
    /// No output is open.
    NoOutput,
    /// The notes are looked for, or the reference is made ready.
    Finding,
    /// `notes` are what was found (none: no single pitch was heard).
    Ready,
    /// The audio does not read.
    Unreadable,
}

/// `PianoRollView::ear`: the desk, while it is open.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct EarCopyView {
    /// What is listened to; `None` when the song has nothing to offer.
    pub source: Option<EarSource>,
    /// The reference first (when the song has one), then the vocal tracks in the order of
    /// the song.
    pub sources: Vec<EarSourceView>,
    /// `EAR_SPEED_LEAST..=EAR_SPEED_MOST` percent.
    pub speed: u8,
    pub focus: EarFocus,
    pub state: EarState,
    /// The part: the loop's range, in ticks; `None` without one.
    pub from: Option<u64>,
    pub to: Option<u64>,
    /// The part is heard, again and again from its head (▶).
    pub playing: bool,
    /// A new number each time the part starts to be heard from its head: the screen's line
    /// counts from when it sees it.
    pub serial: u32,
    /// How long the part lasts as it is heard (at `speed`), in ms; 0 while it is not heard.
    pub heard_ms: u32,
    /// In order of `start`.
    pub notes: Vec<EarNoteView>,
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::{Command, NotesCommand};

    fn both_ways<T>(v: T, json: serde_json::Value)
    where
        T: Serialize + serde::de::DeserializeOwned + PartialEq + std::fmt::Debug,
    {
        assert_eq!(serde_json::to_value(&v).unwrap(), json);
        assert_eq!(serde_json::from_value::<T>(json).unwrap(), v);
    }

    #[test]
    fn the_commands() {
        both_ways(
            Command::Notes(NotesCommand::SetEarCopy { on: true }),
            json!({"type": "setEarCopy", "on": true}),
        );
        both_ways(
            Command::Notes(NotesCommand::SetEarSource {
                source: EarSource::Reference,
            }),
            json!({"type": "setEarSource", "source": {"kind": "reference"}}),
        );
        both_ways(
            Command::Notes(NotesCommand::SetEarSource {
                source: EarSource::Track { id: 4 },
            }),
            json!({"type": "setEarSource", "source": {"kind": "track", "id": 4}}),
        );
        both_ways(
            Command::Notes(NotesCommand::SetEarSpeed { percent: 60 }),
            json!({"type": "setEarSpeed", "percent": 60}),
        );
        both_ways(
            Command::Notes(NotesCommand::SetEarFocus {
                focus: EarFocus::Low,
            }),
            json!({"type": "setEarFocus", "focus": "low"}),
        );
        both_ways(
            Command::Notes(NotesCommand::PlayEarCopy { on: false }),
            json!({"type": "playEarCopy", "on": false}),
        );
    }

    #[test]
    fn the_view() {
        both_ways(
            EarCopyView {
                source: Some(EarSource::Track { id: 2 }),
                sources: vec![
                    EarSourceView {
                        source: EarSource::Reference,
                        name: "好きな曲.mp3".into(),
                    },
                    EarSourceView {
                        source: EarSource::Track { id: 2 },
                        name: "ボーカル".into(),
                    },
                ],
                speed: 75,
                focus: EarFocus::Middle,
                state: EarState::Ready,
                from: Some(7680),
                to: Some(23_040),
                playing: true,
                serial: 3,
                heard_ms: 10_667,
                notes: vec![EarNoteView {
                    start: 7700,
                    end: 8600,
                    cents: 6403,
                }],
            },
            json!({
                "source": {"kind": "track", "id": 2},
                "sources": [
                    {"source": {"kind": "reference"}, "name": "好きな曲.mp3"},
                    {"source": {"kind": "track", "id": 2}, "name": "ボーカル"},
                ],
                "speed": 75, "focus": "middle", "state": "ready",
                "from": 7680, "to": 23040, "playing": true, "serial": 3, "heardMs": 10667,
                "notes": [{"start": 7700, "end": 8600, "cents": 6403}],
            }),
        );
        for (state, name) in [
            (EarState::NoSource, "noSource"),
            (EarState::NoRange, "noRange"),
            (EarState::TooLong, "tooLong"),
            (EarState::NoOutput, "noOutput"),
            (EarState::Finding, "finding"),
            (EarState::Unreadable, "unreadable"),
        ] {
            both_ways(state, json!(name));
        }
        both_ways(EarFocus::All, json!("all"));
    }
}
