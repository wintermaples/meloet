//! Sending to devices outside meloet: the notes of a track whose sound is an
//! outside synth, and the MIDI clock.
//!
//! [`MidiOutput::start`] joins the sequencer as "meloet" with one port, "out", and owns one
//! thread. What is sent comes from sources ([`OutSource`]): rings the audio thread writes,
//! each with the time its events are to go out. The thread wakes for the next of them (and
//! at least every [`POLL`] while a source is there to read), so a send is late by the
//! scheduler's wake-up only. Events go straight to the port, with no subscription and no queue
//! of the sequencer.

mod plan;

use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::thread::JoinHandle;
use std::time::Duration;

pub use plan::{OutDest, SourceId};
use plan::{Outgoing, Plan};

use crate::imp::output::{Port, set_timer_slack};
use crate::{MidiError, MidiOptions, OutEvent, OutPort, monotonic_us};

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
        let port = Port::open()?;
        let (tx, rx) = channel();
        let thread = std::thread::Builder::new()
            .name("meloet-midi-out".into())
            .spawn(move || Worker::new(port).run(rx))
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
    crate::imp::output::list_out_ports(options)
}

/// The thread's side.
struct Worker {
    port: Port,
    plan: Plan,
    clock: Option<String>,
}

impl Worker {
    fn new(port: Port) -> Worker {
        Worker {
            port,
            plan: Plan::default(),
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
                self.port.set_ports(ports);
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
        if let Some(id) = id {
            self.port.send(id, send.event);
        }
    }
}
