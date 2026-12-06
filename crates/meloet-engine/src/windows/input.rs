//! The input on Windows: a WASAPI shared capture stream of meloet's own on one endpoint, driven
//! by the audio engine's event, on a thread of its own that is an audio thread (no memory taken,
//! no lock waited for, between its waits for the event).
//!
//! The stream runs at the output's rate, whatever rate the endpoint's mix format has: the audio
//! engine converts (`AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM`), as it does for any shared stream that
//! asks for it. The channels are the mix format's (the first [`MAX_INPUT_CHANNELS`] of them go to
//! the tap), the samples f32. The period is the engine's; exclusive mode is never asked for, and
//! the PC's settings are only read. The rules that need no Windows are in [`crate::wasapi`].
//!
//! [`open`] starts the thread, which opens the endpoint, starts the stream and hands back the
//! readers. It ends when the [`Stream`] is dropped, or by itself when the endpoint or the audio
//! service goes away, or when the engine sets no event for [`SILENT_US`]: those count as the
//! stream lost ([`InputMeters::count_stream_lost`]).

use std::ptr;
use std::sync::Arc;
use std::sync::mpsc::{self, RecvTimeoutError, SyncSender};
use std::thread::JoinHandle;
use std::time::Duration;

use windows::Win32::Foundation::{WAIT_EVENT, WAIT_OBJECT_0, WAIT_TIMEOUT};
use windows::Win32::Media::Audio::{
    AUDCLNT_BUFFERFLAGS_DATA_DISCONTINUITY, AUDCLNT_BUFFERFLAGS_SILENT,
    AUDCLNT_BUFFERFLAGS_TIMESTAMP_ERROR, AUDCLNT_SHAREMODE_SHARED,
    AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM, AUDCLNT_STREAMFLAGS_EVENTCALLBACK,
    AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, DEVICE_STATE_ACTIVE, IAudioCaptureClient,
    IAudioClient, IMMDeviceEnumerator, MMDeviceEnumerator, WAVEFORMATEX, WAVEFORMATEXTENSIBLE,
    WAVEFORMATEXTENSIBLE_0,
};
use windows::Win32::Media::KernelStreaming::{
    SPEAKER_FRONT_CENTER, SPEAKER_FRONT_LEFT, SPEAKER_FRONT_RIGHT, WAVE_FORMAT_EXTENSIBLE,
};
use windows::Win32::Media::Multimedia::KSDATAFORMAT_SUBTYPE_IEEE_FLOAT;
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};
use windows::Win32::System::Threading::WaitForMultipleObjects;
use windows::core::PCWSTR;

use super::output::{Apartment, Event, Format, activate, is_lost};
use crate::input::{
    InputEnds, InputError, InputMeters, InputRingReader, InputTap, MAX_INPUT_CHANNELS, input_ends,
};
use crate::wasapi::{self, InClock};

/// How long the thread waits for the engine's event before it looks whether the stream is
/// still there.
const WAIT_MS: u32 = 200;
/// A stream whose engine sets no event, or whose every wake fails, for this long is lost.
const SILENT_US: u64 = 1_000_000;
/// How long opening and starting may take before the caller gives up on the thread.
const ANSWER: Duration = Duration::from_secs(5);
/// The buffer asked for, in 100 ns: room for the packets of a wake that comes late. The
/// packets are the engine's period long whatever this is.
const BUFFER_HNS: i64 = 2_000_000;

/// The running capture; dropping it stops the stream, ends the thread, and drops the tap there.
pub(crate) struct Stream {
    stop: Arc<Event>,
    thread: Option<JoinHandle<()>>,
}

impl Drop for Stream {
    fn drop(&mut self) {
        self.stop.set();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// A capture that runs, and the ends of it that are not the thread's.
pub(crate) struct Opened {
    pub(crate) stream: Stream,
    pub(crate) channels: u16,
    pub(crate) meters: Arc<InputMeters>,
    pub(crate) monitor: InputRingReader,
    pub(crate) record: InputRingReader,
    pub(crate) tuner: Option<InputRingReader>,
}

/// What the thread hands back once the stream runs.
struct Ready {
    channels: u16,
    meters: Arc<InputMeters>,
    monitor: InputRingReader,
    record: InputRingReader,
    tuner: Option<InputRingReader>,
    /// What the log says of it.
    mix_rate: u32,
    all_channels: u16,
    buffer: u32,
}

/// Opens the capture endpoint `node_name` (an `IMMDevice::GetId`) at `sample_rate` and starts
/// it on a new input thread.
pub(crate) fn open(node_name: &str, sample_rate: u32) -> Result<Opened, InputError> {
    let endpoint: Vec<u16> = node_name.encode_utf16().chain([0]).collect();
    let stop = Arc::new(Event::new().map_err(InputError::Other)?);
    let (answer_tx, answer) = mpsc::sync_channel(1);
    let thread_stop = stop.clone();
    let thread = std::thread::Builder::new()
        .name("meloet-in".into())
        .spawn(move || run(&endpoint, sample_rate, &thread_stop, answer_tx))
        .map_err(|e| InputError::Other(format!("no thread for the input: {e}")))?;
    match answer.recv_timeout(ANSWER) {
        Ok(Ok(ready)) => {
            eprintln!(
                "meloet: the input {node_name} runs: {} of its {} channels at {sample_rate} Hz \
                 (its mix format {} Hz), a buffer of {} frames",
                ready.channels, ready.all_channels, ready.mix_rate, ready.buffer
            );
            Ok(Opened {
                stream: Stream {
                    stop,
                    thread: Some(thread),
                },
                channels: ready.channels,
                meters: ready.meters,
                monitor: ready.monitor,
                record: ready.record,
                tuner: ready.tuner,
            })
        }
        Ok(Err(e)) => {
            let _ = thread.join();
            Err(e)
        }
        Err(RecvTimeoutError::Timeout) => {
            // The thread ends by itself once it finds nobody to answer.
            stop.set();
            Err(InputError::Other(format!(
                "the input {node_name} did not answer"
            )))
        }
        Err(RecvTimeoutError::Disconnected) => {
            let _ = thread.join();
            Err(InputError::Other("the input's thread ended".into()))
        }
    }
}

/// The input's thread: everything COM is made, used and released here.
fn run(
    endpoint: &[u16],
    sample_rate: u32,
    stop: &Event,
    answer: SyncSender<Result<Ready, InputError>>,
) {
    let apartment = match Apartment::enter() {
        Ok(apartment) => apartment,
        Err(e) => {
            let _ = answer.send(Err(InputError::Other(e)));
            return;
        }
    };
    serve(endpoint, sample_rate, stop, answer);
    drop(apartment);
}

fn serve(
    endpoint: &[u16],
    sample_rate: u32,
    stop: &Event,
    answer: SyncSender<Result<Ready, InputError>>,
) {
    let mut capture = match Capture::prepare(endpoint, sample_rate) {
        Ok(capture) => capture,
        Err(e) => {
            let _ = answer.send(Err(e));
            return;
        }
    };
    let InputEnds {
        mut tap,
        monitor,
        record,
        meters,
    } = input_ends(capture.kept, sample_rate);
    let tuner = tap.take_tuner();
    let raised = crate::priority::raise_this("audio input");
    // SAFETY: a plain COM call on an initialized client.
    if let Err(e) = unsafe { capture.client.Start() } {
        if raised {
            meloet_os::rt::leave();
        }
        let _ = answer.send(Err(InputError::Other(format!("IAudioClient::Start: {e}"))));
        return;
    }
    let ready = Ready {
        channels: capture.kept,
        meters: meters.clone(),
        monitor,
        record,
        tuner,
        mix_rate: capture.mix_rate,
        all_channels: capture.all,
        buffer: capture.buffer,
    };
    if answer.send(Ok(ready)).is_ok() {
        capture.pump(&mut tap, &meters, stop);
    }
    // SAFETY: as above.
    let _ = unsafe { capture.client.Stop() };
    if raised {
        meloet_os::rt::leave();
    }
}

/// A capture stream made, not started yet. Its fields drop in this order: the event is closed
/// after the client's last release.
struct Capture {
    client: IAudioClient,
    capture_client: IAudioCaptureClient,
    event: Event,
    /// The channels of the stream (the mix format's) and the first ones the tap takes.
    all: u16,
    kept: u16,
    /// The stream's rate (the output's) and the mix format's.
    rate: u32,
    mix_rate: u32,
    buffer: u32,
    clock: InClock,
    /// A packet's frames when they cannot go to the tap as they are: silence, more channels
    /// than the tap takes, or samples not aligned for f32. As long as the buffer.
    scratch: Vec<f32>,
}

impl Capture {
    fn prepare(endpoint: &[u16], sample_rate: u32) -> Result<Capture, InputError> {
        let name = String::from_utf16_lossy(&endpoint[..endpoint.len().saturating_sub(1)]);
        let other = |e: String| InputError::Other(format!("{name}: {e}"));
        // SAFETY: plain COM calls on this thread's apartment; `endpoint` is NUL-terminated and
        // lives across the call; the format asked for lives across Initialize; what the calls
        // return is released at its drop.
        unsafe {
            let enumerator: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
                    .map_err(|e| InputError::Other(format!("no audio endpoints: {e}")))?;
            let Ok(device) = enumerator.GetDevice(PCWSTR(endpoint.as_ptr())) else {
                return Err(InputError::NoSuchInput(name));
            };
            let state = device.GetState().map_err(|e| other(e.to_string()))?;
            if state != DEVICE_STATE_ACTIVE {
                return Err(InputError::NoSuchInput(name));
            }
            let client = activate(&device).map_err(other)?;
            let mix = client.GetMixFormat().map_err(|e| other(e.to_string()))?;
            let mix = Format::take(mix).map_err(|_| other("no mix format".into()))?;
            let raw = mix.raw();
            if raw.channels == 0 {
                return Err(other("a mix format of no channels".into()));
            }
            let wanted = float_format(raw.channels, sample_rate, channel_mask(&mix));
            client
                .Initialize(
                    AUDCLNT_SHAREMODE_SHARED,
                    AUDCLNT_STREAMFLAGS_EVENTCALLBACK
                        | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM
                        | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
                    BUFFER_HNS,
                    0,
                    ptr::from_ref(&wanted).cast::<WAVEFORMATEX>(),
                    None,
                )
                .map_err(|e| {
                    other(format!(
                        "IAudioClient::Initialize at {sample_rate} Hz, {} channels: {e}",
                        raw.channels
                    ))
                })?;
            let buffer = client
                .GetBufferSize()
                .map_err(|e| other(format!("IAudioClient::GetBufferSize: {e}")))?;
            let event = Event::new().map_err(other)?;
            client
                .SetEventHandle(event.0)
                .map_err(|e| other(format!("IAudioClient::SetEventHandle: {e}")))?;
            let capture_client: IAudioCaptureClient = client
                .GetService()
                .map_err(|e| other(format!("IAudioCaptureClient: {e}")))?;
            let kept = raw.channels.min(MAX_INPUT_CHANNELS as u16);
            Ok(Capture {
                client,
                capture_client,
                event,
                all: raw.channels,
                kept,
                rate: sample_rate,
                mix_rate: raw.rate,
                buffer,
                clock: InClock::new(sample_rate),
                scratch: vec![0.0; buffer.max(1) as usize * usize::from(kept)],
            })
        }
    }

    /// Reads the packets at every wake of the engine until `stop` is set or the stream is lost.
    fn pump(&mut self, tap: &mut InputTap, meters: &InputMeters, stop: &Event) {
        let handles = [stop.0, self.event.0];
        let woken = WAIT_EVENT(WAIT_OBJECT_0.0 + 1);
        let mut good_us = meloet_os::clock::monotonic_us();
        let mut first = true;
        loop {
            // SAFETY: both handles are open while this runs.
            let waited = unsafe { WaitForMultipleObjects(&handles, false, WAIT_MS) };
            if waited == WAIT_OBJECT_0 {
                return;
            }
            let _block = crate::rt::enter();
            let looked = if waited == woken {
                self.drain(tap, meters, &mut first).map(|()| true)
            } else if waited == WAIT_TIMEOUT {
                // SAFETY: a plain COM call; it says whether the stream is still there.
                unsafe { self.capture_client.GetNextPacketSize() }.map(|_| false)
            } else {
                meters.count_stream_lost();
                return;
            };
            let now = meloet_os::clock::monotonic_us();
            match looked {
                Ok(true) => good_us = now,
                Ok(false) => {}
                Err(e) if is_lost(e.code()) => {
                    meters.count_stream_lost();
                    return;
                }
                Err(_) => {}
            }
            if now.saturating_sub(good_us) > SILENT_US {
                meters.count_stream_lost();
                return;
            }
        }
    }

    /// Every packet that waits, to the tap.
    fn drain(
        &mut self,
        tap: &mut InputTap,
        meters: &InputMeters,
        first: &mut bool,
    ) -> windows::core::Result<()> {
        let all = usize::from(self.all);
        let kept = usize::from(self.kept);
        loop {
            // SAFETY: plain COM calls on a started stream. GetBuffer gives `frames` frames of the
            // stream's format (f32, `all` channels) at `data`, ours until ReleaseBuffer, which
            // follows whatever the tap does; the f32 view is made only when every channel goes
            // to the tap and the samples are aligned for it.
            unsafe {
                if self.capture_client.GetNextPacketSize()? == 0 {
                    return Ok(());
                }
                let (mut data, mut frames, mut flags) = (ptr::null_mut::<u8>(), 0u32, 0u32);
                let mut qpc = 0u64;
                self.capture_client.GetBuffer(
                    &mut data,
                    &mut frames,
                    &mut flags,
                    None,
                    Some(&mut qpc),
                )?;
                if frames == 0 || data.is_null() {
                    let _ = self.capture_client.ReleaseBuffer(0);
                    return Ok(());
                }
                let now = meloet_os::clock::monotonic_us();
                let wrong = flags & AUDCLNT_BUFFERFLAGS_TIMESTAMP_ERROR.0 as u32 != 0;
                let capture_us = self.clock.packet(qpc, wrong, frames, now);
                // Undefined on the first packet after the start.
                if !*first && flags & AUDCLNT_BUFFERFLAGS_DATA_DISCONTINUITY.0 as u32 != 0 {
                    meters.count_xrun();
                }
                *first = false;
                let silent = flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0;
                let n = frames as usize;
                if !silent && all == kept && data.align_offset(align_of::<f32>()) == 0 {
                    let samples = std::slice::from_raw_parts(data.cast::<f32>(), n * all);
                    tap.block(samples, capture_us, now);
                } else {
                    let bytes = std::slice::from_raw_parts(data, n * all * size_of::<f32>());
                    self.through_scratch(tap, bytes, silent, capture_us, now);
                }
                self.capture_client.ReleaseBuffer(frames)?;
            }
        }
    }

    /// A packet to the tap through the scratch, a scratch's worth of frames at a time.
    fn through_scratch(
        &mut self,
        tap: &mut InputTap,
        bytes: &[u8],
        silent: bool,
        capture_us: u64,
        now: u64,
    ) {
        let all = usize::from(self.all);
        let kept = usize::from(self.kept);
        let room = self.scratch.len() / kept;
        let rate = f64::from(self.rate);
        for (i, part) in bytes.chunks(room * all * size_of::<f32>()).enumerate() {
            let n = part.len() / (all * size_of::<f32>());
            let into = &mut self.scratch[..n * kept];
            if silent {
                into.fill(0.0);
            } else {
                wasapi::first_channels(part, all, kept, into);
            }
            let ahead = (i * room) as f64 * 1e6 / rate;
            tap.block(into, capture_us + ahead.round() as u64, now);
        }
    }
}

/// The channel mask of the mix format when it has one that fits its channels, else the usual
/// one for one or two channels, else none.
fn channel_mask(mix: &Format) -> u32 {
    // SAFETY: `Format` holds a WAVEFORMATEX that COM allocated, and its extensible form when its
    // tag and size say so; both are read unaligned, by value.
    let (channels, said) = unsafe {
        let head = ptr::read_unaligned(mix.0);
        let extensible = u32::from(head.wFormatTag) == WAVE_FORMAT_EXTENSIBLE
            && usize::from(head.cbSize) + size_of::<WAVEFORMATEX>()
                >= size_of::<WAVEFORMATEXTENSIBLE>();
        let said = extensible
            .then(|| ptr::read_unaligned(mix.0 as *const WAVEFORMATEXTENSIBLE).dwChannelMask);
        (head.nChannels, said)
    };
    let said = said.filter(|mask| mask.count_ones() == u32::from(channels));
    said.unwrap_or(match channels {
        1 => SPEAKER_FRONT_CENTER,
        2 => SPEAKER_FRONT_LEFT | SPEAKER_FRONT_RIGHT,
        _ => 0,
    })
}

/// A float32 `WAVEFORMATEXTENSIBLE` of `channels` channels at `rate`.
fn float_format(channels: u16, rate: u32, mask: u32) -> WAVEFORMATEXTENSIBLE {
    let block_align = channels * size_of::<f32>() as u16;
    WAVEFORMATEXTENSIBLE {
        Format: WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_EXTENSIBLE as u16,
            nChannels: channels,
            nSamplesPerSec: rate,
            nAvgBytesPerSec: rate * u32::from(block_align),
            nBlockAlign: block_align,
            wBitsPerSample: 32,
            cbSize: (size_of::<WAVEFORMATEXTENSIBLE>() - size_of::<WAVEFORMATEX>()) as u16,
        },
        Samples: WAVEFORMATEXTENSIBLE_0 {
            wValidBitsPerSample: 32,
        },
        dwChannelMask: mask,
        SubFormat: KSDATAFORMAT_SUBTYPE_IEEE_FLOAT,
    }
}
