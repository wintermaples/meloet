//! cpal's PipeWire host, and its devices by PipeWire `node.name`.

use cpal::traits::{DeviceTrait, HostTrait};

/// The output device `node_name` names, with the host it was found in: keep the host until
/// the stream is built (it keeps PipeWire set up while it lives). `Ok(None)`: no such device.
pub(crate) fn output(node_name: &str) -> Result<Option<(cpal::Host, cpal::Device)>, String> {
    // A fresh host each time: cpal's device list (and the object serial it connects to) is a
    // snapshot taken when the host is made.
    let host = cpal::host_from_id(cpal::HostId::PipeWire).map_err(|e| e.to_string())?;
    let wanted = cpal::DeviceId::new(cpal::HostId::PipeWire, node_name);
    let device = host
        .devices()
        .map_err(|e| e.to_string())?
        .find(|d| d.supports_output() && d.id().is_ok_and(|id| id == wanted));
    Ok(device.map(|device| (host, device)))
}

/// As [`output`], for a source; with `sink_monitor`, the monitor of the sink `node_name`.
pub(crate) fn input(
    node_name: &str,
    sink_monitor: bool,
) -> Result<Option<(cpal::Host, cpal::Device)>, String> {
    // A fresh host each time, as for the output.
    let host = cpal::host_from_id(cpal::HostId::PipeWire).map_err(|e| e.to_string())?;
    let wanted = cpal::DeviceId::new(cpal::HostId::PipeWire, node_name);
    let device = host.devices().map_err(|e| e.to_string())?.find(|d| {
        // cpal lists a sink as a device that takes input too (its monitor).
        let source = d
            .description()
            .is_ok_and(|about| about.direction() == cpal::DeviceDirection::Input);
        d.supports_input() && source != sink_monitor && d.id().is_ok_and(|id| id == wanted)
    });
    Ok(device.map(|device| (host, device)))
}
