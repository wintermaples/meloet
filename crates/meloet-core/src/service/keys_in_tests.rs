//! Two keyboards from the MIDI thread's sink to the engine and back as what a
//! recording is told (`service/sources.rs`). No device.

use std::sync::mpsc::{self, Sender, channel};

use meloet_engine::{BlockTiming, ROUTE_TARGET, monotonic_us};
use meloet_model::record::HeldControls;

use super::typed_tests::shared;
use super::*;

/// Writes down what the engine plays on it.
struct Tape(Sender<InstrumentEvent>);

impl meloet_engine::Instrument for Tape {
    fn prepare(&mut self, _: f32, _: usize) {}
    fn event(&mut self, ev: InstrumentEvent) {
        let _ = self.0.send(ev);
    }
    fn render(&mut self, left: &mut [f32], right: &mut [f32]) {
        left.fill(0.0);
        right.fill(0.0);
    }
    fn reset(&mut self) {}
}

const BLOCK_US: u64 = 256 * 1_000_000 / 48_000;

#[test]
fn each_keyboard_reaches_its_track_and_one_pulled_out_lets_go_in_the_recording() {
    let hub = Arc::new(Hub::new(Model::new(Settings::default()).view()));
    let shared = shared(0);
    shared.stream.open.store(true, Relaxed);
    let (tx, _core) = mpsc::channel();
    let links = Links {
        hub,
        shared: shared.clone(),
        tx,
    };
    let mut parts = Engine::new(EngineConfig::default());
    let mut tapes = Vec::new();
    for track in 0..2 {
        let (tape_tx, tape) = channel();
        let tape_in = Box::new(Tape(tape_tx));
        assert!(parts.handle.swap_instrument(track, tape_in).is_ok());
        tapes.push(tape);
    }
    // Track 0 (the keys target) takes keyboard a, track 1 keyboard b.
    let routes = (shared.held.sources).routes(Some("a"), &[(1, Some("b".to_owned()))]);
    assert!(
        (parts.handle)
            .send(EngineCommand::SetKeyRoutes { routes })
            .is_ok()
    );
    let record = EngineCommand::Record {
        from: 0,
        count_in_beats: 0,
        muted: TrackSet::default(),
    };
    assert!(parts.handle.send(record).is_ok());

    // The blocks are heard on the clock the sink reads when a keyboard is pulled out.
    let base = monotonic_us();
    let mut blocks = 0u64;
    let mut out = vec![0.0f32; 512];
    let mut render = |engine: &mut Engine, n: u64| {
        for _ in 0..n {
            let at = base + blocks * BLOCK_US;
            let timing = BlockTiming {
                callback_us: at,
                playback_us: at,
            };
            engine.process(&mut out, timing);
            blocks += 1;
        }
    };
    render(&mut parts.engine, 1);

    let mut sink = links.midi_sink(parts.midi_in);
    let key = |keyboard: &str, event| MidiMessage::Event {
        keyboard: keyboard.into(),
        channel: 0,
        event,
        t_us: base + 2_000,
    };
    let on = |note| MidiEvent::NoteOn { note, velocity: 80 };
    let pedal = |value| MidiEvent::Control {
        controller: 64,
        value,
    };
    sink(key("a", on(60)));
    sink(key("b", on(72)));
    sink(key("b", pedal(127)));

    // A recording that starts now: each track with what its own keyboard holds.
    let started = Recorded::Started {
        from: 0,
        count_in_beats: 0,
        frame: 0,
    };
    let Some(RecordReport::Started {
        held, also_held, ..
    }) = record_report(started, &shared.held, &routes, None)
    else {
        panic!("a start");
    };
    let b_holds = HeldControls {
        sustain: 127,
        ..HeldControls::default()
    };
    assert_eq!((held, also_held[0]), (HeldControls::default(), b_holds));

    // Segments well past now, as an output's delay gives them; then keyboard b goes.
    render(&mut parts.engine, 200);
    sink(MidiMessage::Removed { id: "b".into() });
    render(&mut parts.engine, 1);

    let note_on = |note| InstrumentEvent::NoteOn { note, velocity: 80 };
    let control = |value| InstrumentEvent::Control {
        controller: 64,
        value,
    };
    let heard = |tape: &mpsc::Receiver<InstrumentEvent>| tape.try_iter().collect::<Vec<_>>();
    assert_eq!(
        heard(&tapes[0]),
        [note_on(60)],
        "keyboard a's key sounds on"
    );
    let b_played = [
        note_on(72),
        control(127),
        InstrumentEvent::NoteOff { note: 72 },
        control(0),
    ];
    assert_eq!(heard(&tapes[1]), b_played);

    let recorded: Vec<_> = std::iter::from_fn(|| parts.handle.pop_recorded())
        .filter_map(|r| match r {
            Recorded::Event {
                event,
                tick,
                routes,
                ..
            } => Some((event, tick, routes)),
            _ => None,
        })
        .collect();
    let also = ROUTE_TARGET << 1;
    assert_eq!(
        recorded.iter().map(|r| (r.0, r.2)).collect::<Vec<_>>(),
        [
            (note_on(60), ROUTE_TARGET),
            (b_played[0], also),
            (b_played[1], also),
            (b_played[2], also),
            (b_played[3], also),
        ],
        "what keyboard b held ends in the recording of its track only"
    );
    assert_eq!(recorded[0].1, recorded[1].1, "one moment, one position");
    assert!(
        recorded[3].1 > recorded[1].1,
        "let go where it was pulled out, later than it was pressed: {recorded:?}"
    );
    assert_eq!(
        (shared.held.sources).held(routes.also[0].unwrap().1, b_holds),
        HeldControls::default(),
        "a keyboard that is gone holds nothing"
    );
}

#[test]
fn after_an_overrun_every_keyboard_lets_go_and_stays() {
    let hub = Arc::new(Hub::new(Model::new(Settings::default()).view()));
    let shared = shared(0);
    shared.stream.open.store(true, Relaxed);
    let (tx, core) = mpsc::channel();
    let links = Links {
        hub,
        shared: shared.clone(),
        tx,
    };
    let mut parts = Engine::new(EngineConfig::default());
    let mut tapes = Vec::new();
    for track in 0..2 {
        let (tape_tx, tape) = channel();
        let tape_in = Box::new(Tape(tape_tx));
        assert!(parts.handle.swap_instrument(track, tape_in).is_ok());
        tapes.push(tape);
    }
    let routes = (shared.held.sources).routes(Some("a"), &[(1, Some("b".to_owned()))]);
    assert!(
        (parts.handle)
            .send(EngineCommand::SetKeyRoutes { routes })
            .is_ok()
    );
    let base = monotonic_us();
    let mut blocks = 0u64;
    let mut out = vec![0.0f32; 512];
    let mut render = |engine: &mut Engine, n: u64| {
        for _ in 0..n {
            let at = base + blocks * BLOCK_US;
            let timing = BlockTiming {
                callback_us: at,
                playback_us: at,
            };
            engine.process(&mut out, timing);
            blocks += 1;
        }
    };
    render(&mut parts.engine, 1);

    let mut sink = links.midi_sink(parts.midi_in);
    let key = |keyboard: &str, event| MidiMessage::Event {
        keyboard: keyboard.into(),
        channel: 0,
        event,
        t_us: base + 2_000,
    };
    let on = |note| MidiEvent::NoteOn { note, velocity: 80 };
    let pedal = |value| MidiEvent::Control {
        controller: 64,
        value,
    };
    sink(key("a", on(60)));
    sink(key("b", on(72)));
    sink(key("b", pedal(127)));
    render(&mut parts.engine, 200);
    sink(MidiMessage::Overrun);
    render(&mut parts.engine, 1);

    let note_on = |note| InstrumentEvent::NoteOn { note, velocity: 80 };
    let control = |value| InstrumentEvent::Control {
        controller: 64,
        value,
    };
    let heard = |tape: &mpsc::Receiver<InstrumentEvent>| tape.try_iter().collect::<Vec<_>>();
    assert_eq!(
        heard(&tapes[0]),
        [note_on(60), InstrumentEvent::NoteOff { note: 60 }]
    );
    assert_eq!(
        heard(&tapes[1]),
        [
            note_on(72),
            control(127),
            InstrumentEvent::NoteOff { note: 72 },
            control(0)
        ]
    );
    let b_source = routes.also[0].unwrap().1;
    assert_eq!(
        (shared.held.sources).held(b_source, HeldControls::default()),
        HeldControls::default(),
        "the pedal is up for a recording that starts now"
    );

    // The keyboards stay where they were: no word to the core, and their keys go on.
    sink(key("b", on(74)));
    render(&mut parts.engine, 1);
    assert_eq!(heard(&tapes[1]), [note_on(74)]);
    let removed = core
        .try_iter()
        .filter(|m| matches!(m, Msg::Input(Input::KeyboardRemoved { .. }, _)))
        .count();
    assert_eq!(removed, 0);
}
