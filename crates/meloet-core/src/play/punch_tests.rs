use meloet_protocol::{
    ArrangeCommand, Command, SelectMode, SongCommand, TakeNotes, TickSpan, TransportCommand,
    TransportState,
};

use super::tests::{cmd, event, off, on, ready, record_once, report, started};
use super::*;
use crate::state::{Effect, Model};

const Q: u64 = meloet_model::TICKS_PER_QUARTER;
const BAR: u64 = 4 * Q;

fn ops(effects: &[Effect]) -> Vec<EngineOp> {
    (effects.iter())
        .filter_map(|e| match e {
            Effect::Engine(op) => Some(op.clone()),
            _ => None,
        })
        .collect()
}

fn lives(effects: &[Effect]) -> usize {
    (effects.iter())
        .filter(|e| matches!(e, Effect::LiveNotes(_)))
        .count()
}

fn stop(m: &mut Model, tick: f64, lap: u32) -> Vec<Effect> {
    m.set_now(
        100,
        Some(Heard {
            tick,
            state: TransportState::Recording,
            lap,
        }),
    );
    cmd(m, Command::Transport(TransportCommand::Record));
    report(
        m,
        RecordReport::Stopped {
            t_us: 100,
            tick,
            lap,
        },
    )
}

/// The range is bar 2, and 「パンチ」 is on.
fn punch_bar_two(m: &mut Model) {
    cmd(
        m,
        Command::Transport(TransportCommand::SetPunchRange {
            start: BAR,
            end: 2 * BAR,
        }),
    );
    assert!(m.view().song.punch_on, "a range drawn turns it on");
}

/// A clip over bars 1 to 4: a note held over the start of bar 2, one inside bar 2, one in
/// bar 3.
fn four_bars(m: &mut Model) {
    record_once(
        m,
        &[
            (60, (BAR - 100) as f64, (BAR + 500) as f64),
            (62, (BAR + 1_000) as f64, (BAR + 1_200) as f64),
            (64, (2 * BAR + 100) as f64, (2 * BAR + 300) as f64),
        ],
        (4 * BAR) as f64,
    );
    cmd(m, Command::Transport(TransportCommand::Locate { tick: 0 }));
}

fn spans(m: &Model) -> Vec<(u64, u64, u32, u32)> {
    (m.view().song.tracks[0].clips.iter())
        .map(|c| (c.start, c.end, c.take, c.takes))
        .collect()
}

fn notes_of(m: &Model, take: u32) -> Vec<(u32, u32, u8)> {
    let take = TakeNotes::decode(&m.take_notes(take).unwrap()).unwrap();
    (take.notes.iter())
        .map(|n| (n.start, n.length, n.key))
        .collect()
}

#[test]
fn punch_turned_on_with_no_range_makes_one_and_neither_is_a_step() {
    let m = &mut ready();
    assert_eq!(
        (m.view().song.punch_on, m.view().song.punch_range),
        (false, None)
    );
    cmd(
        m,
        Command::Transport(TransportCommand::Locate { tick: BAR + 700 }),
    );
    cmd(m, Command::Transport(TransportCommand::TogglePunch));
    let two_bars = Some(TickSpan {
        start: BAR,
        end: 3 * BAR,
    });
    assert_eq!(
        (m.view().song.punch_on, m.view().song.punch_range),
        (true, two_bars),
        "2 bars from the bar of the play line"
    );
    // Off keeps the range, and on again does not make another.
    cmd(m, Command::Transport(TransportCommand::TogglePunch));
    cmd(m, Command::Transport(TransportCommand::Locate { tick: 0 }));
    assert_eq!(
        (m.view().song.punch_on, m.view().song.punch_range),
        (false, two_bars)
    );
    cmd(m, Command::Transport(TransportCommand::TogglePunch));
    assert_eq!(m.view().song.punch_range, two_bars);

    let drawn = TickSpan {
        start: 480,
        end: 2 * BAR + 480,
    };
    cmd(
        m,
        Command::Transport(TransportCommand::SetPunchRange {
            start: drawn.start,
            end: drawn.end,
        }),
    );
    assert_eq!(m.view().song.punch_range, Some(drawn));
    for (start, end) in [(BAR, BAR), (2 * BAR, BAR)] {
        cmd(
            m,
            Command::Transport(TransportCommand::SetPunchRange { start, end }),
        );
        assert_eq!(m.view().song.punch_range, Some(drawn), "an empty range");
    }
    assert_eq!(m.view().song.undo_count, 0);
    // The song keeps them, so its file needs writing again (as the monitor's effects).
    assert!(m.play().has_unsaved_changes());
}

#[test]
fn punch_that_changes_nothing_leaves_the_song_saved() {
    let m = &mut ready();
    cmd(
        m,
        Command::Transport(TransportCommand::SetPunchRange {
            start: BAR,
            end: BAR,
        }),
    );
    assert!(!m.play().has_unsaved_changes(), "an empty range");
    cmd(
        m,
        Command::Transport(TransportCommand::SetPunchRange {
            start: BAR,
            end: 2 * BAR,
        }),
    );
    assert!(m.play().has_unsaved_changes());
}

#[test]
fn punch_turned_on_with_clips_selected_takes_their_span() {
    let m = &mut ready();
    record_once(m, &[(60, 10.0, 90.0)], (2 * BAR + 40) as f64);
    let clip = m.view().song.tracks[0].clips[0].clone();
    cmd(
        m,
        Command::Arrange(ArrangeCommand::SelectClips {
            clips: vec![clip.id],
            mode: SelectMode::Replace,
        }),
    );
    cmd(m, Command::Transport(TransportCommand::TogglePunch));
    assert_eq!(
        m.view().song.punch_range,
        Some(TickSpan {
            start: clip.start,
            end: clip.end
        })
    );
}

#[test]
fn the_range_and_the_switch_wait_while_recording() {
    let m = &mut ready();
    cmd(
        m,
        Command::Transport(TransportCommand::SetCountIn { bars: 0 }),
    );
    cmd(m, Command::Transport(TransportCommand::Record));
    started(m);
    cmd(m, Command::Transport(TransportCommand::TogglePunch));
    cmd(
        m,
        Command::Transport(TransportCommand::SetPunchRange { start: 0, end: BAR }),
    );
    assert_eq!(
        (m.view().song.punch_on, m.view().song.punch_range),
        (false, None)
    );
}

#[test]
fn a_punch_cuts_the_clip_at_the_range_and_fills_it_as_one_step() {
    let m = &mut ready();
    four_bars(m);
    let whole = m.view().song.tracks[0].clips[0].clone();
    assert_eq!(spans(m), [(0, 4 * BAR, 1, 1)]);
    punch_bar_two(m);
    let steps = m.view().song.undo_count;

    let said = ops(&cmd(m, Command::Transport(TransportCommand::Record)));
    assert_eq!(
        said,
        [
            EngineOp::RecordRange {
                start: BAR,
                end: 2 * BAR
            },
            EngineOp::Record {
                from: 0,
                count_in_beats: 0,
                muted: [0].into_iter().collect()
            }
        ]
    );
    started(m);
    let (a, b) = (BAR as f64, (2 * BAR) as f64);
    // Before the range: not shown and not kept, however long it is held.
    assert_eq!(lives(&event(m, on(48), 1, a - 2_000.0, 0)), 0);
    assert_eq!(lives(&event(m, on(50), 2, a - 100.0, 0)), 0);
    // Exactly on the start: inside.
    assert_eq!(lives(&event(m, on(72), 3, a, 0)), 1);
    event(m, off(48), 4, a + 200.0, 0);
    event(m, off(50), 5, a + 300.0, 0);
    event(m, off(72), 6, a + 400.0, 0);
    // Held over the end: cut there.
    assert_eq!(lives(&event(m, on(76), 7, b - 1.0, 0)), 1);
    // Exactly on the end: outside.
    assert_eq!(lives(&event(m, on(77), 8, b, 0)), 0);
    event(m, off(76), 9, b + 500.0, 0);
    event(m, off(77), 10, b + 600.0, 0);
    stop(m, b + BAR as f64, 0);

    assert_eq!(m.view().song.undo_count, steps + 1, "one step");
    assert_eq!(
        spans(m),
        [
            (0, BAR, 1, 1),
            (BAR, 2 * BAR, 2, 2),
            (2 * BAR, 4 * BAR, 1, 1)
        ]
    );
    let clips = m.view().song.tracks[0].clips.clone();
    assert_eq!(clips[0].id, whole.id);
    // The key pressed just before the range and held into it starts with it.
    assert_eq!(
        notes_of(m, clips[1].take_id),
        [(0, 300, 50), (0, 400, 72), (BAR as u32 - 1, 1, 76)]
    );
    // Outside the range: the note held over the cut ends there, as when a clip is cut (the
    // take keeps the notes past the clip's end, trimmed off).
    assert_eq!(
        notes_of(m, clips[0].take_id)[0],
        (BAR as u32 - 100, 100, 60)
    );
    assert_eq!(clips[2].take_id, whole.take_id);
    assert_eq!(m.view().arrange.selected_clip, Some(clips[1].id));

    cmd(m, Command::Song(SongCommand::Undo));
    let back = m.view().song.tracks[0].clips.clone();
    assert_eq!(spans(m), [(0, 4 * BAR, 1, 1)]);
    assert_eq!((back[0].id, back[0].take_id), (whole.id, whole.take_id));
    cmd(m, Command::Song(SongCommand::Redo));
    assert_eq!(m.view().song.tracks[0].clips, clips);
}

#[test]
fn a_punch_with_nothing_played_inside_changes_nothing() {
    let m = &mut ready();
    four_bars(m);
    punch_bar_two(m);
    let before = m.view().song.clone();
    cmd(m, Command::Transport(TransportCommand::Record));
    started(m);
    event(m, on(60), 1, 500.0, 0);
    event(m, off(60), 2, 900.0, 0);
    event(m, on(61), 3, (2 * BAR + 5) as f64, 0);
    event(m, off(61), 4, (2 * BAR + 50) as f64, 0);
    stop(m, (3 * BAR) as f64, 0);
    assert_eq!(m.view().song, before);
}

#[test]
fn a_punch_on_an_empty_place_makes_a_clip_of_the_range() {
    let m = &mut ready();
    cmd(
        m,
        Command::Transport(TransportCommand::SetCountIn { bars: 0 }),
    );
    punch_bar_two(m);
    cmd(m, Command::Transport(TransportCommand::Record));
    started(m);
    event(m, on(60), 1, (BAR + 10) as f64, 0);
    // Stopped inside the range with the key down.
    stop(m, (BAR + 700) as f64, 0);
    assert_eq!(spans(m), [(BAR, 2 * BAR, 1, 1)]);
    let clip = &m.view().song.tracks[0].clips[0];
    assert_eq!(notes_of(m, clip.take_id), [(10, 690, 60)]);
}

#[test]
fn with_the_loop_each_pass_inside_the_range_is_a_take_and_nothing_goes_on_top() {
    let m = &mut ready();
    four_bars(m);
    // The loop is bars 1 and 2; the range is bar 2.
    cmd(
        m,
        Command::Transport(TransportCommand::SetLoop {
            from_bar: 1,
            to_bar: 3,
        }),
    );
    cmd(
        m,
        Command::Transport(TransportCommand::SetOverdub { on: true }),
    );
    punch_bar_two(m);
    let steps = m.view().song.undo_count;
    let said = ops(&cmd(m, Command::Transport(TransportCommand::Record)));
    assert!(
        matches!(&said[..], [EngineOp::RecordRange { .. }, EngineOp::Record { muted, .. }]
            if muted.contains(0)),
        "{said:?}"
    );
    started(m);
    assert!(!m.view().transport.recording.unwrap().overdub);
    let lap = |m: &mut Model, lap| {
        report(
            m,
            RecordReport::LapChanged {
                lap,
                frame: 0,
                file_frame: None,
            },
        )
    };
    // Pass 1: only outside the range. Pass 2 and 3: inside.
    event(m, on(40), 1, 100.0, 0);
    event(m, off(40), 2, 200.0, 0);
    lap(m, 1);
    event(m, on(70), 3, (BAR + 10) as f64, 1);
    event(m, off(70), 4, (BAR + 20) as f64, 1);
    lap(m, 2);
    event(m, on(71), 5, (BAR + 30) as f64, 2);
    event(m, off(71), 6, (BAR + 40) as f64, 2);
    assert_eq!(m.view().song.undo_count, steps, "nothing until the stop");
    stop(m, (BAR + 50) as f64, 2);

    assert_eq!(m.view().song.undo_count, steps + 1);
    // What bar 2 held, and a take for each pass played inside it.
    assert_eq!(
        spans(m),
        [
            (0, BAR, 1, 1),
            (BAR, 2 * BAR, 3, 3),
            (2 * BAR, 4 * BAR, 1, 1)
        ]
    );
    let clip = m.view().song.tracks[0].clips[1].clone();
    assert_eq!(notes_of(m, clip.take_id), [(30, 10, 71)]);
    cmd(m, Command::Song(SongCommand::Undo));
    assert_eq!(spans(m), [(0, 4 * BAR, 1, 1)]);
}

#[test]
fn a_range_the_loop_never_comes_to_keeps_nothing() {
    let m = &mut ready();
    four_bars(m);
    cmd(
        m,
        Command::Transport(TransportCommand::SetLoop {
            from_bar: 3,
            to_bar: 4,
        }),
    );
    punch_bar_two(m);
    let before = m.view().song.clone();
    cmd(m, Command::Transport(TransportCommand::Record));
    started(m);
    assert_eq!(lives(&event(m, on(60), 1, (2 * BAR + 10) as f64, 0)), 0);
    event(m, off(60), 2, (2 * BAR + 90) as f64, 0);
    stop(m, (2 * BAR + 500) as f64, 0);
    assert_eq!(m.view().song, before);
}

#[test]
fn without_punch_the_range_does_nothing() {
    let m = &mut ready();
    cmd(
        m,
        Command::Transport(TransportCommand::SetPunchRange {
            start: BAR,
            end: 2 * BAR,
        }),
    );
    cmd(m, Command::Transport(TransportCommand::TogglePunch));
    assert!(!m.view().song.punch_on);
    let effects = record_once(m, &[(60, 10.0, 90.0)], 500.0);
    assert!(
        !ops(&effects)
            .iter()
            .any(|op| matches!(op, EngineOp::RecordRange { .. }))
    );
    assert_eq!(spans(m), [(0, 500, 1, 1)]);
}
