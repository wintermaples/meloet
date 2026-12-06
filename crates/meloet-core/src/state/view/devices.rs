//! The section `audio` (the sound system), one output or input as the devices name it, a row
//! of the sections `outputs` and `inputs`, and why a keyboard may not be heard.

use meloet_protocol::{AudioView, DriverView, EndpointView, KeyboardTroubleView};

use super::*;

impl Model {
    pub(in crate::state) fn audio_view(&self) -> AudioView {
        let rate = self.open.as_ref().map(|o| o.sample_rate);
        let measured = (!self.latencies.is_empty()).then(|| {
            let mean = self.latencies.iter().sum::<f32>() / self.latencies.len() as f32;
            (mean * 10.0).round() / 10.0
        });
        AudioView {
            running: self.open.is_some(),
            system: AUDIO_SYSTEM.into(),
            sample_rate: rate,
            requested_frames: self.sound.buffer,
            actual_frames: self.actual_frames,
            forced_quantum: self.devices.as_ref().and_then(|d| d.clock.force_quantum),
            latency_ms: measured.or_else(|| Some(estimate_ms(self.actual_frames?, rate?))),
            latency_ms_at_requested: rate.map(|r| estimate_ms(self.sound.buffer, r)),
            output_device: self.open.as_ref().map(|o| o.node_name.clone()),
            midi_input: self
                .active_keyboard()
                .filter(|k| self.keyboards.contains(k))
                .map(Keyboard::label),
            buffer_choices: BUFFER_CHOICES.to_vec(),
            requested_sample_rate: self.sound.sample_rate,
            sample_rate_choices: SAMPLE_RATE_CHOICES.to_vec(),
            record_format: self.sound.record_format,
            latency: self.latency_view(),
            midi_outs: self.out_ports_view(),
            midi_clock: self.midi_clock_view(),
        }
    }

    pub(in crate::state) fn keyboard_trouble_view(&self) -> Vec<KeyboardTroubleView> {
        let driver = |d: &meloet_midi::Driver| DriverView {
            name: d.name.clone(),
            maker: d.maker.clone(),
        };
        self.keyboard_trouble
            .iter()
            .map(|t| match t {
                meloet_midi::Trouble::CannotOpen {
                    keyboard,
                    one_program,
                } => KeyboardTroubleView::CannotOpen {
                    keyboard: keyboard.clone(),
                    one_program: *one_program,
                },
                meloet_midi::Trouble::NotWorking { device, driver: d } => {
                    KeyboardTroubleView::NotWorking {
                        device: device.clone(),
                        driver: d.as_ref().map(driver),
                    }
                }
                meloet_midi::Trouble::OldDriver { driver: d } => {
                    KeyboardTroubleView::OldDriver { driver: driver(d) }
                }
            })
            .collect()
    }
}

pub(in crate::state) fn endpoint_view(endpoint: &Endpoint) -> EndpointView {
    use meloet_devices as d;
    EndpointView {
        id: endpoint.id.clone(),
        name: endpoint.name.clone(),
        friendly: endpoint.friendly.map(|f| match f {
            d::Friendly::Headphones => Friendly::Headphones,
            d::Friendly::Hdmi => Friendly::Hdmi,
            d::Friendly::LineOut => Friendly::LineOut,
            d::Friendly::RearMic => Friendly::RearMic,
        }),
        availability: match endpoint.availability {
            d::Availability::Yes => Availability::Yes,
            d::Availability::No => Availability::No,
            d::Availability::Unknown => Availability::Unknown,
        },
        link: match endpoint.link {
            d::LinkKind::Jack => LinkKind::Jack,
            d::LinkKind::Plug => LinkKind::Plug,
        },
        channels: endpoint.channels.map(u16::from),
        node_name: endpoint.node_name.clone(),
        device: endpoint.device_description.clone(),
        unusable: endpoint.unusable().map(|u| match u {
            d::Unusable::SwitchedByPc => Unusable::SwitchedByPc,
            d::Unusable::StoppedByPc => Unusable::StoppedByPc,
        }),
    }
}
