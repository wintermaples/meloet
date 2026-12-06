//! Why a keyboard that is plugged in may not be heard, as far as the OS lets meloet tell. Pure:
//! the OS side reads what the PC says ([`PcFacts`]), the MIDI thread adds what it knows of its
//! own ports, and [`troubles`] makes the list it tells as [`crate::MidiMessage::Trouble`].
//! Only Windows tells any so far.

/// A driver as the PC names it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Driver {
    /// The name the driver gives itself ("USB Audio Device", "KORG USB-MIDI Driver"); its
    /// file's name when it gives none.
    pub name: String,
    /// Who made it ("Microsoft", "KORG Inc."), when the PC says.
    pub maker: Option<String>,
}

/// One reason a keyboard may not be heard.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Trouble {
    /// The port of the keyboard `keyboard` (its name) is there, but it could not be opened.
    /// `one_program`: the PC lets one program at a time open a port, so another program may
    /// hold it.
    CannotOpen { keyboard: String, one_program: bool },
    /// A device of the sound and MIDI kind is plugged in, but the PC says it does not work, so
    /// it shows no port. `device` is its name.
    NotWorking {
        device: String,
        driver: Option<Driver>,
    },
    /// A MIDI driver of the old kind is installed: meloet cannot hear the keyboards that use
    /// it, and it can keep others from showing.
    OldDriver { driver: Driver },
}

/// A device of the sound and MIDI kind that is plugged in, as the PC tells of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DeviceFacts {
    /// What its ports have as [`crate::book::PortFacts::device`]; `None`: it is part of the PC.
    pub device: Option<String>,
    pub name: String,
    /// The PC's problem code; 0: it works.
    pub problem: u32,
    pub driver: Option<Driver>,
}

/// What the PC tells, besides its ports.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct PcFacts {
    pub devices: Vec<DeviceFacts>,
    /// The MIDI drivers of the old kind the PC loads, in the order it loads them.
    pub old_drivers: Vec<Driver>,
    /// Only one program at a time can open a port.
    pub one_program: bool,
}

/// The problem code of a device the person turned off (Windows' `CM_PROB_DISABLED`, Device
/// Manager's code 22): it does not work by their choice, and plugging it in again or a restart
/// would not change that.
const DISABLED: u32 = 22;

/// The MIDI drivers of Windows itself that a program loads: the classic one and the one that
/// goes through Windows MIDI Services.
const WINDOWS_OWN: [&str; 2] = ["wdmaud.drv", "wdmaud2.drv"];

/// The file (as the entry has it, a bare name or a path) of an entry of the PC's list of MIDI
/// drivers when it is a driver of the old kind, not one of Windows' own; `None` for Windows'
/// own and for an empty entry.
pub(crate) fn old_driver_file(entry: &str) -> Option<&str> {
    let entry = entry.trim();
    let file = entry.rsplit(['\\', '/']).next()?;
    (!file.is_empty() && !WINDOWS_OWN.iter().any(|own| file.eq_ignore_ascii_case(own)))
        .then_some(entry)
}

/// What is told: first the keyboards whose port could not be opened (`unopened`, their
/// names), then the devices that do not work, then the drivers of the old kind. A device whose
/// keyboard is heard (its device is in `heard`), or that is part of the PC, is left out: no
/// keyboard is missing there. So is a device the person turned off. The same thing is told
/// once.
pub(crate) fn troubles(pc: &PcFacts, unopened: &[String], heard: &[&str]) -> Vec<Trouble> {
    let mut out: Vec<Trouble> = Vec::new();
    let mut push = |t: Trouble| {
        if !out.contains(&t) {
            out.push(t);
        }
    };
    for keyboard in unopened {
        push(Trouble::CannotOpen {
            keyboard: keyboard.clone(),
            one_program: pc.one_program,
        });
    }
    for d in &pc.devices {
        let Some(device) = &d.device else { continue };
        if !matches!(d.problem, 0 | DISABLED) && !heard.contains(&device.as_str()) {
            push(Trouble::NotWorking {
                device: d.name.clone(),
                driver: d.driver.clone(),
            });
        }
    }
    for driver in &pc.old_drivers {
        push(Trouble::OldDriver {
            driver: driver.clone(),
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn driver(name: &str, maker: &str) -> Driver {
        Driver {
            name: name.into(),
            maker: Some(maker.into()),
        }
    }

    fn device(device: Option<&str>, name: &str, problem: u32) -> DeviceFacts {
        DeviceFacts {
            device: device.map(String::from),
            name: name.into(),
            problem,
            driver: Some(driver("USB Audio Device", "Microsoft")),
        }
    }

    #[test]
    fn windows_own_midi_drivers_are_not_old_ones() {
        assert_eq!(old_driver_file("wdmaud.drv"), None);
        assert_eq!(old_driver_file("WDMAUD2.DRV"), None);
        assert_eq!(old_driver_file(r"C:\Windows\System32\wdmaud.drv"), None);
        assert_eq!(old_driver_file("  "), None);
        assert_eq!(old_driver_file("korgum64.drv"), Some("korgum64.drv"));
        assert_eq!(
            old_driver_file(r" C:\Windows\system32\korgbm64.drv "),
            Some(r"C:\Windows\system32\korgbm64.drv")
        );
        assert_eq!(old_driver_file(r"C:\Windows\system32\"), None);
    }

    #[test]
    fn a_pc_where_everything_works_tells_nothing() {
        let pc = PcFacts {
            devices: vec![
                device(Some("K"), "Keystation 49 MK3", 0),
                device(None, "High Definition Audio Device", 0),
            ],
            old_drivers: Vec::new(),
            one_program: false,
        };
        assert_eq!(troubles(&pc, &[], &["K"]), []);
        assert_eq!(troubles(&PcFacts::default(), &[], &[]), []);
    }

    #[test]
    fn an_unopened_keyboard_comes_first_then_devices_then_drivers() {
        let pc = PcFacts {
            devices: vec![device(Some("N"), "nanoKEY2", 10)],
            old_drivers: vec![driver("KORG USB-MIDI Driver", "KORG Inc.")],
            one_program: true,
        };
        assert_eq!(
            troubles(&pc, &["Keystation 49 MK3".into()], &[]),
            [
                Trouble::CannotOpen {
                    keyboard: "Keystation 49 MK3".into(),
                    one_program: true,
                },
                Trouble::NotWorking {
                    device: "nanoKEY2".into(),
                    driver: Some(driver("USB Audio Device", "Microsoft")),
                },
                Trouble::OldDriver {
                    driver: driver("KORG USB-MIDI Driver", "KORG Inc."),
                },
            ]
        );
    }

    #[test]
    fn a_device_that_is_heard_or_part_of_the_pc_is_left_out() {
        // A device whose sound part fails while its keyboard is heard, and the PC's own sound
        // device with a problem: no keyboard is missing.
        let pc = PcFacts {
            devices: vec![
                device(Some("K"), "Audio interface", 10),
                device(None, "High Definition Audio Device", 10),
                device(Some("M"), "MPK mini", 43),
            ],
            ..PcFacts::default()
        };
        assert_eq!(
            troubles(&pc, &[], &["K"]),
            [Trouble::NotWorking {
                device: "MPK mini".into(),
                driver: Some(driver("USB Audio Device", "Microsoft")),
            }]
        );
    }

    #[test]
    fn a_device_the_person_turned_off_is_left_out() {
        let pc = PcFacts {
            devices: vec![
                device(Some("C"), "USB Camera Audio", 22),
                device(Some("M"), "MPK mini", 43),
            ],
            ..PcFacts::default()
        };
        assert_eq!(
            troubles(&pc, &[], &[]),
            [Trouble::NotWorking {
                device: "MPK mini".into(),
                driver: Some(driver("USB Audio Device", "Microsoft")),
            }]
        );
    }

    #[test]
    fn the_same_thing_is_told_once() {
        // Two functions of one device with the same name and driver, and a driver listed twice.
        let pc = PcFacts {
            devices: vec![
                device(Some("M"), "MPK mini", 10),
                device(Some("M"), "MPK mini", 10),
            ],
            old_drivers: vec![
                driver("KORG USB-MIDI Driver", "KORG Inc."),
                driver("KORG USB-MIDI Driver", "KORG Inc."),
            ],
            one_program: false,
        };
        assert_eq!(troubles(&pc, &[], &[]).len(), 2);
    }
}
