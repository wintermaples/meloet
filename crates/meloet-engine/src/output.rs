//! The way out: a stream on one named output, with the engine inside its callback. The stream
//! itself is the OS's (`crate::imp::output`): on Linux a cpal stream on the PipeWire host, on
//! Windows a WASAPI stream of meloet's own.

use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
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

/// What a stream reports besides its blocks, counted in the engine's meters. A stream that
/// meloet closes may report its end on the way out; `closing` keeps that from counting.
/// Atomics only: the Windows stream counts from its audio thread.
pub(crate) struct Faults {
    meters: Arc<EngineMeters>,
    closing: Arc<AtomicBool>,
    lost: bool,
}

impl Faults {
    fn new(meters: Arc<EngineMeters>, closing: Arc<AtomicBool>) -> Self {
        Faults {
            meters,
            closing,
            lost: false,
        }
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
        let faults = Faults::new(meters.clone(), closing.clone());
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
}

impl RunningOutput {
    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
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
