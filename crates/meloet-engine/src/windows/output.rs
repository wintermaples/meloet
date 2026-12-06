//! The output on Windows: a WASAPI shared stream of meloet's own on one endpoint, driven by the
//! audio engine's event, on a thread of its own that is the audio thread (no memory taken, no
//! lock waited for, between its waits for the event).
//!
//! With IAudioClient3 the stream's period is one the audio engine offers for the endpoint's mix
//! format ([`wasapi::choose_period`]); when another stream holds the engine at its period, that
//! one; without IAudioClient3, or when it refuses, an ordinary shared stream at the engine's
//! default period. The stream always takes the mix format: nothing is converted, and the rate
//! that runs is the mix format's. Exclusive mode is never asked for, and the PC's settings are
//! only read. The rules that need no Windows are in [`crate::wasapi`].
//!
//! The thread is started by [`find`], which opens the endpoint there (COM's multithreaded
//! apartment), and starts the stream when [`Device::start`] hands it the callback. It ends when
//! the [`Stream`] is dropped, or by itself when the endpoint or the audio service goes away, or
//! when the engine sets no event for [`SILENT_US`]: those count as the stream lost.

use std::ptr;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender};
use std::thread::JoinHandle;
use std::time::Duration;

use windows::Win32::Foundation::{
    CloseHandle, HANDLE, RPC_E_CHANGED_MODE, WAIT_EVENT, WAIT_OBJECT_0, WAIT_TIMEOUT,
};
use windows::Win32::Media::Audio::{
    AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_E_DEVICE_INVALIDATED, AUDCLNT_E_ENGINE_PERIODICITY_LOCKED,
    AUDCLNT_E_RESOURCES_INVALIDATED, AUDCLNT_E_SERVICE_NOT_RUNNING, AUDCLNT_SHAREMODE_SHARED,
    AUDCLNT_STREAMFLAGS_EVENTCALLBACK, DEVICE_STATE_ACTIVE, IAudioClient, IAudioClient3,
    IAudioClock, IAudioRenderClient, IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator,
    WAVEFORMATEX, WAVEFORMATEXTENSIBLE,
};
use windows::Win32::Media::KernelStreaming::{KSDATAFORMAT_SUBTYPE_PCM, WAVE_FORMAT_EXTENSIBLE};
use windows::Win32::Media::Multimedia::KSDATAFORMAT_SUBTYPE_IEEE_FLOAT;
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
    CoUninitialize,
};
use windows::Win32::System::Threading::{CreateEventW, SetEvent, WaitForMultipleObjects};
use windows::core::{HRESULT, Interface, PCWSTR};

use crate::engine::BlockTiming;
use crate::output::Faults;
use crate::wasapi::{self, Kind, MixFormat, OutClock, Periods, Position, RawFormat};

type Render = Box<dyn FnMut(&mut [f32], BlockTiming) + Send>;

/// How long the thread waits for the engine's event before it looks whether the stream is
/// still there.
const WAIT_MS: u32 = 200;
/// A stream whose engine sets no event, or whose every wake fails, for this long is lost.
const SILENT_US: u64 = 1_000_000;
/// How long opening and starting may take before the caller gives up on the thread.
const ANSWER: Duration = Duration::from_secs(5);

/// An endpoint opened on the output's thread, waiting for [`Device::start`].
pub(crate) struct Device {
    rate: u32,
    link: Option<Link>,
}

struct Link {
    orders: mpsc::Sender<Start>,
    answers: Receiver<Result<Started, String>>,
    stop: Arc<Event>,
    thread: JoinHandle<()>,
}

/// What the thread needs to start the stream.
struct Start {
    render: Render,
    faults: Faults,
    request_frames: u32,
}

/// What runs, as the thread tells it.
struct Started {
    way: &'static str,
    period: u32,
    buffer: u32,
    /// `IAudioClient::GetStreamLatency`, in microseconds.
    latency_us: Option<u64>,
}

/// The running stream; dropping it stops the sound, ends the thread, and drops the callback
/// there.
pub(crate) struct Stream {
    stop: Arc<Event>,
    thread: Option<JoinHandle<()>>,
}

/// The endpoint `node_name` (an `IMMDevice::GetId`) opened on a new output thread.
pub(crate) fn find(node_name: &str) -> Result<Device, String> {
    let endpoint: Vec<u16> = node_name.encode_utf16().chain([0]).collect();
    let stop = Arc::new(Event::new()?);
    let (told_tx, told) = mpsc::sync_channel(1);
    let (orders, orders_rx) = mpsc::channel();
    let (answer_tx, answers) = mpsc::sync_channel(1);
    let thread_stop = stop.clone();
    let thread = std::thread::Builder::new()
        .name("meloet-out".into())
        .spawn(move || run(&endpoint, &thread_stop, told_tx, orders_rx, answer_tx))
        .map_err(|e| format!("no thread for the output: {e}"))?;
    match told.recv_timeout(ANSWER) {
        Ok(Ok(rate)) => Ok(Device {
            rate,
            link: Some(Link {
                orders,
                answers,
                stop,
                thread,
            }),
        }),
        Ok(Err(e)) => {
            let _ = thread.join();
            Err(e)
        }
        Err(RecvTimeoutError::Timeout) => Err(format!("the output {node_name} did not answer")),
        Err(RecvTimeoutError::Disconnected) => {
            let _ = thread.join();
            Err("the output's thread ended".into())
        }
    }
}

impl Device {
    /// The rate of the endpoint's mix format, whatever was asked for: a shared stream with
    /// IAudioClient3's periods takes no other.
    pub(crate) fn sample_rate(&self, _request_rate: Option<u32>) -> Result<u32, String> {
        Ok(self.rate)
    }

    /// Starts the stream at `request_frames` (a wish: the period is one the engine offers) with
    /// `render` called for every period, on the output's thread. `sample_rate` is
    /// [`Device::sample_rate`]'s.
    pub(crate) fn start(
        mut self,
        sample_rate: u32,
        request_frames: u32,
        render: impl FnMut(&mut [f32], BlockTiming) + Send + 'static,
        faults: Faults,
    ) -> Result<Stream, String> {
        debug_assert_eq!(sample_rate, self.rate);
        let Some(link) = self.link.take() else {
            return Err("the output was started already".into());
        };
        let order = Start {
            render: Box::new(render),
            faults,
            request_frames,
        };
        if link.orders.send(order).is_err() {
            let _ = link.thread.join();
            return Err("the output's thread ended".into());
        }
        match link.answers.recv_timeout(ANSWER) {
            Ok(Ok(started)) => {
                let latency = match started.latency_us {
                    Some(us) => format!("{us} us"),
                    None => "not said".into(),
                };
                eprintln!(
                    "meloet: the output runs ({}): periods of {} frames at {} Hz, a buffer of {} \
                     frames, the stream's latency as Windows says it {latency}",
                    started.way, started.period, self.rate, started.buffer
                );
                Ok(Stream {
                    stop: link.stop,
                    thread: Some(link.thread),
                })
            }
            Ok(Err(e)) => {
                let _ = link.thread.join();
                Err(e)
            }
            Err(RecvTimeoutError::Timeout) => {
                // The thread ends by itself once it gets this far.
                link.stop.set();
                Err("the output did not start".into())
            }
            Err(RecvTimeoutError::Disconnected) => {
                let _ = link.thread.join();
                Err("the output's thread ended".into())
            }
        }
    }
}

impl Drop for Device {
    fn drop(&mut self) {
        if let Some(Link { orders, thread, .. }) = self.link.take() {
            // The thread sees the order channel close and ends.
            drop(orders);
            let _ = thread.join();
        }
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        self.stop.set();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// An auto-reset event of our own, closed at the drop.
pub(super) struct Event(pub(super) HANDLE);

// SAFETY: an event handle may be set, waited for and closed from any thread; it is closed once,
// at the drop, when no thread holds the event any more.
unsafe impl Send for Event {}
// SAFETY: as above.
unsafe impl Sync for Event {}

impl Event {
    pub(super) fn new() -> Result<Event, String> {
        // SAFETY: no attributes and no name; the handle is ours to close.
        unsafe { CreateEventW(None, false, false, None) }
            .map(Event)
            .map_err(|e| format!("CreateEventW: {e}"))
    }

    pub(super) fn set(&self) {
        // SAFETY: the handle is open while `self` lives.
        let _ = unsafe { SetEvent(self.0) };
    }
}

impl Drop for Event {
    fn drop(&mut self) {
        // SAFETY: the handle is ours and closed only here.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// COM on this thread, from [`Apartment::enter`] until the drop: declared before every COM
/// object of the thread, so that it is dropped after them.
pub(super) struct Apartment {
    uninitialize: bool,
}

impl Apartment {
    pub(super) fn enter() -> Result<Apartment, String> {
        // SAFETY: no reserved pointer; the drop balances a call that succeeded, on this thread
        // (the output's or the input's own, which nothing else uses).
        let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        if hr == RPC_E_CHANGED_MODE {
            return Ok(Apartment {
                uninitialize: false,
            });
        }
        hr.ok().map_err(|e| format!("CoInitializeEx: {e}"))?;
        Ok(Apartment { uninitialize: true })
    }
}

impl Drop for Apartment {
    fn drop(&mut self) {
        if self.uninitialize {
            // SAFETY: balances the CoInitializeEx of `enter`, on the same thread.
            unsafe { CoUninitialize() };
        }
    }
}

/// A format COM allocated for us, freed at the drop.
pub(super) struct Format(pub(super) *mut WAVEFORMATEX);

impl Format {
    pub(super) fn take(format: *mut WAVEFORMATEX) -> Result<Format, String> {
        if format.is_null() {
            return Err("the output has no mix format".into());
        }
        Ok(Format(format))
    }

    pub(super) fn raw(&self) -> RawFormat {
        // SAFETY: the pointer is not null and points at a WAVEFORMATEX (or its extensible form
        // when its tag and size say so) that COM allocated and we own until the drop; both are
        // read unaligned, by value.
        unsafe {
            let head = ptr::read_unaligned(self.0);
            let extensible = u32::from(head.wFormatTag) == WAVE_FORMAT_EXTENSIBLE
                && usize::from(head.cbSize) + size_of::<WAVEFORMATEX>()
                    >= size_of::<WAVEFORMATEXTENSIBLE>();
            let kind = if extensible {
                let whole = ptr::read_unaligned(self.0 as *const WAVEFORMATEXTENSIBLE);
                let sub = whole.SubFormat;
                if sub == KSDATAFORMAT_SUBTYPE_IEEE_FLOAT {
                    Kind::Float
                } else if sub == KSDATAFORMAT_SUBTYPE_PCM {
                    Kind::Pcm
                } else {
                    Kind::Other
                }
            } else {
                Kind::Other
            };
            RawFormat {
                tag: head.wFormatTag,
                channels: head.nChannels,
                rate: head.nSamplesPerSec,
                bits: head.wBitsPerSample,
                block_align: head.nBlockAlign,
                kind,
            }
        }
    }
}

impl Drop for Format {
    fn drop(&mut self) {
        // SAFETY: allocated by COM for us and freed exactly once, here.
        unsafe { CoTaskMemFree(Some(self.0 as *const _)) };
    }
}

/// The endpoint or the audio service went away.
pub(super) fn is_lost(code: HRESULT) -> bool {
    code == AUDCLNT_E_DEVICE_INVALIDATED
        || code == AUDCLNT_E_SERVICE_NOT_RUNNING
        || code == AUDCLNT_E_RESOURCES_INVALIDATED
}

/// The output's thread: everything COM is made, used and released here.
fn run(
    endpoint: &[u16],
    stop: &Event,
    told: SyncSender<Result<u32, String>>,
    orders: Receiver<Start>,
    answer: SyncSender<Result<Started, String>>,
) {
    let apartment = match Apartment::enter() {
        Ok(apartment) => apartment,
        Err(e) => {
            let _ = told.send(Err(e));
            return;
        }
    };
    serve(endpoint, stop, told, orders, answer);
    drop(apartment);
}

fn serve(
    endpoint: &[u16],
    stop: &Event,
    told: SyncSender<Result<u32, String>>,
    orders: Receiver<Start>,
    answer: SyncSender<Result<Started, String>>,
) {
    let opened = match open(endpoint) {
        Ok(opened) => opened,
        Err(e) => {
            let _ = told.send(Err(e));
            return;
        }
    };
    if told.send(Ok(opened.mix.rate)).is_err() {
        return;
    }
    let Ok(Start {
        mut render,
        mut faults,
        request_frames,
    }) = orders.recv()
    else {
        return;
    };
    let mut stream = match Running::prepare(&opened, request_frames) {
        Ok(stream) => stream,
        Err(e) => {
            // The engine goes back before the caller looks for it.
            drop(render);
            let _ = answer.send(Err(e));
            return;
        }
    };
    let raised = crate::priority::raise_this("audio output");
    // SAFETY: a plain COM call on an initialized client.
    if let Err(e) = unsafe { stream.client.Start() } {
        if raised {
            meloet_os::rt::leave();
        }
        drop(render);
        let _ = answer.send(Err(format!("IAudioClient::Start: {e}")));
        return;
    }
    if let Some(us) = stream.latency_us {
        faults.stream_latency(us);
    }
    let started = Started {
        way: stream.way,
        period: stream.period,
        buffer: stream.buffer,
        latency_us: stream.latency_us,
    };
    if answer.send(Ok(started)).is_ok() {
        stream.pump(&mut *render, &mut faults, stop);
    }
    // SAFETY: as above.
    let _ = unsafe { stream.client.Stop() };
    if raised {
        meloet_os::rt::leave();
    }
    drop(render);
}

/// An endpoint and what it offers, before a stream is made.
struct Opened {
    device: IMMDevice,
    client: IAudioClient,
    format: Format,
    mix: MixFormat,
    periods: Option<Periods>,
}

fn open(endpoint: &[u16]) -> Result<Opened, String> {
    let name = String::from_utf16_lossy(&endpoint[..endpoint.len().saturating_sub(1)]);
    // SAFETY: plain COM calls on this thread's apartment; `endpoint` is NUL-terminated and
    // lives across the call; what they return is released at its drop.
    unsafe {
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
                .map_err(|e| format!("no audio endpoints: {e}"))?;
        let device = enumerator
            .GetDevice(PCWSTR(endpoint.as_ptr()))
            .map_err(|e| format!("no output endpoint {name}: {e}"))?;
        let state = device.GetState().map_err(|e| format!("{name}: {e}"))?;
        if state != DEVICE_STATE_ACTIVE {
            return Err(format!(
                "the output endpoint {name} is not there ({})",
                state.0
            ));
        }
        let client = activate(&device)?;
        let format = Format::take(client.GetMixFormat().map_err(|e| format!("{name}: {e}"))?)?;
        let mix = MixFormat::read(format.raw())?;
        let periods = client.cast::<IAudioClient3>().ok().and_then(|client| {
            let (mut default, mut fundamental, mut min, mut max) = (0, 0, 0, 0);
            client
                .GetSharedModeEnginePeriod(
                    format.0,
                    &mut default,
                    &mut fundamental,
                    &mut min,
                    &mut max,
                )
                .ok()
                .map(|()| Periods {
                    default,
                    fundamental,
                    min,
                    max,
                })
        });
        Ok(Opened {
            device,
            client,
            format,
            mix,
            periods,
        })
    }
}

pub(super) fn activate(device: &IMMDevice) -> Result<IAudioClient, String> {
    // SAFETY: activating an audio client opens no stream; it is released at its drop.
    unsafe { device.Activate::<IAudioClient>(CLSCTX_ALL, None) }
        .map_err(|e| format!("IMMDevice::Activate: {e}"))
}

/// A stream made and filled with its first period of silence, not started yet. Its fields drop
/// in this order: the event is closed after the client's last release.
struct Running {
    client: IAudioClient,
    render_client: IAudioRenderClient,
    clock: IAudioClock,
    event: Event,
    way: &'static str,
    /// The clock's ticks a second.
    frequency: f64,
    rate: f64,
    period: u32,
    buffer: u32,
    /// The frames of silence given before the start.
    silence: u32,
    /// What `IAudioClient::GetStreamLatency` says, in microseconds. Told, never added: the
    /// position of the clock already stands at the speakers ([`OutClock`]).
    latency_us: Option<u64>,
    mix: MixFormat,
    out: OutClock,
    /// The engine's stereo for an endpoint that takes something else; as long as the buffer.
    scratch: Vec<f32>,
}

impl Running {
    fn prepare(opened: &Opened, request_frames: u32) -> Result<Running, String> {
        let (client, period, way) = initialize(opened, request_frames)?;
        // SAFETY: plain COM calls on an initialized client; the event lives in the stream,
        // after the client; the buffer GetBuffer gives is released at once, as silence.
        unsafe {
            let buffer = client
                .GetBufferSize()
                .map_err(|e| format!("IAudioClient::GetBufferSize: {e}"))?;
            let event = Event::new()?;
            client
                .SetEventHandle(event.0)
                .map_err(|e| format!("IAudioClient::SetEventHandle: {e}"))?;
            let render_client: IAudioRenderClient = client
                .GetService()
                .map_err(|e| format!("IAudioRenderClient: {e}"))?;
            let clock: IAudioClock = client
                .GetService()
                .map_err(|e| format!("IAudioClock: {e}"))?;
            let frequency = clock
                .GetFrequency()
                .map_err(|e| format!("IAudioClock::GetFrequency: {e}"))?;
            if frequency == 0 {
                return Err("the output's clock has no frequency".into());
            }
            let mut out = OutClock::new(opened.mix.rate, period);
            // One period of silence, so the engine's first pass finds something.
            let first = period.min(buffer);
            render_client
                .GetBuffer(first)
                .map_err(|e| format!("IAudioRenderClient::GetBuffer: {e}"))?;
            render_client
                .ReleaseBuffer(first, AUDCLNT_BUFFERFLAGS_SILENT.0 as u32)
                .map_err(|e| format!("IAudioRenderClient::ReleaseBuffer: {e}"))?;
            out.silence(first);
            let latency_us = client
                .GetStreamLatency()
                .ok()
                .map(|hns| (hns.max(0) as u64) / 10);
            Ok(Running {
                client,
                render_client,
                clock,
                event,
                way,
                frequency: frequency as f64,
                rate: f64::from(opened.mix.rate),
                period,
                buffer,
                silence: first,
                latency_us,
                mix: opened.mix,
                out,
                scratch: vec![0.0; buffer as usize * 2],
            })
        }
    }

    /// Writes a period at every wake of the engine until `stop` is set or the stream is lost.
    fn pump(
        &mut self,
        render: &mut dyn FnMut(&mut [f32], BlockTiming),
        faults: &mut Faults,
        stop: &Event,
    ) {
        let handles = [stop.0, self.event.0];
        let woken = WAIT_EVENT(WAIT_OBJECT_0.0 + 1);
        let mut good_us = meloet_os::clock::monotonic_us();
        loop {
            // SAFETY: both handles are open while this runs.
            let waited = unsafe { WaitForMultipleObjects(&handles, false, WAIT_MS) };
            if waited == WAIT_OBJECT_0 {
                return;
            }
            let _block = crate::rt::enter();
            let looked = if waited == woken {
                self.wake(render, faults)
            } else if waited == WAIT_TIMEOUT {
                // SAFETY: a plain COM call; it says whether the stream is still there.
                unsafe { self.client.GetCurrentPadding() }.map(|_| false)
            } else {
                faults.lost();
                return;
            };
            let now = meloet_os::clock::monotonic_us();
            match looked {
                Ok(true) => good_us = now,
                Ok(false) => {}
                Err(e) if is_lost(e.code()) => {
                    faults.lost();
                    return;
                }
                Err(_) => faults.other(),
            }
            if now.saturating_sub(good_us) > SILENT_US {
                faults.lost();
                return;
            }
        }
    }

    /// One wake: a period written, or none when a period still waits. True when the stream
    /// answered as it should.
    fn wake(
        &mut self,
        render: &mut dyn FnMut(&mut [f32], BlockTiming),
        faults: &mut Faults,
    ) -> windows::core::Result<bool> {
        // SAFETY: plain COM calls on a started stream. GetBuffer gives `frames` frames of the
        // mix format at `data`, ours until ReleaseBuffer, which follows whatever the callback
        // does; the f32 view is made only when the frames are stereo f32 and aligned for it.
        unsafe {
            let padding = self.client.GetCurrentPadding()?;
            let frames = wasapi::frames_to_write(padding, self.period, self.buffer);
            if frames == 0 {
                return Ok(true);
            }
            let at = self.position()?;
            if let Some(p) = at {
                faults.device_said(p.frames - f64::from(self.silence), p.at_us);
            }
            let block = self.out.block(meloet_os::clock::monotonic_us(), at);
            if block.xrun {
                faults.xrun();
            }
            let data = self.render_client.GetBuffer(frames)?;
            let samples = frames as usize * 2;
            if self.mix.is_stereo_f32() && data.align_offset(align_of::<f32>()) == 0 {
                let out = std::slice::from_raw_parts_mut(data.cast::<f32>(), samples);
                render(out, block.timing);
            } else {
                let stereo = &mut self.scratch[..samples];
                render(stereo, block.timing);
                let bytes = frames as usize * usize::from(self.mix.block_align);
                self.mix
                    .spread(stereo, std::slice::from_raw_parts_mut(data, bytes));
            }
            self.render_client.ReleaseBuffer(frames, 0)?;
            self.out.wrote(frames);
            Ok(true)
        }
    }

    /// The position the clock says, or `None` when it says nothing; only a lost stream is an
    /// error.
    fn position(&self) -> windows::core::Result<Option<Position>> {
        let (mut position, mut qpc) = (0u64, 0u64);
        // SAFETY: both point at live u64s that the call writes.
        match unsafe { self.clock.GetPosition(&mut position, Some(&mut qpc)) } {
            Ok(()) => Ok(Some(Position {
                frames: position as f64 / self.frequency * self.rate,
                // In 100 ns of the performance counter, as meloet's clock.
                at_us: qpc as f64 / 10.0,
            })),
            Err(e) if is_lost(e.code()) => Err(e),
            Err(_) => Ok(None),
        }
    }
}

/// Initializes a client for the mix format: IAudioClient3's period where it is offered (the one
/// the engine runs at when another stream holds it), else an ordinary shared stream. A client
/// whose initialization failed is not used again.
fn initialize(
    opened: &Opened,
    request_frames: u32,
) -> Result<(IAudioClient, u32, &'static str), String> {
    let flags = AUDCLNT_STREAMFLAGS_EVENTCALLBACK;
    let mut first = Some(opened.client.clone());
    if let Some(periods) = opened.periods {
        let period = wasapi::choose_period(request_frames, periods);
        first = None;
        let short = |client: &IAudioClient, period: u32| -> windows::core::Result<()> {
            let client: IAudioClient3 = client.cast()?;
            // SAFETY: the format lives in `opened` across the call.
            unsafe { client.InitializeSharedAudioStream(flags, period, opened.format.0, None) }
        };
        match short(&opened.client, period) {
            Ok(()) => return Ok((opened.client.clone(), period, "IAudioClient3")),
            Err(e) if is_lost(e.code()) => return Err(format!("{e}")),
            Err(e) if e.code() == AUDCLNT_E_ENGINE_PERIODICITY_LOCKED => {
                if let Some(held) = held_period(&opened.client, &opened.mix) {
                    let fresh = activate(&opened.device)?;
                    if short(&fresh, held).is_ok() {
                        return Ok((
                            fresh,
                            held,
                            "IAudioClient3, the period another stream holds",
                        ));
                    }
                }
            }
            Err(_) => {}
        }
    }
    let client = match first {
        Some(client) => client,
        None => activate(&opened.device)?,
    };
    let mut default_hns = 0i64;
    // SAFETY: plain COM calls; the format lives in `opened` across them.
    unsafe {
        client
            .Initialize(AUDCLNT_SHAREMODE_SHARED, flags, 0, 0, opened.format.0, None)
            .map_err(|e| format!("IAudioClient::Initialize: {e}"))?;
        client
            .GetDevicePeriod(Some(&mut default_hns), None)
            .map_err(|e| format!("IAudioClient::GetDevicePeriod: {e}"))?;
    }
    let period = (default_hns as f64 * f64::from(opened.mix.rate) / 1e7).round() as u32;
    Ok((client, period.max(1), "IAudioClient"))
}

/// The period the engine runs at now, when it runs the mix format.
fn held_period(client: &IAudioClient, mix: &MixFormat) -> Option<u32> {
    let client: IAudioClient3 = client.cast().ok()?;
    let mut format = ptr::null_mut();
    let mut period = 0;
    // SAFETY: both point at live values the call writes; the format is ours and freed by
    // `Format`.
    unsafe { client.GetCurrentSharedModeEnginePeriod(&mut format, &mut period) }.ok()?;
    let format = Format::take(format).ok()?;
    let same = MixFormat::read(format.raw()).is_ok_and(|now| now == *mix);
    (same && period > 0).then_some(period)
}
