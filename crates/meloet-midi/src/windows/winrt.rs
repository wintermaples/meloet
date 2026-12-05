//! The WinRT objects of the MIDI thread: the watcher of the MIDI input ports, and the ports.
//! Their handlers run on threads of Windows' pool. They stamp, read and send, wait for nothing,
//! and a panic in them stops at [`guarded`].

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::sync::mpsc::Sender;

use windows::Devices::Enumeration::{
    DeviceInformation, DeviceInformationKind, DeviceInformationUpdate, DeviceWatcher,
    DeviceWatcherStatus,
};
use windows::Devices::Midi::{IMidiMessage, MidiInPort, MidiMessageReceivedEventArgs};
use windows::Foundation::{IReference, TypedEventHandler};
use windows::Win32::Foundation::E_POINTER;
use windows::Win32::System::WinRT::IBufferByteAccess;
use windows::core::{GUID, HSTRING, IInspectable, Interface, Ref};
use windows_collections::IIterable;
use windows_future::IAsyncOperation;

use crate::book::PortFacts;
use crate::gate::{Admit, Gate};
use crate::trouble::{DeviceFacts, Driver};
use crate::{MidiEvent, monotonic_us, raw};

/// The ports of one device share it, and so does the device.
const CONTAINER_ID: &str = "System.Devices.ContainerId";

/// The container Windows gives what is part of the PC itself, software ports among them.
const THE_PC: GUID = GUID::from_u128(0x00000000_0000_0000_ffff_ffffffffffff);

/// The devices of the sound and MIDI kind (the device class "MEDIA") that are plugged in.
const MEDIA_DEVICES: &str = "System.Devices.ClassGuid:=\"{4d36e96c-e325-11ce-bfc1-08002be10318}\" \
     AND System.Devices.Present:=System.StructuredQueryType.Boolean#True";

/// The device's problem code (`DEVPKEY_Device_ProblemCode`).
const PROBLEM_CODE: &str = "{4340a6c5-93fa-4706-972c-7b648008a5a7} 3";
/// The name its driver gives (`DEVPKEY_Device_DriverDesc`) and who made the driver
/// (`DEVPKEY_Device_DriverProvider`).
const DRIVER_NAME: &str = "{a8b865dd-2e3d-4094-ad97-e593a70c75d6} 4";
const DRIVER_MAKER: &str = "{a8b865dd-2e3d-4094-ad97-e593a70c75d6} 9";

pub(crate) struct Key {
    /// The serial of the [`Listened`] port it came on.
    pub serial: u32,
    pub generation: u16,
    pub channel: u8,
    pub event: MidiEvent,
    /// meloet's clock when the port's handler began.
    pub t_us: u64,
    /// The port's own time of the message: 100 ns steps since the port was opened.
    #[allow(dead_code)]
    pub port_time: i64,
}

pub(crate) enum Msg {
    Key(Key),
    /// Keys were dropped ([`crate::gate`]).
    Mark,
    Found(PortFacts),
    Updated(String),
    Gone(String),
    /// The watcher has told of every port that was there when it started.
    Counted,
    /// A watcher, of the ports or of the devices, stopped by itself.
    WatcherStopped(String),
    /// How the opening asked for with `serial` went; `None`: the port could not be opened.
    Opened {
        serial: u32,
        port: Option<OpenPort>,
    },
    /// A device of the sound and MIDI kind came, went or changed.
    DevicesChanged,
    /// What [`super::look::look`] read.
    Looked(crate::trouble::PcFacts),
    Stop,
}

/// Where the handlers send.
pub(crate) struct Inbox {
    pub tx: Sender<Msg>,
    pub gate: Gate,
}

impl Inbox {
    fn send(&self, msg: Msg) {
        // Fails only when the MIDI thread is gone, and then nobody needs it.
        let _ = self.tx.send(msg);
    }
}

/// Runs a handler's work. An error or a panic comes back as `false` instead of crossing into
/// Windows (a panic there would end the process).
fn guarded(work: impl FnOnce() -> windows::core::Result<()>) -> bool {
    matches!(catch_unwind(AssertUnwindSafe(work)), Ok(Ok(())))
}

/// The properties asked for besides the usual ones.
fn properties() -> IIterable<HSTRING> {
    IIterable::from(vec![HSTRING::from(CONTAINER_ID)])
}

fn facts_of(info: &DeviceInformation) -> windows::core::Result<PortFacts> {
    let id = info.Id()?.to_string_lossy();
    let name = info.Name().map(|n| n.to_string_lossy()).unwrap_or_default();
    let name = match name.trim() {
        "" => id.clone(),
        name => name.to_owned(),
    };
    Ok(PortFacts {
        device: container_of(info),
        name,
        id,
    })
}

/// The device a port belongs to; `None` when it is part of the PC or Windows does not say.
fn container_of(info: &DeviceInformation) -> Option<String> {
    let guid = property::<GUID>(info, CONTAINER_ID)?;
    (guid != GUID::zeroed() && guid != THE_PC).then(|| format!("{guid:?}"))
}

/// A property asked for, when Windows gives it.
fn property<T: windows::core::RuntimeType + 'static>(
    info: &DeviceInformation,
    key: &str,
) -> Option<T> {
    let value: IInspectable = info.Properties().ok()?.Lookup(&HSTRING::from(key)).ok()?;
    value.cast::<IReference<T>>().ok()?.Value().ok()
}

fn text(info: &DeviceInformation, key: &str) -> Option<String> {
    let value = property::<HSTRING>(info, key)?.to_string_lossy();
    let value = value.trim();
    (!value.is_empty()).then(|| value.to_owned())
}

fn media_properties() -> IIterable<HSTRING> {
    IIterable::from(
        [CONTAINER_ID, PROBLEM_CODE, DRIVER_NAME, DRIVER_MAKER]
            .map(HSTRING::from)
            .to_vec(),
    )
}

fn device_facts(info: &DeviceInformation) -> DeviceFacts {
    let name = info.Name().map(|n| n.to_string_lossy()).unwrap_or_default();
    DeviceFacts {
        device: container_of(info),
        name: name.trim().to_owned(),
        problem: property::<u32>(info, PROBLEM_CODE).unwrap_or(0),
        driver: text(info, DRIVER_NAME).map(|name| Driver {
            name,
            maker: text(info, DRIVER_MAKER),
        }),
    }
}

/// The devices of the sound and MIDI kind that are plugged in, as they are now.
pub(crate) fn media_devices(
    wait: std::time::Duration,
) -> windows::core::Result<Option<Vec<DeviceFacts>>> {
    let (tx, rx) = std::sync::mpsc::channel();
    DeviceInformation::FindAllAsyncWithKindAqsFilterAndAdditionalProperties(
        &HSTRING::from(MEDIA_DEVICES),
        &media_properties(),
        DeviceInformationKind::Device,
    )?
    .when(move |found| {
        let listed = found.map(|all| (&all).into_iter().map(|i| device_facts(&i)).collect());
        let _ = tx.send(listed);
    })?;
    match rx.recv_timeout(wait) {
        Ok(listed) => listed.map(Some),
        Err(_) => Ok(None),
    }
}

/// The MIDI input ports as they are now, as [`DeviceInformation`] lists them.
pub(crate) fn ports_now(
    wait: std::time::Duration,
) -> windows::core::Result<Option<Vec<PortFacts>>> {
    let (tx, rx) = std::sync::mpsc::channel();
    DeviceInformation::FindAllAsyncAqsFilterAndAdditionalProperties(
        &MidiInPort::GetDeviceSelector()?,
        &properties(),
    )?
    .when(move |found| {
        let listed = found.map(|all| {
            (&all)
                .into_iter()
                .filter_map(|info| facts_of(&info).ok())
                .collect::<Vec<_>>()
        });
        let _ = tx.send(listed);
    })?;
    match rx.recv_timeout(wait) {
        Ok(listed) => listed.map(Some),
        Err(_) => Ok(None),
    }
}

/// The device watcher with meloet's handlers on it. Dropping it takes them off and stops it.
pub(crate) struct Watcher {
    watcher: DeviceWatcher,
    added: Option<i64>,
    updated: Option<i64>,
    removed: Option<i64>,
    completed: Option<i64>,
    stopped: Option<i64>,
}

impl Watcher {
    fn new(watcher: DeviceWatcher) -> Watcher {
        Watcher {
            watcher,
            added: None,
            updated: None,
            removed: None,
            completed: None,
            stopped: None,
        }
    }

    /// Starts watching the MIDI input ports. Every port there now comes as [`Msg::Found`], then
    /// [`Msg::Counted`], then changes as they happen.
    pub(crate) fn start(inbox: &Arc<Inbox>) -> windows::core::Result<Watcher> {
        let watcher = DeviceInformation::CreateWatcherAqsFilterAndAdditionalProperties(
            &MidiInPort::GetDeviceSelector()?,
            &properties(),
        )?;
        let mut w = Watcher::new(watcher);
        let to = inbox.clone();
        w.added = Some(w.watcher.Added(
            &TypedEventHandler::<DeviceWatcher, DeviceInformation>::new(move |_, info| {
                guarded(|| {
                    to.send(Msg::Found(facts_of(info.ok()?)?));
                    Ok(())
                });
                Ok(())
            }),
        )?);
        let to = inbox.clone();
        w.updated = Some(w.watcher.Updated(&TypedEventHandler::<
            DeviceWatcher,
            DeviceInformationUpdate,
        >::new(move |_, update| {
            guarded(|| {
                to.send(Msg::Updated(update.ok()?.Id()?.to_string_lossy()));
                Ok(())
            });
            Ok(())
        }))?);
        let to = inbox.clone();
        w.removed = Some(w.watcher.Removed(&TypedEventHandler::<
            DeviceWatcher,
            DeviceInformationUpdate,
        >::new(move |_, update| {
            guarded(|| {
                to.send(Msg::Gone(update.ok()?.Id()?.to_string_lossy()));
                Ok(())
            });
            Ok(())
        }))?);
        let to = inbox.clone();
        w.completed = Some(w.watcher.EnumerationCompleted(&TypedEventHandler::<
            DeviceWatcher,
            IInspectable,
        >::new(move |_, _| {
            to.send(Msg::Counted);
            Ok(())
        }))?);
        w.stopped = Some(w.watcher.Stopped(&on_stopped(inbox, "the MIDI ports"))?);
        w.watcher.Start()?;
        Ok(w)
    }

    /// Starts watching the devices of the sound and MIDI kind that are plugged in: those there
    /// now, one that comes or goes, and a change of its problem code or driver each send
    /// [`Msg::DevicesChanged`].
    pub(crate) fn start_devices(inbox: &Arc<Inbox>) -> windows::core::Result<Watcher> {
        let watcher = DeviceInformation::CreateWatcherWithKindAqsFilterAndAdditionalProperties(
            &HSTRING::from(MEDIA_DEVICES),
            &media_properties(),
            DeviceInformationKind::Device,
        )?;
        let mut w = Watcher::new(watcher);
        let to = inbox.clone();
        w.added = Some(w.watcher.Added(
            &TypedEventHandler::<DeviceWatcher, DeviceInformation>::new(move |_, _| {
                to.send(Msg::DevicesChanged);
                Ok(())
            }),
        )?);
        let changed = || {
            let to = inbox.clone();
            TypedEventHandler::<DeviceWatcher, DeviceInformationUpdate>::new(move |_, _| {
                to.send(Msg::DevicesChanged);
                Ok(())
            })
        };
        w.updated = Some(w.watcher.Updated(&changed())?);
        w.removed = Some(w.watcher.Removed(&changed())?);
        let to = inbox.clone();
        w.completed = Some(w.watcher.EnumerationCompleted(&TypedEventHandler::<
            DeviceWatcher,
            IInspectable,
        >::new(move |_, _| {
            to.send(Msg::DevicesChanged);
            Ok(())
        }))?);
        w.stopped = Some(
            w.watcher
                .Stopped(&on_stopped(inbox, "the sound and MIDI devices"))?,
        );
        w.watcher.Start()?;
        Ok(w)
    }
}

/// Sends [`Msg::WatcherStopped`] when the watcher of `watched` stops by itself.
fn on_stopped(
    inbox: &Arc<Inbox>,
    watched: &'static str,
) -> TypedEventHandler<DeviceWatcher, IInspectable> {
    let to = inbox.clone();
    TypedEventHandler::new(move |watcher: Ref<DeviceWatcher>, _| {
        let status = watcher.as_ref().and_then(|w| w.Status().ok());
        to.send(Msg::WatcherStopped(match status {
            Some(DeviceWatcherStatus::Aborted) => format!("Windows stopped watching {watched}"),
            other => format!("the watcher of {watched} stopped ({other:?})"),
        }));
        Ok(())
    })
}

impl Drop for Watcher {
    fn drop(&mut self) {
        // Taking a handler off does not wait for a call of it that is running. The calls own
        // what they use, and what they send then goes nowhere.
        let w = &self.watcher;
        if let Some(token) = self.added.take() {
            let _ = w.RemoveAdded(token);
        }
        if let Some(token) = self.updated.take() {
            let _ = w.RemoveUpdated(token);
        }
        if let Some(token) = self.removed.take() {
            let _ = w.RemoveRemoved(token);
        }
        if let Some(token) = self.completed.take() {
            let _ = w.RemoveEnumerationCompleted(token);
        }
        if let Some(token) = self.stopped.take() {
            let _ = w.RemoveStopped(token);
        }
        if matches!(
            w.Status(),
            Ok(DeviceWatcherStatus::Started | DeviceWatcherStatus::EnumerationCompleted)
        ) {
            let _ = w.Stop();
        }
    }
}

/// Asks Windows to open the port of `id`. How it went comes as [`Msg::Opened`] with `serial`.
pub(crate) fn open(
    id: &str,
    serial: u32,
    inbox: &Arc<Inbox>,
) -> windows::core::Result<IAsyncOperation<MidiInPort>> {
    let to = inbox.clone();
    let operation = MidiInPort::FromIdAsync(&HSTRING::from(id))?;
    operation.when(move |port| {
        let _ = catch_unwind(AssertUnwindSafe(|| {
            to.send(Msg::Opened {
                serial,
                port: port.ok().map(|port| OpenPort(Some(port))),
            });
        }));
    })?;
    Ok(operation)
}

/// A port that opened. Let go of, wherever that is (also in the channel, or here when the MIDI
/// thread is gone), it is closed aside.
pub(crate) struct OpenPort(Option<MidiInPort>);

impl OpenPort {
    /// The port, which is no longer closed when this is let go of.
    pub(crate) fn into_port(mut self) -> Option<MidiInPort> {
        self.0.take()
    }
}

impl Drop for OpenPort {
    fn drop(&mut self) {
        close_ports_aside(self.0.take().into_iter().collect());
    }
}

#[cfg(test)]
pub(crate) mod live {
    use std::sync::atomic::{AtomicIsize, Ordering};

    /// Message handlers of ports not yet let go by Windows.
    pub(crate) static HANDLERS: AtomicIsize = AtomicIsize::new(0);

    pub(crate) struct Counted;

    impl Counted {
        pub(crate) fn new() -> Counted {
            HANDLERS.fetch_add(1, Ordering::SeqCst);
            Counted
        }
    }

    impl Drop for Counted {
        fn drop(&mut self) {
            HANDLERS.fetch_sub(1, Ordering::SeqCst);
        }
    }
}

/// Stops listening to `ports` and closes them on a thread of their own, which nobody waits
/// for: Windows does not say that closing a port whose device was pulled out returns soon, and
/// the MIDI thread must go on meanwhile.
pub(crate) fn close_aside(ports: Vec<Listened>) {
    if !ports.is_empty() {
        aside(move || drop(ports));
    }
}

/// [`close_aside`] for ports that are open but not listened to.
fn close_ports_aside(ports: Vec<MidiInPort>) {
    if !ports.is_empty() {
        aside(move || {
            for port in ports {
                let _ = port.Close();
            }
        });
    }
}

/// Runs `close` on a thread of its own. When no thread can be had, `close` is dropped here,
/// which lets go of the ports all the same.
fn aside(close: impl FnOnce() + Send + 'static) {
    let _ = (std::thread::Builder::new())
        .name("meloet-midi-close".into())
        .spawn(close);
}

/// A port listened to. Dropping it takes the handler off and closes the port.
pub(crate) struct Listened {
    port: MidiInPort,
    token: i64,
}

impl Listened {
    /// Listens to `port`; when that cannot be done, the port is closed aside.
    pub(crate) fn new(
        port: MidiInPort,
        serial: u32,
        inbox: &Arc<Inbox>,
    ) -> windows::core::Result<Listened> {
        let to = inbox.clone();
        #[cfg(test)]
        let counted = live::Counted::new();
        let handler =
            TypedEventHandler::<MidiInPort, MidiMessageReceivedEventArgs>::new(move |_, args| {
                // First, so that the time is when the message reached meloet.
                let t_us = monotonic_us();
                #[cfg(test)]
                let _ = &counted;
                let read = guarded(|| received(&to, serial, t_us, args.ok()?));
                if !read && to.gate.lost() {
                    to.send(Msg::Mark);
                }
                Ok(())
            });
        match port.MessageReceived(&handler) {
            Ok(token) => Ok(Listened { port, token }),
            Err(e) => {
                close_ports_aside(vec![port]);
                Err(e)
            }
        }
    }
}

impl Drop for Listened {
    fn drop(&mut self) {
        // Both fail when the device is gone, which is the usual case.
        let _ = self.port.RemoveMessageReceived(self.token);
        let _ = self.port.Close();
    }
}

fn received(
    inbox: &Inbox,
    serial: u32,
    t_us: u64,
    args: &MidiMessageReceivedEventArgs,
) -> windows::core::Result<()> {
    read(inbox, serial, t_us, &args.Message()?)
}

/// Reads one message; a key goes to the MIDI thread, everything else is passed by.
fn read(
    inbox: &Inbox,
    serial: u32,
    t_us: u64,
    message: &IMidiMessage,
) -> windows::core::Result<()> {
    if !raw::carries(message.Type()?.0 as u8) {
        return Ok(());
    }
    let data = message.RawData()?;
    let mut bytes = [0u8; 3];
    let n = (data.Length()? as usize).min(bytes.len());
    if n > 0 {
        let access: IBufferByteAccess = data.cast()?;
        // SAFETY: the buffer is `data`'s, alive for this call, and holds `Length()` bytes; only
        // the first `n` of them are copied.
        unsafe {
            let p = access.Buffer()?;
            if p.is_null() {
                return Err(E_POINTER.into());
            }
            std::ptr::copy_nonoverlapping(p, bytes.as_mut_ptr(), n);
        }
    }
    let Some((channel, event)) = raw::channel_message(&bytes[..n]) else {
        return Ok(());
    };
    match inbox.gate.admit() {
        Admit::Send(generation) => inbox.send(Msg::Key(Key {
            serial,
            generation,
            channel,
            event,
            t_us,
            port_time: message.Timestamp().map_or(0, |t| t.Duration),
        })),
        Admit::Drop => {}
        Admit::DropAndMark => inbox.send(Msg::Mark),
    }
    Ok(())
}

#[cfg(test)]
mod tests;
