//! [`Now`]: a view some frames into a stretch says what the transport itself says once it has
//! rendered those frames, and a track stepped through the view does what it does stepped
//! through the transport.

use super::*;
use crate::instrument::InstrumentEvent;
use crate::transport::SequenceEvent;

const RATE: u32 = 48_000;
const Q: u64 = TICKS_PER_QUARTER;
/// Frames of a quarter note at 120.
const QUARTER: u64 = 24_000;

fn playing(from: u64) -> Transport {
    let mut t = Transport::new(RATE);
    t.state = TransportState::Playing;
    t.set_pos(from as f64);
    t
}

/// Plays from `from` in a loop from 4 to 8 quarters.
fn looping(from: u64) -> Transport {
    let mut t = Transport::new(RATE);
    t.state = TransportState::Playing;
    t.looping = true;
    t.loop_start = 4 * Q;
    t.loop_end = 8 * Q;
    t.set_pos(from as f64);
    t
}

/// Counts in from `from` to a recording at `record_from`.
fn counting_in(from: f64, record_from: u64) -> Transport {
    let mut t = Transport::new(RATE);
    t.record_from = record_from;
    t.state = TransportState::CountIn;
    t.set_pos(from);
    t
}

/// Everything a view is asked, as bits.
fn facts(now: Now) -> Vec<u64> {
    let mut facts = vec![now.frames, now.tick().to_bits(), now.head_tick().to_bits()];
    let told = now.for_plugins();
    facts.extend([
        u64::from(told.flags),
        u64::from(told.meter_num),
        u64::from(told.meter_den),
        told.tempo_bpm.to_bits(),
        told.position_quarters.to_bits(),
        told.bar_start_quarters.to_bits(),
        told.position_frames as u64,
        told.bar,
    ]);
    for ahead in [0, 1, 63, 1_000, 30_000] {
        facts.push(now.tick_ahead(ahead).to_bits());
        for tick in [
            0.0,
            4.5 * Q as f64,
            7.0 * Q as f64,
            8.0 * Q as f64,
            9.0 * Q as f64,
        ] {
            facts.push(now.frames_to(tick, ahead).unwrap_or(u64::MAX - 1));
        }
        match now.stream_now(ahead as u32) {
            Some(s) => {
                let (end, start) = s.wrap.unwrap_or((u64::MAX, -1.0));
                facts.extend([s.at, s.anchor_sec.to_bits(), end, start.to_bits()]);
            }
            None => facts.push(u64::MAX),
        }
    }
    facts
}

/// The view `n` frames on from where `t` stands against `t` moved there.
fn same_after(t: &mut Transport, n: usize, what: &str) {
    let seen = facts(t.now().after(n));
    let before = t.frames;
    if t.state.is_moving() {
        t.frames += n as u64;
    }
    assert_eq!(seen, facts(t.now()), "{what}: {n} frames on from {before}");
    t.frames = before;
}

#[test]
fn a_view_into_the_stretch_is_the_transport_moved_there() {
    let mut cases = [
        ("stopped", Transport::new(RATE)),
        ("playing", playing(3 * Q + 7)),
        ("looping", looping(6 * Q)),
        ("counting in", counting_in(3.0 * Q as f64 + 0.25, 8 * Q)),
    ];
    for (what, t) in cases.iter_mut() {
        for at in [0, 1, 255, 47_000, 47_999] {
            t.frames = if t.state.is_moving() { at } else { 0 };
            for n in [0, 1, 7, 256, 999, 1_000, 1_001, 4_096] {
                same_after(t, n, what);
            }
        }
    }
}

/// At the anchor the position is the anchor's own tick, not what the map gives back for its
/// time; one frame on it is the map's.
#[test]
fn at_frame_0_the_view_is_at_the_anchor() {
    let from = 3.0 * Q as f64 + 1.0 / 3.0;
    let mut t = Transport::new(RATE);
    t.state = TransportState::Playing;
    t.set_pos(from);
    let now = t.now();
    assert_eq!(now.frames, 0);
    assert_eq!(now.tick().to_bits(), from.to_bits());
    assert_eq!(now.after(0).tick().to_bits(), from.to_bits());
    let next = now.after(1);
    assert_eq!(next.frames, 1);
    let want = t.map.tick_at(t.anchor_sec + 1.0 / f64::from(RATE));
    assert_eq!(next.tick().to_bits(), want.to_bits());
    assert!(next.tick() > from);
}

/// The count-in is a straight line at the tempo of the place the recording starts from, also
/// seen from inside a stretch, and ends on the same frame from wherever it is looked at.
#[test]
fn the_count_in_is_a_straight_line_from_any_frame() {
    let from = 4.0 * Q as f64;
    let t = counting_in(from, 8 * Q);
    let per_frame = t.count_in.ticks_per_s / f64::from(RATE);
    assert_eq!(t.count_in.end_frame, 4 * QUARTER);
    for n in [0usize, 1, 100, 24_000, 95_999] {
        let now = t.now().after(n);
        let line = |frames: u64| from + frames as f64 / f64::from(RATE) * t.count_in.ticks_per_s;
        if n > 0 {
            assert_eq!(now.tick().to_bits(), line(n as u64).to_bits());
        }
        assert_eq!(now.tick_ahead(0).to_bits(), line(n as u64).to_bits());
        assert_eq!(
            now.tick_ahead(500).to_bits(),
            line(n as u64 + 500).to_bits()
        );
        assert!((now.tick_ahead(1) - now.tick_ahead(0) - per_frame).abs() < 1e-9);
        assert_eq!(
            now.frames_to(8.0 * Q as f64, 0),
            Some(4 * QUARTER - n as u64)
        );
        // The clips do not move while counting in.
        assert!(now.stream_now(0).is_none());
        assert_eq!(now.for_plugins().flags, 0);
    }
}

/// A lane that reads ahead past the loop's end reads on from the loop's start, and nothing
/// past the end is a number of frames away.
#[test]
fn reading_ahead_past_the_loop_end_wraps_from_any_frame() {
    let t = looping(6 * Q);
    assert_eq!(t.loop_end_frame, 2 * QUARTER);
    let end = t.loop_end_frame;
    for n in [0usize, 1, 40_000, 47_000, 47_999] {
        let now = t.now().after(n);
        let left = end - now.frames;
        // The last frame before the end is still on the way there.
        let last = now.tick_ahead(left - 1);
        assert!(
            last < 8.0 * Q as f64 && last > 6.0 * Q as f64,
            "{n}: {last}"
        );
        // At the end and past it: the loop's start and on.
        for past in [0u64, 1, 1_000] {
            let want = t
                .map
                .tick_at(t.loop_start_sec + past as f64 / f64::from(RATE));
            assert_eq!(now.tick_ahead(left + past).to_bits(), want.to_bits());
        }
        assert_eq!(now.tick_ahead(left), 4.0 * Q as f64);
        // What lies before the end is that many frames away; the end itself and what lies
        // past it never comes.
        assert_eq!(
            now.frames_to(7.5 * Q as f64, 0),
            Some((36_000 - now.frames as i64).max(0) as u64)
        );
        assert_eq!(now.frames_to(8.0 * Q as f64, 0), None);
        assert_eq!(now.frames_to(9.0 * Q as f64, 0), None);
        assert_eq!(now.frames_to(7.0 * Q as f64, left), None);
        let stream = now.stream_now(1_000).expect("the song moves");
        assert_eq!(stream.at, now.frames + 1_000);
        assert_eq!(stream.wrap, Some((end, t.loop_start_sec)));
    }
}

/// A stopped transport does not move, however far into the stretch.
#[test]
fn a_stopped_transport_stands_still_in_every_view() {
    let mut t = Transport::new(RATE);
    t.set_pos(5.0 * Q as f64);
    let head = facts(t.now());
    for n in [0usize, 1, 256, 100_000] {
        let now = t.now().after(n);
        assert_eq!(now.frames, 0);
        assert_eq!(facts(now), head);
        assert_eq!(now.tick(), 5.0 * Q as f64);
        assert_eq!(now.tick_ahead(1_000), 5.0 * Q as f64);
        assert_eq!(now.frames_to(6.0 * Q as f64, 0), None);
        assert!(now.stream_now(0).is_none());
        let told = now.for_plugins();
        assert_eq!(told.flags, 0);
        assert_eq!(told.position_quarters, 5.0);
    }
}

/// Writes down what it is sent.
struct Log(Producer<InstrumentEvent>);

impl Instrument for Log {
    fn prepare(&mut self, _: f32, _: usize) {}
    fn event(&mut self, ev: InstrumentEvent) {
        self.0.push(ev).expect("log full");
    }
    fn render(&mut self, _: &mut [f32], _: &mut [f32]) {}
    fn reset(&mut self) {}
}

fn note(tick: u64, note: u8) -> [SequenceEvent; 2] {
    let on = InstrumentEvent::NoteOn { note, velocity: 90 };
    let off = InstrumentEvent::NoteOff { note };
    [
        SequenceEvent { tick, event: on },
        SequenceEvent {
            tick: tick + 100,
            event: off,
        },
    ]
}

fn track(lookahead: u32) -> (Track, Consumer<InstrumentEvent>) {
    let (tx, log) = RingBuffer::new(256);
    let mut track = Track::empty();
    track.instrument = Some(Box::new(Log(tx)));
    track.lookahead = lookahead;
    let events = [4 * Q, 4 * Q + 10, 6 * Q, 7 * Q, 8 * Q - 101, 8 * Q - 1]
        .into_iter()
        .enumerate()
        .flat_map(|(i, tick)| note(tick, 60 + i as u8))
        .collect();
    (track.lane).replace_sequence(Some(Box::new(Sequence::new(events))));
    (track, log)
}

/// A track sent its sequence through views into a stretch sends what it sends when the
/// transport itself is moved frame by frame, also where its lookahead takes it round the
/// loop before the song.
#[test]
fn a_track_steps_through_a_view_as_through_the_transport() {
    for lookahead in [0u32, 1_000] {
        let head = looping(6 * Q);
        let mut moved = looping(6 * Q);
        let (mut seen, mut seen_log) = track(lookahead);
        let (mut real, mut real_log) = track(lookahead);
        let (mut seen_sent, mut real_sent) = (Vec::new(), Vec::new());
        seen.seek_lane(head.now());
        real.seek_lane(moved.now());
        let mut sent_at = Vec::new();
        // Up to the last frame before the loop's end, where the song itself goes round.
        for frame in 0..head.loop_end_frame as usize {
            let before = seen_sent.len();
            seen.play_due(head.now().after(frame));
            moved.frames = frame as u64;
            real.play_due(moved.now());
            seen_sent.extend(std::iter::from_fn(|| seen_log.pop().ok()));
            real_sent.extend(std::iter::from_fn(|| real_log.pop().ok()));
            assert_eq!(seen_sent, real_sent, "lookahead {lookahead}, frame {frame}");
            assert_eq!(seen.ahead_wrapped, real.ahead_wrapped);
            assert_eq!(seen.due, real.due);
            if seen_sent.len() > before {
                sent_at.push(frame as u64);
            }
        }
        let ahead = u64::from(lookahead);
        // The note at 6 quarters at once, the one at 7 a quarter on, each early by the
        // lookahead; the notes at the loop's start only by a lane that reads ahead.
        assert_eq!(sent_at[0], 0);
        assert!(sent_at.contains(&(QUARTER - ahead)));
        assert_eq!(seen.ahead_wrapped, lookahead > 0);
        let went_round =
            (seen_sent.iter()).any(|ev| matches!(ev, InstrumentEvent::NoteOn { note: 60, .. }));
        assert_eq!(went_round, lookahead > 0);
        if lookahead > 0 {
            assert!(sent_at.contains(&(2 * QUARTER - ahead)));
        }
    }
}

/// The range of a recording mutes a recorded track from the same frame, read from the head
/// of a stretch or from inside it.
#[test]
fn the_record_range_mutes_from_the_same_frame_in_every_view() {
    for lookahead in [0u32, 500] {
        let mut head = Transport::new(RATE);
        head.state = TransportState::Recording;
        head.muted.insert(0);
        head.rec_range = Some((7.0 * Q as f64, 9.0 * Q as f64));
        head.set_pos(6.0 * Q as f64);
        let ahead = u64::from(lookahead);
        for n in [0usize, 1, 10_000, 23_999 - lookahead as usize] {
            let (mut track, _log) = track(lookahead);
            track.mute_lane(head.now().after(n), 0);
            assert!(!track.auto_silent, "{n}");
            assert_eq!(track.mute_due, QUARTER - ahead, "{n}");
        }
        // On the frame the lane reads the range's start, and one track only.
        for (n, index) in [(QUARTER - ahead, 0), (QUARTER - ahead + 5, 0), (QUARTER, 1)] {
            let (mut track, _log) = track(lookahead);
            track.mute_lane(head.now().after(n as usize), index);
            assert_eq!(track.auto_silent, index == 0, "{n}");
            let due = if index == 0 {
                3 * QUARTER - ahead
            } else {
                u64::MAX
            };
            assert_eq!(track.mute_due, due, "{n}");
        }
    }
}
