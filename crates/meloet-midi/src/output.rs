//! Sending to devices outside meloet (round 14 X2): the notes of a track whose sound is an
//! outside synth, and the MIDI clock.
//!
//! [`MidiOutput::start`] joins the sequencer as "meloet" with one port, "out", and owns one
//! thread. What is sent comes from sources ([`OutSource`]): rings the audio thread writes,
//! each with the time its events are to go out. The thread wakes for the next of them (and
//! at least every [`POLL`] while a source is there to read), so a send is late by the
//! scheduler's wake-up only. Events go straight to the port ([`alsa::seq::Event::set_direct`]),
//! with no subscription and no queue of the sequencer.

mod plan;

use std::collections::HashMap;
use std::ffi::CString;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::thread::JoinHandle;
use std::time::Duration;

use alsa::seq::{
    Addr, ClientIter, EvCtrl, EvNote, EvQueueControl, Event, EventType, PortCap, PortIter,
    PortType, Seq,
};

pub use plan::{OutDest, SourceId};
use plan::{Outgoing, Plan};

use crate::rules::{keyboard_id, out_port_wanted};
use crate::{MidiError, MidiEvent, MidiOptions, OWN_CLIENT_NAME, OutEvent, OutPort, monotonic_us};

/// The name of meloet's sending port.
pub const OUT_PORT_NAME: &str = "out";

/// How long the thread sleeps at most while a source may write.
const POLL: Duration = Duration::from_millis(1);
/// How long it sleeps while nothing is there to read: only to notice a source that ended.
const IDLE: Duration = Duration::from_millis(50);

/// What a source puts in its ring, in order.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum OutItem {
    /// Waits, with the ones after it, for the next `At` or `Now`.
    Event(OutEvent),
    /// Waits like an event; when it is sent, everything the source holds then is let go.
    AllOff,
    /// What waits goes out at this time (CLOCK_MONOTONIC, µs).
    At(f64),
    /// What waits goes out at once.
    Now,
    /// Nothing that waits goes out, and everything the source holds is let go at once.
    Reset,
    /// Goes out at once, by itself: what waits keeps waiting.
    Played(OutEvent),
}

/// A ring of [`OutItem`]s that another thread writes.
pub trait OutSource: Send {
    /// The next item, `None` while the ring is empty.
    fn next(&mut self) -> Option<OutItem>;
    /// The writer is gone: nothing more will come after what is in the ring.
    fn ended(&self) -> bool;
}

enum Control {
    Ports(Vec<OutPort>),
    Add(OutDest, Box<dyn OutSource>),
    ClockPort(Option<String>),
}

/// The sending side. Dropping it stops the thread.
pub struct MidiOutput {
    tx: Option<Sender<Control>>,
    thread: Option<JoinHandle<()>>,
}

impl MidiOutput {
    /// Joins the sequencer and starts the thread. It sends nothing until it is given ports
    /// ([`MidiOutput::set_ports`]) and sources ([`MidiOutput::add`]).
    pub fn start() -> Result<MidiOutput, MidiError> {
        // Non-blocking: a device that takes nothing must not hold up the sends to the others.
        let seq =
            Seq::open(None, None, true).map_err(MidiError::alsa("open the ALSA sequencer"))?;
        let own = CString::new(OWN_CLIENT_NAME).expect("no NUL in the name");
        seq.set_client_name(&own)
            .map_err(MidiError::alsa("name the sequencer client"))?;
        let name = CString::new(OUT_PORT_NAME).expect("no NUL in the name");
        let port = seq
            .create_simple_port(
                &name,
                PortCap::READ | PortCap::SUBS_READ,
                PortType::MIDI_GENERIC | PortType::APPLICATION,
            )
            .map_err(MidiError::alsa("create the output port"))?;
        let (tx, rx) = channel();
        let thread = std::thread::Builder::new()
            .name("meloet-midi-out".into())
            .spawn(move || Worker::new(seq, port).run(rx))
            .map_err(MidiError::io("start the MIDI output thread"))?;
        Ok(MidiOutput {
            tx: Some(tx),
            thread: Some(thread),
        })
    }

    /// The ports there are now ([`crate::MidiMessage::Outputs`]): a source names its port by
    /// id, and sends to a port that is not here are dropped.
    pub fn set_ports(&self, ports: Vec<OutPort>) {
        self.send(Control::Ports(ports));
    }

    /// A ring to read and send from, until its writer is gone.
    pub fn add(&self, dest: OutDest, source: Box<dyn OutSource>) {
        self.send(Control::Add(dest, source));
    }

    /// Where the sources of [`OutDest::Clock`] send to; `None`: nowhere.
    pub fn set_clock_port(&self, port: Option<String>) {
        self.send(Control::ClockPort(port));
    }

    fn send(&self, control: Control) {
        if let Some(tx) = &self.tx {
            let _ = tx.send(control);
        }
    }
}

impl Drop for MidiOutput {
    fn drop(&mut self) {
        self.tx.take();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// The ports meloet may send to that exist right now, in client order.
pub fn list_out_ports(options: MidiOptions) -> Result<Vec<OutPort>, MidiError> {
    let seq = Seq::open(None, None, false).map_err(MidiError::alsa("open the ALSA sequencer"))?;
    Ok(out_ports_of(&seq, &options))
}

pub(crate) fn out_ports_of(seq: &Seq, options: &MidiOptions) -> Vec<OutPort> {
    let mut found: Vec<OutPort> = Vec::new();
    let clients: Vec<i32> = ClientIter::new(seq).map(|c| c.get_client()).collect();
    for client in clients {
        let Ok(info) = seq.get_any_client_info(client) else {
            continue;
        };
        let Ok(name) = info.get_name() else {
            continue;
        };
        let name = name.trim_end().to_string();
        let mut ports: Vec<(i32, String)> = PortIter::new(seq, client)
            .filter(|p| out_port_wanted(client, &name, p.get_capability(), options))
            .filter_map(|p| Some((p.get_port(), p.get_name().ok()?.trim_end().to_string())))
            .collect();
        ports.sort_by_key(|(port, _)| *port);
        for (port, port_name) in ports {
            let id = keyboard_id(&name, &port_name, |id| found.iter().any(|p| p.id == id));
            found.push(OutPort {
                id,
                name: name.clone(),
                port_name,
                client,
                port,
            });
        }
    }
    found
}

/// The thread's side.
struct Worker {
    seq: Seq,
    port: i32,
    plan: Plan,
    ports: HashMap<String, Addr>,
    clock: Option<String>,
}

impl Worker {
    fn new(seq: Seq, port: i32) -> Worker {
        Worker {
            seq,
            port,
            plan: Plan::default(),
            ports: HashMap::new(),
            clock: None,
        }
    }

    fn run(mut self, rx: Receiver<Control>) {
        set_timer_slack();
        loop {
            let now = monotonic_us() as f64;
            self.plan.take_in(now);
            for send in self.plan.due(now) {
                self.deliver(&send);
            }
            let now = monotonic_us() as f64;
            let wait = match self.plan.next_at() {
                Some(at) => Duration::from_secs_f64(((at - now) / 1e6).max(0.0)).min(POLL),
                None if self.plan.is_idle() => IDLE,
                None => POLL,
            };
            match rx.recv_timeout(wait) {
                Ok(control) => self.control(control),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
            while let Ok(control) = rx.try_recv() {
                self.control(control);
            }
        }
        // Whatever the sources hold is let go before the port goes.
        self.plan.end_all(monotonic_us() as f64);
        for send in self.plan.due(f64::INFINITY) {
            self.deliver(&send);
        }
    }

    fn control(&mut self, control: Control) {
        match control {
            Control::Ports(ports) => {
                self.ports = ports
                    .into_iter()
                    .map(|p| {
                        let addr = Addr {
                            client: p.client,
                            port: p.port,
                        };
                        (p.id, addr)
                    })
                    .collect();
            }
            Control::Add(dest, source) => {
                self.plan.add(dest, source);
            }
            Control::ClockPort(port) => {
                if let Some(old) = self.clock.take().filter(|old| Some(old) != port.as_ref()) {
                    let stop = Outgoing {
                        at: monotonic_us() as f64,
                        dest: OutDest::Port(old),
                        event: OutEvent::Stop,
                    };
                    self.deliver(&stop);
                }
                self.clock = port;
            }
        }
    }

    fn deliver(&self, send: &Outgoing) {
        let id = match &send.dest {
            OutDest::Port(id) => Some(id),
            OutDest::Clock => self.clock.as_ref(),
        };
        let Some(&addr) = id.and_then(|id| self.ports.get(id)) else {
            return;
        };
        let mut ev = event(send.event);
        ev.set_source(self.port);
        ev.set_dest(addr);
        ev.set_direct();
        // A port that went away a moment ago, or one that takes nothing: the event is lost.
        let _ = self.seq.event_output_direct(&mut ev);
    }
}

fn event(event: OutEvent) -> Event<'static> {
    let queue = |kind| {
        Event::new(
            kind,
            &EvQueueControl {
                queue: 0,
                value: (),
            },
        )
    };
    match event {
        OutEvent::Voice { channel, event } => {
            let channel = channel & 15;
            let note = |note: u8, velocity: u8| EvNote {
                channel,
                note: note & 127,
                velocity: velocity & 127,
                off_velocity: 0,
                duration: 0,
            };
            match event {
                MidiEvent::NoteOn { note: n, velocity } => {
                    Event::new(EventType::Noteon, &note(n, velocity))
                }
                MidiEvent::NoteOff { note: n, velocity } => {
                    Event::new(EventType::Noteoff, &note(n, velocity))
                }
                MidiEvent::Control { controller, value } => Event::new(
                    EventType::Controller,
                    &EvCtrl {
                        channel,
                        param: u32::from(controller & 127),
                        value: i32::from(value & 127),
                    },
                ),
                MidiEvent::PitchBend { value } => Event::new(
                    EventType::Pitchbend,
                    &EvCtrl {
                        channel,
                        param: 0,
                        value: i32::from(value.clamp(-8192, 8191)),
                    },
                ),
            }
        }
        OutEvent::Clock => queue(EventType::Clock),
        OutEvent::Start => queue(EventType::Start),
        OutEvent::Continue => queue(EventType::Continue),
        OutEvent::Stop => queue(EventType::Stop),
        OutEvent::SongPosition(at) => Event::new(
            EventType::Songpos,
            &EvCtrl {
                channel: 0,
                param: 0,
                value: i32::from(at.min(16383)),
            },
        ),
    }
}

/// The thread wakes when asked, not up to 50 µs later (the kernel's slack for a normal thread).
fn set_timer_slack() {
    // SAFETY: PR_SET_TIMERSLACK takes one unsigned long and touches only this thread.
    unsafe {
        libc::prctl(libc::PR_SET_TIMERSLACK, 1_000 as libc::c_ulong);
    }
}
