use meloet_protocol::{
    ArrangeCommand, Command, IndexRange, NotesCommand, SongCommand, StepName, StepWhat,
    TakeCompareView, TakeNotes, TakePairView, TransportCommand,
};

use crate::play::tests::{cmd, ready, record_once};
use crate::state::Model;

const Q: f64 = meloet_model::TICKS_PER_QUARTER as f64;

fn clip(m: &Model) -> meloet_protocol::ClipView {
    m.view().song.tracks[0].clips[0].clone()
}

fn notes(m: &Model, take: u32) -> Vec<(u32, u8)> {
    let take = TakeNotes::decode(&m.take_notes(take).unwrap()).unwrap();
    take.notes.iter().map(|n| (n.start, n.key)).collect()
}

fn compare(m: &Model) -> Option<TakeCompareView> {
    m.view().piano_roll.compare
}

/// One clip of three takes of the same phrase, the third shown: take 1 is the phrase, take 2
/// plays the second note late and a wrong third note, take 3 leaves the second note out.
fn three_takes() -> Model {
    let mut m = ready();
    let phrase = |second: Option<f64>, third: u8| {
        let mut notes = vec![(60, 10.0, 400.0)];
        if let Some(at) = second {
            notes.push((62, at, at + 400.0));
        }
        notes.push((third, 2.0 * Q, 2.0 * Q + 400.0));
        notes
    };
    for notes in [
        phrase(Some(Q), 64),
        phrase(Some(Q + 200.0), 65),
        phrase(None, 64),
    ] {
        cmd(
            &mut m,
            Command::Transport(TransportCommand::Locate { tick: 0 }),
        );
        record_once(&mut m, &notes, 3.0 * Q);
    }
    let c = clip(&m);
    assert_eq!((c.take, c.takes), (3, 3));
    assert_eq!(m.view().arrange.piano_roll_clip, Some(c.id));
    m
}

#[test]
fn comparing_shows_what_differs_and_is_not_a_step() {
    let m = &mut three_takes();
    let c = clip(m);
    let steps = m.view().song.undo_count;
    assert_eq!(compare(m), None);
    cmd(
        m,
        Command::Notes(NotesCommand::CompareTake {
            clip: c.id,
            number: Some(2),
        }),
    );
    let got = compare(m).unwrap();
    assert_eq!(got.number, 2);
    assert_eq!(got.offset, 0);
    assert_ne!(got.other, c.take_id);
    // Take 2 has the second note (only there) and key 65 for 64.
    assert_eq!(notes(m, got.other)[1].1, 62);
    assert_eq!(got.only_theirs, [1, 2]);
    assert_eq!(got.only_mine, [1]);
    assert_eq!(got.changed, []);
    assert_eq!(m.view().song.undo_count, steps);
    assert_eq!(clip(m), c);

    // Its own number, a number it does not have, and another clip: nothing to compare.
    for number in [3, 0, 4] {
        cmd(
            m,
            Command::Notes(NotesCommand::CompareTake {
                clip: c.id,
                number: Some(number),
            }),
        );
        assert_eq!(compare(m), None, "{number}");
    }
    cmd(
        m,
        Command::Notes(NotesCommand::CompareTake {
            clip: c.id + 1000,
            number: Some(1),
        }),
    );
    assert_eq!(compare(m), None);

    cmd(
        m,
        Command::Notes(NotesCommand::CompareTake {
            clip: c.id,
            number: Some(1),
        }),
    );
    assert_eq!(compare(m).unwrap().only_theirs, [1]);
    cmd(
        m,
        Command::Notes(NotesCommand::CompareTake {
            clip: c.id,
            number: None,
        }),
    );
    assert_eq!(compare(m), None);
}

#[test]
fn a_late_note_is_a_changed_pair() {
    let m = &mut three_takes();
    let c = clip(m);
    cmd(
        m,
        Command::Arrange(ArrangeCommand::StepTake {
            delta: 1,
            clip: None,
        }),
    );
    assert_eq!(clip(m).take, 1);
    cmd(
        m,
        Command::Notes(NotesCommand::CompareTake {
            clip: c.id,
            number: Some(2),
        }),
    );
    let got = compare(m).unwrap();
    assert_eq!(
        got.changed,
        [TakePairView {
            mine: 1,
            theirs: 1,
            moved: true,
            velocity: false
        }]
    );
    assert_eq!((got.only_mine, got.only_theirs), (vec![2], vec![2]));
}

#[test]
fn taking_is_one_step_with_a_new_take_in_place() {
    let m = &mut three_takes();
    let c = clip(m);
    cmd(
        m,
        Command::Notes(NotesCommand::CompareTake {
            clip: c.id,
            number: Some(1),
        }),
    );
    let other = compare(m).unwrap().other;
    let steps = m.view().song.undo_count;
    cmd(
        m,
        Command::Notes(NotesCommand::TakeFromTake {
            take: c.take_id,
            other,
            mine: vec![],
            theirs: vec![1],
        }),
    );
    let after = clip(m);
    assert_eq!(m.view().song.undo_count, steps + 1);
    assert_eq!((after.take, after.takes), (3, 3));
    assert_ne!(after.take_id, c.take_id);
    assert_eq!(notes(m, after.take_id), notes(m, other));
    assert_eq!(
        m.view().piano_roll.selected_notes,
        [IndexRange { start: 1, end: 2 }]
    );
    // Still compared with take 1, and nothing differs any more.
    let now = compare(m).unwrap();
    assert_eq!(now.other, other);
    assert!(now.only_mine.is_empty() && now.only_theirs.is_empty() && now.changed.is_empty());
    let total = m.view().history.current;
    let row = m.history_rows(total, total)[0].clone();
    assert_eq!(row.name, StepName::TakeFromTake);
    assert_eq!(row.what, StepWhat::Note { key: 62 });

    // An intent aimed at the take from before does nothing.
    cmd(
        m,
        Command::Notes(NotesCommand::TakeFromTake {
            take: c.take_id,
            other,
            mine: vec![0],
            theirs: vec![],
        }),
    );
    assert_eq!(m.view().song.undo_count, steps + 1);

    cmd(m, Command::Song(SongCommand::Undo));
    assert_eq!(clip(m), c);
    assert_eq!(compare(m).unwrap().only_theirs, [1]);
    cmd(m, Command::Song(SongCommand::Redo));
    assert_eq!(clip(m).take_id, after.take_id);
}

#[test]
fn taking_from_what_is_not_a_take_of_the_clip_does_nothing() {
    let m = &mut three_takes();
    let c = clip(m);
    let steps = m.view().song.undo_count;
    for (other, mine, theirs) in [
        (9999, vec![0], vec![]),
        (c.take_id, vec![0], vec![]),
        (c.take_id - 1, vec![99], vec![]),
        (c.take_id - 1, vec![], vec![99]),
        (c.take_id - 1, vec![], vec![]),
    ] {
        cmd(
            m,
            Command::Notes(NotesCommand::TakeFromTake {
                take: c.take_id,
                other,
                mine,
                theirs,
            }),
        );
        assert_eq!(m.view().song.undo_count, steps);
        assert_eq!(clip(m), c);
    }
}

#[test]
fn the_middle_is_one_step_and_a_new_take_at_the_end() {
    let m = &mut three_takes();
    let c = clip(m);
    cmd(
        m,
        Command::Notes(NotesCommand::CompareTake {
            clip: c.id,
            number: Some(1),
        }),
    );
    let steps = m.view().song.undo_count;
    cmd(
        m,
        Command::Notes(NotesCommand::MedianTake {
            take: c.take_id,
            numbers: vec![1, 2, 3],
        }),
    );
    let after = clip(m);
    assert_eq!(m.view().song.undo_count, steps + 1);
    assert_eq!((after.take, after.takes), (4, 4));
    // Key 60 in all three, 62 in two (the middle of two starts), 64 in two; 65 in one.
    let got = notes(m, after.take_id);
    let keys: Vec<u8> = got.iter().map(|n| n.1).collect();
    assert_eq!(keys, [60, 62, 64]);
    assert_eq!(got[1].0, Q as u32 + 100);
    assert_eq!(m.view().piano_roll.take, Some(after.take_id));
    assert_eq!(m.view().piano_roll.selected_notes, []);
    assert_eq!(compare(m).unwrap().number, 1);
    let total = m.view().history.current;
    let row = m.history_rows(total, total)[0].clone();
    assert_eq!(row.name, StepName::MedianTake);
    assert_eq!(row.what, StepWhat::Take { number: 4 });

    cmd(m, Command::Song(SongCommand::Undo));
    assert_eq!(clip(m), c);

    // An old take, a number the clip does not have, and one take only.
    for (take, numbers) in [
        (c.take_id - 1, vec![1, 2]),
        (c.take_id, vec![1, 4]),
        (c.take_id, vec![0, 1]),
        (c.take_id, vec![2]),
        (c.take_id, vec![2, 2]),
    ] {
        cmd(
            m,
            Command::Notes(NotesCommand::MedianTake { take, numbers }),
        );
        assert_eq!(clip(m), c);
    }
}

#[test]
fn the_compare_ends_when_its_take_is_shown_or_gone() {
    let m = &mut three_takes();
    let c = clip(m);
    cmd(
        m,
        Command::Notes(NotesCommand::CompareTake {
            clip: c.id,
            number: Some(1),
        }),
    );
    assert!(compare(m).is_some());
    // Take 1 shown: nothing to compare with. Take 2 shown: compared with take 1 again.
    cmd(
        m,
        Command::Arrange(ArrangeCommand::StepTake {
            delta: 1,
            clip: None,
        }),
    );
    assert_eq!(clip(m).take, 1);
    assert_eq!(compare(m), None);
    cmd(
        m,
        Command::Arrange(ArrangeCommand::StepTake {
            delta: 1,
            clip: None,
        }),
    );
    assert_eq!(compare(m).unwrap().number, 1);
    cmd(
        m,
        Command::Arrange(ArrangeCommand::DeleteOtherTakes { clip: c.id }),
    );
    assert_eq!(compare(m), None);
    cmd(m, Command::Song(SongCommand::Undo));
    assert_eq!(compare(m).unwrap().number, 1);
    // Another song: its ids are its own.
    cmd(m, Command::Song(SongCommand::NewSong));
    let dialog = m.view().workspace.song_dialog.unwrap().id;
    cmd(
        m,
        Command::Song(SongCommand::AnswerSongDialog {
            dialog,
            answer: meloet_protocol::SongAnswer::DontSave,
        }),
    );
    assert_eq!(m.view().song.tracks[0].clips.len(), 0);
    assert_eq!(compare(m), None);
}
