//! The MIDI thread on Windows. It keeps the [`Ports`] (the book of the MIDI input ports and
//! their openings), opens and closes the ports as they ask, and gives the sink what they send.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use meloet_os::com::Apartment;
use windows::Devices::Midi::MidiInPort;
use windows_future::IAsyncOperation;

use super::look::look_aside;
use super::winrt::{self, Inbox, Key, Listened, Msg, OpenPort, Watcher, close_aside};
use super::winrt_error;
use crate::book::{self, Route};
use crate::gate::Gate;
use crate::openings::{Ports, Side};
use crate::rules::button_of;
use crate::{Keyboard, MidiError, MidiMessage, MidiOptions, MidiSink};

/// How long `Ready` waits for the ports that were there at the start to open. One that opens
/// later comes as plugged in.
const READY_WITHIN: Duration = Duration::from_secs(3);

/// How long [`list_ports`] waits for Windows' list.
const LIST_WITHIN: Duration = Duration::from_secs(10);

/// What Windows says of its devices is read again this long after the first change told
/// (devices come with several changes at once), and at most this often.
const LOOK_AFTER: Duration = Duration::from_millis(500);

/// The MIDI thread of [`crate::MidiInput`]. Dropping it stops the thread.
pub(crate) struct Listening {
    inbox: Arc<Inbox>,
    thread: Option<JoinHandle<MidiSink>>,
}

impl Listening {
    pub(crate) fn start(
        options: MidiOptions,
        sink: MidiSink,
    ) -> Result<Listening, (MidiError, Option<MidiSink>)> {
        let (tx, rx) = mpsc::channel();
        let inbox = Arc::new(Inbox {
            tx,
            gate: Gate::default(),
        });
        let (set_up_tx, set_up) = mpsc::channel();
        let theirs = inbox.clone();
        let thread = thread::Builder::new()
            .name("meloet-midi".into())
            .spawn(move || run(options, sink, theirs, rx, set_up_tx))
            .map_err(|e| (MidiError::io("start the MIDI thread")(e), None))?;
        match set_up.recv() {
            Ok(Ok(())) => Ok(Listening {
                inbox,
                thread: Some(thread),
            }),
            Ok(Err(e)) => Err((e, thread.join().ok())),
            Err(_) => Err((
                MidiError::Os {
                    doing: "start the MIDI thread",
                    source: "it ended before it was set up".into(),
                },
                thread.join().ok(),
            )),
        }
    }

    pub(crate) fn into_sink(mut self) -> Option<MidiSink> {
        let _ = self.inbox.tx.send(Msg::Stop);
        self.thread.take()?.join().ok()
    }
}

impl Drop for Listening {
    fn drop(&mut self) {
        let _ = self.inbox.tx.send(Msg::Stop);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

pub(crate) fn list_ports(options: MidiOptions) -> Result<Vec<Keyboard>, MidiError> {
    const DOING: &str = "list the MIDI input ports";
    let _apartment = Apartment::enter_kept().map_err(MidiError::io("join COM"))?;
    let ports = winrt::ports_now(LIST_WITHIN)
        .map_err(winrt_error(DOING))?
        .ok_or_else(|| MidiError::io(DOING)(std::io::ErrorKind::TimedOut.into()))?;
    Ok(book::keyboards(ports, &options))
}

fn run(
    options: MidiOptions,
    sink: MidiSink,
    inbox: Arc<Inbox>,
    rx: Receiver<Msg>,
    set_up: mpsc::Sender<Result<(), MidiError>>,
) -> MidiSink {
    // Dropped last: every WinRT object of the thread is released before COM is left.
    let apartment = match Apartment::enter_kept() {
        Ok(apartment) => apartment,
        Err(e) => {
            let _ = set_up.send(Err(MidiError::io("join COM")(e)));
            return sink;
        }
    };
    let watcher = match Watcher::start(&inbox) {
        Ok(watcher) => watcher,
        Err(e) => {
            let _ = set_up.send(Err(winrt_error("watch the MIDI input ports")(e)));
            return sink;
        }
    };
    // Only for telling why a keyboard may not show: the keys come without it.
    let devices = Watcher::start_devices(&inbox).ok();
    let _ = set_up.send(Ok(()));
    let mut listener = Listener {
        ports: Ports::new(options.clone()),
        fail_after_events: options.fail_after_events,
        last_t_us: 0,
        events: 0,
        look_at: Some(Instant::now() + LOOK_AFTER),
        looking: false,
        os: Os {
            inbox,
            opening: None,
            open: HashMap::new(),
            sink,
        },
    };
    let ended = listener.listen(&rx);
    let Os {
        opening,
        open,
        mut sink,
        ..
    } = listener.os;
    if let Some((_, operation)) = opening {
        let _ = operation.Cancel();
    }
    close_aside(open.into_values().map(|o| o.listened).collect());
    drop(devices);
    drop(watcher);
    // A port that opened and was not taken yet is closed where it is let go of (`OpenPort`).
    drop(rx);
    drop(apartment);
    // Last, once every port is on its way to be closed.
    if let Err(reason) = ended {
        sink(MidiMessage::Stopped { reason });
    }
    sink
}

/// An open port.
struct Open {
    id: String,
    listened: Listened,
}

/// What [`Ports`] has the OS do: the openings, the open ports and the sink.
struct Os {
    inbox: Arc<Inbox>,
    /// The opening going on, by its serial. The operation is held until it ends.
    opening: Option<(u32, IAsyncOperation<MidiInPort>)>,
    open: HashMap<u32, Open>,
    sink: MidiSink,
}

impl Side for Os {
    fn start(&mut self, serial: u32, id: &str) -> bool {
        match winrt::open(id, serial, &self.inbox) {
            Ok(operation) => {
                self.opening = Some((serial, operation));
                true
            }
            Err(_) => false,
        }
    }

    fn cancel(&mut self, serial: u32) {
        if let Some((_, operation)) = self.opening.take_if(|(s, _)| *s == serial) {
            let _ = operation.Cancel();
        }
    }

    fn close(&mut self, id: &str) {
        let serials: Vec<u32> = (self.open.iter())
            .filter(|(_, open)| open.id == id)
            .map(|(serial, _)| *serial)
            .collect();
        let closing = (serials.iter())
            .filter_map(|serial| self.open.remove(serial))
            .map(|open| open.listened)
            .collect();
        close_aside(closing);
    }

    fn tell(&mut self, message: MidiMessage) {
        let ready = message == MidiMessage::Ready;
        (self.sink)(message);
        if ready {
            // Sending is not written for Windows yet.
            (self.sink)(MidiMessage::Outputs(Vec::new()));
        }
    }
}

struct Listener {
    ports: Ports,
    fail_after_events: Option<u32>,
    /// The time of the last key told.
    last_t_us: u64,
    /// Key events told so far, for [`MidiOptions::fail_after_events`].
    events: u32,
    /// When Windows is read again.
    look_at: Option<Instant>,
    /// A reading is going on.
    looking: bool,
    os: Os,
}

impl Listener {
    /// `Ok` when asked to stop, `Err` with the reason when Windows stopped telling of the ports
    /// or of the devices.
    fn listen(&mut self, rx: &Receiver<Msg>) -> Result<(), String> {
        let ready_by = Instant::now() + READY_WITHIN;
        loop {
            let ready_at = (!self.ports.book().is_ready()).then_some(ready_by);
            let next_at = self.ports.next_at();
            let look_at = self.look_at.filter(|_| !self.looking);
            let msg = match ready_at.into_iter().chain(next_at).chain(look_at).min() {
                None => rx.recv().map_err(|_| RecvTimeoutError::Disconnected),
                Some(at) => rx.recv_timeout(at.saturating_duration_since(Instant::now())),
            };
            let now = Instant::now();
            let os = &mut self.os;
            match msg {
                Ok(Msg::Stop) | Err(RecvTimeoutError::Disconnected) => return Ok(()),
                Err(RecvTimeoutError::Timeout) => {
                    if !self.looking && self.look_at.is_some_and(|at| at <= now) {
                        self.look_at = None;
                        self.looking = look_aside(&os.inbox);
                    }
                    self.ports.on_time(now, ready_by, os);
                }
                Ok(Msg::Key(key)) => {
                    if os.inbox.gate.take(key.generation) {
                        self.key(key)?;
                    }
                }
                Ok(Msg::Mark) => {
                    os.inbox.gate.mark_taken();
                    if self.ports.book().is_ready() {
                        (os.sink)(MidiMessage::Overrun);
                    }
                }
                Ok(Msg::Found(facts)) => self.ports.step(now, os, |b, o| b.found(facts, o)),
                Ok(Msg::Updated(id)) => self.ports.step(now, os, |b, o| b.updated(&id, o)),
                Ok(Msg::Gone(id)) => self.ports.step(now, os, |b, o| b.gone(&id, o)),
                Ok(Msg::Counted) => self.ports.step(now, os, |b, o| b.counted(o)),
                Ok(Msg::Opened { serial, port }) => self.opened(serial, port, now),
                Ok(Msg::DevicesChanged) => {
                    self.look_at.get_or_insert(now + LOOK_AFTER);
                }
                Ok(Msg::Looked(pc)) => {
                    self.looking = false;
                    self.ports.looked(pc, os);
                }
                Ok(Msg::WatcherStopped(reason)) => return Err(reason),
            }
        }
    }

    fn key(&mut self, key: Key) -> Result<(), String> {
        let Some(port) = self.os.open.get(&key.serial) else {
            return Ok(());
        };
        let sink = &mut self.os.sink;
        match self.ports.book().route(&port.id) {
            Some(Route::Keys(keyboard)) => {
                // Handlers on different threads may hand keys over a hair out of order.
                let t_us = key.t_us.max(self.last_t_us);
                self.last_t_us = t_us;
                sink(MidiMessage::Event {
                    keyboard: keyboard.to_owned(),
                    channel: key.channel,
                    event: key.event,
                    t_us,
                });
                self.events = self.events.saturating_add(1);
                if self.fail_after_events == Some(self.events) {
                    return Err("failure injected for a test".into());
                }
            }
            Some(Route::Buttons(keyboard)) => {
                if let Some(button) = button_of(key.event) {
                    sink(MidiMessage::Button {
                        keyboard: keyboard.to_owned(),
                        button,
                    });
                }
            }
            None => {}
        }
        Ok(())
    }

    /// An opening ended. A port nobody waits for any more is closed as it is let go of.
    fn opened(&mut self, serial: u32, port: Option<OpenPort>, now: Instant) {
        let Some(id) = self.ports.awaited(serial).map(str::to_owned) else {
            return;
        };
        let os = &mut self.os;
        os.opening.take_if(|(s, _)| *s == serial);
        let listened = (port.and_then(OpenPort::into_port))
            .and_then(|port| Listened::new(port, serial, &os.inbox).ok());
        let ok = listened.is_some();
        if let Some(listened) = listened {
            os.open.insert(serial, Open { id, listened });
        }
        self.ports.answered(serial, ok, now, os);
    }
}

#[cfg(test)]
mod tests;
