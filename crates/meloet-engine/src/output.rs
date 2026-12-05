//! The way out: a stream on one named output, with the engine inside its callback. The stream
//! itself is the OS's (`crate::imp::output`): on Linux a cpal stream on the PipeWire host, on
//! Windows a WASAPI stream of meloet's own.

use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering, Ordering::Relaxed, fence};
use std::time::{Duration, Instant};

use rtrb::{Consumer, Producer, RingBuffer};

use crate::engine::{Engine, EngineMeters};

/// An output device, by the name the OS gives it: on Linux a PipeWire sink's `node.name` (for
/// example `alsa_output.pci-0000_0e_00.6.analog-stereo`), on Windows an endpoint id
/// (`IMMDevice::GetId`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OutputTarget {
    pub node_name: String,
}

/// Lives inside the stream's data callback. The stream drops the callback on its own thread
/// after it has stopped; that drop hands the engine back instead of destroying it.
struct Carrier {
    engine: Option<Engine>,
    back: Producer<Engine>,
}

impl Drop for Carrier {
    fn drop(&mut self) {
        if let Some(engine) = self.engine.take() {
            let _ = self.back.push(engine);
        }
    }
}

/// The engine normally is already in the ring. The wait covers cpal's failure paths, where its
/// thread may still be unwinding when the error reaches us.
fn recover(back: &mut Consumer<Engine>) -> Option<Engine> {
    let deadline = Instant::now() + Duration::from_millis(250);
    loop {
        if let Ok(engine) = back.pop() {
            return Some(engine);
        }
        if back.is_abandoned() || Instant::now() >= deadline {
            return back.pop().ok();
        }
        std::thread::yield_now();
    }
}

/// What the device's own clock said of a stream, as it was read: nothing of meloet's block
/// times is in it, so the times the engine gives its blocks can be measured against it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DeviceReading {
    /// The frame the device said it was playing, with the fraction, counting the frames the
    /// engine rendered into this stream (as [`crate::Recorded::Rolling::frame`] counts for an
    /// engine that has had no other stream). Negative while the silence given before the
    /// start still plays.
    pub frame: f64,
    /// When it said so, [`crate::monotonic_us`] clock, with the fraction.
    pub at_us: f64,
}

/// The last reading of the device's clock, and what the OS says the stream adds after it.
/// Written by the audio thread at every block (atomics only), read by anyone. On an OS whose
/// stream gives no such reading (Linux: cpal's PipeWire times are already block times) it
/// stays empty.
#[derive(Debug)]
pub(crate) struct DeviceClock {
    /// Odd while the reading is being written.
    seq: AtomicU64,
    frame: AtomicU64,
    at_us: AtomicU64,
    /// `u64::MAX`: not said.
    latency_us: AtomicU64,
}

impl DeviceClock {
    fn new() -> Self {
        DeviceClock {
            seq: AtomicU64::new(0),
            frame: AtomicU64::new(0),
            at_us: AtomicU64::new(0),
            latency_us: AtomicU64::new(u64::MAX),
        }
    }

    /// Only the stream's audio thread calls this.
    fn note(&self, reading: DeviceReading) {
        let seq = self.seq.load(Relaxed);
        self.seq.store(seq.wrapping_add(1), Relaxed);
        fence(Ordering::Release);
        self.frame.store(reading.frame.to_bits(), Relaxed);
        self.at_us.store(reading.at_us.to_bits(), Relaxed);
        self.seq.store(seq.wrapping_add(2), Ordering::Release);
    }

    fn read(&self) -> Option<DeviceReading> {
        for _ in 0..64 {
            let before = self.seq.load(Ordering::Acquire);
            if before == 0 {
                return None;
            }
            if before & 1 == 1 {
                std::hint::spin_loop();
                continue;
            }
            let reading = DeviceReading {
                frame: f64::from_bits(self.frame.load(Relaxed)),
                at_us: f64::from_bits(self.at_us.load(Relaxed)),
            };
            fence(Ordering::Acquire);
            if self.seq.load(Relaxed) == before {
                return Some(reading);
            }
        }
        None
    }
}

/// What a stream reports besides its blocks, counted in the engine's meters. A stream that
/// meloet closes may report its end on the way out; `closing` keeps that from counting.
/// Atomics only: the Windows stream counts from its audio thread.
pub(crate) struct Faults {
    meters: Arc<EngineMeters>,
    closing: Arc<AtomicBool>,
    device: Arc<DeviceClock>,
    lost: bool,
}

impl Faults {
    fn new(meters: Arc<EngineMeters>, closing: Arc<AtomicBool>, device: Arc<DeviceClock>) -> Self {
        Faults {
            meters,
            closing,
            device,
            lost: false,
        }
    }

    /// The device's clock was read ([`DeviceReading`]).
    #[cfg_attr(not(windows), allow(dead_code))]
    pub(crate) fn device_said(&self, frame: f64, at_us: f64) {
        self.device.note(DeviceReading { frame, at_us });
    }

    /// What the OS says lies between the device's clock and the ear for this stream, once,
    /// before the first block.
    #[cfg_attr(not(windows), allow(dead_code))]
    pub(crate) fn stream_latency(&self, us: u64) {
        self.device.latency_us.store(us, Relaxed);
    }

    /// An underrun or an overrun.
    pub(crate) fn xrun(&mut self) {
        if !self.closing.load(Relaxed) {
            self.meters.count_xrun();
        }
    }

    /// The stream ended by itself: the output or the sound system went away. Counted once.
    pub(crate) fn lost(&mut self) {
        if !self.closing.load(Relaxed) && !self.lost {
            self.lost = true;
            self.meters.count_stream_lost();
        }
    }

    /// Neither of those.
    pub(crate) fn other(&mut self) {
        if !self.closing.load(Relaxed) {
            self.meters.count_other_error();
        }
    }
}

pub struct OpenError {
    pub message: String,
    /// The engine that was passed in, so it can be used for another try. `None` only if the
    /// stream's thread did not let go of it in time (cpal's timed out talking to PipeWire).
    pub engine: Option<Box<Engine>>,
}

impl OpenError {
    fn new(message: impl fmt::Display, engine: Option<Engine>) -> Self {
        OpenError {
            message: message.to_string(),
            engine: engine.map(Box::new),
        }
    }
}

impl fmt::Debug for OpenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OpenError")
            .field("message", &self.message)
            .field("engine", &self.engine.is_some())
            .finish()
    }
}

impl fmt::Display for OpenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for OpenError {}

pub struct AudioOutput;

impl AudioOutput {
    /// Opens a stereo f32 stream on `target` and starts it with `engine` inside.
    ///
    /// `request_frames` is only a wish (PipeWire `node.latency`; on Windows the period of the
    /// shared stream, within what the audio engine offers). The size that really runs is
    /// [`EngineMeters::last_frames`]. The engine is prepared here for the device's sample rate.
    pub fn open(
        target: &OutputTarget,
        request_frames: u32,
        engine: Engine,
    ) -> Result<RunningOutput, OpenError> {
        AudioOutput::open_at(target, request_frames, None, engine)
    }

    /// As [`AudioOutput::open`], asking for `request_rate` too. The device's own rate runs
    /// when it does not take the one asked for (on Windows always the rate of the endpoint's
    /// mix format); what runs is [`RunningOutput::sample_rate`].
    pub fn open_at(
        target: &OutputTarget,
        request_frames: u32,
        request_rate: Option<u32>,
        mut engine: Engine,
    ) -> Result<RunningOutput, OpenError> {
        let device = match crate::imp::output::find(&target.node_name) {
            Ok(device) => device,
            Err(e) => return Err(OpenError::new(e, Some(engine))),
        };
        let sample_rate = match device.sample_rate(request_rate) {
            Ok(rate) => rate,
            Err(e) => return Err(OpenError::new(e, Some(engine))),
        };

        engine.prepare(sample_rate);
        let meters = engine.meters().clone();
        let (back_tx, mut back) = RingBuffer::new(1);
        let mut carrier = Carrier {
            engine: Some(engine),
            back: back_tx,
        };
        let closing = Arc::new(AtomicBool::new(false));
        let device_clock = Arc::new(DeviceClock::new());
        let faults = Faults::new(meters.clone(), closing.clone(), device_clock.clone());
        let started = device.start(
            sample_rate,
            request_frames,
            move |out: &mut [f32], timing| {
                if let Some(engine) = carrier.engine.as_mut() {
                    engine.process(out, timing);
                }
            },
            faults,
        );
        let stream = match started {
            Ok(stream) => stream,
            Err(e) => return Err(OpenError::new(e, recover(&mut back))),
        };
        Ok(RunningOutput {
            stream,
            closing,
            back,
            meters,
            sample_rate,
            device_clock,
        })
    }
}

/// A running stream. Dropping it stops the sound and destroys the engine; use
/// [`RunningOutput::close`] to keep the engine.
pub struct RunningOutput {
    stream: crate::imp::output::Stream,
    closing: Arc<AtomicBool>,
    back: Consumer<Engine>,
    meters: Arc<EngineMeters>,
    sample_rate: u32,
    device_clock: Arc<DeviceClock>,
}

impl RunningOutput {
    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    /// What the device's own clock said at the last block that read it. `None` before the
    /// first reading, and always on an OS whose stream gives none (Linux).
    pub fn device_reading(&self) -> Option<DeviceReading> {
        self.device_clock.read()
    }

    /// What the OS says the stream adds between the device's clock and the ear, in
    /// microseconds (on Windows `IAudioClient::GetStreamLatency`). It is told, not added to
    /// any time. `None` where the OS does not say.
    pub fn stream_latency_us(&self) -> Option<u64> {
        Some(self.device_clock.latency_us.load(Relaxed)).filter(|us| *us != u64::MAX)
    }

    pub fn meters(&self) -> &Arc<EngineMeters> {
        &self.meters
    }

    /// Stops the stream and returns the engine with its rings, meters and instruments intact.
    /// Do not call this from inside a stream callback.
    pub fn close(self) -> Option<Engine> {
        let RunningOutput {
            stream,
            closing,
            mut back,
            ..
        } = self;
        closing.store(true, Relaxed);
        drop(stream);
        recover(&mut back)
    }
}
