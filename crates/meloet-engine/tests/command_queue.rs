//! Commands the ring has no room for wait on the control side ([`EngineHandle::queue`]): none
//! is lost, and they act in the order they were sent.

use meloet_engine::{
    BlockTiming, Engine, EngineCommand, EngineConfig, EngineHandle, EngineParts, InstrumentEvent,
    Sequence, SequenceEvent,
};

/// More than the ring holds, several times over.
const MANY: usize = 3000;

fn sequence(key: usize) -> Sequence {
    let event = InstrumentEvent::NoteOn {
        note: (key % 128) as u8,
        velocity: 1 + (key / 128) as u8,
    };
    Sequence::new(vec![SequenceEvent { tick: 0, event }])
}

fn swap(key: usize) -> EngineCommand {
    EngineCommand::SwapSequence {
        track: 0,
        sequence: Box::new(sequence(key)),
    }
}

fn same(got: &Sequence, key: usize) -> bool {
    format!("{got:?}") == format!("{:?}", sequence(key))
}

/// Runs blocks until nothing waits and the engine has read the last command (each one here
/// but the first gives a sequence back). Returns the sequences it gave back, oldest first.
fn blocks(parts: &mut EngineParts) -> Vec<Sequence> {
    let mut out = [0.0f32; 512];
    let mut back = Vec::new();
    for _ in 0..1000 {
        let waiting = parts.handle.flush();
        parts.engine.process(&mut out, BlockTiming::default());
        let before = back.len();
        while let Some(sequence) = parts.handle.take_retired_sequence() {
            back.push(*sequence);
        }
        // The engine reads on only as fast as it is given room for what it gives back.
        if waiting == 0 && back.len() == before {
            return back;
        }
    }
    panic!("commands still wait: {}", parts.handle.waiting());
}

fn queue_many(handle: &mut EngineHandle) {
    for key in 0..MANY {
        handle.queue(swap(key));
    }
}

#[test]
fn commands_that_do_not_fit_wait_and_act_in_the_order_sent() {
    let mut parts = Engine::new(EngineConfig::default());
    queue_many(&mut parts.handle);
    assert!(parts.handle.waiting() > 0);
    assert!(parts.handle.waiting() < MANY, "the ring took what fits");

    // Each swap gives back the sequence of the one before it.
    let back = blocks(&mut parts);
    assert_eq!(parts.handle.waiting(), 0);
    assert_eq!(back.len(), MANY - 1);
    for (key, got) in back.iter().enumerate() {
        assert!(same(got, key), "{key}");
    }
}

#[test]
fn nothing_goes_into_the_ring_ahead_of_a_command_that_waits() {
    let mut parts = Engine::new(EngineConfig::default());
    queue_many(&mut parts.handle);
    let waiting = parts.handle.waiting();
    // One block empties the ring, but the commands that wait come first.
    let mut out = [0.0f32; 512];
    parts.engine.process(&mut out, BlockTiming::default());
    while parts.handle.take_retired_sequence().is_some() {}
    assert!(parts.handle.send(swap(MANY)).is_err());
    assert!(parts.handle.waiting() < waiting, "a send moves them on");
    assert!(parts.handle.swap_sequence(0, sequence(MANY)).is_err());
    parts.handle.queue(swap(MANY));

    let back = blocks(&mut parts);
    // The one sent last is the one the track ends with: the next swap gives it back.
    assert!(parts.handle.send(swap(0)).is_ok());
    let last = blocks(&mut parts);
    assert!(back.len() > 1);
    assert_eq!(last.len(), 1);
    assert!(same(&last[0], MANY));
}

#[test]
fn the_tempo_map_can_wait_too_and_is_the_one_last_sent_at_once() {
    let mut parts = Engine::new(EngineConfig::default());
    queue_many(&mut parts.handle);
    let (map, before) = parts.handle.tempo_map();
    let map = map.clone();
    parts.handle.queue_tempo_map(map);
    let (_, after) = parts.handle.tempo_map();
    assert_ne!(before, after);
    assert!(parts.handle.waiting() > 0);
    blocks(&mut parts);
    assert_eq!(parts.handle.waiting(), 0);
}

#[test]
fn an_engine_made_anew_is_not_told_what_waited_for_the_lost_one() {
    let mut parts = Engine::new(EngineConfig::default());
    queue_many(&mut parts.handle);
    let (engine, _midi) = parts.handle.rebuild();
    assert_eq!(parts.handle.waiting(), 0);
    parts.engine = engine;
    assert!(blocks(&mut parts).is_empty());
}
