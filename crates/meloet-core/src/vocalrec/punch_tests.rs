//! `takes_from` with 「録音の範囲」 (round 13, V4): the takes hold only the frames sung
//! inside it, counted from the frame the song rolled at.

use meloet_model::{Meter, NewAudioTake, Tempo, TempoMap, Timeline};

use super::{Marks, takes_from};

const RATE: u32 = 48_000;
const BAR: u64 = 7_680;

/// 120: a bar is 96000 frames, a tick 12.5 frames.
fn map() -> TempoMap {
    TempoMap::new(&Timeline::new(
        Tempo::from_centi(12_000).unwrap(),
        Meter::FOUR_FOUR,
    ))
}

fn marks(punch: (u64, u64)) -> Marks {
    Marks {
        from: 0,
        loop_range: None,
        // The file began 12000 frames and a bit before the song rolled.
        roll: Some((12_000.4, 0.0)),
        laps: Vec::new(),
        punch: Some(punch),
    }
}

#[test]
fn a_take_is_the_frames_of_the_range_and_no_more() {
    let m = marks((BAR, 2 * BAR));
    let whole = NewAudioTake {
        origin: BAR,
        length: BAR,
        first_frame: 108_000,
        frames: 96_000,
    };
    // Sung on past the range.
    let takes = takes_from(&m, &map(), RATE, 400_000, Some((3.0 * BAR as f64, 0)));
    assert_eq!(takes, [whole]);
    // Stopped exactly on the end.
    let takes = takes_from(&m, &map(), RATE, 400_000, Some((2.0 * BAR as f64, 0)));
    assert_eq!(takes, [whole]);
    // Stopped inside: to the stop.
    let takes = takes_from(&m, &map(), RATE, 400_000, Some((BAR as f64 + 1_920.0, 0)));
    assert_eq!(
        takes,
        [NewAudioTake {
            length: 1_920,
            frames: 24_000,
            ..whole
        }]
    );
    // Stopped on the start, or before it: nothing.
    for stop in [BAR as f64, BAR as f64 - 0.5, 100.0] {
        assert!(takes_from(&m, &map(), RATE, 400_000, Some((stop, 0))).is_empty());
    }
    // meloet ended while recording: the file to its end, but not past the range.
    assert_eq!(takes_from(&m, &map(), RATE, 400_000, None), [whole]);
    let ended = takes_from(&m, &map(), RATE, 132_000, None);
    assert_eq!((ended[0].first_frame, ended[0].frames), (108_000, 23_988));
}

#[test]
fn a_recording_begun_inside_the_range_starts_where_it_began() {
    let m = Marks {
        from: BAR + 1_920,
        roll: Some((12_000.0, (BAR + 1_920) as f64)),
        ..marks((BAR, 2 * BAR))
    };
    let takes = takes_from(&m, &map(), RATE, 400_000, Some((3.0 * BAR as f64, 0)));
    assert_eq!(
        takes,
        [NewAudioTake {
            origin: BAR + 1_920,
            length: BAR - 1_920,
            first_frame: 12_000,
            frames: 72_000,
        }]
    );
}

#[test]
fn with_a_loop_each_lap_gives_the_part_of_the_range_inside_it() {
    // The loop is bars 1 and 2, the range from the middle of bar 2 to the middle of bar 3.
    let m = Marks {
        loop_range: Some((0, 2 * BAR)),
        laps: vec![204_000.0, 396_000.0],
        ..marks((BAR + BAR / 2, 2 * BAR + BAR / 2))
    };
    // Stopped in the third lap before the range comes.
    let takes = takes_from(&m, &map(), RATE, 600_000, Some((BAR as f64, 2)));
    let lap = |first_frame| NewAudioTake {
        origin: BAR + BAR / 2,
        length: BAR / 2,
        first_frame,
        frames: 48_000,
    };
    assert_eq!(takes, [lap(12_000 + 144_000), lap(204_000 + 144_000)]);

    // A range the loop never comes to.
    let outside = Marks {
        punch: Some((2 * BAR, 3 * BAR)),
        ..m
    };
    assert!(takes_from(&outside, &map(), RATE, 600_000, Some((BAR as f64, 2))).is_empty());
}
