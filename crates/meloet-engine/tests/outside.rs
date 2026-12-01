//! An instrument outside meloet (round 14 X2): its events come out of a ring with the time
//! they are to be sent, early by its `early`, and the MIDI clock follows the song.

mod common;

use meloet_engine::{
    BlockTiming, ClockMessage, Effect, EffectContext, Engine, EngineCommand, EngineConfig,
    EngineParts, InstrumentEvent, MidiIn, MixStrip, Outside, OutsideItem, OutsideReader, Sequence,
    SequenceEvent,
};
use rtrb::{Consumer, RingBuffer};

const RATE: u64 = 48_000;
const Q: u64 = meloet_model::TICKS_PER_QUARTER;
const BAR: u64 = 4 * Q;
const BLOCK: usize = 256;
/// From a callback to the time its first frame reaches the DAC.
const DELAY_US: u64 = 5_000;
const BASE_US: u64 = 1_000_000;

struct Rig {
    parts: EngineParts,
    frames: u64,
    out: Vec<f32>,
    keys: Vec<MidiIn>,
}

impl Rig {
    fn new() -> Rig {
        let mut rig = Rig {
            parts: Engine::new(EngineConfig::default()),
            frames: 0,
            out: vec![0.0; BLOCK * 2],
            keys: Vec::new(),
        };
        let map = common::flat_map(12_000, 4, 4);
        assert!(rig.parts.handle.set_tempo_map(map).is_ok());
        rig
    }

    fn outside(&mut self, track: usize, early_ms: f32) -> Consumer<OutsideItem> {
        let (tx, rx) = RingBuffer::new(1 << 14);
        let instrument = Box::new(Outside::new(tx, early_ms));
        assert!(self.parts.handle.swap_instrument(track, instrument).is_ok());
        rx
    }

    fn send(&mut self, command: EngineCommand) {
        assert!(self.parts.handle.send(command).is_ok(), "command ring full");
    }

    fn sequence(&mut self, track: usize, events: &[(u64, InstrumentEvent)]) {
        let events = events
            .iter()
            .map(|&(tick, event)| SequenceEvent { tick, event })
            .collect();
        assert!(
            self.parts
                .handle
                .swap_sequence(track, Sequence::new(events))
                .is_ok()
        );
    }

    fn now_us(&self) -> u64 {
        BASE_US + (self.frames as f64 * 1e6 / RATE as f64) as u64
    }

    /// When frame `n` (counted from the first render) reaches the DAC.
    fn dac_us(n: u64) -> f64 {
        BASE_US as f64 + DELAY_US as f64 + n as f64 * 1e6 / RATE as f64
    }

    fn run(&mut self, frames: u64) {
        let end = self.frames + frames;
        while self.frames < end {
            let callback_us = self.now_us();
            while self.keys.first().is_some_and(|k| k.t_us <= callback_us) {
                let key = self.keys.remove(0);
                self.parts.midi_in.push(key).expect("midi ring full");
            }
            let timing = BlockTiming {
                callback_us,
                playback_us: callback_us + DELAY_US,
            };
            self.parts.engine.process(&mut self.out, timing);
            self.frames += BLOCK as u64;
        }
    }
}

fn drain(ring: &mut Consumer<OutsideItem>) -> Vec<OutsideItem> {
    std::iter::from_fn(|| ring.pop().ok()).collect()
}

fn drain_clock(ring: &mut OutsideReader) -> Vec<OutsideItem> {
    std::iter::from_fn(|| ring.pop()).collect()
}

/// The events of the ring, each with the time it goes at (`None`: at once).
fn timed(items: &[OutsideItem]) -> Vec<(InstrumentEvent, Option<f64>)> {
    let (mut out, mut open) = (Vec::new(), Vec::new());
    for item in items {
        match *item {
            OutsideItem::Event(e) => open.push(e),
            OutsideItem::At(at) => out.extend(open.drain(..).map(|e| (e, Some(at)))),
            OutsideItem::Played(e) => out.push((e, None)),
            OutsideItem::Reset => open.clear(),
            OutsideItem::Clock(_) => panic!("a clock in an instrument's ring"),
        }
    }
    assert!(open.is_empty(), "events with no time: {open:?}");
    out
}

/// The clock's messages, each with its time.
fn clocks(items: &[OutsideItem]) -> Vec<(ClockMessage, f64)> {
    let (mut out, mut open) = (Vec::new(), Vec::new());
    for item in items {
        match *item {
            OutsideItem::Clock(m) => open.push(m),
            OutsideItem::At(at) => out.extend(open.drain(..).map(|m| (m, at))),
            other => panic!("not a clock: {other:?}"),
        }
    }
    out
}

fn on(note: u8) -> InstrumentEvent {
    InstrumentEvent::NoteOn {
        note,
        velocity: 100,
    }
}

fn off(note: u8) -> InstrumentEvent {
    InstrumentEvent::NoteOff { note }
}

/// At 120.00 a quarter note is 24000 frames.
fn frame_of(tick: u64) -> u64 {
    tick * 24_000 / Q
}

/// The rig's callback times are whole microseconds.
fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1.5
}

#[test]
fn the_song_s_notes_go_out_early_by_early() {
    let mut rig = Rig::new();
    let mut ring = rig.outside(0, 10.0);
    rig.sequence(0, &[(Q, on(60)), (2 * Q, off(60))]);
    rig.send(EngineCommand::Play { from: 0 });
    rig.run(RATE * 3 / 2);
    let got = timed(&drain(&mut ring));
    assert_eq!(got.len(), 2, "{got:?}");
    for ((event, at), (want, tick)) in got.iter().zip([(on(60), Q), (off(60), 2 * Q)]) {
        assert_eq!(*event, want);
        let heard = Rig::dac_us(frame_of(tick));
        let at = at.expect("timed");
        assert!(near(at, heard - 10_000.0), "{at} vs {heard}");
    }
}

#[test]
fn an_insert_that_delays_does_not_move_the_notes_of_an_outside_track() {
    struct Delays;
    impl Effect for Delays {
        fn prepare(&mut self, _: f32, _: usize) {}
        fn set_param(&mut self, _: u32, _: f32) {}
        fn process(&mut self, _: &mut [f32], _: &mut [f32], _: &EffectContext) {}
        fn reset(&mut self) {}
        fn latency(&self) -> u32 {
            700
        }
    }
    let mut rig = Rig::new();
    let mut ring = rig.outside(0, 4.0);
    let effect = Box::new(Delays);
    assert!(
        rig.parts
            .handle
            .set_effect(MixStrip::Track(0), 0, Some(effect))
            .is_ok()
    );
    rig.sequence(0, &[(Q, on(62))]);
    rig.send(EngineCommand::Play { from: 0 });
    rig.run(RATE);
    let got = timed(&drain(&mut ring));
    assert_eq!(got.len(), 1, "{got:?}");
    let heard = Rig::dac_us(frame_of(Q));
    let at = got[0].1.expect("timed");
    assert!(near(at, heard - 4_000.0), "{at} vs {heard}");
}

#[test]
fn keys_played_go_at_once_and_nothing_is_marked_without_events() {
    let mut rig = Rig::new();
    let mut ring = rig.outside(0, 10.0);
    rig.run(RATE / 10);
    assert!(drain(&mut ring).is_empty(), "no events, no times");
    let t_us = rig.now_us() + 1_000;
    rig.keys.push(MidiIn {
        event: on(64),
        t_us,
        source: 0,
    });
    rig.run(RATE / 10);
    assert_eq!(drain(&mut ring), [OutsideItem::Played(on(64))]);
}

#[test]
fn the_clock_starts_ticks_on_the_song_and_stops() {
    let mut rig = Rig::new();
    let mut ring = rig.parts.handle.take_clock_out().expect("the clock's ring");
    assert!(rig.parts.handle.take_clock_out().is_none());
    rig.send(EngineCommand::Play { from: 0 });
    rig.run(RATE / 4);
    assert!(drain_clock(&mut ring).is_empty(), "off: nothing");
    rig.send(EngineCommand::Stop { t_us: 0 });
    rig.run(RATE / 4);
    rig.send(EngineCommand::SetMidiClock { on: true });
    let start = rig.frames;
    rig.send(EngineCommand::Locate { tick: 0 });
    rig.send(EngineCommand::Play { from: 0 });
    rig.run(RATE / 2);
    let got = clocks(&drain_clock(&mut ring));
    let head = Rig::dac_us(start);
    assert_eq!(got[0].0, ClockMessage::Start);
    assert!(near(got[0].1, head - 1_000.0), "{got:?}");
    let ticks: Vec<&(ClockMessage, f64)> = got[1..].iter().collect();
    // Half a second at 120.00 (and the blocks past it): a quarter note, 24 clocks and the
    // first of the next, every 1000 frames.
    assert_eq!(ticks.len(), 25, "{got:?}");
    for (k, (m, at)) in ticks.iter().enumerate() {
        assert_eq!(*m, ClockMessage::Clock);
        let want = Rig::dac_us(start + 1_000 * k as u64);
        assert!(near(*at, want), "clock {k}: {at} vs {want}");
    }
    rig.send(EngineCommand::Stop { t_us: 0 });
    rig.run(RATE / 10);
    let got = clocks(&drain_clock(&mut ring));
    assert_eq!(
        got.first().map(|c| c.0),
        Some(ClockMessage::Stop),
        "{got:?}"
    );
    assert!(got[1..].is_empty(), "{got:?}");
}

#[test]
fn the_clock_waits_for_a_sixteenth_and_jumps_back_at_the_loop() {
    let mut rig = Rig::new();
    let mut ring = rig.parts.handle.take_clock_out().expect("the clock's ring");
    rig.send(EngineCommand::SetMidiClock { on: true });
    rig.send(EngineCommand::SetLoop {
        start: BAR,
        end: 2 * BAR,
        on: true,
    });
    // 1000 ticks: the next sixteenth is 1440 (the 3rd).
    let from = BAR + 1_000;
    rig.send(EngineCommand::Play { from });
    rig.run(RATE * 2);
    let got = clocks(&drain_clock(&mut ring));
    assert_eq!(
        got[..2].iter().map(|c| c.0).collect::<Vec<_>>(),
        [ClockMessage::SongPosition(19), ClockMessage::Continue]
    );
    assert_eq!(got[2].0, ClockMessage::Clock);
    let first = Rig::dac_us(frame_of(BAR + 1_440 - from));
    assert!(near(got[2].1, first), "{} vs {first}", got[2].1);
    // At the loop's end: stop, back to the loop's head, go on.
    let at = got
        .iter()
        .position(|c| c.0 == ClockMessage::Stop)
        .expect("a stop at the loop");
    assert_eq!(
        got[at..at + 3].iter().map(|c| c.0).collect::<Vec<_>>(),
        [
            ClockMessage::Stop,
            ClockMessage::SongPosition(16),
            ClockMessage::Continue
        ]
    );
    let clocks_before = got[2..at]
        .iter()
        .filter(|c| c.0 == ClockMessage::Clock)
        .count() as u64;
    assert_eq!(clocks_before, (2 * BAR - (BAR + 1_440)) / 80);
    let loop_end = Rig::dac_us(frame_of(2 * BAR - from));
    assert!(
        near(got[at].1, loop_end - 1_000.0),
        "{} vs {loop_end}",
        got[at].1
    );
    assert!(near(got[at + 3].1, loop_end), "the loop's head is on time");
}

#[test]
fn a_jump_never_goes_before_the_last_clock_and_another_port_starts_again() {
    let mut rig = Rig::new();
    let mut ring = rig.parts.handle.take_clock_out().unwrap();
    rig.send(EngineCommand::SetMidiClock { on: true });
    rig.send(EngineCommand::Play { from: 0 });
    rig.run(RATE / 4);
    let last = clocks(&drain_clock(&mut ring)).last().unwrap().1;
    rig.send(EngineCommand::Locate { tick: 3 * Q + 100 });
    rig.run(RATE / 10);
    let got = clocks(&drain_clock(&mut ring));
    let at = got.iter().position(|c| c.0 == ClockMessage::Stop).unwrap();
    assert!(
        got[at].1 >= last,
        "{} before the clock at {last}",
        got[at].1
    );
    assert_eq!(got[at + 1].0, ClockMessage::SongPosition(13));
    let times: Vec<f64> = got.iter().map(|c| c.1).collect();
    assert!(times.windows(2).all(|w| w[0] <= w[1]), "{got:?}");
    // On again (another port): the song position and Continue anew, with no Stop.
    rig.send(EngineCommand::SetMidiClock { on: true });
    rig.run(BLOCK as u64);
    let again = clocks(&drain_clock(&mut ring));
    assert!(
        matches!(again[0].0, ClockMessage::SongPosition(_)),
        "{again:?}"
    );
    assert_eq!(again[1].0, ClockMessage::Continue);
    assert!(again.iter().all(|c| c.0 != ClockMessage::Stop));
}

#[test]
fn nothing_is_allocated_in_the_audio_block() {
    let mut rig = Rig::new();
    let mut ring = rig.outside(0, 10.0);
    let mut clock = rig.parts.handle.take_clock_out().unwrap();
    rig.send(EngineCommand::SetMidiClock { on: true });
    let notes: Vec<(u64, InstrumentEvent)> = (0..64)
        .flat_map(|i| {
            [
                (i * Q / 4, on(60 + (i % 12) as u8)),
                (i * Q / 4 + 100, off(60 + (i % 12) as u8)),
            ]
        })
        .collect();
    rig.sequence(0, &notes);
    rig.send(EngineCommand::SetLoop {
        start: 0,
        end: BAR,
        on: true,
    });
    rig.run(BLOCK as u64);
    let before = common::audio_block_counts();
    rig.send(EngineCommand::Play { from: 0 });
    for i in 0..20 {
        rig.keys.push(MidiIn {
            event: if i % 2 == 0 { on(72) } else { off(72) },
            t_us: rig.now_us() + i * 50_000,
            source: 0,
        });
    }
    rig.run(RATE * 3);
    rig.send(EngineCommand::Stop { t_us: 0 });
    rig.run(RATE / 10);
    assert_eq!(common::audio_block_counts(), before);
    assert!(!drain(&mut ring).is_empty());
    assert!(!drain_clock(&mut clock).is_empty());
}
