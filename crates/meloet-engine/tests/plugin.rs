//! A plugin slot where an instrument and an effect go (docs/architecture.md 20-2), with the
//! plugin's end of the shared memory on a thread of this process. The audio thread's side
//! allocates nothing, also while a slot stops.

// The plugin's end of the tests sleeps (a slow plugin); the engine's side never does.
#![allow(clippy::disallowed_methods)]

mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::thread::JoinHandle;

use meloet_engine::{
    AutoLane, BlockTiming, ClipRegion, ClipTable, Effect, EffectContext, Engine, EngineCommand,
    EngineConfig, EngineParts, Instrument, InstrumentEvent, MixStrip, PluginBlock, PluginEffect,
    PluginInstrument, PluginSlot, Sequence, SequenceEvent, StreamChunk, StreamLayout, StreamWant,
    StreamWriter, stream_ring,
};
use meloet_model::{AutoTarget, TempoMap};
use meloet_os::clock::monotonic_ns;
use meloet_plugin::ipc::{
    Bell, EngineEnd, FromPlugin, Geometry, Mapping, PluginEnd, ToPlugin, Transport, block_flags,
};
use rtrb::Consumer;

const GEOMETRY: Geometry = Geometry {
    max_frames: 256,
    channels: 2,
    slots: 2,
    to_plugin_events: 64,
    from_plugin_events: 16,
};
/// Long blocks, so that their deadline (most of a block) is far away on a busy PC.
const DEVICE_FRAMES: usize = 9600;

struct FakeHost {
    quit: Arc<AtomicBool>,
    /// The notes held, as the plugin's end heard them.
    held: Arc<AtomicU32>,
    resets: Arc<AtomicU32>,
    /// How long every block takes the plugins, in milliseconds.
    slow_ms: Arc<AtomicU32>,
    map: Arc<Mapping>,
    thread: Option<JoinHandle<()>>,
}

impl FakeHost {
    /// Slot 0 is an instrument: 0.1 on the left and 0.2 on the right for every key held.
    /// Slot 1 is an effect: the input times its parameter 3 (0.5 at first), a NaN when the
    /// parameter is 1. Both say a latency of 32 frames with their first block.
    fn start(map: &Arc<Mapping>) -> FakeHost {
        let quit = Arc::new(AtomicBool::new(false));
        let held = Arc::new(AtomicU32::new(0));
        let resets = Arc::new(AtomicU32::new(0));
        let slow_ms = Arc::new(AtomicU32::new(0));
        let thread = {
            let (map, quit, held, resets) =
                (map.clone(), quit.clone(), held.clone(), resets.clone());
            let slow_ms = slow_ms.clone();
            std::thread::spawn(move || {
                let work = || {
                    let ms = u64::from(slow_ms.load(Relaxed));
                    std::thread::sleep(std::time::Duration::from_millis(ms));
                };
                let bell = Bell::new(map.clone());
                let mut instrument = PluginEnd::new(map.clone(), 0).unwrap();
                let mut effect = PluginEnd::new(map, 1).unwrap();
                let (mut left, mut right) = ([0.0f32; 256], [0.0f32; 256]);
                let mut factor = 0.5f32;
                let mut first = [true; 2];
                while !quit.load(Relaxed) {
                    let seen = bell.count();
                    let mut worked = false;
                    if let Some(block) = instrument.take_request() {
                        worked = true;
                        if block.flags & block_flags::RESET != 0 {
                            held.store(0, Relaxed);
                            resets.fetch_add(1, Relaxed);
                        }
                        while let Some(event) = instrument.pop_event() {
                            match event {
                                ToPlugin::Midi {
                                    data: [0x90, _, 1..=127],
                                    ..
                                } => held.fetch_add(1, Relaxed),
                                ToPlugin::Midi {
                                    data: [0x80, ..], ..
                                } => held.fetch_sub(1, Relaxed),
                                _ => 0,
                            };
                        }
                        let keys = held.load(Relaxed) as f32;
                        left[..block.frames].fill(0.1 * keys);
                        right[..block.frames].fill(0.2 * keys);
                        instrument.write_output(0, &left[..block.frames]);
                        instrument.write_output(1, &right[..block.frames]);
                        if std::mem::take(&mut first[0]) {
                            instrument.push_event(FromPlugin::Latency { frames: 32 });
                        }
                        work();
                        instrument.finish();
                    }
                    if let Some(block) = effect.take_request() {
                        worked = true;
                        while let Some(event) = effect.pop_event() {
                            if let ToPlugin::Param { id: 3, value, .. } = event {
                                factor = value as f32;
                            }
                        }
                        let factor = if factor == 1.0 { f32::NAN } else { factor };
                        for channel in 0..2 {
                            effect.read_input(channel, &mut left[..block.frames]);
                            left[..block.frames].iter_mut().for_each(|x| *x *= factor);
                            effect.write_output(channel, &left[..block.frames]);
                        }
                        if std::mem::take(&mut first[1]) {
                            effect.push_event(FromPlugin::Latency { frames: 32 });
                        }
                        work();
                        effect.finish();
                    }
                    if !worked {
                        bell.wait(seen, 20_000_000);
                    }
                }
            })
        };
        FakeHost {
            quit,
            held,
            resets,
            slow_ms,
            map: map.clone(),
            thread: Some(thread),
        }
    }

    /// The host process is gone: nothing answers any more.
    fn stop(&mut self) {
        self.quit.store(true, Relaxed);
        Bell::new(self.map.clone()).ring();
        if let Some(thread) = self.thread.take() {
            thread.join().unwrap();
        }
    }
}

impl Drop for FakeHost {
    fn drop(&mut self) {
        self.stop();
    }
}

fn slot(
    map: &Arc<Mapping>,
    slot: u32,
    block: &Arc<PluginBlock>,
) -> (PluginSlot, Arc<meloet_engine::PluginWatch>) {
    PluginSlot::new(EngineEnd::new(map.clone(), slot).unwrap(), block.clone(), 0)
}

#[test]
fn a_plugin_sits_where_an_instrument_and_an_effect_go() {
    let map = Arc::new(Mapping::create(GEOMETRY).unwrap());
    let EngineParts {
        mut engine,
        mut handle,
        ..
    } = Engine::new(EngineConfig {
        sample_rate: 48_000,
        max_frames: 256,
        max_tracks: 2,
        ..EngineConfig::default()
    });
    engine.prepare(48_000);
    let block = handle.plugin_block().clone();
    let (instrument, instrument_watch) = slot(&map, 0, &block);
    let (effect, effect_watch) = slot(&map, 1, &block);
    let mut host = FakeHost::start(&map);

    handle
        .swap_instrument(0, Box::new(PluginInstrument(instrument)))
        .ok()
        .unwrap();
    handle
        .set_effect(MixStrip::Track(0), 0, Some(Box::new(PluginEffect(effect))))
        .ok()
        .unwrap();
    handle
        .send(EngineCommand::Audition {
            track: 0,
            keys: meloet_engine::Chord::new(&[60, 64]),
            velocity: 100,
        })
        .ok()
        .unwrap();
    let mut out = vec![0.0f32; DEVICE_FRAMES * 2];
    engine.process(&mut out, BlockTiming::default());
    // Two keys through the instrument (0.2 and 0.4), halved by the effect; the fades of the
    // first block are over at its end.
    let last = &out[out.len() - 2..];
    assert!(
        (last[0] - 0.1).abs() < 1e-6 && (last[1] - 0.2).abs() < 1e-6,
        "{last:?}"
    );
    assert_eq!(host.held.load(Relaxed), 2);
    assert_eq!(instrument_watch.latency(), 32);
    assert_eq!(effect_watch.latency(), 32);

    // A parameter through the effect's ring; then one that makes the plugin give NaN, which
    // becomes silence and not a NaN in the mix.
    handle
        .send(EngineCommand::SetEffectParam {
            strip: MixStrip::Track(0),
            slot: 0,
            param: 3,
            value: 0.25,
        })
        .ok()
        .unwrap();
    engine.process(&mut out, BlockTiming::default());
    let last = &out[out.len() - 2..];
    assert!(
        (last[0] - 0.05).abs() < 1e-6 && (last[1] - 0.1).abs() < 1e-6,
        "{last:?}"
    );
    handle
        .send(EngineCommand::SetEffectParam {
            strip: MixStrip::Track(0),
            slot: 0,
            param: 3,
            value: 1.0,
        })
        .ok()
        .unwrap();
    engine.process(&mut out, BlockTiming::default());
    assert!(out.iter().all(|x| x.is_finite()));
    assert_eq!(&out[out.len() - 2..], [0.0, 0.0]);
    handle
        .send(EngineCommand::SetEffectParam {
            strip: MixStrip::Track(0),
            slot: 0,
            param: 3,
            value: 0.5,
        })
        .ok()
        .unwrap();
    engine.process(&mut out, BlockTiming::default());
    assert!(!instrument_watch.stopped() && !effect_watch.stopped());
    assert_eq!(
        (instrument_watch.unanswered(), effect_watch.unanswered()),
        (0, 0)
    );

    // The host process goes. The engine goes on: the first block waits out its deadline, the
    // second waits for the missing answer once more, and then both slots are stopped (the
    // effect with the instrument: they are in one host process) and cost no time.
    host.stop();
    let began = monotonic_ns();
    engine.process(&mut out, BlockTiming::default());
    assert!(!instrument_watch.stopped() && !effect_watch.stopped());
    engine.process(&mut out, BlockTiming::default());
    let took = monotonic_ns() - began;
    assert!(instrument_watch.stopped() && effect_watch.stopped());
    assert_eq!(
        (instrument_watch.unanswered(), effect_watch.unanswered()),
        (2, 1)
    );
    assert!(out.iter().all(|x| *x == 0.0));
    // One deadline a block (most of a block of 0.2 s, shared), not one for every stretch or
    // slot.
    assert!(took < 450_000_000, "{took}");
    let began = monotonic_ns();
    engine.process(&mut out, BlockTiming::default());
    assert!(monotonic_ns() - began < 100_000_000);

    assert_eq!(common::audio_block_counts(), (0, 0));
    drop(engine);
    while handle.take_retired().is_some() || handle.take_retired_effect().is_some() {}
}

#[test]
fn a_stopped_effect_lets_the_sound_through_and_a_reset_reaches_the_plugin() {
    let map = Arc::new(Mapping::create(GEOMETRY).unwrap());
    let block = Arc::new(PluginBlock::default());
    let (instrument, _) = slot(&map, 0, &block);
    let (effect, watch) = slot(&map, 1, &block);
    let (mut instrument, mut effect) = (PluginInstrument(instrument), PluginEffect(effect));
    let mut host = FakeHost::start(&map);
    let ctx = EffectContext::at_tempo(120.0);
    let patient = || block.set_deadline(monotonic_ns() + 5_000_000_000);
    let (mut left, mut right) = (vec![0.0f32; 600], vec![0.0f32; 600]);

    {
        let _audio = meloet_engine::rt::enter();
        // Longer than the slot's block: rendered in pieces.
        patient();
        instrument.event(InstrumentEvent::NoteOn {
            note: 60,
            velocity: 100,
        });
        instrument.event(InstrumentEvent::PitchBend { value: -8192 });
        instrument.event(InstrumentEvent::Control {
            controller: 64,
            value: 127,
        });
        instrument.render(&mut left, &mut right);
        assert!(left.iter().all(|x| *x == 0.1) && right.iter().all(|x| *x == 0.2));
        effect.process(&mut left, &mut right, &ctx);
        assert!(left.iter().all(|x| *x == 0.05) && right.iter().all(|x| *x == 0.1));

        patient();
        instrument.reset();
        instrument.render(&mut left[..64], &mut right[..64]);
        assert!(left[..64].iter().all(|x| *x == 0.0));
    }
    assert_eq!(host.resets.load(Relaxed), 1);

    host.stop();
    {
        let _audio = meloet_engine::rt::enter();
        left.fill(0.7);
        right.fill(-0.7);
        for round in 0..3 {
            block.set_deadline(monotonic_ns() + 3_000_000);
            effect.process(&mut left, &mut right, &ctx);
            assert!(
                left.iter().all(|x| *x == 0.7) && right.iter().all(|x| *x == -0.7),
                "round {round}"
            );
            instrument.render(&mut left[..10], &mut right[..10]);
            assert!(left[..10].iter().all(|x| *x == 0.0));
            left.fill(0.7);
            right.fill(-0.7);
        }
        effect.set_param(3, 0.25);
        effect.reset();
    }
    assert!(watch.stopped());
    assert_eq!(watch.unanswered(), 2);
    assert_eq!(common::audio_block_counts(), (0, 0));
}

#[test]
fn an_export_slot_waits_for_a_slow_plugin_and_stops_when_no_answer_can_come() {
    let map = Arc::new(Mapping::create(GEOMETRY).unwrap());
    // The block's deadline is long past: an export's slot does not look at it.
    let block = Arc::new(PluginBlock::default());
    let export =
        |at| PluginSlot::for_export(EngineEnd::new(map.clone(), at).unwrap(), block.clone(), 0);
    let ((instrument, instrument_watch), (effect, effect_watch)) = (export(0), export(1));
    let (mut instrument, mut effect) = (PluginInstrument(instrument), PluginEffect(effect));
    let mut host = FakeHost::start(&map);
    // Every block takes the plugins eight times the 5 ms a block of 256 frames lasts.
    host.slow_ms.store(40, Relaxed);
    let ctx = EffectContext::at_tempo(120.0);
    let (mut left, mut right) = (vec![0.0f32; 600], vec![0.0f32; 600]);

    {
        let _audio = meloet_engine::rt::enter();
        instrument.event(InstrumentEvent::NoteOn {
            note: 60,
            velocity: 100,
        });
        for round in 0..3 {
            // Asked ahead, as the engine does, and not.
            if round == 1 {
                instrument.ask(256);
            }
            let began = monotonic_ns();
            instrument.render(&mut left, &mut right);
            effect.process(&mut left, &mut right, &ctx);
            // Three pieces each.
            assert!(monotonic_ns() - began >= 200_000_000, "round {round}");
            assert!(
                left.iter().all(|x| *x == 0.05) && right.iter().all(|x| *x == 0.1),
                "round {round}"
            );
        }
    }
    assert!(!instrument_watch.stopped() && !effect_watch.stopped());
    assert_eq!(
        (instrument_watch.unanswered(), effect_watch.unanswered()),
        (0, 0)
    );

    // The host process ends, and the control side sees that a little later.
    host.stop();
    let marker = {
        let map = map.clone();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(100));
            map.mark_stopped();
        })
    };
    {
        let _audio = meloet_engine::rt::enter();
        left.fill(0.7);
        right.fill(-0.7);
        effect.process(&mut left, &mut right, &ctx);
        assert!(left.iter().all(|x| *x == 0.7) && right.iter().all(|x| *x == -0.7));
        assert!(effect_watch.stopped());
        // The other slot of the process stops without a wait of its own.
        let began = monotonic_ns();
        instrument.render(&mut left, &mut right);
        assert!(monotonic_ns() - began < 50_000_000);
        assert!(left.iter().all(|x| *x == 0.0));
        assert!(instrument_watch.stopped());
    }
    marker.join().unwrap();
    assert_eq!(common::audio_block_counts(), (0, 0));
}

/// The keys' messages the plugin's end finds in its ring.
fn midi_heard(host: &mut PluginEnd) -> Vec<[u8; 3]> {
    let mut heard = Vec::new();
    while let Some(event) = host.pop_event() {
        if let ToPlugin::Midi { data, .. } = event {
            heard.push(data);
        }
    }
    heard
}

#[test]
fn a_note_off_that_found_the_ring_full_is_sent_once_there_is_room() {
    let map = Arc::new(Mapping::create(GEOMETRY).unwrap());
    let block = Arc::new(PluginBlock::default());
    let (instrument, _) = slot(&map, 0, &block);
    let mut instrument = PluginInstrument(instrument);
    let mut host = PluginEnd::new(map.clone(), 0).unwrap();
    let wheel = InstrumentEvent::Control {
        controller: 1,
        value: 0,
    };
    let (mut left, mut right) = ([0.0f32; 16], [0.0f32; 16]);

    {
        let _audio = meloet_engine::rt::enter();
        instrument.event(InstrumentEvent::NoteOn {
            note: 60,
            velocity: 100,
        });
        // The host process is late: what is played meanwhile fills the ring.
        for _ in 0..GEOMETRY.to_plugin_events {
            instrument.event(wheel);
        }
        instrument.event(InstrumentEvent::NoteOff { note: 60 });
        instrument.event(InstrumentEvent::Control {
            controller: 64,
            value: 0,
        });
        instrument.event(InstrumentEvent::AllNotesOff);
    }
    // It catches up: none of them is there.
    let heard = midi_heard(&mut host);
    assert!(
        heard
            .iter()
            .all(|data| *data == [0x90, 60, 100] || data[1] == 1)
    );
    {
        let _audio = meloet_engine::rt::enter();
        // The next message has them before it.
        instrument.event(InstrumentEvent::NoteOn {
            note: 62,
            velocity: 100,
        });
    }
    assert_eq!(
        midi_heard(&mut host),
        [
            [0xb0, 64, 0],
            [0xb0, 123, 0],
            [0x80, 60, 0],
            [0x90, 62, 100]
        ]
    );

    {
        let _audio = meloet_engine::rt::enter();
        for _ in 0..GEOMETRY.to_plugin_events {
            instrument.event(wheel);
        }
        instrument.event(InstrumentEvent::NoteOff { note: 62 });
    }
    assert!(!midi_heard(&mut host).contains(&[0x80, 62, 0]));
    {
        let _audio = meloet_engine::rt::enter();
        // The next block has it, though nothing else was played; nobody answers that block.
        block.set_deadline(monotonic_ns());
        instrument.render(&mut left, &mut right);
    }
    assert_eq!(midi_heard(&mut host), [[0x80, 62, 0]]);
    assert_eq!(common::audio_block_counts(), (0, 0));
}

/// A host that answers every block of both slots (silence from slot 0, the input from slot 1)
/// and writes down what each was told of the song: `(slot, frames, transport)`.
type Told = (u32, usize, Transport);

fn telling_host(map: &Arc<Mapping>, quit: &Arc<AtomicBool>) -> JoinHandle<Vec<Told>> {
    let (map, quit) = (map.clone(), quit.clone());
    std::thread::spawn(move || {
        let mut log = Vec::new();
        let bell = Bell::new(map.clone());
        let mut ends = [0, 1].map(|slot| PluginEnd::new(map.clone(), slot).unwrap());
        let mut buf = [0.0f32; 256];
        while !quit.load(Relaxed) {
            let seen = bell.count();
            let mut worked = false;
            for (slot, end) in ends.iter_mut().enumerate() {
                let Some(block) = end.take_request() else {
                    continue;
                };
                worked = true;
                while end.pop_event().is_some() {}
                log.push((slot as u32, block.frames, end.transport()));
                for channel in 0..2 {
                    end.read_input(channel, &mut buf[..block.frames]);
                    if slot == 0 {
                        buf.fill(0.0);
                    }
                    end.write_output(channel, &buf[..block.frames]);
                }
                end.finish();
            }
            if !worked {
                bell.wait(seen, 20_000_000);
            }
        }
        log
    })
}

/// Where the song is goes to each plugin with its own call, not through what all slots of the
/// engine share: two slots are told two things in the same block.
#[test]
fn each_slot_is_told_the_song_with_its_own_call() {
    let map = Arc::new(Mapping::create(GEOMETRY).unwrap());
    let block = Arc::new(PluginBlock::default());
    let (instrument, _) = slot(&map, 0, &block);
    let (effect, _) = slot(&map, 1, &block);
    let (mut instrument, mut effect) = (PluginInstrument(instrument), PluginEffect(effect));
    let quit = Arc::new(AtomicBool::new(false));
    let host = telling_host(&map, &quit);

    let here = Transport {
        flags: Transport::PLAYING,
        meter_num: 6,
        meter_den: 8,
        tempo_bpm: 90.0,
        position_quarters: 12.5,
        bar_start_quarters: 12.0,
        loop_start_quarters: 4.0,
        loop_end_quarters: 16.0,
        position_frames: 400_000,
        bar: 4,
    };
    let there = Transport {
        position_quarters: 13.0,
        position_frames: 416_000,
        ..here
    };
    let ctx = EffectContext {
        tempo_bpm: 90.0,
        transport: there,
    };
    let (mut left, mut right) = (vec![0.0f32; 100], vec![0.0f32; 100]);
    {
        let _audio = meloet_engine::rt::enter();
        block.set_deadline(monotonic_ns() + 5_000_000_000);
        // Asked ahead, as the engine does: the block that is submitted here carries it.
        instrument.told(&here);
        instrument.ask(100);
        effect.process(&mut left, &mut right, &ctx);
        instrument.render(&mut left, &mut right);
        // Not asked ahead, and told something else meanwhile.
        instrument.told(&there);
        instrument.render(&mut left, &mut right);
    }
    quit.store(true, Relaxed);
    Bell::new(map.clone()).ring();
    let mut told = host.join().unwrap();
    told.sort_by_key(|&(slot, ..)| slot);
    assert_eq!(told, [(0, 100, here), (0, 100, there), (1, 100, there)]);
    assert_eq!(common::audio_block_counts(), (0, 0));
}

/// Through the engine: an instrument on a track is told the head of each of its stretches,
/// an effect on the master the head of the piece, in the same block.
#[test]
fn the_engine_tells_a_track_its_stretch_and_the_master_the_piece() {
    let map = Arc::new(Mapping::create(GEOMETRY).unwrap());
    let EngineParts {
        mut engine,
        mut handle,
        ..
    } = Engine::new(EngineConfig {
        sample_rate: 48_000,
        max_frames: 256,
        max_tracks: 2,
        ..EngineConfig::default()
    });
    engine.prepare(48_000);
    let block = handle.plugin_block().clone();
    let (instrument, instrument_watch) = slot(&map, 0, &block);
    let (effect, effect_watch) = slot(&map, 1, &block);
    let quit = Arc::new(AtomicBool::new(false));
    let host = telling_host(&map, &quit);

    let instrument = Box::new(PluginInstrument(instrument));
    handle.swap_instrument(0, instrument).ok().unwrap();
    let effect = Some(Box::new(PluginEffect(effect)) as Box<dyn Effect>);
    handle.set_effect(MixStrip::Master, 0, effect).ok().unwrap();
    // At 120 a quarter note is 24 000 frames: a key or a key let go every 100 frames, 50
    // frames into the block.
    let events = (0..400u64)
        .map(|n| SequenceEvent {
            tick: n * 8 + 4,
            event: match n % 2 {
                0 => InstrumentEvent::NoteOn {
                    note: 60,
                    velocity: 100,
                },
                _ => InstrumentEvent::NoteOff { note: 60 },
            },
        })
        .collect();
    handle.swap_sequence(0, Sequence::new(events)).ok().unwrap();
    handle.send(EngineCommand::Play { from: 0 }).ok().unwrap();
    let mut out = vec![0.0f32; DEVICE_FRAMES * 2];
    engine.process(&mut out, BlockTiming::default());

    quit.store(true, Relaxed);
    Bell::new(map.clone()).ring();
    let told = host.join().unwrap();
    assert_eq!(
        (instrument_watch.unanswered(), effect_watch.unanswered()),
        (0, 0)
    );
    let of = |which: u32| told.iter().filter(move |&&(slot, ..)| slot == which);
    // The instrument: every stretch, each told the frame it begins on.
    let mut at = 0;
    let mut cut = 0;
    for &(_, frames, t) in of(0) {
        assert_eq!(t.position_frames, at as i64);
        assert_eq!(t.flags, Transport::PLAYING);
        assert!((t.position_quarters - at as f64 / 24_000.0).abs() < 1e-9);
        cut += usize::from(at % 256 != 0);
        at += frames;
    }
    assert_eq!(at, DEVICE_FRAMES);
    // A stretch begins on every key: 50, 150, ... of the block.
    assert_eq!(cut, DEVICE_FRAMES / 100);
    // The effect on the master: every piece, each told its first frame.
    let pieces: Vec<(usize, i64)> = of(1).map(|&(_, n, t)| (n, t.position_frames)).collect();
    let want: Vec<(usize, i64)> = (0..DEVICE_FRAMES)
        .step_by(256)
        .map(|head| ((DEVICE_FRAMES - head).min(256), head as i64))
        .collect();
    assert_eq!(pieces, want);

    assert_eq!(common::audio_block_counts(), (0, 0));
    drop(engine);
    while handle.take_retired().is_some() || handle.take_retired_effect().is_some() {}
}

/// A block asked for in one block of the engine and rendered only in a later one is not that
/// later block's answer: the slot asks again with what it is told then.
#[test]
fn an_ask_left_from_an_earlier_block_of_the_engine_is_not_taken_as_the_answer() {
    let map = Arc::new(Mapping::create(GEOMETRY).unwrap());
    let block = Arc::new(PluginBlock::default());
    let (instrument, watch) = slot(&map, 0, &block);
    let mut instrument = PluginInstrument(instrument);
    let quit = Arc::new(AtomicBool::new(false));
    let host = telling_host(&map, &quit);

    let then = Transport {
        flags: Transport::PLAYING,
        position_quarters: 4.0,
        position_frames: 96_000,
        ..Transport::default()
    };
    let now = Transport {
        position_quarters: 12.0,
        position_frames: 288_000,
        ..then
    };
    let (mut left, mut right) = (vec![0.0f32; 256], vec![0.0f32; 256]);
    {
        let _audio = meloet_engine::rt::enter();
        block.set_deadline(monotonic_ns() + 5_000_000_000);
        instrument.told(&then);
        instrument.ask(256);
        // A later block of the engine, of the same length.
        block.set_deadline(monotonic_ns() + 10_000_000_000);
        instrument.told(&now);
        instrument.render(&mut left, &mut right);
    }
    quit.store(true, Relaxed);
    Bell::new(map.clone()).ring();
    let told = host.join().unwrap();
    assert_eq!(told, [(0, 256, then), (0, 256, now)]);
    assert_eq!(watch.unanswered(), 0);
    assert_eq!(common::audio_block_counts(), (0, 0));
}

/// The baked sound of the frozen track: one value, so that a block of it alone is told apart
/// from a block the plugin did not answer.
const BAKED: f32 = 0.001;

/// Plays the read-ahead thread for a frozen track's baked sound, as far as asked.
struct Feeder {
    writer: StreamWriter,
    wants: Consumer<StreamWant>,
    map: Arc<TempoMap>,
    now: Option<(u32, StreamLayout, u64)>,
}

impl Feeder {
    fn run(&mut self) {
        let mut fresh = false;
        while let Ok(want) = self.wants.pop() {
            match &mut self.now {
                Some((generation, _, next)) if *generation == want.generation => {
                    *next = (*next).max(want.frame);
                }
                _ => {
                    let layout = StreamLayout::new(&want, &self.map, 48_000.0);
                    self.now = Some((want.generation, layout, want.frame));
                    fresh = true;
                }
            }
        }
        let Some((generation, layout, next)) = &mut self.now else {
            return;
        };
        while fresh || self.writer.waiting_frames() < 48_000 {
            let (_, run) = layout.at(*next);
            let frames = run.min(1_024).min(self.writer.room_frames() as u64) as u32;
            if frames == 0 {
                break;
            }
            let data = vec![BAKED; frames as usize * 2];
            let chunk = StreamChunk {
                generation: *generation,
                first_frame: *next,
                frames,
            };
            assert!(self.writer.push(chunk, &data));
            *next += u64::from(frames);
        }
    }
}

/// The track of [`frozen_track`].
const TRACK: usize = 0;

/// An engine at 120 with the plugin instrument of slot 0 of `map` on [`TRACK`], whose baked
/// sound is a minute from the head of the song, and the feeder of that sound. Told it may
/// be frozen; not yet frozen.
fn frozen_track(map: &Arc<Mapping>) -> (EngineParts, Feeder) {
    let mut parts = Engine::new(EngineConfig {
        sample_rate: 48_000,
        max_frames: 256,
        max_tracks: 4,
        ..EngineConfig::default()
    });
    parts.engine.prepare(48_000);
    let tempo_map = common::flat_map(12_000, 4, 4);
    assert!(parts.handle.set_tempo_map(tempo_map.clone()).is_ok());
    let block = parts.handle.plugin_block().clone();
    let (instrument, _) = slot(map, 0, &block);
    let instrument = Box::new(PluginInstrument(instrument));
    assert!(parts.handle.swap_instrument(TRACK, instrument).is_ok());
    let (writer, reader) = stream_ring(48_000);
    assert!(parts.handle.set_stream(TRACK, Some(reader)).is_ok());
    let feeder = Feeder {
        writer,
        wants: parts.handle.take_stream_wants().unwrap(),
        map: tempo_map,
        now: None,
    };
    let region = ClipRegion {
        start: 0,
        end: 60 * 48_000,
        fade_in: 0,
        fade_out: 0,
        gain: 1.0,
    };
    let table = ClipTable::new(vec![region]).unwrap();
    assert!(parts.handle.set_clips(TRACK, Some(table), true).is_ok());
    assert!(parts.handle.send(frozen(false)).is_ok());
    (parts, feeder)
}

fn frozen(on: bool) -> EngineCommand {
    EngineCommand::SetFrozen { track: TRACK, on }
}

/// `count` blocks of the device, each after the feeder's turn; the left channel of them. At
/// 120 a quarter is 24 000 frames, and a block is 0.4 of one.
fn blocks(parts: &mut EngineParts, feeder: &mut Feeder, count: usize) -> Vec<f32> {
    let mut out = vec![0.0f32; DEVICE_FRAMES * 2];
    let mut left = Vec::with_capacity(count * DEVICE_FRAMES);
    for _ in 0..count {
        feeder.run();
        parts.engine.process(&mut out, BlockTiming::default());
        parts.handle.drop_retired();
        left.extend(out.as_chunks::<2>().0.iter().map(|f| f[0]));
    }
    left
}

/// A plugin instrument on a frozen track sounds, after the thaw, from where the song is: the
/// block it was asked for when only the baked sound came to be heard is not taken.
#[test]
fn a_thawed_plugin_instrument_sounds_from_where_the_song_is() {
    let map = Arc::new(Mapping::create(GEOMETRY).unwrap());
    let quit = Arc::new(AtomicBool::new(false));
    // Answers every block with where the song was when it was asked for: 0.01 a quarter.
    let host = {
        let (map, quit) = (map.clone(), quit.clone());
        std::thread::spawn(move || {
            let bell = Bell::new(map.clone());
            let mut end = PluginEnd::new(map, 0).unwrap();
            let mut buf = [0.0f32; 256];
            while !quit.load(Relaxed) {
                let seen = bell.count();
                if let Some(block) = end.take_request() {
                    while end.pop_event().is_some() {}
                    let at = end.transport().position_quarters as f32 * 0.01;
                    buf[..block.frames].fill(at);
                    end.write_output(0, &buf[..block.frames]);
                    end.write_output(1, &buf[..block.frames]);
                    end.finish();
                } else {
                    bell.wait(seen, 20_000_000);
                }
            }
        })
    };

    let (mut parts, mut feeder) = frozen_track(&map);
    assert!(parts.handle.send(EngineCommand::Play { from: 0 }).is_ok());
    // Live for 4 quarters, then frozen for 8 more.
    blocks(&mut parts, &mut feeder, 10);
    assert!(parts.handle.send(frozen(true)).is_ok());
    let heard = blocks(&mut parts, &mut feeder, 20);
    // Thawed at quarter 12: the plugin's share comes up over 10 ms (480 frames), so at the
    // end of the first 256 frames it is over half of 0.12.
    assert!(parts.handle.send(frozen(false)).is_ok());
    let thawed = blocks(&mut parts, &mut feeder, 1);
    quit.store(true, Relaxed);
    Bell::new(map.clone()).ring();
    host.join().unwrap();

    let alone = heard
        .iter()
        .rposition(|x| *x != BAKED)
        .map_or(0, |at| at + 1);
    assert!(alone < heard.len(), "the baked sound is heard alone");
    assert!(
        thawed[255] > 0.05,
        "the first block after the thaw is the plugin's answer from the freeze: {}",
        thawed[255]
    );
    assert_eq!(common::audio_block_counts(), (0, 0));
}

/// A plugin instrument on a frozen track is sent no automation while only the baked sound is
/// heard, so its first block after the thaw comes with the lane's value where the song is,
/// not with what the ring to the plugin held from the freeze.
#[test]
fn a_thawed_plugin_instrument_gets_the_lanes_value_from_where_the_song_is() {
    const PARAM: u32 = 7;
    let map = Arc::new(Mapping::create(GEOMETRY).unwrap());
    let quit = Arc::new(AtomicBool::new(false));
    // Keeps, for each block, where the song was and the values of `PARAM` it came with.
    let host = {
        let (map, quit) = (map.clone(), quit.clone());
        std::thread::spawn(move || {
            let bell = Bell::new(map.clone());
            let mut end = PluginEnd::new(map, 0).unwrap();
            let silence = [0.0f32; 256];
            let mut told = Vec::new();
            while !quit.load(Relaxed) {
                let seen = bell.count();
                if let Some(block) = end.take_request() {
                    let mut values = Vec::new();
                    while let Some(event) = end.pop_event() {
                        if let ToPlugin::Param {
                            id: PARAM, value, ..
                        } = event
                        {
                            values.push(value);
                        }
                    }
                    told.push((end.transport().position_quarters, values));
                    end.write_output(0, &silence[..block.frames]);
                    end.write_output(1, &silence[..block.frames]);
                    end.finish();
                } else {
                    bell.wait(seen, 20_000_000);
                }
            }
            told
        })
    };

    let (mut parts, mut feeder) = frozen_track(&map);
    // A point every eighth of a quarter, rising to 0.9 at quarter 11, where it stays.
    let points = (0..=88_u64)
        .map(|k| (k * 240, k as f32 * 0.9 / 88.0))
        .collect();
    let lane = AutoLane {
        target: AutoTarget::Instrument { param: PARAM },
        step: false,
        points,
        curves: Vec::new(),
        slot: 0,
        effect: None,
    };
    assert!(parts.handle.set_automation(TRACK, vec![lane]).is_ok());
    assert!(parts.handle.send(EngineCommand::Play { from: 0 }).is_ok());
    // Live for 4 quarters, frozen for 8 more, thawed at quarter 12.
    blocks(&mut parts, &mut feeder, 10);
    assert!(parts.handle.send(frozen(true)).is_ok());
    let heard = blocks(&mut parts, &mut feeder, 20);
    assert!(parts.handle.send(frozen(false)).is_ok());
    blocks(&mut parts, &mut feeder, 1);
    quit.store(true, Relaxed);
    Bell::new(map.clone()).ring();
    let told = host.join().unwrap();

    assert!(
        heard.iter().rposition(|x| *x != BAKED).unwrap_or(0) < heard.len() - 1,
        "the baked sound is heard alone"
    );
    let (_, first) = (told.iter())
        .find(|(at, _)| *at > 11.0)
        .expect("a block after the thaw");
    assert!(
        !first.is_empty() && first.iter().all(|value| (value - 0.9).abs() < 1e-6),
        "the first block after the thaw came with {first:?}"
    );
    assert_eq!(common::audio_block_counts(), (0, 0));
}

/// A host that answers every block of both slots (silence from slot 0, the input from slot 1)
/// and keeps every parameter value each was sent, in order: `(slot, id, value)`.
fn param_host(map: &Arc<Mapping>, quit: &Arc<AtomicBool>) -> JoinHandle<Vec<(u32, u32, f64)>> {
    let (map, quit) = (map.clone(), quit.clone());
    std::thread::spawn(move || {
        let mut told = Vec::new();
        let bell = Bell::new(map.clone());
        let mut ends = [0, 1].map(|slot| PluginEnd::new(map.clone(), slot).unwrap());
        let mut buf = [0.0f32; 256];
        while !quit.load(Relaxed) {
            let seen = bell.count();
            let mut worked = false;
            for (slot, end) in ends.iter_mut().enumerate() {
                let Some(block) = end.take_request() else {
                    continue;
                };
                worked = true;
                while let Some(event) = end.pop_event() {
                    if let ToPlugin::Param { id, value, .. } = event {
                        told.push((slot as u32, id, value));
                    }
                }
                for channel in 0..2 {
                    end.read_input(channel, &mut buf[..block.frames]);
                    if slot == 0 {
                        buf.fill(0.0);
                    }
                    end.write_output(channel, &buf[..block.frames]);
                }
                end.finish();
            }
            if !worked {
                bell.wait(seen, 20_000_000);
            }
        }
        told
    })
}

/// A lane's value that found the ring to the plugin full is sent again with a later stretch,
/// so a plugin instrument and a plugin effect hold the lane's value where the lane is flat.
#[test]
fn a_lanes_value_that_found_the_ring_full_is_sent_again() {
    const LANES: u32 = 8;
    let map = Arc::new(Mapping::create(GEOMETRY).unwrap());
    let quit = Arc::new(AtomicBool::new(false));
    let host = param_host(&map, &quit);
    let mut parts = Engine::new(EngineConfig {
        sample_rate: 48_000,
        max_frames: 256,
        max_tracks: 2,
        ..EngineConfig::default()
    });
    parts.engine.prepare(48_000);
    assert!(
        parts
            .handle
            .set_tempo_map(common::flat_map(12_000, 4, 4))
            .is_ok()
    );
    let block = parts.handle.plugin_block().clone();
    let (instrument, _) = slot(&map, 0, &block);
    let (effect, _) = slot(&map, 1, &block);
    let instrument = Box::new(PluginInstrument(instrument));
    assert!(parts.handle.swap_instrument(TRACK, instrument).is_ok());
    let effect: Box<dyn Effect> = Box::new(PluginEffect(effect));
    let strip = MixStrip::Track(TRACK);
    assert!(parts.handle.set_effect(strip, 0, Some(effect)).is_ok());
    // At 120 a tick is 12.5 frames. Each lane goes up and down at every tick of the first
    // stretch (256 frames), more points than the ring holds for all of them, and stays at a
    // value of its own from tick 20.
    let flat = |param: u32| 0.5 + param as f32 * 0.05;
    let lane = |target: AutoTarget, param: u32| AutoLane {
        target,
        step: false,
        points: (0..20)
            .map(|tick| (tick, if tick % 2 == 0 { 0.2 } else { 0.1 }))
            .chain([(20, flat(param))])
            .collect(),
        curves: Vec::new(),
        slot: 0,
        effect: None,
    };
    let lanes = (0..LANES)
        .flat_map(|param| {
            let insert = meloet_model::InsertId(1);
            [
                lane(AutoTarget::Instrument { param }, param),
                lane(AutoTarget::Insert { insert, param }, param),
            ]
        })
        .collect();
    assert!(parts.handle.set_automation(TRACK, lanes).is_ok());
    assert!(parts.handle.send(EngineCommand::Play { from: 0 }).is_ok());
    let mut out = vec![0.0f32; DEVICE_FRAMES * 2];
    parts.engine.process(&mut out, BlockTiming::default());
    quit.store(true, Relaxed);
    Bell::new(map.clone()).ring();
    let told = host.join().unwrap();

    for slot in [0, 1] {
        let sent = told.iter().filter(|t| t.0 == slot).count();
        assert!(
            sent < (LANES * 21) as usize,
            "slot {slot}: the ring held all {sent}"
        );
        for param in 0..LANES {
            let holds = (told.iter().rev())
                .find(|t| (t.0, t.1) == (slot, param))
                .map(|t| t.2);
            assert_eq!(
                holds,
                Some(f64::from(flat(param))),
                "slot {slot}, parameter {param}"
            );
        }
    }
    assert_eq!(common::audio_block_counts(), (0, 0));
}
