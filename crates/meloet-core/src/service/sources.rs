//! Round 14 R1: the keyboards as the numbers the engine knows them by (`MidiIn::source`), and
//! what each one holds of the pedal, the bend and the modulation, so that a recording starts
//! with what its own keyboard holds.
//!
//! The MIDI thread and the core thread both come here. The lock is held for a few
//! instructions only, and the MIDI thread takes it only for a keyboard it sees for the first
//! time and for a controller move ([`SourceCache`] holds the numbers it knows).

use std::sync::Mutex;

use meloet_engine::KeyRoutes;
use meloet_midi::MidiEvent;
use meloet_model::record::HeldControls;

use super::lock;

/// The number of the keyboards that come after 254 were seen: one that takes every keyboard
/// still takes them.
const OTHERS: u8 = u8::MAX;

const SUSTAIN: u8 = 64;
const MODULATION: u8 = 1;

#[derive(Default)]
pub(super) struct KeySources {
    /// By `meloet_midi::Keyboard::id`, in the order they were first named: number `i + 1`.
    /// Never taken out, so a keyboard keeps its number when it is plugged in again.
    seen: Mutex<Vec<(String, HeldControls)>>,
}

impl KeySources {
    /// The number of a keyboard, the same for as long as meloet runs. Never 0.
    pub(super) fn of(&self, id: &str) -> u8 {
        let mut seen = lock(&self.seen);
        let at = match seen.iter().position(|(k, _)| k == id) {
            Some(at) => at,
            None if seen.len() >= usize::from(OTHERS) - 1 => return OTHERS,
            None => {
                seen.push((id.to_owned(), HeldControls::default()));
                seen.len() - 1
            }
        };
        at as u8 + 1
    }

    /// A keyboard's event: what it holds of the controllers is remembered.
    pub(super) fn saw(&self, source: u8, event: MidiEvent) {
        let (sustain, modulation, bend) = match event {
            MidiEvent::Control {
                controller: SUSTAIN,
                value,
            } => (Some(value), None, None),
            MidiEvent::Control {
                controller: MODULATION,
                value,
            } => (None, Some(value), None),
            MidiEvent::PitchBend { value } => (None, None, Some(value)),
            // The keys take no lock.
            _ => return,
        };
        if let Some((_, held)) = lock(&self.seen).get_mut(usize::from(source).wrapping_sub(1)) {
            held.sustain = sustain.unwrap_or(held.sustain);
            held.modulation = modulation.unwrap_or(held.modulation);
            held.bend = bend.unwrap_or(held.bend);
        }
    }

    /// The keyboard is pulled out: it holds nothing.
    pub(super) fn let_go(&self, source: u8) {
        if let Some((_, held)) = lock(&self.seen).get_mut(usize::from(source).wrapping_sub(1)) {
            *held = HeldControls::default();
        }
    }

    /// No keyboard holds anything (the MIDI thread ended).
    pub(super) fn let_go_all(&self) {
        for (_, held) in lock(&self.seen).iter_mut() {
            *held = HeldControls::default();
        }
    }

    /// What a track that takes keyboard `from` starts a recording with; `all` for one that
    /// takes every keyboard.
    pub(super) fn held(&self, from: u8, all: HeldControls) -> HeldControls {
        if from == 0 {
            return all;
        }
        let seen = lock(&self.seen);
        let held = seen.get(usize::from(from) - 1).map(|(_, held)| *held);
        held.unwrap_or_default()
    }

    /// `EngineOp::KeyRoutes` as the engine takes it.
    pub(super) fn routes(
        &self,
        target_from: Option<&str>,
        also: &[(usize, Option<String>)],
    ) -> KeyRoutes {
        let from = |keyboard: Option<&str>| keyboard.map_or(0, |k| self.of(k));
        let mut routes = KeyRoutes {
            target_from: from(target_from),
            ..KeyRoutes::default()
        };
        for (slot, (seat, keyboard)) in routes.also.iter_mut().zip(also) {
            *slot = u16::try_from(*seat)
                .ok()
                .map(|seat| (seat, from(keyboard.as_deref())));
        }
        routes
    }
}

/// The numbers the MIDI thread knows without asking.
#[derive(Default)]
pub(super) struct SourceCache {
    known: Vec<(String, u8)>,
}

impl SourceCache {
    pub(super) fn of(&mut self, sources: &KeySources, id: &str) -> u8 {
        if let Some((_, source)) = self.known.iter().find(|(k, _)| k == id) {
            return *source;
        }
        let source = sources.of(id);
        self.known.push((id.to_owned(), source));
        source
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pedal(value: u8) -> MidiEvent {
        MidiEvent::Control {
            controller: SUSTAIN,
            value,
        }
    }

    #[test]
    fn a_keyboard_keeps_its_number_and_no_number_is_0() {
        let sources = KeySources::default();
        let mut cache = SourceCache::default();
        assert_eq!(sources.of("a"), 1);
        assert_eq!(cache.of(&sources, "b"), 2);
        assert_eq!(cache.of(&sources, "a"), 1);
        assert_eq!(sources.of("b"), 2);
        for i in 0..300 {
            assert_ne!(sources.of(&format!("k{i}")), 0);
        }
        assert_eq!(sources.of("one more"), OTHERS);
        assert_eq!(sources.of("a"), 1);
    }

    #[test]
    fn a_recording_starts_with_what_its_own_keyboard_holds() {
        let sources = KeySources::default();
        let (a, b) = (sources.of("a"), sources.of("b"));
        sources.saw(a, pedal(127));
        sources.saw(b, MidiEvent::PitchBend { value: -200 });
        sources.saw(
            b,
            MidiEvent::Control {
                controller: MODULATION,
                value: 9,
            },
        );
        sources.saw(
            b,
            MidiEvent::NoteOn {
                note: 60,
                velocity: 100,
            },
        );
        let all = HeldControls {
            sustain: 127,
            bend: -200,
            modulation: 9,
        };
        assert_eq!(sources.held(0, all), all);
        let only_pedal = HeldControls {
            sustain: 127,
            ..HeldControls::default()
        };
        assert_eq!(sources.held(a, all), only_pedal);
        let b_holds = HeldControls {
            sustain: 0,
            bend: -200,
            modulation: 9,
        };
        assert_eq!(sources.held(b, all), b_holds);
        assert_eq!(sources.held(OTHERS, all), HeldControls::default());
        sources.let_go(a);
        assert_eq!(sources.held(a, all), HeldControls::default());
        assert_eq!(sources.held(b, all), b_holds);
        sources.let_go_all();
        assert_eq!(sources.held(b, all), HeldControls::default());
    }

    #[test]
    fn the_routes_name_the_keyboards_by_their_numbers() {
        let sources = KeySources::default();
        sources.of("a");
        let also = [(3, Some("b".to_owned())), (5, None), (7, Some("a".into()))];
        let routes = sources.routes(Some("b"), &also);
        assert_eq!(routes.target_from, 2);
        assert_eq!(
            routes.also[..4],
            [Some((3, 2)), Some((5, 0)), Some((7, 1)), None]
        );
        assert_eq!(sources.routes(None, &[]), KeyRoutes::default());
    }
}
