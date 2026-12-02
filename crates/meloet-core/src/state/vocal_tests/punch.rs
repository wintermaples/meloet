//! 「パンチ」 on vocal tracks (spec 3, V4). At 96 a bar is 2.5 s, 120000 frames; the song
//! rolls 12000 frames into the file (`record_vocals`).

use super::*;
use meloet_protocol::SongCommand;
use meloet_protocol::TracksCommand;
use meloet_protocol::TransportCommand;

const BAR: u64 = 4 * Q;

fn stop(m: &mut Model, tick: f64, frames: u64) -> Vec<Effect> {
    cmd(m, Command::Transport(TransportCommand::PlayStop));
    let mut effects = m.handle(Input::Record(RecordReport::Stopped {
        t_us: 1,
        tick,
        lap: 0,
    }));
    effects.extend(m.handle(written(frames)));
    effects
}

/// Only the vocal track, with a clip of four bars, the range on bar 2 and 「パンチ」 on.
fn sung_four_bars() -> (Model, u32) {
    let (mut m, id) = with_vocal(1);
    cmd(
        &mut m,
        Command::Tracks(TracksCommand::DeleteTrack { track: 1 }),
    );
    record_vocals(&mut m);
    stop(&mut m, (4 * BAR) as f64, 500_000);
    cmd(
        &mut m,
        Command::Transport(TransportCommand::Locate { tick: 0 }),
    );
    cmd(
        &mut m,
        Command::Transport(TransportCommand::SetPunchRange {
            start: BAR,
            end: 2 * BAR,
        }),
    );
    (m, id)
}

/// The clips of the track: start, end, the shown take's number, and for each take the
/// file, the first frame and the frames.
type Shape = Vec<(u64, u64, usize, Vec<(u32, u64, u64)>)>;

fn shape(m: &Model, id: u32) -> Shape {
    let doc = &m.play.song().doc;
    (doc.track(TrackId(id)).unwrap().clips.iter())
        .map(|c| {
            let takes = (c.takes.vocal().iter())
                .map(|t| (t.take.source.id.0, t.take.first_frame, t.take.frames))
                .collect();
            (c.start, c.end, c.active, takes)
        })
        .collect()
}

#[test]
fn a_punch_keeps_only_what_was_sung_inside_the_range() {
    let (mut m, id) = sung_four_bars();
    let before = shape(&m, id);
    let old = before[0].3[0];
    assert_eq!(before, [(0, 4 * BAR, 0, vec![(old.0, 12_000, 480_000)])]);
    let steps = m.view().song.undo_count;
    let whole = m.play.song().doc.clone();

    let effects = record_vocals(&mut m);
    let at = |op: fn(&EngineOp) -> bool| {
        (effects.iter()).position(|e| matches!(e, Effect::Engine(e) if op(e)))
    };
    let range = at(
        |e| matches!(e, EngineOp::RecordRange { start, end } if (*start, *end) == (BAR, 2 * BAR)),
    );
    let record = at(|e| matches!(e, EngineOp::Record { .. }));
    assert!(range.is_some() && range < record, "{effects:?}");
    // The note about the recording says the range: a recording kept after meloet ended
    // while it went on is cut the same way.
    assert_eq!(m.play.noted_vocals().unwrap().punch, Some((BAR, 2 * BAR)));

    // Sung from the song's start to the middle of bar 3: the file holds all of it.
    stop(&mut m, (2 * BAR + 2 * Q) as f64, 400_000);
    assert_eq!(m.view().song.undo_count, steps + 1, "one step");
    let after = shape(&m, id);
    let new = after[1].3[1].0;
    assert_ne!(new, old.0);
    assert_eq!(
        after,
        [
            (0, BAR, 0, vec![(old.0, 12_000, 480_000)]),
            // Bar 2 of the new file is frames 132000 to 252000.
            (
                BAR,
                2 * BAR,
                1,
                vec![(old.0, 12_000, 480_000), (new, 132_000, 120_000)]
            ),
            (2 * BAR, 4 * BAR, 0, vec![(old.0, 12_000, 480_000)]),
        ]
    );
    let frames = m.play.song().doc.audio.iter().map(|a| a.frames);
    assert_eq!(frames.collect::<Vec<_>>(), [500_000, 400_000]);

    cmd(&mut m, Command::Song(SongCommand::Undo));
    let doc = &m.play.song().doc;
    assert_eq!((&doc.tracks, &doc.audio), (&whole.tracks, &whole.audio));
}

#[test]
fn a_punch_stopped_inside_the_range_still_fills_it() {
    let (mut m, id) = sung_four_bars();
    record_vocals(&mut m);
    stop(&mut m, (BAR + 2 * Q) as f64, 400_000);
    let after = shape(&m, id);
    assert_eq!(after.len(), 3);
    let (start, end, active, takes) = &after[1];
    assert_eq!((*start, *end, *active), (BAR, 2 * BAR, 1));
    assert_eq!((takes[1].1, takes[1].2), (132_000, 60_000));
}

#[test]
fn a_punch_stopped_before_the_range_keeps_nothing() {
    let (mut m, id) = sung_four_bars();
    let before = m.view().song.clone();
    record_vocals(&mut m);
    let effects = stop(&mut m, (BAR - 1) as f64, 100_000);
    assert!(
        (effects.iter()).any(|e| matches!(e, Effect::DropVocalFiles(files) if files.len() == 1)),
        "{effects:?}"
    );
    assert_eq!(m.view().song, before);
    assert_eq!(shape(&m, id).len(), 1);
}
