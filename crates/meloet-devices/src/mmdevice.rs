//! What was read from Windows' MMDevice API, as plain data, and the pure steps that turn it into
//! a picture. Outside `windows/` so that its tests run on every OS.

use std::{
    collections::{BTreeMap, HashSet},
    time::{Duration, Instant},
};

use crate::{
    Availability, ClockSettings, DevicesPicture, Endpoint, Friendly, LinkKind, facts::Direction,
};

/// `DEVICE_STATE_*` of an endpoint that is read. One whose adapter is gone (`NOTPRESENT`) is not.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum State {
    Active,
    /// The adapter is there and nothing is in the endpoint's jack (only with jack detection).
    Unplugged,
    /// Turned off in the PC's sound settings.
    Disabled,
}

/// `EndpointFormFactor` values.
pub(crate) mod form {
    pub(crate) const LINE_LEVEL: u32 = 2;
    pub(crate) const HEADPHONES: u32 = 3;
    pub(crate) const MICROPHONE: u32 = 4;
    pub(crate) const HEADSET: u32 = 5;
    pub(crate) const DIGITAL_AUDIO_DISPLAY: u32 = 9;
}

/// A property key as `(fmtid, pid)`.
pub(crate) type Key = (u128, u32);

pub(crate) const FRIENDLY_NAME: Key = (0xa45c254e_df1c_4efd_8020_67d146a850e0, 14);
pub(crate) const DEVICE_DESC: Key = (0xa45c254e_df1c_4efd_8020_67d146a850e0, 2);
pub(crate) const ENUMERATOR_NAME: Key = (0xa45c254e_df1c_4efd_8020_67d146a850e0, 24);
pub(crate) const INTERFACE_FRIENDLY_NAME: Key = (0x026e516e_b814_414b_83cd_856d6fef4822, 2);
pub(crate) const FORM_FACTOR: Key = (0x1da5d803_d492_4edd_8c23_e0c0ffee7f0e, 0);
/// `PKEY_AudioEndpoint_StableId` (mmdeviceapi.h of the Windows SDK 10.0.26100; Windows 11 24H2).
pub(crate) const STABLE_ID: Key = (0x1da5d803_d492_4edd_8c23_e0c0ffee7f0e, 12);
pub(crate) const DEVICE_FORMAT: Key = (0xf19f064d_082c_4e27_bc73_6882a1bb8e4c, 0);

/// Whether a change of this property can change the picture.
pub(crate) fn watched(key: Key) -> bool {
    [
        FRIENDLY_NAME,
        DEVICE_DESC,
        ENUMERATOR_NAME,
        INTERFACE_FRIENDLY_NAME,
        FORM_FACTOR,
        STABLE_ID,
        DEVICE_FORMAT,
    ]
    .contains(&key)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct EndpointFacts {
    /// `IMMDevice::GetId`: what a stream is opened by (cpal's WASAPI `DeviceId` holds it).
    pub id: String,
    pub stable_id: Option<String>,
    pub state: State,
    pub friendly_name: Option<String>,
    pub description: Option<String>,
    pub interface_name: Option<String>,
    pub enumerator: Option<String>,
    pub form_factor: Option<u32>,
    pub channels: Option<u16>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct Facts {
    /// In the order the MMDevice API lists them.
    pub outputs: Vec<EndpointFacts>,
    pub inputs: Vec<EndpointFacts>,
    /// `GetId` of the PC's default endpoint (role console).
    pub default_output: Option<String>,
    pub default_input: Option<String>,
}

/// The clock stays empty: Windows runs each endpoint at a rate and a period of its own, and
/// fixes none for the whole PC.
pub(crate) fn build_picture(facts: &Facts) -> DevicesPicture {
    let all = || facts.outputs.iter().chain(&facts.inputs);
    let shared_stable_id = |e: &EndpointFacts| {
        e.stable_id
            .as_ref()
            .is_some_and(|s| all().filter(|o| o.stable_id.as_ref() == Some(s)).count() > 1)
    };
    let endpoints = |list: &[EndpointFacts], default: Option<&str>, direction| {
        let is_default = |e: &&EndpointFacts| Some(e.id.as_str()) == default;
        let ordered: Vec<&EndpointFacts> = (list.iter().filter(is_default))
            .chain(list.iter().filter(|e| !is_default(e)))
            .collect();
        let mut out: Vec<Endpoint> = (ordered.iter())
            .map(|e| endpoint(e, direction, shared_stable_id(e)))
            .collect();
        let names = numbered_names(
            &(ordered.iter().zip(&out))
                .map(|(f, e)| (f.id.as_str(), e.name.as_str()))
                .collect::<Vec<_>>(),
        );
        for (e, name) in out.iter_mut().zip(names) {
            e.name = name;
        }
        out
    };
    DevicesPicture {
        outputs: endpoints(
            &facts.outputs,
            facts.default_output.as_deref(),
            Direction::Output,
        ),
        inputs: endpoints(
            &facts.inputs,
            facts.default_input.as_deref(),
            Direction::Input,
        ),
        clock: ClockSettings::default(),
    }
}

fn endpoint(e: &EndpointFacts, direction: Direction, shared_stable_id: bool) -> Endpoint {
    let on_board = e
        .enumerator
        .as_deref()
        .is_some_and(|n| n.eq_ignore_ascii_case("HDAUDIO"));
    Endpoint {
        id: (e.stable_id.clone())
            .filter(|_| !shared_stable_id)
            .unwrap_or_else(|| e.id.clone()),
        name: (filled(e.description.as_deref()))
            .or(filled(e.friendly_name.as_deref()))
            .unwrap_or(e.id.as_str())
            .to_owned(),
        friendly: friendly_for(direction, e.form_factor, on_board),
        availability: match e.state {
            State::Active => Availability::Yes,
            State::Unplugged => Availability::No,
            State::Disabled => Availability::Unknown,
        },
        link: link_for(e.form_factor, on_board),
        // Windows does not switch between the endpoints of one adapter: each is on by itself.
        active: true,
        node_name: (e.state != State::Disabled).then(|| e.id.clone()),
        device_name: None,
        device_description: filled(e.interface_name.as_deref()).map(str::to_owned),
        channels: e.channels.map(|c| c.min(255) as u8),
    }
}

/// The names to show for `(endpoint id, name)` of one direction, in the same order. Of the
/// endpoints that share a name, the one with the smallest endpoint id keeps it and the others
/// get `#2`, `#3`, … in the order of their ids (the form of a keyboard's id), so the numbers
/// stay the same from one listing to the next. A number that would give a name already there is
/// passed over.
fn numbered_names(list: &[(&str, &str)]) -> Vec<String> {
    let mut out: Vec<String> = list.iter().map(|(_, name)| (*name).to_owned()).collect();
    let mut taken: HashSet<String> = out.iter().cloned().collect();
    let mut groups: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for (i, (_, name)) in list.iter().enumerate() {
        groups.entry(name).or_default().push(i);
    }
    for (name, mut indices) in groups.into_iter().filter(|(_, g)| g.len() > 1) {
        indices.sort_by_key(|&i| list[i].0);
        let mut n = 2;
        for &i in &indices[1..] {
            let numbered = loop {
                let candidate = format!("{name}#{n}");
                n += 1;
                if !taken.contains(&candidate) {
                    break candidate;
                }
            };
            taken.insert(numbered.clone());
            out[i] = numbered;
        }
    }
    out
}

fn filled(text: Option<&str>) -> Option<&str> {
    text.map(str::trim).filter(|t| !t.is_empty())
}

/// The friendly wording, only when the kind is certain. Windows does not say where a jack is
/// (front, rear) without reading the adapter's topology: line out only on the PC's own HD Audio
/// adapter, a rear mic never.
fn friendly_for(
    direction: Direction,
    form_factor: Option<u32>,
    on_board: bool,
) -> Option<Friendly> {
    match (direction, form_factor?) {
        (Direction::Output, form::HEADPHONES) => Some(Friendly::Headphones),
        (Direction::Output, form::LINE_LEVEL) if on_board => Some(Friendly::LineOut),
        (Direction::Output, form::DIGITAL_AUDIO_DISPLAY) => Some(Friendly::Hdmi),
        _ => None,
    }
}

/// Jack for an analog hole on an HD Audio adapter (the PC's own); Plug for everything else.
fn link_for(form_factor: Option<u32>, on_board: bool) -> LinkKind {
    let analog_hole = matches!(
        form_factor,
        Some(form::HEADPHONES | form::LINE_LEVEL | form::MICROPHONE | form::HEADSET)
    );
    if analog_hole && on_board {
        LinkKind::Jack
    } else {
        LinkKind::Plug
    }
}

/// How long notices are gathered before the endpoints are listed again: until none came for
/// `QUIET`, at most `LONGEST` after the first (a plug brings a burst of them).
pub(crate) const QUIET: Duration = Duration::from_millis(30);
pub(crate) const LONGEST: Duration = Duration::from_millis(200);
/// After a listing that had to leave out an endpoint it could not read, it is listed once more
/// this much later; after that, only the next notice lists again.
pub(crate) const AGAIN: Duration = Duration::from_millis(250);

pub(crate) fn list_at(first: Instant, last: Instant) -> Instant {
    (last + QUIET).min(first + LONGEST)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts(id: &str, state: State) -> EndpointFacts {
        EndpointFacts {
            id: id.into(),
            stable_id: None,
            state,
            friendly_name: None,
            description: None,
            interface_name: None,
            enumerator: None,
            form_factor: None,
            channels: None,
        }
    }

    fn one(e: EndpointFacts, direction: Direction) -> Endpoint {
        let list = vec![e];
        let picture = build_picture(&Facts {
            outputs: if direction == Direction::Output {
                list.clone()
            } else {
                Vec::new()
            },
            inputs: if direction == Direction::Input {
                list
            } else {
                Vec::new()
            },
            ..Default::default()
        });
        (picture.outputs.into_iter().chain(picture.inputs))
            .next()
            .unwrap()
    }

    #[test]
    fn an_endpoint_takes_its_own_name_and_its_adapters_as_the_device() {
        let e = EndpointFacts {
            stable_id: Some("{0.0.0.00000000}.{001.{2CB5}}".into()),
            friendly_name: Some("ヘッドホン (High Definition Audio Device)".into()),
            description: Some("ヘッドホン".into()),
            interface_name: Some("High Definition Audio Device".into()),
            enumerator: Some("HDAUDIO".into()),
            form_factor: Some(form::HEADPHONES),
            channels: Some(2),
            ..facts("{0.0.0.00000000}.{35c8}", State::Active)
        };
        assert_eq!(
            one(e, Direction::Output),
            Endpoint {
                id: "{0.0.0.00000000}.{001.{2CB5}}".into(),
                name: "ヘッドホン".into(),
                friendly: Some(Friendly::Headphones),
                availability: Availability::Yes,
                link: LinkKind::Jack,
                active: true,
                node_name: Some("{0.0.0.00000000}.{35c8}".into()),
                device_name: None,
                device_description: Some("High Definition Audio Device".into()),
                channels: Some(2),
            }
        );
    }

    #[test]
    fn a_missing_name_is_the_whole_friendly_name_then_the_id() {
        let only_friendly = EndpointFacts {
            friendly_name: Some("Speakers (Realtek(R) Audio)".into()),
            description: Some("  ".into()),
            interface_name: Some("".into()),
            ..facts("a", State::Active)
        };
        let e = one(only_friendly, Direction::Output);
        assert_eq!(e.name, "Speakers (Realtek(R) Audio)");
        assert_eq!(e.device_description, None);
        assert_eq!(e.id, "a", "no stable id: the endpoint id");

        let nothing = one(facts("b", State::Active), Direction::Output);
        assert_eq!(nothing.name, "b");
    }

    #[test]
    fn a_stable_id_two_endpoints_share_is_not_used() {
        let with = |id: &str, stable: &str| EndpointFacts {
            stable_id: Some(stable.into()),
            ..facts(id, State::Active)
        };
        let picture = build_picture(&Facts {
            outputs: vec![with("a", "same"), with("b", "own")],
            inputs: vec![with("c", "same")],
            ..Default::default()
        });
        let ids = |l: &[Endpoint]| l.iter().map(|e| e.id.clone()).collect::<Vec<_>>();
        assert_eq!(ids(&picture.outputs), ["a", "own"]);
        assert_eq!(ids(&picture.inputs), ["c"]);
    }

    #[test]
    fn states_give_availability_and_whether_a_stream_can_be_opened() {
        let active = one(facts("a", State::Active), Direction::Input);
        assert_eq!(active.availability, Availability::Yes);
        assert_eq!(active.unusable(), None);
        assert_eq!(active.node_name.as_deref(), Some("a"));

        let unplugged = one(facts("u", State::Unplugged), Direction::Input);
        assert_eq!(unplugged.availability, Availability::No);
        assert_eq!(unplugged.unusable(), None);
        assert_eq!(unplugged.node_name.as_deref(), Some("u"));

        let disabled = one(facts("d", State::Disabled), Direction::Input);
        assert_eq!(disabled.node_name, None);
        assert_eq!(disabled.unusable(), Some(crate::Unusable::StoppedByPc));
    }

    #[test]
    fn friendly_wording_when_the_kind_is_certain_and_jacks_only_on_the_pcs_own_adapter() {
        use Direction::*;
        let on = |ff| {
            (
                friendly_for(Output, Some(ff), true),
                link_for(Some(ff), true),
            )
        };
        let usb = |ff| {
            (
                friendly_for(Output, Some(ff), false),
                link_for(Some(ff), false),
            )
        };
        assert_eq!(
            on(form::HEADPHONES),
            (Some(Friendly::Headphones), LinkKind::Jack)
        );
        assert_eq!(
            on(form::LINE_LEVEL),
            (Some(Friendly::LineOut), LinkKind::Jack)
        );
        assert_eq!(
            on(form::DIGITAL_AUDIO_DISPLAY),
            (Some(Friendly::Hdmi), LinkKind::Plug)
        );
        assert_eq!(on(1), (None, LinkKind::Plug), "speakers");
        assert_eq!(
            usb(form::HEADPHONES),
            (Some(Friendly::Headphones), LinkKind::Plug)
        );
        assert_eq!(usb(form::LINE_LEVEL), (None, LinkKind::Plug));
        assert_eq!(
            usb(form::DIGITAL_AUDIO_DISPLAY),
            (Some(Friendly::Hdmi), LinkKind::Plug)
        );
        assert_eq!(friendly_for(Input, Some(form::MICROPHONE), true), None);
        assert_eq!(friendly_for(Input, Some(form::HEADPHONES), true), None);
        assert_eq!(link_for(Some(form::MICROPHONE), true), LinkKind::Jack);
        assert_eq!(link_for(Some(form::HEADSET), false), LinkKind::Plug);
        assert_eq!(friendly_for(Output, None, true), None);
        assert_eq!(link_for(None, true), LinkKind::Plug);

        let lower_case = EndpointFacts {
            enumerator: Some("HDAudio".into()),
            form_factor: Some(form::MICROPHONE),
            ..facts("a", State::Active)
        };
        assert_eq!(one(lower_case, Input).link, LinkKind::Jack);
    }

    #[test]
    fn the_pcs_default_comes_first_and_the_rest_keep_their_order() {
        let list: Vec<_> = ["a", "b", "c", "d"]
            .into_iter()
            .map(|id| facts(id, State::Active))
            .collect();
        let picture = build_picture(&Facts {
            outputs: list.clone(),
            inputs: list,
            default_output: Some("c".into()),
            default_input: Some("gone".into()),
        });
        let ids = |l: &[Endpoint]| l.iter().map(|e| e.id.clone()).collect::<Vec<_>>();
        assert_eq!(ids(&picture.outputs), ["c", "a", "b", "d"]);
        assert_eq!(ids(&picture.inputs), ["a", "b", "c", "d"]);
        assert_eq!(picture.clock, ClockSettings::default());
        assert_eq!(build_picture(&Facts::default()), DevicesPicture::default());
    }

    #[test]
    fn twins_get_numbers_in_the_order_of_their_endpoint_ids() {
        assert_eq!(
            numbered_names(&[("c", "マイク"), ("b", "ヘッドホン"), ("a", "マイク")]),
            ["マイク#2", "ヘッドホン", "マイク"]
        );
        assert_eq!(
            numbered_names(&[("3", "M"), ("1", "M"), ("2", "M"), ("0", "S")]),
            ["M#3", "M", "M#2", "S"]
        );
        assert_eq!(
            numbered_names(&[("a", "M"), ("b", "M"), ("c", "M#2")]),
            ["M", "M#3", "M#2"],
            "a name that is there already is passed over"
        );
        assert_eq!(numbered_names(&[("a", "M"), ("b", "m")]), ["M", "m"]);
        assert!(numbered_names(&[]).is_empty());
    }

    #[test]
    fn twins_are_told_apart_in_each_direction_alone_whatever_comes_first() {
        let named = |id: &str, name: &str| EndpointFacts {
            description: Some(name.into()),
            ..facts(id, State::Active)
        };
        let picture = build_picture(&Facts {
            outputs: vec![named("o1", "マイク"), named("o2", "スピーカー")],
            inputs: vec![
                named("{0.0.1}.{b}", "マイク"),
                named("{0.0.1}.{a}", "マイク"),
                named("{0.0.1}.{c}", "ライン"),
            ],
            default_input: Some("{0.0.1}.{b}".into()),
            ..Default::default()
        });
        let names = |l: &[Endpoint]| l.iter().map(|e| e.name.clone()).collect::<Vec<_>>();
        assert_eq!(names(&picture.outputs), ["マイク", "スピーカー"]);
        assert_eq!(names(&picture.inputs), ["マイク#2", "マイク", "ライン"]);
        assert_eq!(
            picture.inputs[0].id, "{0.0.1}.{b}",
            "the id does not change"
        );
    }

    #[test]
    fn channels_above_255_are_held_at_255() {
        let many = EndpointFacts {
            channels: Some(300),
            ..facts("a", State::Active)
        };
        assert_eq!(one(many, Direction::Output).channels, Some(255));
    }

    #[test]
    fn only_properties_that_show_wake_the_watcher() {
        assert!(watched(FRIENDLY_NAME));
        assert!(watched(DEVICE_FORMAT));
        assert!(watched(STABLE_ID));
        // PKEY_AudioEndpoint_GUID, and a key a driver changes on its own.
        assert!(!watched((0x1da5d803_d492_4edd_8c23_e0c0ffee7f0e, 4)));
        assert!(!watched((0x9855c4cd_df8c_449c_a181_8191b68bd06c, 0)));
    }

    #[test]
    fn notices_are_gathered_until_quiet_but_not_for_long() {
        let t = Instant::now();
        assert_eq!(list_at(t, t), t + QUIET);
        assert_eq!(
            list_at(t, t + Duration::from_millis(50)),
            t + Duration::from_millis(80)
        );
        assert_eq!(list_at(t, t + Duration::from_millis(190)), t + LONGEST);
    }
}
