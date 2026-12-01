//! Round 14 X2 in the rules: the ports of the PC's MIDI meloet can send to, and where the
//! MIDI clock goes (a setting of this PC).

use std::sync::Arc;

use meloet_midi::OutPort;
use meloet_model::{InstrumentRef, OutsideRef};
use meloet_protocol::{MidiClockView, OutPortView};

use super::{Effect, Model};
use crate::settings::MidiClockSetting;

#[derive(Debug, Default)]
pub(super) struct OutsideSide {
    /// As the MIDI thread last told.
    pub ports: Vec<OutPort>,
    pub clock: Option<MidiClockSetting>,
}

impl OutsideSide {
    pub fn new(clock: Option<MidiClockSetting>) -> OutsideSide {
        OutsideSide {
            ports: Vec::new(),
            clock,
        }
    }
}

impl Model {
    /// `Input::MidiOutputs`: the sending side learns them, and where the clock goes, which
    /// may be plugged in now.
    pub(super) fn midi_outputs(&mut self, ports: Vec<OutPort>, effects: &mut Vec<Effect>) {
        self.outside.ports = ports.clone();
        effects.push(Effect::MidiOutPorts(ports));
        effects.push(Effect::MidiClock(self.clock_port()));
    }

    fn clock_port(&self) -> Option<String> {
        self.outside.clock.as_ref().map(|c| c.port.clone())
    }

    /// `Command::SetMidiClock`. A port that is not there now is not taken.
    pub(super) fn set_midi_clock(&mut self, port: Option<String>, effects: &mut Vec<Effect>) {
        let setting = match port {
            Some(id) => {
                let Some(p) = self.outside.ports.iter().find(|p| p.id == id) else {
                    return;
                };
                Some(MidiClockSetting {
                    port: id,
                    name: p.name.clone(),
                })
            }
            None => None,
        };
        self.take_midi_clock(setting, effects);
    }

    /// The clock's port from the settings file, or from the dialog.
    pub(super) fn take_midi_clock(
        &mut self,
        setting: Option<MidiClockSetting>,
        effects: &mut Vec<Effect>,
    ) {
        if setting == self.outside.clock {
            return;
        }
        self.outside.clock = setting;
        effects.push(Effect::MidiClock(self.clock_port()));
        effects.push(Effect::SaveSettings(self.settings()));
    }

    pub(super) fn out_ports_view(&self) -> Vec<OutPortView> {
        (self.outside.ports.iter())
            .map(|p| OutPortView {
                id: p.id.clone(),
                name: p.name.clone(),
                port_name: p.port_name.clone(),
            })
            .collect()
    }

    pub(super) fn midi_clock_view(&self) -> Option<MidiClockView> {
        let clock = self.outside.clock.as_ref()?;
        let port = self.outside.ports.iter().find(|p| p.id == clock.port);
        Some(MidiClockView {
            port: clock.port.clone(),
            name: port.map_or_else(|| clock.name.clone(), |p| p.name.clone()),
            connected: port.is_some(),
        })
    }

    /// The instrument a row 「外の機械」 of the shelf puts on a track; `None` when the port is
    /// not there.
    pub(super) fn outside_instrument(&self, port: &str) -> Option<InstrumentRef> {
        let p = self.outside.ports.iter().find(|p| p.id == port)?;
        Some(InstrumentRef::Outside(Arc::new(OutsideRef::new(
            &p.id, &p.name,
        ))))
    }
}
