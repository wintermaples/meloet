//! An engine as large as a song can be ([`MAX_TRACKS`]): its last tracks play, go silent and
//! are metered as the first ones do, and its blocks still allocate nothing.

mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

use meloet_engine::{
    BlockTiming, Engine, EngineCommand, EngineConfig, EngineParts, Instrument, InstrumentEvent,
    MAX_TRACKS, Sequence, SequenceEvent, TrackSet,
};

/// 0.001 on both sides; counts the presses it gets.
struct Counting(Arc<AtomicU32>);

impl Instrument for Counting {
    fn prepare(&mut self, _sample_rate: f32, _max_frames: usize) {}
    fn event(&mut self, ev: InstrumentEvent) {
        if matches!(ev, InstrumentEvent::NoteOn { velocity, .. } if velocity > 0) {
            self.0.fetch_add(1, Relaxed);
        }
    }
    fn render(&mut self, left: &mut [f32], right: &mut [f32]) {
        left.fill(0.001);
        right.fill(0.001);
    }
    fn reset(&mut self) {}
}

fn block(parts: &mut EngineParts) {
    let mut out = [0.0f32; 512];
    parts.engine.process(&mut out, BlockTiming::default());
    while parts.handle.take_retired().is_some() {}
}

/// Every track of the engine holds an instrument and a note at the song's head.
fn full() -> (EngineParts, Vec<Arc<AtomicU32>>) {
    let mut parts = Engine::new(EngineConfig {
        max_tracks: MAX_TRACKS + 100,
        ..EngineConfig::default()
    });
    let mut presses = Vec::new();
    for track in 0..MAX_TRACKS {
        let count = Arc::new(AtomicU32::new(0));
        presses.push(count.clone());
        let mut instrument: Box<dyn Instrument> = Box::new(Counting(count));
        while let Err(EngineCommand::SwapInstrument {
            instrument: back, ..
        }) = parts.handle.swap_instrument(track, instrument)
        {
            instrument = back;
            block(&mut parts);
        }
        let note = InstrumentEvent::NoteOn {
            note: 60,
            velocity: 100,
        };
        let events = vec![SequenceEvent {
            tick: 0,
            event: note,
        }];
        while parts
            .handle
            .swap_sequence(track, Sequence::new(events.clone()))
            .is_err()
        {
            block(&mut parts);
        }
    }
    block(&mut parts);
    (parts, presses)
}

#[test]
fn the_last_tracks_play_go_silent_and_are_metered() {
    let (mut parts, presses) = full();
    assert_eq!(parts.handle.meters().track_count(), MAX_TRACKS);
    assert_eq!(parts.handle.audition_track(), MAX_TRACKS);
    let (last, quiet) = (MAX_TRACKS - 1, MAX_TRACKS - 2);
    let silent: TrackSet = [quiet].into_iter().collect();
    assert!(silent.contains(quiet) && !silent.contains(last));
    assert!(
        parts
            .handle
            .send(EngineCommand::SetSilentTracks { tracks: silent })
            .is_ok()
    );
    assert!(parts.handle.send(EngineCommand::Play { from: 0 }).is_ok());
    let before = common::audio_block_counts();
    for _ in 0..20 {
        block(&mut parts);
    }
    assert_eq!(common::audio_block_counts(), before);
    assert!(parts.engine.unnamed_seats_are_empty());

    assert_eq!(presses[0].load(Relaxed), 1);
    assert_eq!(presses[last].load(Relaxed), 1);
    assert_eq!(presses[quiet].load(Relaxed), 0);
    let peak = parts.handle.meters().take_track_peak(last);
    assert!(peak[0] > 0.0 && peak[1] > 0.0, "{peak:?}");
}

/// Four tracks of the placeholder synth with notes, a loop, a slot that hears another track,
/// a muted track in a punched recording, the audition, and the master: what an engine of
/// [`MAX_TRACKS`] seats gives for 400 blocks of 128 frames, left and right.
fn small_song(every_seat: bool) -> (Vec<f32>, EngineParts) {
    let mut parts = Engine::new(EngineConfig {
        max_tracks: MAX_TRACKS,
        ..EngineConfig::default()
    });
    let mut out = Vec::new();
    let run = |parts: &mut EngineParts, blocks: usize, out: &mut Vec<f32>| {
        let mut block = [0.0f32; 256];
        for _ in 0..blocks {
            parts.engine.process(&mut block, BlockTiming::default());
            out.extend_from_slice(&block);
            while parts.handle.take_retired().is_some() {}
            while parts.handle.take_retired_sequence().is_some() {}
        }
    };
    let send = |parts: &mut EngineParts, command: EngineCommand| {
        assert!(parts.handle.send(command).is_ok(), "command ring full");
    };
    if every_seat {
        send(
            &mut parts,
            EngineCommand::ClearTrack {
                track: MAX_TRACKS - 1,
            },
        );
    }
    let audition = parts.handle.audition_track();
    for track in (0..4).chain([audition]) {
        let synth = Box::new(meloet_engine::PlaceholderSynth::new());
        assert!(parts.handle.swap_instrument(track, synth).is_ok());
    }
    for track in 0..4u64 {
        let events = (0..64u64)
            .flat_map(|i| {
                let tick = i * 240 + track * 37;
                let note = 48 + (i * 5 + track * 7) as u8 % 36;
                [
                    SequenceEvent {
                        tick,
                        event: InstrumentEvent::NoteOn { note, velocity: 90 },
                    },
                    SequenceEvent {
                        tick: tick + 200,
                        event: InstrumentEvent::NoteOff { note },
                    },
                ]
            })
            .collect();
        assert!(
            parts
                .handle
                .swap_sequence(track as usize, Sequence::new(events))
                .is_ok()
        );
    }
    send(
        &mut parts,
        EngineCommand::SetKey {
            track: 1,
            slot: 0,
            source: Some(0),
        },
    );
    let q = meloet_model::TICKS_PER_QUARTER;
    send(
        &mut parts,
        EngineCommand::SetLoop {
            start: q,
            end: 5 * q,
            on: true,
        },
    );
    send(&mut parts, EngineCommand::Play { from: 0 });
    run(&mut parts, 150, &mut out);
    send(
        &mut parts,
        EngineCommand::Audition {
            track: audition,
            keys: meloet_engine::Chord::new(&[60, 64]),
            velocity: 100,
        },
    );
    send(
        &mut parts,
        EngineCommand::SetSilentTracks {
            tracks: [3].into_iter().collect(),
        },
    );
    run(&mut parts, 100, &mut out);
    send(&mut parts, EngineCommand::AuditionOff);
    send(&mut parts, EngineCommand::Stop { t_us: 0 });
    send(
        &mut parts,
        EngineCommand::RecordRange {
            start: 2 * q,
            end: 3 * q,
        },
    );
    send(
        &mut parts,
        EngineCommand::Record {
            from: 0,
            count_in_beats: 0,
            muted: [2].into_iter().collect(),
        },
    );
    run(&mut parts, 150, &mut out);
    (out, parts)
}

#[test]
fn seats_no_command_named_are_left_out_and_change_nothing() {
    let (every, parts) = small_song(true);
    assert!(parts.engine.unnamed_seats_are_empty());
    let (used, parts) = small_song(false);
    assert!(parts.engine.unnamed_seats_are_empty());
    assert!(every.iter().any(|s| *s != 0.0));
    assert_eq!(every.len(), used.len());
    let first = (every.iter().zip(&used)).position(|(a, b)| a.to_bits() != b.to_bits());
    assert_eq!(first, None, "the outputs part at sample {first:?}");
}

#[test]
fn a_set_holds_the_audition_track_and_no_more() {
    let mut set = TrackSet::default();
    for track in [0, 63, 64, 1000, MAX_TRACKS, TrackSet::CAPACITY] {
        set.insert(track);
    }
    for track in [0, 63, 64, 1000, MAX_TRACKS] {
        assert!(set.contains(track), "{track}");
    }
    assert!(!set.contains(TrackSet::CAPACITY) && !set.contains(65));
    assert_eq!(set.last_below(TrackSet::CAPACITY), Some(MAX_TRACKS));
    assert_eq!(set.last_below(MAX_TRACKS), Some(1000));
    assert_eq!(set.last_below(64), Some(63));
    assert_eq!(set.last_below(65), Some(64));
    assert_eq!(set.last_below(0), None);
    set.remove(1000);
    assert!(!set.contains(1000));
    assert_eq!(set.last_below(MAX_TRACKS), Some(64));
}
