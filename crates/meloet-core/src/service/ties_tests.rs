//! Round 13 P5 on the MIDI thread: a tied control change, and the one that ties, reach
//! neither the instrument, nor a recording, nor the held pedals, nor the screen.

use std::sync::mpsc::{Sender, channel};

use meloet_engine::BlockTiming;
use meloet_protocol::ServerMessage;

use super::ties::{KnobWatch, tied_bits};
use super::*;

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

#[test]
fn a_tied_knob_and_the_knob_that_ties_reach_nothing_but_the_core() {
    let hub = Arc::new(Hub::new(Model::new(Settings::default()).view()));
    let (screen_tx, screen) = channel();
    hub.subscribe(
        Box::new(move |m| screen_tx.send(m).is_ok()),
        Box::new(|_| true),
    );
    let shared = Arc::new(Shared {
        held: Held::default(),
        fixed_velocity: AtomicU8::new(0),
        stream: StreamFacts::default(),
        stop: AtomicBool::new(false),
        clock: Mutex::new(Arc::new(TransportClock::default())),
        tempo_map: Mutex::new((
            Arc::new(TempoMap::new(&meloet_model::Timeline::new(
                meloet_model::Tempo::from_centi(12_000).unwrap(),
                meloet_model::Meter::FOUR_FOUR,
            ))),
            0,
        )),
        shell: Mutex::new(None),
        fader: AtomicU16::new(NO_FADER),
        mics: Mutex::new(None),
        typed_played: AtomicBool::new(false),
        step_input: AtomicBool::new(false),
        knobs: KnobWatch::default(),
    });
    shared.stream.open.store(true, Relaxed);
    // CC 64 of channel 1 and the keyboard's fader are tied: they are knobs now.
    shared.knobs.publish(false, &tied_bits([(0, 64), (0, 7)]));
    let (tx, core) = mpsc::channel();
    let links = Links {
        hub: hub.clone(),
        shared: shared.clone(),
        tx,
    };
    let mut parts = Engine::new(EngineConfig::default());
    let (tape_tx, tape) = channel();
    assert!(
        parts
            .handle
            .swap_instrument(0, Box::new(Tape(tape_tx)))
            .is_ok()
    );
    let record = EngineCommand::Record {
        from: 0,
        count_in_beats: 0,
        muted: TrackSet::default(),
    };
    assert!(parts.handle.send(record).is_ok());
    let mut out = vec![0.0f32; 512];
    let mut block = |engine: &mut Engine, at_us: u64| {
        let timing = BlockTiming {
            callback_us: at_us,
            playback_us: at_us,
        };
        engine.process(&mut out, timing);
    };
    block(&mut parts.engine, 1_000_000);
    let mut sink = links.midi_sink(parts.midi_in);
    let control = |channel, controller, value| MidiMessage::Event {
        keyboard: "a".into(),
        channel,
        event: MidiEvent::Control { controller, value },
        t_us: 1_002_000,
    };
    sink(control(0, 64, 127));
    sink(control(0, 7, 20));
    sink(control(1, 64, 127));
    // While a tie is wanted, every knob is kept from the instrument.
    shared.knobs.publish(true, &tied_bits([(0, 64), (0, 7)]));
    sink(control(0, 74, 30));
    sink(control(0, 1, 5));
    sink(control(0, 123, 0));
    block(&mut parts.engine, 1_005_333);

    let played: Vec<_> = tape.try_iter().collect();
    assert_eq!(
        played,
        [InstrumentEvent::Control {
            controller: 64,
            value: 127
        }],
        "only the pedal of channel 2 sounds"
    );
    let recorded = std::iter::from_fn(|| parts.handle.pop_recorded())
        .filter(|r| matches!(r, Recorded::Event { .. }))
        .count();
    assert_eq!(recorded, 1);
    let controls: Vec<_> = (screen.try_iter())
        .filter_map(|m| match m {
            ServerMessage::Event(Event::Control {
                controller, value, ..
            }) => Some((controller, value)),
            _ => None,
        })
        .collect();
    assert_eq!(
        controls,
        [(64, 127)],
        "the screen hears the pedal of channel 2"
    );
    let to_core: Vec<_> = core.try_iter().collect();
    assert_eq!(
        to_core.iter().filter(|m| matches!(m, Msg::Knobs)).count(),
        1,
        "the knobs wait in one message"
    );
    assert!(!to_core.iter().any(|m| matches!(m, Msg::Fader)));
    assert_eq!(shared.fader.load(Relaxed), NO_FADER);
    let turned = shared.knobs.take();
    assert_eq!(turned.learned, Some((0, 74)));
    assert_eq!(turned.moved, [(0, 7, 20), (0, 64, 127)]);
}
