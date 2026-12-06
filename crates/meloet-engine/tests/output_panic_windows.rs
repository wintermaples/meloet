//! A panic in the engine's callback on the WASAPI output's thread. A test binary of its own:
//! the panic takes memory inside an audio block, which the counting allocator of the other
//! tests of the output would count. It needs a real output: run it with `-- --ignored`. The
//! endpoint is `MELOET_TEST_OUTPUT` (an `IMMDevice::GetId`) or else the default output. It
//! plays digital zero only.

#![cfg(windows)]
#![allow(
    clippy::disallowed_methods,
    reason = "the test thread is the control side; it may sleep"
)]

use std::thread::sleep;
use std::time::{Duration, Instant};

use cpal::traits::{DeviceTrait, HostTrait};
use meloet_engine::{AudioOutput, Engine, EngineConfig, Instrument, InstrumentEvent, OutputTarget};

fn target() -> OutputTarget {
    if let Ok(node_name) = std::env::var("MELOET_TEST_OUTPUT") {
        return OutputTarget { node_name };
    }
    let host = cpal::host_from_id(cpal::HostId::Wasapi).expect("the WASAPI host");
    let device = host
        .default_output_device()
        .expect("a default output; or set MELOET_TEST_OUTPUT");
    let id = device.id().expect("the output's id");
    OutputTarget {
        node_name: id.id().to_owned(),
    }
}

/// Panics at its first block.
struct Fails;

impl Instrument for Fails {
    fn prepare(&mut self, _sample_rate: f32, _max_frames: usize) {}
    fn event(&mut self, _ev: InstrumentEvent) {}
    fn render(&mut self, _left: &mut [f32], _right: &mut [f32]) {
        panic!("an instrument that fails, on purpose");
    }
    fn reset(&mut self) {}
}

fn wait_for(what: &str, done: impl Fn() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(2);
    while !done() {
        assert!(Instant::now() < deadline, "{what}");
        sleep(Duration::from_millis(1));
    }
}

/// The output's thread ends, and the stream counts as lost once, so that the core opens the
/// output again; the engine comes back.
#[test]
#[ignore = "needs a WASAPI output"]
fn a_panic_in_the_callback_counts_as_the_stream_lost() {
    let mut parts = Engine::new(EngineConfig::default());
    let meters = parts.handle.meters().clone();
    let running = AudioOutput::open(&target(), 256, parts.engine).expect("output opens");
    let before = meters.callbacks();
    wait_for("no blocks", || meters.callbacks() >= before + 3);
    assert_eq!(meters.streams_lost(), 0);

    assert!(parts.handle.swap_instrument(0, Box::new(Fails)).is_ok());
    wait_for("the stream was not counted lost", || {
        meters.streams_lost() > 0
    });
    let blocks = meters.callbacks();
    sleep(Duration::from_millis(50));
    assert_eq!(meters.callbacks(), blocks, "no block after the panic");
    assert_eq!(meters.streams_lost(), 1);
    assert_eq!(meters.take_master_peak(), [0.0, 0.0], "digital zero only");
    assert!(running.close().is_some(), "the engine comes back");
}
