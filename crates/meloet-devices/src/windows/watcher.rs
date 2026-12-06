//! The thread of [`crate::DeviceWatcher`] on Windows: it lists the endpoints, and lists them
//! again when the MMDevice API tells of a change.

use std::{
    sync::mpsc::{self, Receiver, RecvTimeoutError, Sender},
    thread::{self, JoinHandle},
    time::Instant,
};

use windows::{
    Win32::{
        Foundation::PROPERTYKEY,
        Media::Audio::{
            DEVICE_STATE, EDataFlow, ERole, IMMDeviceEnumerator, IMMNotificationClient,
            IMMNotificationClient_Impl, MMDeviceEnumerator, eConsole,
        },
        System::Com::{CLSCTX_ALL, CoCreateInstance},
    },
    core::{PCWSTR, implement},
};

use meloet_os::com::Apartment;

use super::list;
use crate::{
    DevicesError, DevicesEvent, DevicesPicture,
    mmdevice::{self, build_picture},
};

enum Msg {
    Changed,
    Stop,
}

/// The watcher thread. Dropping it ends the thread and waits for it.
pub(crate) struct Watching {
    tx: Sender<Msg>,
    thread: Option<JoinHandle<()>>,
}

impl Watching {
    pub(crate) fn start(
        sink: impl FnMut(DevicesEvent) + Send + 'static,
    ) -> Result<Watching, DevicesError> {
        let (tx, rx) = mpsc::channel();
        let (ready_tx, ready_rx) = mpsc::channel();
        let notices = tx.clone();
        let thread = thread::Builder::new()
            .name("meloet-devices".into())
            .spawn(move || run(Box::new(sink), notices, rx, ready_tx))
            .map_err(|e| DevicesError::Thread(e.to_string()))?;

        match ready_rx.recv() {
            Ok(Ok(())) => Ok(Watching {
                tx,
                thread: Some(thread),
            }),
            Ok(Err(e)) => {
                let _ = thread.join();
                Err(e)
            }
            Err(_) => {
                let _ = thread.join();
                Err(DevicesError::Thread(
                    "the watcher thread ended early".into(),
                ))
            }
        }
    }
}

impl Drop for Watching {
    fn drop(&mut self) {
        let _ = self.tx.send(Msg::Stop);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

type Sink = Box<dyn FnMut(DevicesEvent)>;

/// The notification client. Its methods run on threads of the MMDevice API: they only send a
/// message (which never blocks), call nothing of COM and cannot panic.
#[implement(IMMNotificationClient)]
struct Notices {
    tx: Sender<Msg>,
}

impl Notices {
    fn new(tx: Sender<Msg>) -> Notices {
        #[cfg(test)]
        tests::LIVE_CLIENTS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Notices { tx }
    }

    fn changed(&self) {
        let _ = self.tx.send(Msg::Changed);
    }
}

#[cfg(test)]
impl Drop for Notices {
    fn drop(&mut self) {
        tests::LIVE_CLIENTS.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
    }
}

impl IMMNotificationClient_Impl for Notices_Impl {
    fn OnDeviceStateChanged(
        &self,
        _id: &PCWSTR,
        _state: DEVICE_STATE,
    ) -> windows::core::Result<()> {
        self.changed();
        Ok(())
    }

    fn OnDeviceAdded(&self, _id: &PCWSTR) -> windows::core::Result<()> {
        self.changed();
        Ok(())
    }

    fn OnDeviceRemoved(&self, _id: &PCWSTR) -> windows::core::Result<()> {
        self.changed();
        Ok(())
    }

    fn OnDefaultDeviceChanged(
        &self,
        _flow: EDataFlow,
        role: ERole,
        _id: &PCWSTR,
    ) -> windows::core::Result<()> {
        // It comes once for each role; the lists follow the console role's default.
        if role == eConsole {
            self.changed();
        }
        Ok(())
    }

    fn OnPropertyValueChanged(&self, _id: &PCWSTR, key: &PROPERTYKEY) -> windows::core::Result<()> {
        if mmdevice::watched((key.fmtid.to_u128(), key.pid)) {
            self.changed();
        }
        Ok(())
    }
}

/// The enumerator with the client registered on it; the drop takes the client off (which
/// waits for a callback that is running) before either is released.
struct Registered {
    enumerator: IMMDeviceEnumerator,
    client: IMMNotificationClient,
}

impl Registered {
    fn new(tx: Sender<Msg>) -> windows::core::Result<Registered> {
        // SAFETY: COM is initialised on this thread (the caller holds an `Apartment`); the
        // enumerator is released at the drop.
        let enumerator: IMMDeviceEnumerator =
            unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }?;
        let client: IMMNotificationClient = Notices::new(tx).into();
        // SAFETY: both interfaces are live; the enumerator holds its own reference to the
        // client until it is unregistered.
        unsafe { enumerator.RegisterEndpointNotificationCallback(&client) }?;
        Ok(Registered { enumerator, client })
    }
}

impl Drop for Registered {
    fn drop(&mut self) {
        // SAFETY: called on the thread that registered, never inside a callback, and the
        // callbacks never wait for this thread, so waiting for one that runs cannot deadlock.
        let _ = unsafe {
            self.enumerator
                .UnregisterEndpointNotificationCallback(&self.client)
        };
    }
}

fn run(
    mut sink: Sink,
    notices: Sender<Msg>,
    rx: Receiver<Msg>,
    ready: Sender<Result<(), DevicesError>>,
) {
    // Dropped last: every COM object of the thread is released before COM is left.
    let _apartment = match Apartment::enter() {
        Ok(apartment) => apartment,
        Err(e) => {
            let _ = ready.send(Err(DevicesError::MmDevice(e.to_string())));
            return;
        }
    };
    // Registered before the first listing, so that no change between the two is missed.
    let registered = match Registered::new(notices) {
        Ok(registered) => registered,
        Err(e) => {
            let _ = ready.send(Err(DevicesError::MmDevice(e.to_string())));
            return;
        }
    };
    let first = match list::read(&registered.enumerator) {
        Ok(listing) => listing,
        Err(e) => {
            let _ = ready.send(Err(DevicesError::MmDevice(e.to_string())));
            return;
        }
    };
    let _ = ready.send(Ok(()));
    if watch(&registered.enumerator, first, &rx, &mut sink) == Ended::Lost {
        drop(registered);
        sink(DevicesEvent::Lost);
    }
}

#[derive(PartialEq)]
enum Ended {
    Stopped,
    Lost,
}

fn watch(
    enumerator: &IMMDeviceEnumerator,
    mut listing: list::Listing,
    rx: &Receiver<Msg>,
    sink: &mut Sink,
) -> Ended {
    let mut last_sent: Option<DevicesPicture> = None;
    // Whether the listing just made was the one more listing after one that left an endpoint out.
    let mut again = false;
    loop {
        let picture = build_picture(&listing.facts);
        if last_sent.as_ref() != Some(&picture) {
            last_sent = Some(picture.clone());
            sink(DevicesEvent::Picture(picture));
        }
        let again_at = (listing.left_out && !again).then(|| Instant::now() + mmdevice::AGAIN);
        match next(rx, again_at) {
            Next::Stop => return Ended::Stopped,
            Next::Again => again = true,
            Next::Notice => {
                again = false;
                if !gathered(rx) {
                    return Ended::Stopped;
                }
            }
        }
        listing = match list::read(enumerator) {
            Ok(listing) => listing,
            Err(_) => return Ended::Lost,
        };
    }
}

enum Next {
    Notice,
    Again,
    Stop,
}

fn next(rx: &Receiver<Msg>, again_at: Option<Instant>) -> Next {
    let received = match again_at {
        None => rx.recv().map_err(|_| RecvTimeoutError::Disconnected),
        Some(at) => rx.recv_timeout(at.saturating_duration_since(Instant::now())),
    };
    match received {
        Ok(Msg::Changed) => Next::Notice,
        Ok(Msg::Stop) | Err(RecvTimeoutError::Disconnected) => Next::Stop,
        Err(RecvTimeoutError::Timeout) => Next::Again,
    }
}

/// Takes in the rest of a burst of notices. `false`: stop.
fn gathered(rx: &Receiver<Msg>) -> bool {
    let first = Instant::now();
    let mut last = first;
    loop {
        let wait = mmdevice::list_at(first, last).saturating_duration_since(Instant::now());
        match rx.recv_timeout(wait) {
            Ok(Msg::Changed) => last = Instant::now(),
            Ok(Msg::Stop) | Err(RecvTimeoutError::Disconnected) => return false,
            Err(RecvTimeoutError::Timeout) => return true,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{
        sync::{
            Mutex,
            atomic::{AtomicIsize, Ordering::SeqCst},
        },
        time::Duration,
    };

    use super::*;

    /// Notification clients not yet released by COM.
    pub(super) static LIVE_CLIENTS: AtomicIsize = AtomicIsize::new(0);
    /// The tests that make clients run one at a time, so that the count is theirs.
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

    fn one_at_a_time() -> std::sync::MutexGuard<'static, ()> {
        ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Runs `work` on a thread of its own and fails, instead of hanging, when it takes longer
    /// than `limit`.
    fn within(limit: Duration, work: impl FnOnce() + Send + 'static) {
        let (done, finished) = mpsc::channel();
        let worker = thread::spawn(move || {
            work();
            let _ = done.send(());
        });
        match finished.recv_timeout(limit) {
            Ok(()) => worker.join().unwrap(),
            Err(RecvTimeoutError::Disconnected) => {
                std::panic::resume_unwind(worker.join().unwrap_err())
            }
            Err(RecvTimeoutError::Timeout) => panic!("still running after {limit:?}"),
        }
    }

    #[test]
    fn the_first_picture_comes_with_the_start_and_nothing_after_the_stop() {
        let _one = one_at_a_time();
        within(Duration::from_secs(20), || {
            let (tx, rx) = mpsc::channel();
            let watching = Watching::start(move |event| {
                let _ = tx.send(event);
            })
            .expect("the watcher starts");
            let first = rx
                .recv_timeout(Duration::from_secs(2))
                .expect("a picture at once");
            let DevicesEvent::Picture(picture) = first else {
                panic!("not a picture: {first:?}");
            };
            assert_eq!(picture.clock, crate::ClockSettings::default());
            drop(watching);
            assert_eq!(LIVE_CLIENTS.load(SeqCst), 0, "the client is released");
            let after: Vec<_> = rx.try_iter().collect();
            assert!(
                after.iter().all(|e| matches!(e, DevicesEvent::Picture(_))),
                "{after:?}"
            );
            assert!(
                matches!(rx.recv(), Err(mpsc::RecvError)),
                "the sink went with the thread"
            );
        });
    }

    #[test]
    fn the_client_is_registered_and_released_again_and_again() {
        let _one = one_at_a_time();
        within(Duration::from_secs(60), || {
            for round in 0..50 {
                let watching = Watching::start(|_| {}).expect("the watcher starts");
                assert_eq!(LIVE_CLIENTS.load(SeqCst), 1, "round {round}");
                drop(watching);
                assert_eq!(LIVE_CLIENTS.load(SeqCst), 0, "round {round}");
            }
        });
    }

    #[test]
    fn a_burst_of_notices_brings_one_listing_and_no_new_picture_when_nothing_changed() {
        let _one = one_at_a_time();
        within(Duration::from_secs(20), || {
            let (tx, rx) = mpsc::channel();
            let watching = Watching::start(move |event| {
                let _ = tx.send(event);
            })
            .expect("the watcher starts");
            rx.recv_timeout(Duration::from_secs(2))
                .expect("a picture at once");
            for _ in 0..200 {
                let _ = watching.tx.send(Msg::Changed);
            }
            // The PC's devices may change by themselves; a picture that comes must differ.
            let mut last = None;
            while let Ok(event) = rx.recv_timeout(Duration::from_millis(600)) {
                assert_ne!(Some(&event), last.as_ref());
                last = Some(event);
            }
            drop(watching);
        });
    }

    #[test]
    fn a_stop_while_notices_are_gathered_ends_at_once() {
        let _one = one_at_a_time();
        within(Duration::from_secs(20), || {
            let watching = Watching::start(|_| {}).expect("the watcher starts");
            let _ = watching.tx.send(Msg::Changed);
            let started = Instant::now();
            drop(watching);
            assert!(started.elapsed() < Duration::from_secs(2));
            assert_eq!(LIVE_CLIENTS.load(SeqCst), 0);
        });
    }
}
