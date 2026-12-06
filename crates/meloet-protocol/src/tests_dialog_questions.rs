//! The shapes protocol 39 added: the song dialog that asks, right
//! after "戻さない", whether the recovery file goes too; the export dialog asks before it
//! writes over files that are there already; the kind of the clips the clipboard holds. And
//! the song dialog of protocol 49 that asks before a song is written over.

use serde_json::{Value, json};

use super::*;

fn both_ways<T>(v: T, json: Value)
where
    T: serde::Serialize + serde::de::DeserializeOwned + PartialEq + std::fmt::Debug,
{
    assert_eq!(serde_json::to_value(&v).unwrap(), json);
    assert_eq!(serde_json::from_value::<T>(json).unwrap(), v);
}

#[test]
fn the_recovery_file_question() {
    both_ways(
        SongDialogView {
            id: 4,
            kind: SongDialogKind::DeleteRecovery,
            title: "はじめての曲".into(),
            previous: false,
        },
        json!({"id": 4, "kind": "deleteRecovery", "title": "はじめての曲", "previous": false}),
    );
    both_ways(
        Command::Song(SongCommand::AnswerSongDialog {
            dialog: 4,
            answer: SongAnswer::Delete,
        }),
        json!({"type": "answerSongDialog", "dialog": 4, "answer": "delete"}),
    );
    both_ways(
        Command::Song(SongCommand::AnswerSongDialog {
            dialog: 4,
            answer: SongAnswer::Keep,
        }),
        json!({"type": "answerSongDialog", "dialog": 4, "answer": "keep"}),
    );
}

/// Protocol 49: a save into the place of a song that is there asks first.
#[test]
fn the_question_before_writing_over_a_song() {
    both_ways(
        SongDialogView {
            id: 5,
            kind: SongDialogKind::Overwrite,
            title: "夏の曲".into(),
            previous: false,
        },
        json!({"id": 5, "kind": "overwrite", "title": "夏の曲", "previous": false}),
    );
    both_ways(
        Command::Song(SongCommand::AnswerSongDialog {
            dialog: 5,
            answer: SongAnswer::Overwrite,
        }),
        json!({"type": "answerSongDialog", "dialog": 5, "answer": "overwrite"}),
    );
}

#[test]
fn the_question_before_writing_over() {
    both_ways(
        ExportReplace {
            count: 1,
            file: "はじめての曲.wav".into(),
        },
        json!({"count": 1, "file": "はじめての曲.wav"}),
    );
    both_ways(
        ExportReplace {
            count: 3,
            file: "ピアノ.wav".into(),
        },
        json!({"count": 3, "file": "ピアノ.wav"}),
    );
}

#[test]
fn the_clipboard_kind() {
    both_ways(
        ArrangeView {
            clipboard_clips: 2,
            clipboard_kind: Some(ClipKind::Vocal),
            ..ArrangeView::default()
        },
        json!({"selectedClips": [], "selectedClip": null, "pianoRollClip": null,
               "clipboardClips": 2, "clipboardKind": "vocal", "tallTrack": null}),
    );
    both_ways(ClipKind::Keys, json!("keys"));
}
