//! MIDI files brought in from the screen (`SongCommand::ImportMidi`, a MIDI file
//! dropped on the window) and the question about the file's tempo and meter.

use serde::{Deserialize, Serialize};

/// 「テンポと拍子」 of a MIDI file being brought in, asked only when they differ from the
/// song's where the file goes. The file is not in the song while this is up.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct MidiAskView {
    /// New for every question; `SongCommand::AnswerMidiImport` names it.
    pub id: u32,
    /// The file's name, without its folder.
    pub file: String,
    /// The tempo and meter the file starts at (120 and 4/4 when it says none).
    pub bpm: f64,
    pub num: u8,
    pub den: u8,
    /// How many times its tempo or meter change after the start.
    pub changes: u32,
    /// The song's where the file goes.
    pub song_bpm: f64,
    pub song_num: u8,
    pub song_den: u8,
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::MidiAskView;
    use crate::{Command, FileDropView, SongCommand, StatusMessage};

    fn both_ways<T>(v: T, json: serde_json::Value)
    where
        T: serde::Serialize + serde::de::DeserializeOwned + PartialEq + std::fmt::Debug,
    {
        assert_eq!(serde_json::to_value(&v).unwrap(), json);
        assert_eq!(serde_json::from_value::<T>(json).unwrap(), v);
    }

    #[test]
    fn the_commands_the_question_and_the_notices() {
        both_ways(
            Command::Song(SongCommand::ImportMidi),
            json!({"type": "importMidi"}),
        );
        both_ways(
            Command::Song(SongCommand::AnswerMidiImport {
                ask: 3,
                take_timeline: true,
            }),
            json!({"type": "answerMidiImport", "ask": 3, "takeTimeline": true}),
        );
        both_ways(
            Command::Song(SongCommand::CancelMidiImport),
            json!({"type": "cancelMidiImport"}),
        );
        both_ways(
            MidiAskView {
                id: 3,
                file: "song.mid".into(),
                bpm: 96.5,
                num: 3,
                den: 4,
                changes: 2,
                song_bpm: 120.0,
                song_num: 4,
                song_den: 4,
            },
            json!({
                "id": 3, "file": "song.mid", "bpm": 96.5, "num": 3, "den": 4, "changes": 2,
                "songBpm": 120.0, "songNum": 4, "songDen": 4,
            }),
        );
        both_ways(
            StatusMessage::MidiImported {
                file: "a.mid".into(),
                tracks: 4,
                notes: 812,
            },
            json!({"id": "midiImported", "file": "a.mid", "tracks": 4, "notes": 812}),
        );
        both_ways(
            StatusMessage::MidiUnreadable {
                file: "a.mid".into(),
            },
            json!({"id": "midiUnreadable", "file": "a.mid"}),
        );
        both_ways(
            StatusMessage::MidiNoNotes {
                file: "a.mid".into(),
            },
            json!({"id": "midiNoNotes", "file": "a.mid"}),
        );
        both_ways(
            StatusMessage::MidiTooManyNotes {
                file: "a.mid".into(),
                max: 50_000,
            },
            json!({"id": "midiTooManyNotes", "file": "a.mid", "max": 50_000}),
        );
        both_ways(StatusMessage::MidiDragging, json!({"id": "midiDragging"}));
        both_ways(
            StatusMessage::MidiManyDragging,
            json!({"id": "midiManyDragging"}),
        );
    }

    #[test]
    fn a_midi_file_a_plugin_dragged_out_and_where_it_goes() {
        both_ways(
            crate::Event::PluginDrop { drop: 4 },
            json!({"type": "pluginDrop", "drop": 4}),
        );
        both_ways(
            Command::Plugins(crate::PluginsCommand::PlacePluginDrop {
                drop: 4,
                track: Some(7),
                tick: 3840,
            }),
            json!({"type": "placePluginDrop", "drop": 4, "track": 7, "tick": 3840}),
        );
    }

    #[test]
    fn a_drop_view_of_before_reads_with_no_midi_files() {
        let old = json!({"name": "a.wav", "addable": true, "files": 1, "sf2": 0, "audio": 1});
        let view: FileDropView = serde_json::from_value(old).unwrap();
        assert_eq!(view.midi, 0);
    }
}
