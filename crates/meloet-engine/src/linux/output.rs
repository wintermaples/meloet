//! The output on Linux: a cpal stream on the PipeWire host, connected to one named node.

use cpal::traits::{DeviceTrait, StreamTrait};

use crate::engine::BlockTiming;
use crate::output::Faults;

/// A PipeWire sink found by its `node.name`, with the host it was found in: the host is kept
/// until the stream is built (it keeps PipeWire set up while it lives).
pub(crate) struct Device {
    _host: cpal::Host,
    device: cpal::Device,
}

/// A running cpal stream; dropping it stops the sound and drops the callback on cpal's thread.
pub(crate) struct Stream {
    _stream: cpal::Stream,
}

pub(crate) fn find(node_name: &str) -> Result<Device, String> {
    match super::host::output(node_name)? {
        Some((host, device)) => Ok(Device {
            _host: host,
            device,
        }),
        None => Err(format!("no PipeWire output node named {node_name}")),
    }
}

impl Device {
    /// `request_rate` when the device takes it, else the device's own.
    pub(crate) fn sample_rate(&self, request_rate: Option<u32>) -> Result<u32, String> {
        let own = (self.device.default_output_config())
            .map_err(|e| e.to_string())?
            .sample_rate();
        let takes = |rate: &u32| {
            self.device
                .supported_output_configs()
                .is_ok_and(|mut configs| {
                    configs.any(|c| (c.min_sample_rate()..=c.max_sample_rate()).contains(rate))
                })
        };
        Ok(request_rate.filter(takes).unwrap_or(own))
    }

    /// A stereo f32 stream at `sample_rate`, started, with `render` called for every block.
    /// `request_frames` is PipeWire's `node.latency`, a wish.
    pub(crate) fn start(
        self,
        sample_rate: u32,
        request_frames: u32,
        mut render: impl FnMut(&mut [f32], BlockTiming) + Send + 'static,
        faults: Faults,
    ) -> Result<Stream, String> {
        let config = cpal::StreamConfig {
            channels: 2,
            sample_rate,
            buffer_size: cpal::BufferSize::Fixed(request_frames),
        };
        let mut thread = crate::priority::ask_for("audio output");
        let stream = self
            .device
            .build_output_stream(
                config,
                move |out: &mut [f32], info: &cpal::OutputCallbackInfo| {
                    thread.note();
                    let stamp = info.timestamp();
                    let timing = BlockTiming {
                        callback_us: (stamp.callback.as_nanos() / 1_000) as u64,
                        playback_us: (stamp.playback.as_nanos() / 1_000) as u64,
                    };
                    render(out, timing);
                },
                error_counter(faults),
                None,
            )
            .map_err(|e| e.to_string())?;
        if let Err(e) = stream.play() {
            drop(stream);
            return Err(e.to_string());
        }
        Ok(Stream { _stream: stream })
    }
}

/// Sorts what cpal reports into xruns, the end of the stream, and the rest. On the PipeWire host
/// this runs on the stream's own thread: xruns from inside its process callback, the rest from
/// its main loop (the core's error event when the connection to the daemon breaks, the stream's
/// state going to `Unconnected` or `Error`). A stream that meloet closes also reports
/// `DeviceNotAvailable` on the way out, which [`Faults`] does not count.
fn error_counter(mut faults: Faults) -> impl FnMut(cpal::Error) + Send + 'static {
    move |error| match error.kind() {
        cpal::ErrorKind::Xrun => faults.xrun(),
        cpal::ErrorKind::DeviceNotAvailable
        | cpal::ErrorKind::StreamInvalidated
        | cpal::ErrorKind::HostUnavailable
        | cpal::ErrorKind::UnsupportedConfig => faults.lost(),
        _ => faults.other(),
    }
}
