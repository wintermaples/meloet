use meloet_model::chords::add_chord;
use meloet_model::edit::{NewTake, add_recording};
use meloet_model::notes::song_controls;
use meloet_model::song::{CC_SUSTAIN, ControlPoint, ControlValue};
use meloet_model::{Chord, ChordQuality, ClipId, Note};
use meloet_protocol::{
    Command, NotesCommand, PedalSpotKind, SongCommand, StepName, TimelineCommand,
};

use super::super::tests::{cmd, ready};
use crate::state::Model;

const Q: u64 = meloet_model::TICKS_PER_QUARTER;
const BAR: u64 = 4 * Q;

/// Ticks of `ms` at the first song's 96 quarter notes a minute.
fn ms(ms: u64) -> u64 {
    (ms as f64 * 96.0 * Q as f64 / 60_000.0).round() as u64
}

/// Three bars on the first track, shown in the piano roll: C, G and F, each a bar, with the
/// pedal changed 180 ms late at G and 120 ms late at F. `lane`: the chords are on the lane.
fn song(lane: bool) -> (Model, ClipId) {
    let mut m = ready();
    let mut song = m.play().song().clone();
    let track = song.doc.tracks[0].id;
    let chords: [(u64, [u8; 3]); 3] = [
        (0, [48, 52, 55]),
        (BAR, [43, 47, 50]),
        (2 * BAR, [41, 45, 48]),
    ];
    let notes: Vec<Note> = (chords.iter())
        .flat_map(|&(start, keys)| {
            keys.into_iter().map(move |key| Note {
                start,
                length: BAR - ms(30),
                key,
                velocity: 90,
                from: None,
                made: meloet_model::Made::Person,
            })
        })
        .collect();
    let pedal = [
        (ms(100), 127),
        (BAR + ms(180), 0),
        (BAR + ms(330), 127),
        (2 * BAR + ms(120), 0),
        (2 * BAR + ms(300), 127),
        (3 * BAR - ms(100), 0),
    ];
    let take = NewTake {
        origin: 0,
        length: 3 * BAR,
        notes,
        controls: (pedal.iter())
            .map(|&(tick, value)| ControlPoint {
                tick,
                value: ControlValue::Cc {
                    number: CC_SUSTAIN,
                    value,
                },
            })
            .collect(),
    };
    let (e, added) = add_recording(&song.doc, track, vec![take], 0).unwrap();
    song.doc = e.doc;
    if lane {
        for (tick, root) in [(0, 0), (BAR, 7), (2 * BAR, 5)] {
            let chord = Chord::new(root, ChordQuality::Major).unwrap();
            song.doc = add_chord(&song.doc, tick, chord).unwrap().0.doc;
        }
    }
    m.play_mut().replace_song(song, false, &mut Vec::new());
    m.play_mut().piano_roll = Some(added.clip);
    (m, added.clip)
}

fn pedal(m: &Model, clip: ClipId) -> Vec<u64> {
    let (_, c) = m.play().song().doc.clip(clip).unwrap();
    song_controls(c).iter().map(|p| p.tick).collect()
}

#[test]
fn the_spots_are_listed_with_or_without_the_lane() {
    for lane in [true, false] {
        let (m, _) = song(lane);
        let spots = m.view().piano_roll.pedal.spots;
        let seen: Vec<_> = (spots.iter())
            .map(|s| (s.at, s.kind, s.grade, s.late_ms, s.keys.clone()))
            .collect();
        assert_eq!(
            seen,
            [
                (BAR, PedalSpotKind::LateRelease, 2, 180, vec![48, 52]),
                (
                    2 * BAR,
                    PedalSpotKind::LateRelease,
                    1,
                    120,
                    vec![43, 47, 50]
                ),
            ],
            "lane {lane}"
        );
        let release = spots[0].release.unwrap();
        assert_eq!((release.from, release.to), (BAR + ms(180), BAR + ms(20)));
    }
}

#[test]
fn nothing_is_listed_without_a_keys_clip() {
    let (mut m, _) = song(true);
    m.play_mut().piano_roll = None;
    assert!(m.view().piano_roll.pedal.spots.is_empty());
}

#[test]
fn fixing_is_one_step_and_a_new_take() {
    let (mut m, clip) = song(true);
    let before = pedal(&m, clip);
    let take = m.view().piano_roll.take.unwrap();

    // The second spot only: the first stays as played and stays listed.
    cmd(
        &mut m,
        Command::Notes(NotesCommand::FixPedal {
            take,
            spots: vec![1],
        }),
    );
    assert_eq!(m.view().song.undo_count, 1);
    let fixed = m.view().piano_roll.take.unwrap();
    assert_ne!(fixed, take, "a new take");
    assert_eq!(m.play().song().doc.clip(clip).unwrap().1.takes.len(), 1);
    let after = pedal(&m, clip);
    assert_eq!(after[..3], before[..3]);
    assert_eq!(after[3], 2 * BAR + ms(20));
    assert_eq!(after[4], 2 * BAR + ms(300) - (ms(120) - ms(20)));
    let row = m.history_rows(1, 1).pop().unwrap();
    assert_eq!(row.name, StepName::FixPedal);
    let spots = m.view().piano_roll.pedal.spots;
    assert_eq!(spots.len(), 1);
    assert_eq!(spots[0].at, BAR);
    // The moved points are the selection.
    let selected = m.view().piano_roll.selected_controls;
    assert_eq!(
        selected
            .iter()
            .map(|r| (r.start, r.end))
            .collect::<Vec<_>>(),
        [(3, 5)]
    );

    // An intent with the old take's id does nothing; neither does a spot that is not there.
    cmd(
        &mut m,
        Command::Notes(NotesCommand::FixPedal {
            take,
            spots: vec![0],
        }),
    );
    cmd(
        &mut m,
        Command::Notes(NotesCommand::FixPedal {
            take: fixed,
            spots: vec![1],
        }),
    );
    cmd(
        &mut m,
        Command::Notes(NotesCommand::FixPedal {
            take: fixed,
            spots: vec![],
        }),
    );
    assert_eq!(m.view().song.undo_count, 1);
    assert_eq!(pedal(&m, clip), after);

    cmd(
        &mut m,
        Command::Notes(NotesCommand::FixPedal {
            take: fixed,
            spots: vec![0],
        }),
    );
    assert_eq!(m.view().song.undo_count, 2);
    assert!(m.view().piano_roll.pedal.spots.is_empty());

    cmd(&mut m, Command::Song(SongCommand::Undo));
    assert_eq!(pedal(&m, clip), after);
    assert_eq!(m.view().piano_roll.pedal.spots.len(), 1);
    cmd(&mut m, Command::Song(SongCommand::Undo));
    assert_eq!(pedal(&m, clip), before);
    assert_eq!(m.view().piano_roll.take, Some(take));
    assert_eq!(m.view().piano_roll.pedal.spots.len(), 2);
    cmd(&mut m, Command::Song(SongCommand::Redo));
    assert_eq!(pedal(&m, clip), after);
}

#[test]
fn the_list_follows_the_chord_lane() {
    let (mut m, _) = song(true);
    assert_eq!(m.view().piano_roll.pedal.spots.len(), 2);
    // The lane's G moved to the middle of its bar, where nothing is played: no change is
    // played at the bar's head any more.
    let id = m.view().timeline.chords.chords[1].id;
    let tick = BAR + 2 * Q;
    cmd(
        &mut m,
        Command::Timeline(TimelineCommand::MoveChord { id, tick }),
    );
    let spots = m.view().piano_roll.pedal.spots;
    assert_eq!(spots.iter().map(|s| s.at).collect::<Vec<_>>(), [2 * BAR]);
    cmd(&mut m, Command::Song(SongCommand::Undo));
    assert_eq!(m.view().piano_roll.pedal.spots.len(), 2);
}
