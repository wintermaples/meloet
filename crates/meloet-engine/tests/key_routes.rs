//! Round 14 R1: several tracks sound and record keyboards at once, each the keyboard it takes
//! (`EngineCommand::SetKeyRoutes`). No device.

mod common;

use meloet_engine::{
    BlockTiming, Engine, EngineCommand, EngineConfig, EngineParts, Instrument, InstrumentEvent,
    KeyRoutes, MAX_ALSO_KEYS, MidiIn, ROUTE_TARGET, Recorded, TrackSet,
};
use meloet_model::Arp;
use rtrb::{Consumer, Producer, RingBuffer};

const RATE: u64 = 48_000;
const Q: u64 = meloet_model::TICKS_PER_QUARTER;
const BPM: u32 = 12_000;

/// Writes down every event it is told.
struct Tape {
    tx: Producer<InstrumentEvent>,
}

impl Instrument for Tape {
    fn prepare(&mut self, _sample_rate: f32, _max_frames: usize) {}
    fn event(&mut self, ev: InstrumentEvent) {
        self.tx.push(ev).expect("tape full");
    }
    fn render(&mut self, left: &mut [f32], right: &mut [f32]) {
        left.fill(0.0);
        right.fill(0.0);
    }
    fn reset(&mut self) {}
}

struct Rig {
    parts: EngineParts,
    block: usize,
    frames: u64,
    delay_us: u64,
    /// Keys not yet arrived, by `t_us`.
    keys: Vec<MidiIn>,
    tapes: Vec<Consumer<InstrumentEvent>>,
}

const BASE_US: u64 = 1_000_000;

impl Rig {
    /// Tracks 0, 1 and 2 with a tape each; track 0 is the play target.
    fn new(block: usize, delay_us: u64) -> Rig {
        let mut rig = Rig {
            parts: Engine::new(EngineConfig::default()),
            block,
            frames: 0,
            delay_us,
            keys: Vec::new(),
            tapes: Vec::new(),
        };
        for track in 0..3 {
            let (tx, rx) = RingBuffer::new(1 << 12);
            let tape = Box::new(Tape { tx });
            assert!(rig.parts.handle.swap_instrument(track, tape).is_ok());
            rig.tapes.push(rx);
        }
        let map = common::flat_map(BPM, 4, 4);
        assert!(rig.parts.handle.set_tempo_map(map).is_ok());
        rig.run(block as u64);
        rig
    }

    fn send(&mut self, command: EngineCommand) {
        assert!(self.parts.handle.send(command).is_ok(), "command ring full");
    }

    fn routes(&mut self, target_from: u8, also: &[(u16, u8)]) {
        let mut routes = KeyRoutes {
            target_from,
            ..KeyRoutes::default()
        };
        for (slot, route) in routes.also.iter_mut().zip(also) {
            *slot = Some(*route);
        }
        self.send(EngineCommand::SetKeyRoutes { routes });
    }

    /// When frame `n` reaches the DAC.
    fn dac_us(&self, n: u64) -> f64 {
        BASE_US as f64 + self.delay_us as f64 + n as f64 * 1e6 / RATE as f64
    }

    fn key(&mut self, source: u8, t_us: u64, event: InstrumentEvent) {
        self.keys.push(MidiIn {
            event,
            t_us,
            source,
        });
        self.keys.sort_by_key(|k| k.t_us);
    }

    /// A key that is played now.
    fn key_now(&mut self, source: u8, event: InstrumentEvent) {
        let t_us = BASE_US + self.frames * 1_000_000 / RATE;
        self.key(source, t_us, event);
    }

    fn run(&mut self, frames: u64) {
        let mut out = vec![0.0f32; self.block * 2];
        let end = self.frames + frames;
        while self.frames < end {
            let callback_us = BASE_US + (self.frames as f64 * 1e6 / RATE as f64) as u64;
            while self.keys.first().is_some_and(|k| k.t_us <= callback_us) {
                let key = self.keys.remove(0);
                self.parts.midi_in.push(key).expect("midi ring full");
            }
            let timing = BlockTiming {
                callback_us,
                playback_us: callback_us + self.delay_us,
            };
            self.parts.engine.process(&mut out, timing);
            self.frames += self.block as u64;
        }
    }

    fn heard(&mut self, track: usize) -> Vec<InstrumentEvent> {
        std::iter::from_fn(|| self.tapes[track].pop().ok()).collect()
    }

    /// The keyboard events a recording was told, each with its tick and the tracks it
    /// sounded on.
    fn recorded(&mut self) -> Vec<(InstrumentEvent, f64, u16)> {
        std::iter::from_fn(|| self.parts.handle.pop_recorded())
            .filter_map(|r| match r {
                Recorded::Event {
                    event,
                    tick,
                    routes,
                    ..
                } => Some((event, tick, routes)),
                _ => None,
            })
            .collect()
    }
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

/// The bit of `KeyRoutes::also[i]`.
fn also(i: usize) -> u16 {
    ROUTE_TARGET << (i + 1)
}

fn ticks_per_us() -> f64 {
    f64::from(BPM) / 100.0 / 60.0 * Q as f64 / 1e6
}

#[test]
fn two_keyboards_sound_and_record_on_their_own_tracks_where_they_were_heard() {
    for block in [64usize, 256, 1024] {
        for delay_ms in [3u64, 13, 53] {
            let label = format!("block {block}, delay {delay_ms} ms");
            let mut rig = Rig::new(block, delay_ms * 1000);
            // Track 0 takes keyboard 1, track 1 keyboard 2, track 2 every keyboard.
            rig.routes(1, &[(1, 2), (2, 0)]);
            rig.run(block as u64);
            let start = rig.frames;
            rig.send(EngineCommand::Record {
                from: 0,
                count_in_beats: 0,
                muted: TrackSet::default(),
            });
            // Both at the same moment, then each alone.
            let at = |rig: &Rig, ms: u64| (rig.dac_us(start) + ms as f64 * 1e3).round() as u64;
            let (t_both, t_one, t_two) = (at(&rig, 500), at(&rig, 700), at(&rig, 900));
            rig.key(1, t_both, on(60));
            rig.key(2, t_both, on(72));
            rig.key(1, t_one, off(60));
            rig.key(2, t_two, off(72));
            rig.run(RATE * 3 / 2);

            assert_eq!(rig.heard(0), [on(60), off(60)], "{label}");
            assert_eq!(rig.heard(1), [on(72), off(72)], "{label}");
            assert_eq!(rig.heard(2), [on(60), on(72), off(60), off(72)], "{label}");
            let got = rig.recorded();
            let want = [
                (on(60), t_both, ROUTE_TARGET | also(1)),
                (on(72), t_both, also(0) | also(1)),
                (off(60), t_one, ROUTE_TARGET | also(1)),
                (off(72), t_two, also(0) | also(1)),
            ];
            assert_eq!(got.len(), want.len(), "{label}: {got:?}");
            for ((event, tick, routes), (want_event, t_us, want_routes)) in got.iter().zip(want) {
                assert_eq!((*event, *routes), (want_event, want_routes), "{label}");
                // The position heard at the moment of the key, whichever keyboard it was.
                let want_tick = (t_us as f64 - rig.dac_us(start)) * ticks_per_us();
                assert!(
                    (tick - want_tick).abs() <= 0.5,
                    "{label}: {tick} {want_tick}"
                );
            }
            assert_eq!(got[0].1, got[1].1, "{label}: one moment, one position");
        }
    }
    assert_eq!(
        common::audio_block_counts(),
        (0, 0),
        "(allocations, frees) inside audio blocks"
    );
}

#[test]
fn with_no_routes_told_every_keyboard_plays_the_play_target_alone() {
    let mut rig = Rig::new(256, 5_000);
    rig.send(EngineCommand::Record {
        from: 0,
        count_in_beats: 0,
        muted: TrackSet::default(),
    });
    rig.run(4_800);
    rig.key_now(0, on(60));
    rig.key_now(3, on(62));
    rig.run(4_800);
    assert_eq!(rig.heard(0), [on(60), on(62)]);
    assert_eq!((rig.heard(1), rig.heard(2)), (vec![], vec![]));
    let routes: Vec<u16> = rig.recorded().iter().map(|r| r.2).collect();
    assert_eq!(routes, [ROUTE_TARGET, ROUTE_TARGET]);
}

#[test]
fn the_pc_keyboard_plays_the_play_target_whatever_keyboard_it_takes() {
    let mut rig = Rig::new(256, 5_000);
    rig.routes(2, &[(1, 0)]);
    rig.run(256);
    rig.key_now(0, on(60));
    rig.key_now(1, on(64));
    rig.run(512);
    assert_eq!(rig.heard(0), [on(60)], "not keyboard 1's key");
    assert_eq!(rig.heard(1), [on(64)], "not the PC keyboard's key");
}

#[test]
fn a_key_no_track_takes_is_neither_heard_nor_recorded() {
    let mut rig = Rig::new(256, 5_000);
    rig.routes(1, &[(1, 2)]);
    rig.send(EngineCommand::Record {
        from: 0,
        count_in_beats: 0,
        muted: TrackSet::default(),
    });
    rig.run(4_800);
    rig.key_now(3, on(60));
    rig.run(4_800);
    assert_eq!((rig.heard(0), rig.heard(1)), (vec![], vec![]));
    assert_eq!(rig.recorded(), []);
}

#[test]
fn a_track_whose_keyboard_changes_lets_go_of_what_was_held_on_it() {
    let mut rig = Rig::new(256, 5_000);
    rig.routes(0, &[(1, 2), (2, 2)]);
    rig.run(256);
    rig.key_now(1, on(60));
    rig.key_now(2, on(64));
    rig.key_now(
        2,
        InstrumentEvent::Control {
            controller: 64,
            value: 127,
        },
    );
    rig.run(512);
    let pedal = |value| InstrumentEvent::Control {
        controller: 64,
        value,
    };
    assert_eq!(rig.heard(0), [on(60), on(64), pedal(127)]);
    assert_eq!(rig.heard(1), [on(64), pedal(127)]);
    assert_eq!(rig.heard(2), [on(64), pedal(127)]);

    // Track 1 takes keyboard 3 now; track 2 stays as it was.
    rig.routes(0, &[(1, 3), (2, 2)]);
    rig.run(512);
    assert_eq!(rig.heard(1), [off(64), pedal(0)]);
    assert_eq!((rig.heard(0), rig.heard(2)), (vec![], vec![]));

    // The play target takes keyboard 2 only: keyboard 1's key would never be let go.
    rig.routes(2, &[(1, 3), (2, 2)]);
    rig.run(512);
    assert_eq!(rig.heard(0), [off(60), off(64), pedal(0)]);
    assert_eq!(rig.heard(2), []);

    // The releases that come afterwards do no harm.
    rig.key_now(1, off(60));
    rig.key_now(2, off(64));
    rig.run(512);
    assert_eq!(rig.heard(0), [off(64)]);
    assert_eq!(rig.heard(1), []);
    assert_eq!(rig.heard(2), [off(64)]);

    // A track that takes keyboards no longer.
    rig.key_now(2, on(67));
    rig.run(512);
    rig.heard(0);
    assert_eq!(rig.heard(2), [on(67)]);
    rig.routes(2, &[(1, 3)]);
    rig.run(512);
    assert_eq!(rig.heard(2), [off(67), pedal(0)]);
    assert_eq!(
        common::audio_block_counts(),
        (0, 0),
        "(allocations, frees) inside audio blocks"
    );
}

#[test]
fn all_notes_off_lets_go_on_every_track_that_takes_keyboards() {
    let mut rig = Rig::new(256, 5_000);
    rig.routes(1, &[(1, 2)]);
    rig.run(256);
    rig.key_now(1, on(60));
    rig.key_now(2, on(64));
    rig.run(512);
    rig.heard(0);
    rig.heard(1);
    rig.send(EngineCommand::AllNotesOff);
    rig.run(512);
    assert_eq!(rig.heard(0), [off(60)]);
    assert_eq!(rig.heard(1), [off(64)]);
}

#[test]
fn the_arpeggio_of_the_play_target_leaves_the_other_tracks_their_keys() {
    let mut rig = Rig::new(256, 5_000);
    let arp = Arp {
        on: true,
        ..Arp::default()
    };
    rig.send(EngineCommand::SetArp { track: 0, arp });
    rig.routes(0, &[(1, 0)]);
    rig.send(EngineCommand::Record {
        from: 0,
        count_in_beats: 0,
        muted: TrackSet::default(),
    });
    rig.run(4_800);
    rig.key_now(1, on(60));
    rig.run(RATE);
    rig.key_now(1, off(60));
    rig.run(RATE / 2);
    assert_eq!(rig.heard(1), [on(60), off(60)], "the keys as played");
    let target = rig.heard(0);
    assert!(target.len() > 2, "the arpeggio's notes: {target:?}");
    let got = rig.recorded();
    // The key itself is the other track's alone; the arpeggio's notes the play target's.
    let raw: Vec<_> = got.iter().filter(|r| r.2 == also(0)).map(|r| r.0).collect();
    assert_eq!(raw, [on(60), off(60)]);
    assert!(got.iter().all(|r| r.2 == also(0) || r.2 == ROUTE_TARGET));
    assert_eq!(
        got.iter().filter(|r| r.2 == ROUTE_TARGET).count(),
        target.len()
    );
}

#[test]
fn every_seat_of_the_routes_can_take_a_keyboard() {
    let mut rig = Rig::new(256, 5_000);
    let routes: Vec<(u16, u8)> = (0..MAX_ALSO_KEYS)
        .map(|i| (1 + (i % 2) as u16, 9))
        .collect();
    rig.routes(1, &routes);
    rig.send(EngineCommand::Record {
        from: 0,
        count_in_beats: 0,
        muted: TrackSet::default(),
    });
    rig.run(4_800);
    rig.key_now(9, on(60));
    rig.run(4_800);
    let all: u16 = (0..MAX_ALSO_KEYS).map(also).sum();
    assert_eq!(
        rig.recorded().iter().map(|r| r.2).collect::<Vec<_>>(),
        [all]
    );
    assert_eq!(rig.heard(0), []);
}
