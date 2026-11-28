//! Round 13 P3, the reference track, without a device and without a disk: a feeder in the test
//! plays the read-ahead thread for a vocal track (the song) and for the reference, each frame
//! saying which frame of the song it is. So the output tells which of the two was heard, and
//! how much of each.

#![allow(clippy::needless_range_loop, reason = "a frame is told by its number")]

mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

use meloet_engine::{
    BlockTiming, ClipRegion, ClipTable, Effect, EffectContext, Engine, EngineCommand, EngineConfig,
    EngineParts, MixStrip, REFERENCE_SEAT, StreamChunk, StreamLayout, StreamWant, StreamWriter,
    TrackSet, stream_ring,
};
use meloet_model::TempoMap;
use rtrb::Consumer;

const RATE: u32 = 48_000;
const BLOCK: usize = 256;
const TRACK: usize = 3;
/// 10 ms and 20 ms.
const FADE: usize = 480;
const RAMP: usize = 960;

/// What the song's vocal track has on the left at a frame of the song; the right is its
/// negative.
fn song(frame: u64) -> f32 {
    0.2 + (frame % 1_000) as f32 / 5_000.0
}

/// The same for the reference: always louder than the song.
fn reference(frame: u64) -> f32 {
    0.5 + (frame % 1_000) as f32 / 10_000.0
}

struct Ring {
    seat: usize,
    writer: StreamWriter,
    now: Option<(u32, StreamLayout, u64)>,
    value: fn(u64) -> f32,
}

struct Feeder {
    rings: Vec<Ring>,
    wants: Consumer<StreamWant>,
    map: Arc<TempoMap>,
}

impl Feeder {
    fn run(&mut self) {
        let mut fresh = vec![false; self.rings.len()];
        while let Ok(want) = self.wants.pop() {
            let at = (self.rings.iter())
                .position(|r| r.seat as u32 == want.track)
                .expect("a ring of the test");
            let ring = &mut self.rings[at];
            match &mut ring.now {
                Some((generation, _, next)) if *generation == want.generation => {
                    *next = (*next).max(want.frame);
                }
                _ => {
                    let layout = StreamLayout::new(&want, &self.map, f64::from(RATE));
                    ring.now = Some((want.generation, layout, want.frame));
                    fresh[at] = true;
                }
            }
        }
        for (ring, fresh) in self.rings.iter_mut().zip(fresh) {
            let Some((generation, layout, next)) = &mut ring.now else {
                continue;
            };
            while fresh || ring.writer.waiting_frames() < RATE as usize {
                let (at, run) = layout.at(*next);
                let frames = run.min(1_024).min(ring.writer.room_frames() as u64) as u32;
                if frames == 0 {
                    break;
                }
                let value = ring.value;
                let data: Vec<f32> = (at..at + u64::from(frames))
                    .flat_map(|s| [value(s), -value(s)])
                    .collect();
                let chunk = StreamChunk {
                    generation: *generation,
                    first_frame: *next,
                    frames,
                };
                assert!(ring.writer.push(chunk, &data));
                *next += u64::from(frames);
                if ring.writer.waiting_frames() >= RATE as usize {
                    break;
                }
            }
        }
    }
}

struct Rig {
    parts: EngineParts,
    feeder: Feeder,
    out: Vec<f32>,
    frames: u64,
}

fn whole() -> ClipTable {
    ClipTable::new(vec![ClipRegion {
        start: 0,
        end: 10_000_000,
        fade_in: 0,
        fade_out: 0,
        gain: 1.0,
    }])
    .unwrap()
}

impl Rig {
    fn new() -> Rig {
        let map = common::flat_map(12_000, 4, 4);
        let mut parts = Engine::new(EngineConfig::default());
        assert!(parts.handle.set_tempo_map(map.clone()).is_ok());
        let mut rings = Vec::new();
        for (seat, value) in [(TRACK, song as fn(u64) -> f32), (REFERENCE_SEAT, reference)] {
            let (writer, reader) = stream_ring(RATE);
            assert!(parts.handle.set_stream(seat, Some(reader)).is_ok());
            assert!(parts.handle.set_clips(seat, Some(whole()), false).is_ok());
            rings.push(Ring {
                seat,
                writer,
                now: None,
                value,
            });
        }
        let wants = parts.handle.take_stream_wants().unwrap();
        let mut rig = Rig {
            parts,
            feeder: Feeder { rings, wants, map },
            out: vec![0.0; BLOCK * 2],
            frames: 0,
        };
        // A block while stopped: the engine says where it is, and the rings fill.
        rig.blocks(1);
        rig
    }

    fn send(&mut self, command: EngineCommand) {
        assert!(self.parts.handle.send(command).is_ok());
    }

    /// The left side of `count` blocks; the right must be its negative.
    fn blocks(&mut self, count: usize) -> Vec<f32> {
        let mut left = Vec::with_capacity(count * BLOCK);
        for _ in 0..count {
            self.feeder.run();
            let t_us = 1_000_000 + self.frames * 1_000_000 / u64::from(RATE);
            let timing = BlockTiming {
                callback_us: t_us,
                playback_us: t_us + 5_000,
            };
            self.parts.engine.process(&mut self.out, timing);
            self.frames += BLOCK as u64;
            for frame in self.out.as_chunks::<2>().0 {
                assert!((frame[1] + frame[0]).abs() < 1e-6, "{frame:?}");
                left.push(frame[0]);
            }
            self.parts.handle.drop_retired();
        }
        left
    }

    fn master_peak(&self) -> f32 {
        let [l, r] = self.parts.handle.meters().take_master_peak();
        l.max(r)
    }
}

fn close(got: f32, want: f32) -> bool {
    (got - want).abs() < 1e-5
}

fn no_memory_was_taken() {
    assert_eq!(common::audio_block_counts(), (0, 0));
}

#[test]
fn the_reference_is_heard_in_place_of_the_song_and_comes_and_goes_in_ten_ms() {
    let mut rig = Rig::new();
    rig.send(EngineCommand::Play { from: 0 });
    let out = rig.blocks(4);
    for n in 0..out.len() {
        assert_eq!(out[n], song(n as u64), "frame {n}");
    }
    rig.master_peak();
    rig.send(EngineCommand::SetReference {
        on: true,
        gain: 1.0,
    });
    let from = 4 * BLOCK;
    let out = rig.blocks(8);
    for k in 0..out.len() {
        let n = (from + k) as u64;
        let x = ((k + 1) as f32 / FADE as f32).min(1.0);
        let want = song(n) + (reference(n) - song(n)) * x;
        assert!(close(out[k], want), "frame {n}: {} {want}", out[k]);
    }
    // The master's meter stays the song's.
    assert!(rig.master_peak() <= 0.4 + 1e-6);
    rig.send(EngineCommand::SetReference {
        on: false,
        gain: 1.0,
    });
    let from = 12 * BLOCK;
    let out = rig.blocks(4);
    for k in 0..out.len() {
        let n = (from + k) as u64;
        let x = (1.0 - (k + 1) as f32 / FADE as f32).max(0.0);
        let want = song(n) + (reference(n) - song(n)) * x;
        assert!(close(out[k], want), "frame {n}: {} {want}", out[k]);
    }
    assert_eq!(rig.parts.handle.meters().stream_missing(), 0);
    no_memory_was_taken();
}

#[test]
fn standing_still_and_recording_the_song_is_what_is_heard() {
    let mut rig = Rig::new();
    rig.send(EngineCommand::SetReference {
        on: true,
        gain: 1.0,
    });
    // Nothing sounds while the song stands still: not the reference either.
    assert!(rig.blocks(4).iter().all(|&s| s == 0.0));
    rig.send(EngineCommand::Record {
        from: 0,
        count_in_beats: 0,
        muted: TrackSet::default(),
    });
    let out = rig.blocks(6);
    for n in 0..out.len() {
        assert_eq!(out[n], song(n as u64), "frame {n}");
    }
    // Stopped and played again: the reference comes in from the start of the play.
    rig.send(EngineCommand::Stop { t_us: 0 });
    rig.blocks(2);
    rig.send(EngineCommand::Play { from: 0 });
    let out = rig.blocks(4);
    for k in FADE..out.len() {
        assert!(close(out[k], reference(k as u64)), "frame {k}");
    }
    no_memory_was_taken();
}

#[test]
fn the_gain_comes_at_once_while_not_heard_and_over_twenty_ms_while_heard() {
    let mut rig = Rig::new();
    rig.send(EngineCommand::SetReference {
        on: true,
        gain: 0.5,
    });
    rig.send(EngineCommand::Play { from: 0 });
    let out = rig.blocks(4);
    for k in FADE..out.len() {
        assert!(close(out[k], reference(k as u64) * 0.5), "frame {k}");
    }
    rig.send(EngineCommand::SetReference {
        on: true,
        gain: 0.25,
    });
    let from = 4 * BLOCK;
    let out = rig.blocks(6);
    for k in 0..out.len() {
        let n = (from + k) as u64;
        let gain = 0.5 - 0.25 * ((k + 1) as f32 / RAMP as f32).min(1.0);
        assert!(close(out[k], reference(n) * gain), "frame {n}: {}", out[k]);
    }
    // A gain that is no number changes nothing.
    rig.send(EngineCommand::SetReference {
        on: true,
        gain: f32::NAN,
    });
    let from = 10 * BLOCK;
    let out = rig.blocks(2);
    for k in 0..out.len() {
        assert!(close(out[k], reference((from + k) as u64) * 0.25));
    }
    no_memory_was_taken();
}

/// A plugin on the master that holds everything back by `LAG` frames.
struct Lag {
    line: Box<[[f32; 2]]>,
    at: usize,
    says: Arc<AtomicU32>,
}

const LAG: u32 = 100;

impl Effect for Lag {
    fn prepare(&mut self, _sample_rate: f32, _max_frames: usize) {}
    fn set_param(&mut self, _index: u32, _value: f32) {}
    fn process(&mut self, left: &mut [f32], right: &mut [f32], _ctx: &EffectContext) {
        let length = self.line.len();
        let delay = self.says.load(Relaxed) as usize;
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            self.line[self.at] = [*l, *r];
            [*l, *r] = self.line[(self.at + length - delay) % length];
            self.at = (self.at + 1) % length;
        }
    }
    fn reset(&mut self) {}
    fn latency(&self) -> u32 {
        self.says.load(Relaxed)
    }
}

/// The master holds the song back by `frames` from the next blocks on.
fn hold_back(rig: &mut Rig, frames: u32) {
    let lag = Box::new(Lag {
        line: vec![[0.0; 2]; 4_096].into_boxed_slice(),
        at: 0,
        says: Arc::new(AtomicU32::new(frames)),
    });
    assert!(
        (rig.parts.handle)
            .set_effect(MixStrip::Master, 0, Some(lag))
            .is_ok()
    );
    rig.blocks(2);
}

#[test]
fn the_reference_waits_as_long_as_the_master_holds_the_song_back() {
    let mut rig = Rig::new();
    hold_back(&mut rig, LAG);
    rig.send(EngineCommand::Play { from: 0 });
    let out = rig.blocks(4);
    let lag = LAG as usize;
    for n in lag..out.len() {
        assert_eq!(out[n], song((n - lag) as u64), "frame {n}");
    }
    rig.send(EngineCommand::SetReference {
        on: true,
        gain: 1.0,
    });
    let from = 4 * BLOCK;
    let out = rig.blocks(8);
    // Once the reference has gone over to where the song is (10 ms) and is heard alone.
    for k in 2 * FADE..out.len() {
        let n = from + k;
        assert!(
            close(out[k], reference((n - lag) as u64)),
            "frame {n}: {} {}",
            out[k],
            reference((n - lag) as u64)
        );
    }
    no_memory_was_taken();
}

#[test]
fn stopping_while_the_master_holds_the_song_back_turns_to_the_song_where_it_stopped() {
    let mut rig = Rig::new();
    let lag = 1_000;
    hold_back(&mut rig, lag as u32);
    rig.send(EngineCommand::SetReference {
        on: true,
        gain: 1.0,
    });
    rig.send(EngineCommand::Play { from: 0 });
    let played = 12 * BLOCK;
    rig.blocks(12);
    rig.send(EngineCommand::Stop { t_us: 0 });
    let out = rig.blocks(8);
    // What the master still holds of the song when it stops was not heard: the reference
    // is, up to where the song stopped.
    for k in 0..lag {
        let n = (played + k - lag) as u64;
        assert!(close(out[k], reference(n)), "frame {k}: {}", out[k]);
    }
    no_memory_was_taken();
}

#[test]
fn a_reference_given_again_later_brings_nothing_of_the_one_before() {
    let mut rig = Rig::new();
    let lag = 2_000;
    hold_back(&mut rig, lag as u32);
    rig.send(EngineCommand::SetReference {
        on: true,
        gain: 1.0,
    });
    rig.send(EngineCommand::Play { from: 0 });
    rig.blocks(16);
    // Taken away as the core does it: no clip, the ring stays.
    let handle = &mut rig.parts.handle;
    assert!(handle.set_clips(REFERENCE_SEAT, None, true).is_ok());
    rig.blocks(20);
    let handle = &mut rig.parts.handle;
    assert!(
        handle
            .set_clips(REFERENCE_SEAT, Some(whole()), true)
            .is_ok()
    );
    let out = rig.blocks(8);
    // While the master still holds back what came before the new one, the reference part is
    // silence: only the song going out (no more than 0.4), never the reference before.
    for k in 0..lag {
        assert!(
            (-1e-6..=0.4 + 1e-6).contains(&out[k]),
            "frame {k}: {}",
            out[k]
        );
    }
    no_memory_was_taken();
}
