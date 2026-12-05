//! The MIDI thread on Windows. It keeps the [`Book`] of the MIDI input ports, opens and closes
//! the ports as the book asks, and gives the sink what they send.

use std::collections::{HashMap, VecDeque};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use windows::Devices::Midi::MidiInPort;
use windows_future::IAsyncOperation;

use super::com::Apartment;
use super::look::look_aside;
use super::winrt::{self, Inbox, Key, Listened, Msg, OpenPort, Watcher, close_aside};
use super::winrt_error;
use crate::book::{self, Book, Do, Route};
use crate::gate::Gate;
use crate::rules::button_of;
use crate::trouble::{PcFacts, troubles};
use crate::{Keyboard, MidiError, MidiMessage, MidiOptions, MidiSink, Trouble};

/// How long `Ready` waits for the ports that were there at the start to open. One that opens
/// later comes as plugged in.
const READY_WITHIN: Duration = Duration::from_secs(3);

/// An opening of a port takes tens of milliseconds. Now and then one never ends (seen with
/// Windows MIDI Services): past this it is given up and asked for again.
const OPEN_WITHIN: Duration = Duration::from_secs(1);

/// The openings of a port asked for before it counts as one that cannot be opened.
const OPEN_TRIES: u32 = 3;

/// Windows tells of the ports of a device that is plugged in one at a time. A port told of
/// after `Ready` is opened this long after, so that the other ports of its device are known by
/// then and the one that carries the keys is not mistaken.
const SETTLE: Duration = Duration::from_millis(200);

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
    let _apartment = Apartment::enter().map_err(winrt_error("join COM"))?;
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
    let apartment = match Apartment::enter() {
        Ok(apartment) => apartment,
        Err(e) => {
            let _ = set_up.send(Err(winrt_error("join COM")(e)));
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
        book: Book::new(options.clone()),
        fail_after_events: options.fail_after_events,
        inbox,
        serials: 0,
        queued: VecDeque::new(),
        opening: None,
        open: HashMap::new(),
        last_t_us: 0,
        events: 0,
        pc: PcFacts::default(),
        look_at: Some(Instant::now() + LOOK_AFTER),
        looking: false,
        told: Vec::new(),
        sink,
    };
    let ended = listener.listen(&rx);
    let Listener {
        opening,
        open,
        mut sink,
        ..
    } = listener;
    if let Some(opening) = opening {
        let _ = opening.operation.Cancel();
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

/// The opening going on. The operation is held until it ends.
struct Opening {
    serial: u32,
    id: String,
    operation: IAsyncOperation<MidiInPort>,
    give_up_at: Instant,
    tries: u32,
}

/// An open port.
struct Open {
    id: String,
    listened: Listened,
}

/// A port to open.
struct Queued {
    id: String,
    /// The openings it has had.
    tries: u32,
    /// Not opened before this.
    at: Instant,
}

struct Listener {
    book: Book,
    fail_after_events: Option<u32>,
    inbox: Arc<Inbox>,
    /// The serial given to the last opening asked for.
    serials: u32,
    /// One port is opened at a time, in this order.
    queued: VecDeque<Queued>,
    opening: Option<Opening>,
    open: HashMap<u32, Open>,
    /// The time of the last key told.
    last_t_us: u64,
    /// Key events told so far, for [`MidiOptions::fail_after_events`].
    events: u32,
    /// What Windows said when it was last read.
    pc: PcFacts,
    /// When Windows is read again.
    look_at: Option<Instant>,
    /// A reading is going on.
    looking: bool,
    /// The last [`MidiMessage::Trouble`] told.
    told: Vec<Trouble>,
    sink: MidiSink,
}

impl Listener {
    /// `Ok` when asked to stop, `Err` with the reason when Windows stopped telling of the ports
    /// or of the devices.
    fn listen(&mut self, rx: &Receiver<Msg>) -> Result<(), String> {
        let ready_by = Instant::now() + READY_WITHIN;
        loop {
            let ready_at = (!self.book.is_ready()).then_some(ready_by);
            let next_at = match &self.opening {
                Some(opening) => Some(opening.give_up_at),
                None => self.queued.front().map(|q| q.at),
            };
            let look_at = self.look_at.filter(|_| !self.looking);
            let msg = match ready_at.into_iter().chain(next_at).chain(look_at).min() {
                None => rx.recv().map_err(|_| RecvTimeoutError::Disconnected),
                Some(at) => rx.recv_timeout(at.saturating_duration_since(Instant::now())),
            };
            match msg {
                Ok(Msg::Stop) | Err(RecvTimeoutError::Disconnected) => return Ok(()),
                Err(RecvTimeoutError::Timeout) => self.on_time(ready_by),
                Ok(Msg::Key(key)) => {
                    if self.inbox.gate.take(key.generation) {
                        self.key(key)?;
                    }
                }
                Ok(Msg::Mark) => {
                    self.inbox.gate.mark_taken();
                    if self.book.is_ready() {
                        (self.sink)(MidiMessage::Overrun);
                    }
                }
                Ok(Msg::Found(facts)) => self.step(|b, o| b.found(facts, o)),
                Ok(Msg::Updated(id)) => self.step(|b, o| b.updated(&id, o)),
                Ok(Msg::Gone(id)) => self.step(|b, o| b.gone(&id, o)),
                Ok(Msg::Counted) => self.step(|b, o| b.counted(o)),
                Ok(Msg::Opened { serial, port }) => self.opened(serial, port),
                Ok(Msg::DevicesChanged) => {
                    self.look_at
                        .get_or_insert_with(|| Instant::now() + LOOK_AFTER);
                }
                Ok(Msg::Looked(pc)) => {
                    self.looking = false;
                    self.pc = pc;
                    self.tell_troubles();
                }
                Ok(Msg::WatcherStopped(reason)) => return Err(reason),
            }
        }
    }

    /// Tells why a keyboard may not show, when that changed since it was last told. Nothing
    /// before `Ready`.
    fn tell_troubles(&mut self) {
        if !self.book.is_ready() {
            return;
        }
        let now = troubles(&self.pc, &self.book.unopened(), &self.book.heard());
        if now != self.told {
            self.told.clone_from(&now);
            (self.sink)(MidiMessage::Trouble(now));
        }
    }

    /// A time waited for has come: an opening that takes too long is asked for again, a port
    /// that waited is opened, `Ready` is told when the openings at the start take too long, and
    /// Windows is read again.
    fn on_time(&mut self, ready_by: Instant) {
        let now = Instant::now();
        if !self.looking && self.look_at.is_some_and(|at| at <= now) {
            self.look_at = None;
            self.looking = look_aside(&self.inbox);
        }
        if let Some(opening) = self.opening.take_if(|o| o.give_up_at <= now) {
            let _ = opening.operation.Cancel();
            self.queued.push_front(Queued {
                id: opening.id,
                tries: opening.tries,
                at: now,
            });
        }
        if ready_by <= now {
            self.step(|b, o| b.ready_now(o));
        } else {
            self.step(|_, _| {});
        }
    }

    fn key(&mut self, key: Key) -> Result<(), String> {
        let Some(port) = self.open.get(&key.serial) else {
            return Ok(());
        };
        match self.book.route(&port.id) {
            Some(Route::Keys(keyboard)) => {
                // Handlers on different threads may hand keys over a hair out of order.
                let t_us = key.t_us.max(self.last_t_us);
                self.last_t_us = t_us;
                (self.sink)(MidiMessage::Event {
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
                    (self.sink)(MidiMessage::Button {
                        keyboard: keyboard.to_owned(),
                        button,
                    });
                }
            }
            None => {}
        }
        Ok(())
    }

    fn opened(&mut self, serial: u32, port: Option<OpenPort>) {
        let Some(Opening { id, .. }) = self.opening.take_if(|o| o.serial == serial) else {
            // Given up meanwhile: the port is closed as it is let go of.
            return;
        };
        let listened = (port.and_then(OpenPort::into_port))
            .and_then(|port| Listened::new(port, serial, &self.inbox).ok());
        let ok = listened.is_some();
        if let Some(listened) = listened {
            let open = Open {
                id: id.clone(),
                listened,
            };
            self.open.insert(serial, open);
        }
        self.step(|b, o| b.opened(&id, ok, o));
    }

    /// Runs a step of the book, does what it asks in order, starts the next opening, and tells
    /// why a keyboard may not show when that changed.
    fn step(&mut self, step: impl FnOnce(&mut Book, &mut Vec<Do>)) {
        self.run_step(step);
        self.tell_troubles();
    }

    fn run_step(&mut self, step: impl FnOnce(&mut Book, &mut Vec<Do>)) {
        let mut first = Vec::new();
        step(&mut self.book, &mut first);
        let mut todo = VecDeque::from(first);
        loop {
            while let Some(next) = todo.pop_front() {
                self.carry_out(next);
            }
            if self.opening.is_some() {
                return;
            }
            if self.queued.front().is_none_or(|q| q.at > Instant::now()) {
                return;
            }
            let Some(Queued { id, tries, .. }) = self.queued.pop_front() else {
                return;
            };
            let failed = if tries >= OPEN_TRIES {
                true
            } else {
                self.serials = self.serials.wrapping_add(1);
                let serial = self.serials;
                match winrt::open(&id, serial, &self.inbox) {
                    Ok(operation) => {
                        self.opening = Some(Opening {
                            serial,
                            id: id.clone(),
                            operation,
                            give_up_at: Instant::now() + OPEN_WITHIN,
                            tries: tries + 1,
                        });
                        false
                    }
                    Err(_) => true,
                }
            };
            if failed {
                let mut more = Vec::new();
                self.book.opened(&id, false, &mut more);
                todo.extend(more);
            }
        }
    }

    fn carry_out(&mut self, todo: Do) {
        match todo {
            Do::Open(id) => {
                let now = Instant::now();
                self.queued.push_back(Queued {
                    id,
                    tries: 0,
                    at: if self.book.is_ready() {
                        now + SETTLE
                    } else {
                        now
                    },
                });
            }
            Do::Close(id) => {
                self.queued.retain(|queued| queued.id != id);
                if let Some(opening) = self.opening.take_if(|o| o.id == id) {
                    let _ = opening.operation.Cancel();
                }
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
            Do::Tell(message) => {
                let ready = message == MidiMessage::Ready;
                (self.sink)(message);
                if ready {
                    // Sending is not written for Windows yet.
                    (self.sink)(MidiMessage::Outputs(Vec::new()));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
