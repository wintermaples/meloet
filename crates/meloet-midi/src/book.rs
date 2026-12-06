//! The keyboards of an OS that tells of its MIDI input ports one at a time and opens each port
//! by itself (Windows): which ports make a keyboard, its id, and what the sink is told as ports
//! come, open and go. Pure: the OS side carries out what it is asked ([`Do`]).
//!
//! The ports of one device ([`PortFacts::device`]) are one keyboard, as the ports of one ALSA
//! client are: the wanted port with the lowest id carries the keys, the other open ones carry
//! buttons. A keyboard is there while its key port is open. Windows tells of the ports of a
//! device that is pulled out one at a time, so a port that goes keeps its place until the last
//! port of its device goes: no other port takes the keys meanwhile.

use crate::rules::{keyboard_id, virtual_wanted};
use crate::{Keyboard, MidiMessage, MidiOptions, VKEYS_CLIENT_NAME};

/// A port as the OS tells of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PortFacts {
    /// The same while the port is plugged in, and when it is plugged in again in the same
    /// place (on Windows the device interface's id).
    pub id: String,
    /// The port's name as people see it.
    pub name: String,
    /// The ports of one device have the same; `None`: the port is a device by itself.
    pub device: Option<String>,
}

/// What the OS side is asked to do, in order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Do {
    /// Open the port of this id and listen to it; say how it went with [`Book::opened`].
    Open(String),
    /// Stop listening to the port of this id and close it, or give up opening it.
    Close(String),
    Tell(MidiMessage),
}

/// Where a key read on a port goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Route<'a> {
    /// The keys of the keyboard of this id.
    Keys(&'a str),
    /// The buttons of the keyboard of this id.
    Buttons(&'a str),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    /// Not a port meloet listens to.
    No,
    Opening,
    Open,
    /// Opening failed: tried again when the OS tells of the port again.
    Failed,
    /// Gone, while another port of its device is still there.
    Gone,
}

#[derive(Debug)]
struct Port {
    facts: PortFacts,
    state: State,
}

/// The ports of one device, or one port that is a device by itself.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Group {
    Device(String),
    Alone(String),
}

impl Port {
    fn group(&self) -> Group {
        match &self.facts.device {
            Some(device) => Group::Device(device.clone()),
            None => Group::Alone(self.facts.id.clone()),
        }
    }
}

#[derive(Debug)]
struct Active {
    keyboard: Keyboard,
    group: Group,
    /// The id of the key port.
    keys: String,
    buttons: Vec<String>,
}

/// A keyboard as its ports make it now.
struct Made<'a> {
    keys: &'a PortFacts,
    buttons: Vec<String>,
}

/// Whether meloet listens to a port of this name.
fn wanted(name: &str, options: &MidiOptions) -> bool {
    if name.starts_with(VKEYS_CLIENT_NAME) {
        virtual_wanted(name, options)
    } else {
        !options.only_virtual
    }
}

/// The keyboard `ports` (those of one group) make, with `open` saying which are open.
fn made<'a>(
    ports: impl Iterator<Item = &'a Port>,
    options: &MidiOptions,
    open: impl Fn(&Port) -> bool,
) -> Option<Made<'a>> {
    let mut ports: Vec<&Port> = ports.filter(|p| wanted(&p.facts.name, options)).collect();
    ports.sort_by(|a, b| a.facts.id.cmp(&b.facts.id));
    let (keys, rest) = ports.split_first()?;
    open(keys).then(|| Made {
        keys: &keys.facts,
        buttons: (rest.iter())
            .filter(|p| open(p))
            .map(|p| p.facts.id.clone())
            .collect(),
    })
}

/// The keyboard whose key port is `keys`, beside the keyboards `there`. Its address is its
/// number among the keyboards of its name, `1`, `2`, …: the lowest one free. The port's own id
/// is too long to show.
fn keyboard<'a>(keys: &PortFacts, there: impl Iterator<Item = &'a Keyboard> + Clone) -> Keyboard {
    let id = keyboard_id(&keys.name, &keys.name, |id| {
        there.clone().any(|k| k.id == id)
    });
    let number = (1u32..)
        .map(|n| n.to_string())
        .find(|n| !(there.clone()).any(|k| k.name == keys.name && &k.address == n))
        .expect("an endless range");
    Keyboard {
        id,
        name: keys.name.clone(),
        port_name: keys.name.clone(),
        address: number,
    }
}

/// The groups of `ports`, in the order their first port came.
fn groups<'a>(ports: impl Iterator<Item = &'a Port>) -> Vec<Group> {
    let mut groups: Vec<Group> = Vec::new();
    for group in ports.map(Port::group) {
        if !groups.contains(&group) {
            groups.push(group);
        }
    }
    groups
}

/// The keyboards `ports` make, as if every wanted port were open, in the order their first
/// port is listed.
pub(crate) fn keyboards(ports: Vec<PortFacts>, options: &MidiOptions) -> Vec<Keyboard> {
    let ports: Vec<Port> = ports
        .into_iter()
        .map(|facts| Port {
            facts,
            state: State::Open,
        })
        .collect();
    let mut found: Vec<Keyboard> = Vec::new();
    for group in groups(ports.iter()) {
        let of_group = ports.iter().filter(|p| p.group() == group);
        if let Some(made) = made(of_group, options, |_| true) {
            let k = keyboard(made.keys, found.iter());
            found.push(k);
        }
    }
    found
}

pub(crate) struct Book {
    options: MidiOptions,
    /// In the order the OS told of them.
    ports: Vec<Port>,
    /// In the order they were told as added.
    active: Vec<Active>,
    /// The OS has told of every port that was there at the start.
    counted: bool,
    ready: bool,
}

impl Book {
    pub(crate) fn new(options: MidiOptions) -> Book {
        Book {
            options,
            ports: Vec::new(),
            active: Vec::new(),
            counted: false,
            ready: false,
        }
    }

    pub(crate) fn is_ready(&self) -> bool {
        self.ready
    }

    /// The OS tells of a port: one that came, or one it told of before.
    pub(crate) fn found(&mut self, facts: PortFacts, out: &mut Vec<Do>) {
        let wanted = wanted(&facts.name, &self.options);
        let before = match self.ports.iter().position(|p| p.facts.id == facts.id) {
            Some(i) => {
                let old = self.ports[i].group();
                self.ports[i].facts = facts;
                Some((i, old))
            }
            None => {
                self.ports.push(Port {
                    facts,
                    state: State::No,
                });
                None
            }
        };
        let i = before.as_ref().map_or(self.ports.len() - 1, |(i, _)| *i);
        let port = &mut self.ports[i];
        match (port.state, wanted) {
            (State::No | State::Failed | State::Gone, true) => {
                port.state = State::Opening;
                out.push(Do::Open(port.facts.id.clone()));
            }
            (State::Opening | State::Open, false) => {
                port.state = State::No;
                out.push(Do::Close(port.facts.id.clone()));
            }
            (State::Failed | State::Gone, false) => port.state = State::No,
            _ => {}
        }
        let group = self.ports[i].group();
        if let Some((_, old)) = before
            && old != group
        {
            self.forget_when_all_gone(&old);
            self.sync(&old, out);
        }
        self.sync(&group, out);
        self.ready_when_counted(out);
    }

    /// The OS tells of a change to a port it told of: one that could not be opened is tried
    /// again.
    pub(crate) fn updated(&mut self, id: &str, out: &mut Vec<Do>) {
        if let Some(port) = self.ports.iter_mut().find(|p| p.facts.id == id)
            && port.state == State::Failed
        {
            port.state = State::Opening;
            out.push(Do::Open(port.facts.id.clone()));
        }
    }

    /// The port is not there any more.
    pub(crate) fn gone(&mut self, id: &str, out: &mut Vec<Do>) {
        let Some(port) = self.ports.iter_mut().find(|p| p.facts.id == id) else {
            return;
        };
        match port.state {
            State::Gone => return,
            State::Opening | State::Open => out.push(Do::Close(port.facts.id.clone())),
            State::No | State::Failed => {}
        }
        port.state = State::Gone;
        let group = port.group();
        self.forget_when_all_gone(&group);
        self.sync(&group, out);
        self.ready_when_counted(out);
    }

    /// Forgets the ports of `group` when none of them is there any more.
    fn forget_when_all_gone(&mut self, group: &Group) {
        if (self.ports.iter()).all(|p| &p.group() != group || p.state == State::Gone) {
            self.ports.retain(|p| &p.group() != group);
        }
    }

    /// How the opening asked for by [`Do::Open`] went. Not called for an opening given up by
    /// [`Do::Close`].
    pub(crate) fn opened(&mut self, id: &str, ok: bool, out: &mut Vec<Do>) {
        let Some(port) = self.ports.iter_mut().find(|p| p.facts.id == id) else {
            return;
        };
        if port.state != State::Opening {
            return;
        }
        port.state = if ok { State::Open } else { State::Failed };
        let group = port.group();
        self.sync(&group, out);
        self.ready_when_counted(out);
    }

    /// The OS has told of every port that was there at the start. `Ready` follows once their
    /// openings are done.
    pub(crate) fn counted(&mut self, out: &mut Vec<Do>) {
        self.counted = true;
        self.ready_when_counted(out);
    }

    /// `Ready` now, whatever openings are still going on: what opens later comes as plugged
    /// in.
    pub(crate) fn ready_now(&mut self, out: &mut Vec<Do>) {
        if self.ready {
            return;
        }
        self.ready = true;
        for group in groups(self.ports.iter()) {
            self.sync(&group, out);
        }
        out.push(Do::Tell(MidiMessage::Ready));
    }

    /// Where a key read on the port of `id` goes; `None`: nowhere.
    pub(crate) fn route(&self, id: &str) -> Option<Route<'_>> {
        self.active.iter().find_map(|a| {
            if a.keys == id {
                Some(Route::Keys(&a.keyboard.id))
            } else if a.buttons.iter().any(|b| b == id) {
                Some(Route::Buttons(&a.keyboard.id))
            } else {
                None
            }
        })
    }

    /// The names of the keyboards whose key port could not be opened, in the order their
    /// first port came.
    pub(crate) fn unopened(&self) -> Vec<String> {
        groups(self.ports.iter())
            .into_iter()
            .filter_map(|group| {
                let mut ports: Vec<&Port> = (self.ports.iter())
                    .filter(|p| p.group() == group && wanted(&p.facts.name, &self.options))
                    .collect();
                ports.sort_by(|a, b| a.facts.id.cmp(&b.facts.id));
                let keys = ports.first()?;
                (keys.state == State::Failed).then(|| keys.facts.name.clone())
            })
            .collect()
    }

    /// The devices ([`PortFacts::device`]) of the keyboards told as added.
    pub(crate) fn heard(&self) -> Vec<&str> {
        (self.active.iter())
            .filter_map(|a| match &a.group {
                Group::Device(device) => Some(device.as_str()),
                Group::Alone(_) => None,
            })
            .collect()
    }

    fn ready_when_counted(&mut self, out: &mut Vec<Do>) {
        if self.counted && !self.ports.iter().any(|p| p.state == State::Opening) {
            self.ready_now(out);
        }
    }

    /// Makes `active` match what the ports of `group` make now. Before `Ready` nothing is told:
    /// [`Book::ready_now`] tells every keyboard at once.
    fn sync(&mut self, group: &Group, out: &mut Vec<Do>) {
        if !self.ready {
            return;
        }
        let have = self.active.iter().position(|a| &a.group == group);
        let of_group = self.ports.iter().filter(|p| &p.group() == group);
        let want = made(of_group, &self.options, |p| p.state == State::Open);
        if let (Some(i), Some(w)) = (have, &want) {
            let a = &mut self.active[i];
            if a.keys == w.keys.id && a.keyboard.name == w.keys.name {
                a.buttons.clone_from(&w.buttons);
                return;
            }
        }
        let want = want.map(|w| (w.keys.clone(), w.buttons));
        if let Some(i) = have {
            let old = self.active.remove(i);
            out.push(Do::Tell(MidiMessage::Removed {
                id: old.keyboard.id,
            }));
        }
        if let Some((keys, buttons)) = want {
            let k = keyboard(&keys, self.active.iter().map(|a| &a.keyboard));
            self.active.push(Active {
                keyboard: k.clone(),
                group: group.clone(),
                keys: keys.id,
                buttons,
            });
            out.push(Do::Tell(MidiMessage::Added(k)));
        }
    }
}

#[cfg(test)]
mod tests;
