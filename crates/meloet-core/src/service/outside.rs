//! On the audio side: an outside device's instrument is a ring the engine writes
//! and the MIDI output thread reads; the engine's clock ring goes to the same thread.

use meloet_engine::{
    ClockMessage, EngineCommand, Instrument, InstrumentEvent, Outside, OutsideItem, OutsideReader,
    outside_ring,
};
use meloet_midi::{MidiEvent, MidiOutput, OutDest, OutEvent, OutItem, OutPort, OutSource};
use meloet_model::{InstrumentRef, OutsideRef};

use super::Audio;
use crate::feed::EngineOp;

/// The sending side, while the sequencer could be opened.
#[derive(Default)]
pub(super) struct OutsideOut {
    midi: Option<MidiOutput>,
    /// A port is chosen for the clock: an engine made anew is told so.
    clock_on: bool,
    /// The port the clock goes to.
    clock_port: Option<String>,
}

/// What the engine wrote for one outside device, on its channel.
struct Ring {
    rx: OutsideReader,
    channel: u8,
}

impl OutSource for Ring {
    fn next(&mut self) -> Option<OutItem> {
        let item = self.rx.pop()?;
        Some(out_item(item, self.channel))
    }

    fn ended(&self) -> bool {
        self.rx.is_abandoned()
    }
}

/// How an item of the engine goes out: a press of velocity 0 is a release.
fn out_item(item: OutsideItem, channel: u8) -> OutItem {
    let voice = |event| OutItem::Event(OutEvent::Voice { channel, event });
    match item {
        OutsideItem::Event(event) => match event {
            InstrumentEvent::NoteOn { note, velocity: 0 } | InstrumentEvent::NoteOff { note } => {
                voice(MidiEvent::NoteOff { note, velocity: 0 })
            }
            InstrumentEvent::NoteOn { note, velocity } => {
                voice(MidiEvent::NoteOn { note, velocity })
            }
            InstrumentEvent::Control { controller, value } => {
                voice(MidiEvent::Control { controller, value })
            }
            InstrumentEvent::PitchBend { value } => voice(MidiEvent::PitchBend { value }),
            InstrumentEvent::AllNotesOff => OutItem::AllOff,
        },
        OutsideItem::Clock(m) => OutItem::Event(match m {
            ClockMessage::Clock => OutEvent::Clock,
            ClockMessage::Start => OutEvent::Start,
            ClockMessage::Continue => OutEvent::Continue,
            ClockMessage::Stop => OutEvent::Stop,
            ClockMessage::SongPosition(at) => OutEvent::SongPosition(at),
        }),
        OutsideItem::At(at) => OutItem::At(at),
        OutsideItem::Played(InstrumentEvent::AllNotesOff) => OutItem::Reset,
        OutsideItem::Played(event) => match out_item(OutsideItem::Event(event), channel) {
            OutItem::Event(event) => OutItem::Played(event),
            other => other,
        },
        OutsideItem::Reset => OutItem::Reset,
    }
}

impl OutsideOut {
    /// The instrument of a seat whose sound is `o`, with its ring given to the thread.
    /// `None` without the thread: the seat is then silent.
    fn make(&self, o: &OutsideRef) -> Option<Box<dyn Instrument>> {
        let midi = self.midi.as_ref()?;
        let (tx, rx) = outside_ring();
        let ring = Ring {
            rx,
            channel: o.channel,
        };
        midi.add(OutDest::Port(o.port.to_string()), Box::new(ring));
        Some(Box::new(Outside::new(tx, f32::from(o.early_ms))))
    }
}

impl Audio {
    /// The MIDI output thread (`None`: no sequencer). Seats made before it are made again.
    pub(super) fn with_midi_out(mut self, midi: Option<MidiOutput>) -> Audio {
        self.outside.midi = midi;
        self.give_clock();
        let again: Vec<EngineOp> = (self.seats.ops().into_iter())
            .filter(|op| match op {
                EngineOp::Instrument { instrument, .. }
                | EngineOp::TryInstrument { instrument, .. } => {
                    matches!(instrument, InstrumentRef::Outside(_))
                }
                _ => false,
            })
            .collect();
        for op in again {
            self.op(op);
        }
        self
    }

    /// An outside device's instrument, when the thread is there.
    pub(super) fn make_outside(&self, instrument: &InstrumentRef) -> Option<Box<dyn Instrument>> {
        match instrument {
            InstrumentRef::Outside(o) => self.outside.make(o),
            _ => None,
        }
    }

    /// The clock ring of the engine there is now goes to the thread.
    pub(super) fn give_clock(&mut self) {
        if let Some(midi) = &self.outside.midi
            && let Some(rx) = self.handle.take_clock_out()
        {
            midi.add(OutDest::Clock, Box::new(Ring { rx, channel: 0 }));
        }
    }

    /// After an engine was made anew: its clock ring and whether it is on.
    pub(super) fn clock_again(&mut self) {
        self.give_clock();
        if self.outside.clock_on {
            self.push(EngineCommand::SetMidiClock { on: true });
            self.settle();
        }
    }

    pub(super) fn midi_out_ports(&self, ports: Vec<OutPort>) {
        if let Some(midi) = &self.outside.midi {
            midi.set_ports(ports);
        }
    }

    /// Another port for the clock: the thread stops the one before, and the engine starts the
    /// new one where the song is.
    pub(super) fn midi_clock(&mut self, port: Option<String>) {
        if port == self.outside.clock_port {
            return;
        }
        let on = port.is_some() && self.outside.midi.is_some();
        self.outside.clock_port = port.clone();
        if let Some(midi) = &self.outside.midi {
            midi.set_clock_port(port);
        }
        if on || self.outside.clock_on {
            self.outside.clock_on = on;
            // Kept without a stream: the one that opens next sends the clock.
            self.push(EngineCommand::SetMidiClock { on });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_engine_s_items_go_out_on_the_channel() {
        let on = OutsideItem::Event(InstrumentEvent::NoteOn {
            note: 60,
            velocity: 90,
        });
        assert_eq!(
            out_item(on, 9),
            OutItem::Event(OutEvent::Voice {
                channel: 9,
                event: MidiEvent::NoteOn {
                    note: 60,
                    velocity: 90
                }
            })
        );
        let zero = OutsideItem::Event(InstrumentEvent::NoteOn {
            note: 60,
            velocity: 0,
        });
        assert_eq!(
            out_item(zero, 2),
            OutItem::Event(OutEvent::Voice {
                channel: 2,
                event: MidiEvent::NoteOff {
                    note: 60,
                    velocity: 0
                }
            })
        );
        let all = OutsideItem::Event(InstrumentEvent::AllNotesOff);
        assert_eq!(out_item(all, 0), OutItem::AllOff);
        let spp = OutsideItem::Clock(ClockMessage::SongPosition(19));
        assert_eq!(out_item(spp, 0), OutItem::Event(OutEvent::SongPosition(19)));
        assert_eq!(out_item(OutsideItem::At(5.0), 0), OutItem::At(5.0));
        let played = OutsideItem::Played(InstrumentEvent::NoteOff { note: 61 });
        assert_eq!(
            out_item(played, 4),
            OutItem::Played(OutEvent::Voice {
                channel: 4,
                event: MidiEvent::NoteOff {
                    note: 61,
                    velocity: 0
                }
            })
        );
        assert_eq!(out_item(OutsideItem::Reset, 0), OutItem::Reset);
    }

    /// The whole way on the real sequencer: the song's notes from the engine, through the
    /// ring and the thread, reach a virtual synth when they are heard less `early`.
    #[test]
    fn the_song_reaches_a_synth_on_time() {
        use meloet_engine::{BlockTiming, Engine, EngineConfig, Sequence, SequenceEvent};
        use meloet_midi::vkeys::VirtualSynth;
        use meloet_midi::{MidiOptions, list_out_ports, monotonic_us};
        use meloet_model::{Meter, TICKS_PER_QUARTER, Tempo, TempoMap, Timeline};
        use std::time::Duration;

        if list_out_ports(MidiOptions::default()).is_err() {
            eprintln!("skipped: the ALSA sequencer cannot be opened here");
            return;
        }
        let name = format!("meloet-vkeys-x2-{}", std::process::id());
        let synth = match VirtualSynth::open(&name) {
            Ok(synth) => synth,
            Err(e) if cfg!(not(target_os = "linux")) => {
                eprintln!("skipped: no virtual synth here ({e})");
                return;
            }
            Err(e) => panic!("{e}"),
        };
        let options = MidiOptions {
            accept_virtual: true,
            virtual_names: vec![name.clone()],
            ..MidiOptions::default()
        };
        let ports = list_out_ports(options).unwrap();
        let port = ports.into_iter().find(|p| p.name == name).unwrap();
        let midi = MidiOutput::start().unwrap();
        midi.set_ports(vec![port.clone()]);

        let mut parts = Engine::new(EngineConfig::default());
        let tempo = Tempo::from_centi(12_000).unwrap();
        let map = TempoMap::new(&Timeline::new(tempo, Meter::FOUR_FOUR));
        assert!(parts.handle.set_tempo_map(std::sync::Arc::new(map)).is_ok());
        let o = OutsideRef {
            channel: 3,
            early_ms: 8,
            ..OutsideRef::new(&port.id, &port.name)
        };
        let out = OutsideOut {
            midi: Some(midi),
            ..OutsideOut::default()
        };
        let instrument = out.make(&o).unwrap();
        assert!(parts.handle.swap_instrument(0, instrument).is_ok());
        const Q: u64 = TICKS_PER_QUARTER;
        let notes = [
            (
                Q / 2,
                InstrumentEvent::NoteOn {
                    note: 60,
                    velocity: 100,
                },
            ),
            (Q, InstrumentEvent::NoteOff { note: 60 }),
        ];
        let events = notes
            .iter()
            .map(|&(tick, event)| SequenceEvent { tick, event })
            .collect();
        assert!(parts.handle.swap_sequence(0, Sequence::new(events)).is_ok());
        assert!(parts.handle.send(EngineCommand::Play { from: 0 }).is_ok());
        // Blocks rendered ahead of time, as a stream 10 ms deep would: the notes wait.
        let base = monotonic_us() + 50_000;
        let (block, delay) = (256usize, 10_000u64);
        let mut buf = vec![0.0f32; block * 2];
        for k in 0..400u64 {
            let callback_us = base + k * block as u64 * 1_000_000 / 48_000;
            let timing = BlockTiming {
                callback_us,
                playback_us: callback_us + delay,
            };
            parts.engine.process(&mut buf, timing);
        }
        // At 120.00 a quarter note is 500 ms; the song's 0 reaches the DAC at base + delay.
        let heard = |tick: u64| (base + delay) as f64 + tick as f64 * 500_000.0 / Q as f64;
        let want = [
            (60u8, true, heard(Q / 2) - 8_000.0),
            (60u8, false, heard(Q) - 8_000.0),
        ];
        for (note, on, at) in want {
            let (event, t) = synth.read(Duration::from_secs(3)).expect("a note");
            let OutEvent::Voice { channel, event } = event else {
                panic!("not a note: {event:?}");
            };
            assert_eq!(channel, 3);
            match event {
                MidiEvent::NoteOn { note: n, .. } => assert!(on && n == note),
                MidiEvent::NoteOff { note: n, .. } => assert!(!on && n == note),
                other => panic!("{other:?}"),
            }
            let late = t as f64 - at;
            // Never early; late by the scheduler's wake-up only, with room for a loaded PC.
            assert!((-100.0..20_000.0).contains(&late), "late by {late} µs");
        }
    }

    /// On the real sequencer: the clock's port is chosen while no stream runs; the stream that
    /// opens afterwards sends the clock.
    #[test]
    fn a_clock_port_chosen_without_a_stream_gets_the_clock_when_one_runs() {
        use crate::play::Play;
        use meloet_engine::{BlockTiming, Engine, EngineConfig};
        use meloet_midi::vkeys::VirtualSynth;
        use meloet_midi::{MidiOptions, list_out_ports, monotonic_us};
        use meloet_soundfiles::sf2store::Sf2Store;
        use std::time::Duration;

        if list_out_ports(MidiOptions::default()).is_err() {
            eprintln!("skipped: the ALSA sequencer cannot be opened here");
            return;
        }
        let name = format!("meloet-vkeys-clk-{}", std::process::id());
        let synth = match VirtualSynth::open(&name) {
            Ok(synth) => synth,
            Err(e) if cfg!(not(target_os = "linux")) => {
                eprintln!("skipped: no virtual synth here ({e})");
                return;
            }
            Err(e) => panic!("{e}"),
        };
        let options = MidiOptions {
            accept_virtual: true,
            virtual_names: vec![name.clone()],
            ..MidiOptions::default()
        };
        let ports = list_out_ports(options).unwrap();
        let port = ports.into_iter().find(|p| p.name == name).unwrap();
        let midi = MidiOutput::start().unwrap();
        midi.set_ports(vec![port.clone()]);

        let parts = Engine::new(EngineConfig::default());
        let mut audio = Audio::new(
            parts.engine,
            parts.handle,
            false,
            super::super::Library::open(Vec::new(), Box::new(|_, _| {})),
            Sf2Store::open(None, Box::new(|_| {})),
            Play::new(false, 1).engine_seats(),
            (256, 48_000),
        )
        .with_midi_out(Some(midi));
        audio.midi_clock(Some(port.id.clone()));
        audio.open_by_hand(48_000);
        audio.push(EngineCommand::Play { from: 0 });
        let base = monotonic_us() + 50_000;
        let mut buf = vec![0.0f32; 512];
        for k in 0..400u64 {
            let callback_us = base + k * 256 * 1_000_000 / 48_000;
            let timing = BlockTiming {
                callback_us,
                playback_us: callback_us + 10_000,
            };
            let engine = audio.engine.as_mut().expect("the test is the stream");
            engine.process(&mut buf, timing);
        }
        let mut clocks = 0;
        while let Some((event, _)) = synth.read(Duration::from_millis(500)) {
            clocks += usize::from(event == OutEvent::Clock);
            if clocks >= 4 {
                break;
            }
        }
        assert!(clocks >= 4, "the synth got {clocks} clock ticks");
    }

    #[test]
    fn a_ring_ends_when_its_instrument_is_dropped() {
        let (mut tx, rx) = outside_ring();
        let mut ring = Ring { rx, channel: 0 };
        tx.push(OutsideItem::Reset).unwrap();
        assert!(!ring.ended());
        drop(tx);
        assert!(ring.ended());
        assert_eq!(ring.next(), Some(OutItem::Reset));
        assert_eq!(ring.next(), None);
    }
}
