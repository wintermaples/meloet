//! No audio device is opened on Windows yet.

pub(crate) fn output(_node_name: &str) -> Result<Option<(cpal::Host, cpal::Device)>, String> {
    Err(meloet_os::unsupported().to_string())
}

pub(crate) fn input(
    _node_name: &str,
    _sink_monitor: bool,
) -> Result<Option<(cpal::Host, cpal::Device)>, String> {
    Err(meloet_os::unsupported().to_string())
}
