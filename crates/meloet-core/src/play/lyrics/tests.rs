use meloet_protocol::{
    Command, SongCommand, StepName, StepWhat, TimelineCommand, TimelineRef, TransportCommand,
    TransportState, WorkspaceCommand,
};

use super::super::tests::{cmd, hear, ready, status};
use super::*;
use crate::state::Model;

const Q: u64 = meloet_model::TICKS_PER_QUARTER;
const BAR: u64 = 4 * Q;

fn lines(m: &Model) -> Vec<(u64, String)> {
    (m.view().timeline.lyrics.iter())
        .map(|l| (l.tick, l.text.clone()))
        .collect()
}

fn id_at(m: &Model, tick: u64) -> u32 {
    (m.view().timeline.lyrics.iter())
        .find(|l| l.tick == tick)
        .unwrap()
        .id
}

fn steps(m: &Model) -> u32 {
    m.view().song.undo_count
}

fn lyric(id: u32) -> Option<TimelineRef> {
    Some(TimelineRef::Lyric { id })
}

fn add(m: &mut Model, tick: u64, text: &str) {
    cmd(
        m,
        Command::Timeline(TimelineCommand::AddLyric {
            tick,
            text: text.into(),
        }),
    );
}

#[test]
fn a_line_goes_to_the_head_of_its_bar_and_is_selected() {
    let m = &mut ready();
    add(m, 2 * BAR + Q + 7, "  あしたのそらへ ");
    assert_eq!(lines(m), [(2 * BAR, "あしたのそらへ".to_owned())]);
    let id = id_at(m, 2 * BAR);
    assert_eq!(m.view().timeline.selected, lyric(id));
    assert_eq!(steps(m), 1);
    // Nothing for an empty text, or where a line is.
    add(m, 0, "   ");
    add(m, 2 * BAR + 3 * Q, "ふたつめ");
    assert_eq!(steps(m), 1);
    assert_eq!(lines(m).len(), 1);
    // Undo takes the line and the selection away; redo brings both back.
    cmd(m, Command::Song(SongCommand::Undo));
    assert!(lines(m).is_empty());
    assert_eq!(m.view().timeline.selected, None);
    cmd(m, Command::Song(SongCommand::Redo));
    assert_eq!(m.view().timeline.selected, lyric(id));
}

#[test]
fn edit_move_and_delete_are_steps() {
    let m = &mut ready();
    add(m, 0, "きみのこえが");
    add(m, BAR, "ほら いま");
    let a = id_at(m, 0);
    let b = id_at(m, BAR);
    cmd(
        m,
        Command::Timeline(TimelineCommand::SetLyric {
            id: a,
            text: "きみのこえがとどくまで".into(),
        }),
    );
    assert_eq!(lines(m)[0].1, "きみのこえがとどくまで");
    assert_eq!(m.view().timeline.selected, lyric(a));
    assert_eq!(steps(m), 3);
    // The same text, or nothing: no step.
    cmd(
        m,
        Command::Timeline(TimelineCommand::SetLyric {
            id: a,
            text: " ".into(),
        }),
    );
    assert_eq!(steps(m), 3);

    cmd(
        m,
        Command::Timeline(TimelineCommand::MoveLyric {
            id: b,
            tick: 3 * BAR + Q,
        }),
    );
    assert_eq!(lines(m)[1], (3 * BAR + Q, "ほら いま".to_owned()));
    assert_eq!(m.view().timeline.selected, lyric(b));
    // Onto the other line: it goes, and undo brings it back.
    cmd(
        m,
        Command::Timeline(TimelineCommand::MoveLyric { id: b, tick: 0 }),
    );
    assert_eq!(lines(m), [(0, "ほら いま".to_owned())]);
    cmd(m, Command::Song(SongCommand::Undo));
    assert_eq!(lines(m).len(), 2);

    cmd(
        m,
        Command::Timeline(TimelineCommand::DeleteTimeline {
            target: TimelineRef::Lyric { id: a },
        }),
    );
    assert_eq!(lines(m), [(3 * BAR + Q, "ほら いま".to_owned())]);
    assert_eq!(steps(m), 5);
    let rows = m.history_rows(0, 10);
    let names: Vec<StepName> = rows.iter().map(|r| r.name.clone()).collect();
    assert_eq!(
        names,
        [
            StepName::WriteLyric,
            StepName::WriteLyric,
            StepName::EditLyric,
            StepName::MoveLyric,
            StepName::DeleteLyric,
        ]
    );
    assert_eq!(
        rows[2].what,
        StepWhat::Renamed {
            from: "きみのこえが".into(),
            to: "きみのこえがとどくまで".into()
        }
    );
    assert_eq!(
        rows[4].what,
        StepWhat::Name {
            name: "きみのこえがとどくまで".into()
        }
    );
}

#[test]
fn a_paste_is_one_step_a_bar_apart() {
    let m = &mut ready();
    add(m, 2 * BAR, "まえから");
    cmd(
        m,
        Command::Timeline(TimelineCommand::PasteLyrics {
            tick: BAR + Q,
            text: "一行目\n\n二行目\n三行目\n".into(),
        }),
    );
    assert_eq!(
        lines(m),
        [
            (BAR, "一行目".to_owned()),
            (2 * BAR, "二行目".to_owned()),
            (3 * BAR, "三行目".to_owned()),
        ]
    );
    assert_eq!(steps(m), 2);
    let rows = m.history_rows(0, 10);
    assert_eq!(rows[1].name, StepName::PasteLyrics);
    assert_eq!(rows[1].what, StepWhat::Lines { count: 3 });
    cmd(m, Command::Song(SongCommand::Undo));
    assert_eq!(lines(m), [(2 * BAR, "まえから".to_owned())]);
    // Past the song's limit: nothing, and the status line says so.
    cmd(
        m,
        Command::Timeline(TimelineCommand::PasteLyrics {
            tick: meloet_model::MAX_TICK,
            text: "a\nb".into(),
        }),
    );
    assert_eq!(status(m), Some(StatusMessage::SongTooLong));
    assert_eq!(lines(m).len(), 1);
}

#[test]
fn nothing_changes_while_counting_in() {
    let m = &mut ready();
    add(m, 0, "いち");
    let id = id_at(m, 0);
    cmd(m, Command::Transport(TransportCommand::Record));
    assert_eq!(m.view().transport.state, TransportState::CountIn);
    let before = lines(m);
    for command in [
        Command::Timeline(TimelineCommand::AddLyric {
            tick: BAR,
            text: "x".into(),
        }),
        Command::Timeline(TimelineCommand::SetLyric {
            id,
            text: "y".into(),
        }),
        Command::Timeline(TimelineCommand::MoveLyric { id, tick: BAR }),
        Command::Timeline(TimelineCommand::PasteLyrics {
            tick: BAR,
            text: "z".into(),
        }),
        Command::Timeline(TimelineCommand::DeleteTimeline {
            target: TimelineRef::Lyric { id },
        }),
    ] {
        cmd(m, command);
    }
    assert_eq!(lines(m), before);
    assert_eq!(steps(m), 1);
}

#[test]
fn the_lane_and_the_strip_follow_the_settings_and_the_transport() {
    let m = &mut ready();
    let layout = |m: &Model| m.view().workspace.layout;
    assert!(!layout(m).lyrics_lane);
    cmd(
        m,
        Command::Workspace(WorkspaceCommand::SetLyricsLane { on: true }),
    );
    assert!(layout(m).lyrics_lane);
    assert!(m.view().workspace.lyrics_lane);
    cmd(
        m,
        Command::Workspace(WorkspaceCommand::SetLyricsLane { on: false }),
    );
    add(m, 0, "いち");
    assert!(layout(m).lyrics_lane, "the song has a line");
    assert!(!layout(m).lyrics_strip, "not while stopped");
    let height = layout(m).arrange_height;
    cmd(m, Command::Transport(TransportCommand::PlayStop));
    hear(m, 1, 10.0, TransportState::Playing, 0);
    assert_eq!(m.view().transport.state, TransportState::Playing);
    assert!(layout(m).lyrics_strip);
    assert_eq!(layout(m).arrange_height, height - 24.0);
    cmd(
        m,
        Command::Workspace(WorkspaceCommand::SetLyricsBig { on: false }),
    );
    assert!(!m.view().workspace.lyrics_big);
    assert!(!layout(m).lyrics_strip);
    assert_eq!(layout(m).arrange_height, height);
}
