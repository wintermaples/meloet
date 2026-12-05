//! cpal's WASAPI host, for the input, and its devices by endpoint id (`IMMDevice::GetId`).

use cpal::traits::{DeviceTrait, HostTrait};

/// The capture endpoint `node_name` names, with the host it was found in. `Ok(None)`: no such
/// endpoint. The loopback of an output (`sink_monitor`) is not opened on Windows.
pub(crate) fn input(
    node_name: &str,
    sink_monitor: bool,
) -> Result<Option<(cpal::Host, cpal::Device)>, String> {
    if sink_monitor {
        return Err(meloet_os::unsupported().to_string());
    }
    let host = cpal::host_from_id(cpal::HostId::Wasapi).map_err(|e| e.to_string())?;
    let wanted = cpal::DeviceId::new(cpal::HostId::Wasapi, node_name);
    let device = host
        .devices()
        .map_err(|e| e.to_string())?
        .find(|d| d.supports_input() && d.id().is_ok_and(|id| id == wanted));
    Ok(device.map(|device| (host, device)))
}
