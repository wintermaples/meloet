use std::sync::Arc;

use super::*;
use crate::arrange::{ClipEdge, split_clips, trim_clip};
use crate::audio::{AudioId, AudioShape, AudioSource, AudioTake, TrackKind, VocalInput};
use crate::history::History;
use crate::song::{ClipTake, ClipTakes, Song, TakeId};
use crate::{TICKS_PER_QUARTER, TrackId};

const Q: u64 = TICKS_PER_QUARTER;
const BAR: u64 = 4 * Q;
const VOCAL: TrackId = TrackId(2);
const CLIP: ClipId = ClipId(10);

fn db(v: f64) -> ClipGain {
    ClipGain::from_db(v).unwrap()
}

fn pt(tick: u64, v: f64) -> LevelPoint {
    LevelPoint { tick, gain: db(v) }
}

/// The default song with a vocal track (id 2) whose one clip (id 10) lies over bar 2.
fn doc() -> Doc {
    let mut song = Song::new_default();
    let source = Arc::new(AudioSource {
        id: AudioId(11),
        uid: [7; 16],
        file: "歌 11.wav".to_owned(),
        frames: 480_000,
        sample_rate: 48_000,
        channels: 1,
        bits: Some(24),
        sha256: None,
    });
    let clip = Clip {
        id: CLIP,
        name: "歌".to_owned(),
        start: BAR,
        end: 2 * BAR,
        takes: ClipTakes::Vocal {
            takes: vec![ClipTake {
                take: Arc::new(AudioTake {
                    id: TakeId(12),
                    source: source.clone(),
                    first_frame: 0,
                    frames: 96_000,
                    sync: None,
                    fixes: Vec::new(),
                    warp: Vec::new(),
                }),
                offset: 0,
            }],
            shape: AudioShape::RECORDED,
        },
        active: 0,
        comp: Vec::new(),
        level: ClipLevel::NONE,
    };
    let keys = Track::clone(&song.doc.tracks[0]);
    song.doc.tracks.push(Arc::new(Track {
        id: VOCAL,
        kind: TrackKind::Vocal {
            input: VocalInput::Mono1,
        },
        clips: vec![Arc::new(clip)],
        ..keys
    }));
    song.doc.audio = Arc::new(vec![source]);
    song.doc.next_id = 20;
    song.doc
}

fn level(doc: &Doc, clip: ClipId) -> Vec<LevelPoint> {
    doc.clip(clip).unwrap().1.level.points().to_vec()
}

fn with(points: Vec<LevelPoint>) -> Doc {
    even_level(&doc(), CLIP, (BAR, 2 * BAR), points)
        .unwrap()
        .doc
}

#[test]
fn the_line_is_straight_in_db_and_holds_at_its_ends() {
    assert_eq!(level_db_at(&[], 5.0), 0.0);
    let line = [pt(100, -6.0), pt(300, 2.0), pt(400, 2.0)];
    assert_eq!(level_db_at(&line, 0.0), -6.0);
    assert_eq!(level_db_at(&line, 100.0), -6.0);
    assert_eq!(level_db_at(&line, 200.0), -2.0);
    assert_eq!(level_db_at(&line, 250.0), 0.0);
    assert_eq!(level_db_at(&line, 350.0), 2.0);
    assert_eq!(level_db_at(&line, 9_999.0), 2.0);
    assert_eq!(level_db_at(&line, f64::NAN), -6.0);
    assert!(level_is_valid(&line, 400));
    assert!(!level_is_valid(&line, 399));
    assert!(!level_is_valid(&[pt(5, 0.0), pt(5, 1.0)], 10));
    assert_eq!(ClipLevel::new(Vec::new()), ClipLevel::NONE);
    assert_eq!(ClipLevel::new(line.to_vec()).db_at(200.0), -2.0);
}

#[test]
fn a_first_point_comes_with_the_two_ends_at_0_db() {
    let doc = doc();
    let (e, at) = add_level_point(&doc, CLIP, Q, db(3.0)).unwrap();
    assert_eq!(e.step, StepKind::AddLevelPoint { clip: CLIP });
    assert_eq!(at, 1);
    assert_eq!(level(&e.doc, CLIP), [pt(0, 0.0), pt(Q, 3.0), pt(BAR, 0.0)]);
    // One past the clip's end goes on its end, in place of the point there.
    let (e2, at) = add_level_point(&e.doc, CLIP, 10 * BAR, db(-2.0)).unwrap();
    assert_eq!(at, 2);
    assert_eq!(
        level(&e2.doc, CLIP),
        [pt(0, 0.0), pt(Q, 3.0), pt(BAR, -2.0)]
    );
    // The same point again changes nothing.
    assert_eq!(
        add_level_point(&e2.doc, CLIP, Q, db(3.0)).map(|_| ()),
        Err(EditError::Unchanged)
    );
    assert_eq!(
        add_level_point(&doc, ClipId(99), Q, db(3.0)).map(|_| ()),
        Err(EditError::NoSuchClip(ClipId(99)))
    );
}

#[test]
fn a_point_moves_between_its_neighbours() {
    let doc = with(vec![pt(0, 0.0), pt(Q, 3.0), pt(2 * Q, 1.0), pt(BAR, 0.0)]);
    let e = move_level_point(&doc, CLIP, 1, 5 * Q, db(-4.5)).unwrap();
    assert_eq!(e.step, StepKind::MoveLevelPoint { clip: CLIP });
    assert_eq!(level(&e.doc, CLIP)[1], pt(2 * Q - 1, -4.5));
    let e = move_level_point(&doc, CLIP, 0, 7, db(0.5)).unwrap();
    assert_eq!(level(&e.doc, CLIP)[0], pt(7, 0.5));
    let e = move_level_point(&doc, CLIP, 3, 9 * BAR, db(1.0)).unwrap();
    assert_eq!(level(&e.doc, CLIP)[3], pt(BAR, 1.0));
    assert_eq!(
        move_level_point(&doc, CLIP, 1, Q, db(3.0)),
        Err(EditError::Unchanged)
    );
    assert_eq!(
        move_level_point(&doc, CLIP, 4, Q, db(3.0)),
        Err(EditError::NoSuchPoint)
    );
}

#[test]
fn points_go_one_by_one_or_all_at_once() {
    let doc = with(vec![pt(0, 0.0), pt(Q, 3.0)]);
    let e = delete_level_point(&doc, CLIP, 0).unwrap();
    assert_eq!(e.step, StepKind::DeleteLevelPoint { clip: CLIP });
    assert_eq!(level(&e.doc, CLIP), [pt(Q, 3.0)]);
    let e = delete_level_point(&e.doc, CLIP, 0).unwrap();
    assert!(e.doc.clip(CLIP).unwrap().1.level.is_empty());
    assert_eq!(
        delete_level_point(&e.doc, CLIP, 0),
        Err(EditError::NoSuchPoint)
    );
    let e = clear_level(&doc, CLIP).unwrap();
    assert_eq!(e.step, StepKind::ClearLevel { clip: CLIP });
    assert!(e.doc.clip(CLIP).unwrap().1.level.is_empty());
    assert_eq!(clear_level(&e.doc, CLIP), Err(EditError::Unchanged));
}

#[test]
fn an_even_line_is_put_only_on_the_clip_it_was_made_for() {
    let doc = doc();
    let points = vec![pt(0, 2.0), pt(Q, -3.0)];
    let e = even_level(&doc, CLIP, (BAR, 2 * BAR), points.clone()).unwrap();
    assert_eq!(e.step, StepKind::EvenLevel { clip: CLIP });
    assert_eq!(level(&e.doc, CLIP), points);
    assert_eq!(
        even_level(&doc, CLIP, (BAR, 2 * BAR + 1), points.clone()),
        Err(EditError::Unchanged)
    );
    assert_eq!(
        even_level(&e.doc, CLIP, (BAR, 2 * BAR), points.clone()),
        Err(EditError::Unchanged)
    );
    assert_eq!(
        even_level(&doc, CLIP, (BAR, 2 * BAR), vec![pt(BAR + 1, 0.0)]),
        Err(EditError::Unchanged)
    );
    let mut history = History::new();
    let mut now = doc.clone();
    history.apply(&mut now, e);
    assert_eq!(level(&now, CLIP), points);
    assert_eq!(
        history.undo(&mut now),
        Some(StepKind::EvenLevel { clip: CLIP })
    );
    assert_eq!(now, doc);
}

#[test]
fn a_trimmed_clip_keeps_its_line_where_the_song_has_it() {
    let doc = with(vec![pt(0, 0.0), pt(Q, 4.0), pt(3 * Q, -4.0), pt(BAR, 0.0)]);
    // The start a half note later: the line is cut there, at the value it had.
    let e = trim_clip(&doc, CLIP, ClipEdge::Start, 2 * Q as i64).unwrap();
    assert_eq!(
        level(&e.doc, CLIP),
        [pt(0, 0.0), pt(Q, -4.0), pt(2 * Q, 0.0)]
    );
    // The end a quarter note sooner.
    let e = trim_clip(&doc, CLIP, ClipEdge::End, -(Q as i64)).unwrap();
    assert_eq!(
        level(&e.doc, CLIP),
        [pt(0, 0.0), pt(Q, 4.0), pt(3 * Q, -4.0)]
    );
    // Longer at the start: every point moves on with the audio.
    let e = trim_clip(&doc, CLIP, ClipEdge::Start, -(Q as i64)).unwrap();
    assert_eq!(
        level(&e.doc, CLIP),
        [pt(Q, 0.0), pt(2 * Q, 4.0), pt(4 * Q, -4.0), pt(5 * Q, 0.0)]
    );
}

#[test]
fn both_halves_of_a_cut_keep_their_part_of_the_line() {
    let doc = with(vec![pt(0, 0.0), pt(2 * Q, 6.0), pt(BAR, 0.0)]);
    let cut = split_clips(&doc, &[CLIP], BAR + Q).unwrap();
    assert_eq!(level(&cut.edit.doc, CLIP), [pt(0, 0.0), pt(Q, 3.0)]);
    assert_eq!(
        level(&cut.edit.doc, cut.right[0]),
        [pt(0, 3.0), pt(Q, 6.0), pt(3 * Q, 0.0)]
    );
    // A clip without a line gives none to its halves.
    let cut = split_clips(&self::doc(), &[CLIP], BAR + Q).unwrap();
    assert!(cut.edit.doc.clip(cut.right[0]).unwrap().1.level.is_empty());
}

#[test]
fn a_line_turned_backwards_and_lines_joined() {
    let line = ClipLevel::new(vec![pt(0, 1.0), pt(Q, 4.0), pt(BAR, -2.0)]);
    assert_eq!(
        level_mirrored(&line, BAR).points(),
        [pt(0, -2.0), pt(3 * Q, 4.0), pt(BAR, 1.0)]
    );
    assert_eq!(level_mirrored(&ClipLevel::NONE, BAR), ClipLevel::NONE);
    let doc = with(vec![pt(0, 2.0), pt(Q, -3.0)]);
    let with_line = doc.clip(CLIP).unwrap().1.clone();
    let plain = Arc::new(Clip {
        id: ClipId(30),
        start: 3 * BAR,
        end: 4 * BAR,
        level: ClipLevel::NONE,
        ..Clip::clone(&with_line)
    });
    let joined = level_joined(&[with_line.clone(), plain.clone()], BAR);
    assert_eq!(
        joined.points(),
        [pt(0, 2.0), pt(Q, -3.0), pt(2 * BAR, 0.0), pt(3 * BAR, 0.0)]
    );
    assert_eq!(level_joined(&[plain], 0), ClipLevel::NONE);
}

#[test]
fn into_the_volume_lane_the_old_line_moves_by_the_changes_over_the_range_only() {
    use crate::automation::{AutoPoint, AutoTarget, LaneHome, add_lane, even_volume, write_press};
    use crate::mixer::Gain;
    use crate::time::TickRange;
    let place = |db: f64| Gain::from_db(db).position();
    let db_of = |place: f32| Gain::from_position(place).db().unwrap();
    let doc = doc();
    let home = LaneHome::Track(VOCAL);
    // No lane: the fader's value (0 dB) moved, a lane made.
    let range = TickRange::new(BAR, 2 * BAR).unwrap();
    let e = even_volume(&doc, VOCAL, range, &[(BAR + Q, 3.0), (BAR + 2 * Q, -2.0)]).unwrap();
    assert_eq!(e.step, StepKind::EvenLevelVolume { track: VOCAL });
    let lane = e.doc.lane_of(home, AutoTarget::Volume).unwrap();
    assert!((db_of(lane.value_at(BAR + Q).unwrap()) - 3.0).abs() < 0.02);
    assert!((db_of(lane.value_at(BAR + 2 * Q).unwrap()) + 2.0).abs() < 0.02);
    assert!(db_of(lane.value_at(3 * BAR).unwrap()).abs() < 0.02);
    assert!(db_of(lane.value_at(0).unwrap()).abs() < 0.02);
    // A lane that moves: its own line under the changes, its point inside the range kept.
    let (with, _) = add_lane(&doc, VOCAL, AutoTarget::Volume, false).unwrap();
    let (with, _) = write_press(&with.doc, VOCAL, AutoTarget::Volume, 0, place(-6.0)).unwrap();
    let (with, _) = write_press(
        &with.doc,
        VOCAL,
        AutoTarget::Volume,
        BAR + 3 * Q,
        place(-12.0),
    )
    .unwrap();
    let old = with.doc.lane_of(home, AutoTarget::Volume).unwrap().clone();
    let e = even_volume(&with.doc, VOCAL, range, &[(BAR, 2.0)]).unwrap();
    let lane = e.doc.lane_of(home, AutoTarget::Volume).unwrap();
    let was = |tick: u64| db_of(old.value_at(tick).unwrap());
    let is = |tick: u64| db_of(lane.value_at(tick).unwrap());
    assert!((is(BAR) - was(BAR) - 2.0).abs() < 0.05);
    assert!((is(BAR + 3 * Q) + 10.0).abs() < 0.05);
    // Outside the range the line is as it was.
    assert!((is(4 * BAR) + 12.0).abs() < 0.05);
    assert!((is(BAR / 2) - was(BAR / 2)).abs() < 0.05);
    assert!(
        lane.points
            .iter()
            .any(|p: &AutoPoint| p.tick == BAR + 3 * Q)
    );
    assert_eq!(
        even_volume(&doc, VOCAL, range, &[]),
        Err(EditError::Unchanged)
    );
}
