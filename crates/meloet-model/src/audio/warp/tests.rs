use std::sync::Arc;

use super::*;
use crate::arrange::split_clips;
use crate::audio::clips::{ImportPlan, ImportedAudio, import_audio};
use crate::audio::follow::FileClock;
use crate::history::History;
use crate::song::Song;
use crate::tempo_map::TempoMap;
use crate::time::TICKS_PER_QUARTER;
use crate::{NewAudio, TrackId};

const BAR: u64 = 4 * TICKS_PER_QUARTER;
const RATE: u64 = 44_100;

/// The default song with a file of four seconds brought in at bar 2. Returns the clip's id.
fn doc() -> (Doc, ClipId) {
    let song = Song::new_default();
    let file = ImportedAudio {
        audio: NewAudio {
            uid: [5; 16],
            file: "ループ.wav".to_owned(),
            frames: 4 * RATE,
            sample_rate: RATE as u32,
            channels: 1,
            bits: Some(16),
        },
        sha256: [3; 32],
        name: "ループ".to_owned(),
    };
    let (e, made) = import_audio(
        &song.doc,
        vec![file],
        ImportPlan::Separate,
        BAR,
        crate::Language::Ja,
    )
    .unwrap();
    (e.doc, made[0].clip)
}

fn shown(doc: &Doc, clip: ClipId) -> Arc<AudioTake> {
    let (_, c) = doc.clip(clip).unwrap();
    c.active_audio().unwrap().take.clone()
}

fn m(src: u64, at: u64) -> WarpMarker {
    WarpMarker { src, at }
}

fn mv(before: u64, src: u64, after: u64, at: u64) -> WarpMove {
    WarpMove {
        src,
        at,
        before,
        after,
    }
}

#[test]
fn which_markers_can_be() {
    assert!(warp_is_valid(&[]));
    assert!(warp_is_valid(&[m(100, 900)]));
    assert!(warp_is_valid(&[m(0, 0), m(100, 150), m(300, 300)]));
    // Four times and a quarter are the ends.
    assert!(warp_is_valid(&[m(0, 0), m(100, 400), m(500, 500)]));
    assert!(!warp_is_valid(&[m(0, 0), m(100, 401)]));
    assert!(!warp_is_valid(&[m(0, 0), m(401, 100)]));
    // Out of order, twice the same audio, the audio standing still or going back.
    assert!(!warp_is_valid(&[m(100, 100), m(0, 0)]));
    assert!(!warp_is_valid(&[m(100, 100), m(100, 200)]));
    assert!(!warp_is_valid(&[m(100, 100), m(200, 100)]));
    assert!(!warp_is_valid(&[m(100, 200), m(200, 150)]));
    let many: Vec<WarpMarker> = (0..=WARP_MARKERS_MOST as u64).map(|i| m(i, i)).collect();
    assert!(!warp_is_valid(&many));
    assert!(warp_is_valid(&many[1..]));
}

#[test]
fn the_map_goes_straight_between_markers_and_at_its_own_speed_outside() {
    let none = WarpMap::new(&[], 1.0);
    assert!(none.is_empty());
    assert_eq!((none.src_at(-7.5), none.at_of(123.25)), (-7.5, 123.25));

    // The audio of 1000 sounds 200 late; the ends are held.
    let map = WarpMap::new(&[m(0, 0), m(1000, 1200), m(2000, 2000)], 1.0);
    assert_eq!(map.src_at(0.0), 0.0);
    assert_eq!(map.src_at(600.0), 500.0);
    assert_eq!(map.src_at(1200.0), 1000.0);
    assert_eq!(map.src_at(1600.0), 1500.0);
    assert_eq!(map.src_at(2000.0), 2000.0);
    // Outside: the file's own speed, from the end marker.
    assert_eq!(map.src_at(-50.0), -50.0);
    assert_eq!(map.src_at(2300.5), 2300.5);
    // And back.
    for at in [
        -50.0, 0.0, 1.0, 600.0, 1199.0, 1200.0, 1201.0, 1999.0, 2500.0,
    ] {
        assert!((map.at_of(map.src_at(at)) - at).abs() < 1e-9, "{at}");
    }

    // One marker moves everything by as much.
    let one = WarpMap::new(&[m(1000, 1300)], 1.0);
    assert_eq!((one.src_at(0.0), one.src_at(1300.0)), (-300.0, 1000.0));
    assert_eq!(one.src_at(5000.0), 4700.0);

    // A copy at another rate: the same map in the copy's frames.
    let copy = WarpMap::new(
        &[m(0, 0), m(1000, 1200), m(2000, 2000)],
        48_000.0 / 44_100.0,
    );
    let r = 48_000.0 / 44_100.0;
    assert!((copy.src_at(600.0 * r) - 500.0 * r).abs() < 1e-9);
    assert!((copy.src_at(3000.0 * r) - 3000.0 * r).abs() < 1e-9);
}

#[test]
fn markers_that_say_nothing_are_left_out() {
    assert_eq!(warp_tidied(&[m(5, 5)]), []);
    assert_eq!(warp_tidied(&[m(0, 0), m(100, 100), m(900, 900)]), []);
    // The same shift all along is one marker.
    assert_eq!(
        warp_tidied(&[m(0, 30), m(100, 130), m(900, 930)]),
        [m(900, 930)]
    );
    // On the line between its neighbours.
    assert_eq!(
        warp_tidied(&[m(0, 0), m(100, 150), m(200, 300), m(500, 500)]),
        [m(0, 0), m(200, 300), m(500, 500)]
    );
    // An end from which the audio runs at its own speed.
    assert_eq!(
        warp_tidied(&[m(0, 0), m(100, 100), m(200, 300), m(400, 400), m(500, 500)]),
        [m(100, 100), m(200, 300), m(400, 400)]
    );
    // The map is the same before and after.
    let all = [m(0, 0), m(100, 100), m(200, 300), m(400, 400), m(500, 500)];
    let (a, b) = (
        WarpMap::new(&all, 1.0),
        WarpMap::new(&warp_tidied(&all), 1.0),
    );
    for at in (-100..700).step_by(7) {
        assert_eq!(a.src_at(f64::from(at)), b.src_at(f64::from(at)));
    }
}

#[test]
fn a_dragged_marker_stretches_only_up_to_its_neighbours() {
    // No markers yet: the neighbours are pinned where they sound, the dragged one moves.
    let got = warp_moved(&[], mv(1000, 2000, 3000, 2300)).unwrap();
    assert_eq!(got, [m(1000, 1000), m(2000, 2300), m(3000, 3000)]);
    let map = WarpMap::new(&got, 1.0);
    // Outside the neighbours nothing moved.
    for at in [0.0, 999.0, 1000.0, 3000.0, 3001.0, 9000.0] {
        assert_eq!(map.src_at(at), at);
    }
    assert_eq!(map.src_at(2300.0), 2000.0);

    // A second drag on top: the first one stays where it was put.
    let again = warp_moved(&got, mv(2000, 3000, 4000, 2900)).unwrap();
    assert_eq!(
        again,
        [m(1000, 1000), m(2000, 2300), m(3000, 2900), m(4000, 4000)]
    );

    // A marker between the neighbour and the dragged one is the nearer neighbour.
    let near = warp_moved(&[m(1500, 1600)], mv(1000, 2000, 3000, 1700)).unwrap();
    assert_eq!(
        near,
        [m(1000, 1100), m(1500, 1600), m(2000, 1850), m(3000, 3100)]
    );
}

#[test]
fn a_drag_stops_at_twice_and_half_the_speed() {
    // 1000 frames on each side: the marker may sound from 500 to 1500 after the one before.
    let at = |to: u64| warp_moved(&[], mv(1000, 2000, 3000, to)).unwrap()[1].at;
    assert_eq!(at(0), 1500);
    assert_eq!(at(1499), 1500);
    assert_eq!(at(1500), 1500);
    assert_eq!(at(2500), 2500);
    assert_eq!(at(2501), 2500);
    assert_eq!(at(u64::MAX), 2500);
    // Uneven sides: the nearer side stops it. 200 before, 1800 after.
    let got = |to: u64| warp_moved(&[], mv(1000, 1200, 3000, to)).unwrap()[1].at;
    assert_eq!(got(0), 1100);
    assert_eq!(got(9000), 1400);
    // Odd lengths round inwards: 101 frames may become 51..=202.
    let odd = |to: u64| warp_moved(&[], mv(0, 101, 100_000, to)).unwrap()[1].at;
    assert_eq!((odd(0), odd(90_000)), (51, 202));
    for to in [0, 1100, 1250, 1400, 9000] {
        let list = warp_moved(&[], mv(1000, 1200, 3000, to)).unwrap();
        assert!(warp_is_valid(&list));
    }
}

#[test]
fn a_move_that_cannot_be() {
    assert_eq!(warp_moved(&[], mv(2000, 2000, 3000, 2100)), None);
    assert_eq!(warp_moved(&[], mv(1000, 3000, 3000, 2100)), None);
    assert_eq!(warp_moved(&[], mv(3000, 2000, 1000, 2100)), None);
}

fn target(src: u64, at: u64, strength: f32) -> WarpTarget {
    WarpTarget { src, at, strength }
}

#[test]
fn snapping_moves_every_onset_it_can_and_holds_the_ends() {
    // Onsets a little off a grid of 1000.
    let targets = [
        target(1040, 1000, 0.9),
        target(1980, 2000, 0.5),
        target(3100, 3000, 0.7),
    ];
    let got = warp_snapped(&[], 500, 3500, &targets);
    assert_eq!(
        got,
        [
            m(500, 500),
            m(1040, 1000),
            m(1980, 2000),
            m(3100, 3000),
            m(3500, 3500)
        ]
    );
    assert!(warp_is_valid(&got));
    // Targets outside the range are not taken; those at its ends neither.
    let got = warp_snapped(&[], 1040, 3100, &targets);
    assert_eq!(got, [m(1040, 1040), m(1980, 2000), m(3100, 3100)]);
}

#[test]
fn where_two_onsets_cannot_both_go_the_stronger_one_does() {
    // Both would go to 2000.
    let both = [target(1900, 2000, 0.3), target(2100, 2000, 0.8)];
    let got = warp_snapped(&[], 0, 4000, &both);
    assert_eq!(got, [m(0, 0), m(2100, 2000), m(4000, 4000)]);
    // The same strength: the earlier one.
    let same = [target(1900, 2000, 0.5), target(2100, 2000, 0.5)];
    let got = warp_snapped(&[], 0, 4000, &same);
    assert_eq!(got, [m(0, 0), m(1900, 2000), m(4000, 4000)]);
    // One that would stretch past twice the speed is left out: 100 frames into 300.
    let far = [target(1000, 1000, 0.9), target(1100, 1300, 0.4)];
    let got = warp_snapped(&[], 0, 4000, &far);
    assert_eq!(got, [m(0, 0), m(1000, 1000), m(4000, 4000)]);
}

#[test]
fn snapping_replaces_the_markers_inside_the_range_and_keeps_the_others() {
    let old = [m(200, 300), m(1500, 1700), m(5000, 5100)];
    let got = warp_snapped(&old, 1000, 3000, &[target(2000, 2400, 1.0)]);
    let map = WarpMap::new(&old, 1.0);
    let end = |src: u64| m(src, map.at_of(src as f64).round() as u64);
    assert_eq!(
        got,
        [
            m(200, 300),
            end(1000),
            m(2000, 2400),
            end(3000),
            m(5000, 5100)
        ]
    );
    // An empty range changes nothing.
    assert_eq!(warp_snapped(&old, 3000, 3000, &[]), old);
}

#[test]
fn a_drag_makes_a_new_take_in_the_same_place_and_is_one_step() {
    let (doc, clip) = doc();
    let old = shown(&doc, clip);
    assert!(old.warp.is_empty());

    let (e, id) = move_warp_marker(&doc, clip, old.id, mv(10_000, 20_000, 30_000, 22_000)).unwrap();
    assert_eq!(e.step, StepKind::WarpAudio { clip });
    let new = shown(&e.doc, clip);
    assert_eq!(new.id, id);
    assert_ne!(new.id, old.id);
    assert_eq!(
        new.warp,
        [m(10_000, 10_000), m(20_000, 22_000), m(30_000, 30_000)]
    );
    assert_eq!(
        (new.first_frame, new.frames, &new.source, &new.sync),
        (old.first_frame, old.frames, &old.source, &old.sync)
    );
    let (c_old, c_new) = (doc.clip(clip).unwrap().1, e.doc.clip(clip).unwrap().1);
    assert_eq!(
        (c_old.start, c_old.end, c_old.takes.vocal().len()),
        (c_new.start, c_new.end, c_new.takes.vocal().len())
    );
    assert_eq!(e.doc.next_id, doc.next_id + 1);
    // The old take is as it was.
    assert!(shown(&doc, clip).warp.is_empty());

    // Undo and redo.
    let mut now = doc.clone();
    let mut history = History::new();
    history.apply(&mut now, e.clone());
    assert_eq!(history.undo(&mut now), Some(StepKind::WarpAudio { clip }));
    assert!(Arc::ptr_eq(&shown(&now, clip), &old));
    history.redo(&mut now);
    assert_eq!(shown(&now, clip).warp.len(), 3);

    // Dragged back: no markers are left, with another new take.
    let (back, _) = move_warp_marker(&e.doc, clip, id, mv(10_000, 20_000, 30_000, 20_000)).unwrap();
    assert!(shown(&back.doc, clip).warp.is_empty());
}

#[test]
fn an_old_take_id_and_the_same_place_do_nothing() {
    let (doc, clip) = doc();
    let old = shown(&doc, clip);
    let drag = mv(10_000, 20_000, 30_000, 22_000);
    let (e, id) = move_warp_marker(&doc, clip, old.id, drag).unwrap();
    // The take the screen knew is not shown any more.
    assert_eq!(
        move_warp_marker(&e.doc, clip, old.id, drag).unwrap_err(),
        EditError::NoSuchTake(0)
    );
    assert_eq!(
        move_warp_marker(&e.doc, clip, id, drag).unwrap_err(),
        EditError::Unchanged
    );
    assert_eq!(
        move_warp_marker(&doc, clip, old.id, mv(10_000, 20_000, 30_000, 20_000)).unwrap_err(),
        EditError::Unchanged
    );
    assert_eq!(
        move_warp_marker(&doc, clip, old.id, mv(30_000, 20_000, 10_000, 1)).unwrap_err(),
        EditError::Unchanged
    );
    assert_eq!(
        clear_warp(&doc, clip, old.id).unwrap_err(),
        EditError::Unchanged
    );
    assert_eq!(
        move_warp_marker(&doc, ClipId(9999), old.id, drag).unwrap_err(),
        EditError::NoSuchClip(ClipId(9999))
    );
    assert_eq!(
        set_warp(
            &doc,
            clip,
            old.id,
            &[m(10, 10), m(5, 20)],
            StepKind::WarpAudio { clip }
        )
        .unwrap_err(),
        EditError::BadTake(0)
    );
    // A keys clip has no audio to warp.
    let keys = Song::new_default();
    let track: TrackId = (keys.doc.tracks.iter())
        .find(|t| !t.kind.is_vocal())
        .unwrap()
        .id;
    let (with_clip, made) = crate::notes::create_clip(&keys.doc, track, 0).unwrap();
    assert_eq!(
        move_warp_marker(&with_clip.doc, made, TakeId(1), drag).unwrap_err(),
        EditError::WrongKind
    );
}

#[test]
fn snapping_and_clearing_are_steps_of_their_own() {
    let (doc, clip) = doc();
    let old = shown(&doc, clip);
    let targets = [target(40_000, 44_100, 1.0), target(90_000, 88_200, 0.5)];
    let (e, id) = snap_warp(&doc, clip, old.id, 0, 4 * RATE, &targets).unwrap();
    assert_eq!(e.step, StepKind::SnapOnsets { clip });
    // The ends are held: the audio before the first onset is stretched too.
    assert_eq!(
        shown(&e.doc, clip).warp,
        [
            m(0, 0),
            m(40_000, 44_100),
            m(90_000, 88_200),
            m(4 * RATE, 4 * RATE)
        ]
    );
    // Nothing to move: no step.
    assert_eq!(
        snap_warp(
            &doc,
            clip,
            old.id,
            0,
            4 * RATE,
            &[target(40_000, 40_000, 1.0)]
        )
        .unwrap_err(),
        EditError::Unchanged
    );
    let (cleared, new) = clear_warp(&e.doc, clip, id).unwrap();
    assert_eq!(cleared.step, StepKind::ClearWarp { clip });
    assert!(shown(&cleared.doc, clip).warp.is_empty());
    assert_ne!(new, id);
}

#[test]
fn the_other_half_of_a_split_keeps_the_old_take() {
    let (doc, clip) = doc();
    let split = split_clips(&doc, &[clip], BAR + BAR / 2).unwrap();
    let (clip, right) = (split.left[0], split.right[0]);
    let split = split.edit;
    let old = shown(&split.doc, clip);
    assert_eq!(shown(&split.doc, right).id, old.id);
    let (e, id) =
        move_warp_marker(&split.doc, clip, old.id, mv(10_000, 20_000, 30_000, 22_000)).unwrap();
    assert_eq!(shown(&e.doc, clip).id, id);
    assert_eq!(shown(&e.doc, right).id, old.id);
    assert!(shown(&e.doc, right).warp.is_empty());
}

#[test]
fn the_clock_and_the_map_say_where_an_onset_sounds() {
    let (doc, clip) = doc();
    let (_, c) = doc.clip(clip).unwrap();
    let clock = FileClock::of_clip(c).unwrap();
    let map = TempoMap::new(&doc.timeline);
    // The clock goes both ways.
    for tick in [BAR as f64, BAR as f64 + 333.25, 3.0 * BAR as f64] {
        let frame = clock.frame_at(&map, tick);
        assert!((clock.tick_at(&map, frame) - tick).abs() < 1e-6, "{tick}");
    }
    // An onset one second into the file, moved to the next beat line.
    let src = RATE as f64;
    let beat = TICKS_PER_QUARTER as f64;
    let now = clock.tick_at(&map, src);
    let line = (now / beat).ceil() * beat;
    let at = clock.frame_at(&map, line).round() as u64;
    let warp = WarpMap::new(&[m(RATE, at)], 1.0);
    let sounds = clock.tick_at(&map, warp.at_of(src));
    assert!((sounds - line).abs() < 0.01, "{sounds} {line}");
    assert!((warp.src_at(clock.frame_at(&map, line)) - src).abs() < 1.0);
}
