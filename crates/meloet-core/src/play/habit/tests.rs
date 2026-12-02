use meloet_model::edit::{NewTake, add_recording};
use meloet_model::notes::song_notes;
use meloet_model::{ClipId, Note};
use meloet_protocol::{Command, NotesCommand, QuantizeAlign, SongCommand, StatusMessage, StepName};

use super::super::tests::{cmd, ready};
use crate::state::Model;

const Q: u64 = meloet_model::TICKS_PER_QUARTER;
const BAR: u64 = 4 * Q;

/// Four bars on the first track, shown in the piano roll: a note on beat 2 of every bar (late
/// by 80, 80, 80 and 120) and four notes at heads of bars (10 early, on it, 10 late, on it).
fn song() -> (Model, ClipId) {
    let mut m = ready();
    let mut song = m.play().song().clone();
    let track = song.doc.tracks[0].id;
    let ones = [BAR - 10, BAR, 2 * BAR + 10, 3 * BAR];
    let twos = [Q + 80, BAR + Q + 80, 2 * BAR + Q + 80, 3 * BAR + Q + 120];
    let mut notes: Vec<Note> = (ones.iter().chain(&twos))
        .map(|&start| Note {
            start,
            length: 100,
            key: 60,
            velocity: 100,
            from: None,
            made: meloet_model::Made::Person,
        })
        .collect();
    notes.sort_by_key(|n| n.start);
    let take = NewTake {
        origin: 0,
        length: 5 * BAR,
        notes,
        controls: Vec::new(),
    };
    let (e, added) = add_recording(&song.doc, track, vec![take], 0).unwrap();
    song.doc = e.doc;
    m.play_mut().replace_song(song, false, &mut Vec::new());
    m.play_mut().piano_roll = Some(added.clip);
    (m, added.clip)
}

fn starts(m: &Model, clip: ClipId) -> Vec<u64> {
    let (_, c) = m.play().song().doc.clip(clip).unwrap();
    song_notes(c).iter().map(|n| n.start).collect()
}

fn quantize(m: &mut Model) {
    let take = m.view().piano_roll.take.unwrap();
    cmd(
        m,
        Command::Notes(NotesCommand::Quantize {
            take,
            notes: vec![],
        }),
    );
}

fn quarters(m: &mut Model) {
    cmd(
        m,
        Command::Notes(NotesCommand::SetQuantize {
            division: 4,
            triplet: false,
            strength: 100,
            swing: 0,
            align: QuantizeAlign::Start,
        }),
    );
}

#[test]
fn the_chart_is_shown_while_the_habit_is_kept() {
    let (mut m, _) = song();
    quarters(&mut m);
    let h = m.view().piano_roll.habit;
    assert_eq!((h.keep, h.chart), (false, None));

    cmd(
        &mut m,
        Command::Notes(NotesCommand::SetKeepHabit { keep: true }),
    );
    assert_eq!(m.view().song.undo_count, 0, "a setting, not a step");
    let h = m.view().piano_roll.habit;
    assert!(h.keep);
    let chart = h.chart.unwrap();
    assert_eq!((chart.bar, chart.beat, chart.step), (7680, 1920, 1920));
    // 96 quarters a minute: a tick is 60 s / 96 / 1920.
    assert_eq!((chart.tick_nanos, chart.min_hits), (325_521, 4));
    let cells: Vec<_> = (chart.cells.iter())
        .map(|c| (c.at, c.hits, c.middle, c.spread, c.kept))
        .collect();
    // Beat 1: as many early as late, no habit. Beat 2: late by 80.
    assert_eq!(cells, [(0, 4, 0, 5, 0), (1920, 4, 80, 10, 80)]);

    // The other settings of the panel leave it on; the chart follows them.
    cmd(
        &mut m,
        Command::Notes(NotesCommand::SetQuantize {
            division: 2,
            triplet: false,
            strength: 100,
            swing: 0,
            align: QuantizeAlign::Start,
        }),
    );
    let h = m.view().piano_roll.habit;
    assert!(h.keep);
    assert_eq!(h.chart.unwrap().step, 3840);

    // No keys clip shown: no chart.
    m.play_mut().piano_roll = None;
    let h = m.view().piano_roll.habit;
    assert_eq!((h.keep, h.chart), (true, None));
}

#[test]
fn a_quantize_that_keeps_the_habit_is_one_step() {
    let (mut m, clip) = song();
    quarters(&mut m);
    cmd(
        &mut m,
        Command::Notes(NotesCommand::SetKeepHabit { keep: true }),
    );
    let before = starts(&m, clip);
    let take = m.view().piano_roll.take.unwrap();
    quantize(&mut m);
    assert_eq!(
        starts(&m, clip),
        [
            Q + 80,
            BAR,
            BAR,
            BAR + Q + 80,
            2 * BAR,
            2 * BAR + Q + 80,
            3 * BAR,
            3 * BAR + Q + 80
        ]
    );
    assert_eq!(m.view().song.undo_count, 1);
    assert_ne!(m.view().piano_roll.take, Some(take), "a new take");
    assert_eq!(m.play().song().doc.clip(clip).unwrap().1.takes.len(), 1);
    let row = m.history_rows(1, 1).pop().unwrap();
    assert_eq!(row.name, StepName::Quantize);
    assert!(matches!(
        (m.view().status.message).unwrap(),
        StatusMessage::Quantized { count: 8, .. }
    ));
    // The chart is still of where the notes were played.
    let chart = m.view().piano_roll.habit.chart.unwrap();
    assert_eq!((chart.cells[1].middle, chart.cells[1].spread), (80, 10));

    // An intent with the old take's id does nothing.
    cmd(
        &mut m,
        Command::Notes(NotesCommand::SetKeepHabit { keep: false }),
    );
    cmd(
        &mut m,
        Command::Notes(NotesCommand::Quantize {
            take,
            notes: vec![],
        }),
    );
    assert_eq!(m.view().song.undo_count, 1);
    // Without the habit, from where the notes were played to the lines.
    quantize(&mut m);
    assert_eq!(starts(&m, clip)[7], 3 * BAR + Q);
    assert_eq!(m.view().song.undo_count, 2);

    cmd(&mut m, Command::Song(SongCommand::Undo));
    cmd(&mut m, Command::Song(SongCommand::Undo));
    assert_eq!(starts(&m, clip), before);
    assert_eq!(m.view().piano_roll.take, Some(take));
}
