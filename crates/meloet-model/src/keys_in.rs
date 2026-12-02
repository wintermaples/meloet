//! Round 14 R1: the keys tracks that record together, and the keyboard each one takes.

use std::collections::{BTreeMap, BTreeSet};

use crate::TrackId;
use crate::song::Song;

/// At most this many keys tracks have their ● set by hand.
pub const MAX_ARMED_KEYS: usize = 8;

/// Part of the `Session`: changing it is no step.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct KeysIn {
    /// The keys tracks whose ● was set by hand. While none is, the ● is on the keys target
    /// and moves with it (spec 3, 12-A). Not saved.
    pub armed: BTreeSet<TrackId>,
    /// The keyboard a keys track takes, by `Keyboard::id` of `meloet-midi`; a track not in
    /// here takes every keyboard. Saved with the song. A track deleted keeps its entry, so
    /// that undo brings the track back with it.
    pub from: BTreeMap<TrackId, String>,
}

/// Where the keys of a recording go.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct KeysArmed {
    /// The keys target, when it records.
    pub target: Option<TrackId>,
    /// The other keys tracks that record, in the order of the tracks. They sound what their
    /// keyboard plays also while nothing is recorded.
    pub also: Vec<TrackId>,
}

/// [`Song::toggle_keys_arm`] did not turn a ● on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeysArmError {
    NotKeys,
    /// [`MAX_ARMED_KEYS`] tracks have it already.
    TooMany,
}

impl Song {
    fn is_keys(&self, id: TrackId) -> bool {
        self.doc.track(id).is_some_and(|t| !t.kind.is_vocal())
    }

    /// The keys tracks of the song whose ● was set by hand, in the order of the tracks.
    pub fn armed_keys(&self) -> Vec<TrackId> {
        let armed = &self.session.keys_in.armed;
        (self.doc.tracks.iter())
            .filter(|t| !t.kind.is_vocal() && armed.contains(&t.id))
            .map(|t| t.id)
            .collect()
    }

    /// Where the keys of a recording go. With no ● set by hand, to the keys target alone.
    /// With some, to those tracks only: the keys target still sounds what is played, and
    /// records only when it is one of them.
    pub fn keys_armed(&self) -> KeysArmed {
        let target = self.keys_target();
        let armed = self.armed_keys();
        if armed.is_empty() {
            // round 14 X2: a keys target that sounds outside plays while a vocal track
            // records that sound back; its ● set by hand records its keys too.
            let outside = |t: &TrackId| {
                self.doc
                    .track(*t)
                    .is_some_and(|t| matches!(t.instrument, crate::InstrumentRef::Outside(_)))
            };
            let target = target.filter(|t| !(outside(t) && !self.session.armed_vocals.is_empty()));
            return KeysArmed {
                target,
                also: Vec::new(),
            };
        }
        KeysArmed {
            target: target.filter(|t| armed.contains(t)),
            also: (armed.into_iter()).filter(|t| Some(*t) != target).collect(),
        }
    }

    /// Whether the ● of a keys track is lit.
    pub fn keys_armed_on(&self, track: TrackId) -> bool {
        let armed = self.keys_armed();
        armed.target == Some(track) || armed.also.contains(&track)
    }

    /// Sets or takes away the ● of a keys track by hand. The first one set also keeps the
    /// ● of the keys target, which had it until then. Returns whether the track has it now.
    pub fn toggle_keys_arm(&mut self, track: TrackId) -> Result<bool, KeysArmError> {
        if !self.is_keys(track) {
            return Err(KeysArmError::NotKeys);
        }
        let mut armed: BTreeSet<TrackId> = self.armed_keys().into_iter().collect();
        if armed.is_empty() {
            armed.extend(self.keys_target());
            armed.insert(track);
        } else if !armed.remove(&track) {
            if armed.len() >= MAX_ARMED_KEYS {
                return Err(KeysArmError::TooMany);
            }
            armed.insert(track);
        }
        let on = armed.contains(&track);
        self.session.keys_in.armed = armed;
        Ok(on)
    }

    /// The keyboard `track` takes; `None`: every keyboard.
    pub fn keys_from(&self, track: TrackId) -> Option<&str> {
        self.session.keys_in.from.get(&track).map(String::as_str)
    }

    /// Returns whether it changed.
    pub fn set_keys_from(&mut self, track: TrackId, keyboard: Option<String>) -> bool {
        if !self.is_keys(track) {
            return false;
        }
        let from = &mut self.session.keys_in.from;
        let keyboard = keyboard.filter(|k| !k.is_empty());
        if from.get(&track) == keyboard.as_ref() {
            return false;
        }
        match keyboard {
            Some(k) => from.insert(track, k),
            None => from.remove(&track),
        };
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit;

    fn song(tracks: usize) -> Song {
        let mut song = Song::new_default();
        let piano = crate::InstrumentRef::GRAND_PIANO;
        for _ in 1..tracks {
            let (e, _) = edit::add_track(&song.doc, None, piano.clone(), crate::Language::Ja)
                .expect("added");
            song.doc = e.doc;
        }
        song
    }

    fn ids(song: &Song) -> Vec<TrackId> {
        song.doc.tracks.iter().map(|t| t.id).collect()
    }

    #[test]
    fn with_no_arm_set_by_hand_the_keys_target_records_alone() {
        let mut s = song(3);
        let t = ids(&s);
        assert_eq!(s.keys_armed().target, Some(t[0]));
        assert!(s.keys_armed().also.is_empty());
        s.session.play_target = Some(t[2]);
        assert_eq!(s.keys_armed().target, Some(t[2]));
        assert!(s.keys_armed_on(t[2]) && !s.keys_armed_on(t[0]));
    }

    #[test]
    fn the_first_arm_set_by_hand_keeps_the_one_of_the_keys_target() {
        let mut s = song(3);
        let t = ids(&s);
        assert_eq!(s.toggle_keys_arm(t[2]), Ok(true));
        let armed = s.keys_armed();
        assert_eq!((armed.target, armed.also), (Some(t[0]), vec![t[2]]));
        // Selecting another track moves no arm: the keys target sounds, and is not recorded.
        s.session.play_target = Some(t[1]);
        let armed = s.keys_armed();
        assert_eq!((armed.target, armed.also), (None, vec![t[0], t[2]]));
        assert!(!s.keys_armed_on(t[1]));
        s.session.play_target = Some(t[2]);
        let armed = s.keys_armed();
        assert_eq!((armed.target, armed.also), (Some(t[2]), vec![t[0]]));
    }

    #[test]
    fn the_last_arm_taken_away_gives_it_back_to_the_keys_target() {
        let mut s = song(2);
        let t = ids(&s);
        assert_eq!(s.toggle_keys_arm(t[0]), Ok(true), "the target's own, kept");
        assert_eq!(s.armed_keys(), [t[0]]);
        assert_eq!(s.toggle_keys_arm(t[1]), Ok(true));
        assert_eq!(s.toggle_keys_arm(t[0]), Ok(false));
        assert_eq!(s.toggle_keys_arm(t[1]), Ok(false));
        assert!(s.session.keys_in.armed.is_empty());
        assert_eq!(s.keys_armed().target, Some(t[0]));
    }

    #[test]
    fn a_vocal_track_a_gone_track_and_a_ninth_one_are_not_armed() {
        let mut s = song(MAX_ARMED_KEYS + 1);
        let (e, vocal) = edit::add_vocal_track(&s.doc, None, crate::Language::Ja).expect("added");
        s.doc = e.doc;
        assert_eq!(s.toggle_keys_arm(vocal), Err(KeysArmError::NotKeys));
        assert_eq!(s.toggle_keys_arm(TrackId(999)), Err(KeysArmError::NotKeys));
        let t = ids(&s);
        for &id in &t[1..MAX_ARMED_KEYS] {
            assert_eq!(s.toggle_keys_arm(id), Ok(true));
        }
        assert_eq!(s.armed_keys().len(), MAX_ARMED_KEYS);
        assert_eq!(
            s.toggle_keys_arm(t[MAX_ARMED_KEYS]),
            Err(KeysArmError::TooMany)
        );
        // An id left in the set by a track that is gone does not count.
        s.session.keys_in.armed.insert(TrackId(999));
        assert_eq!(s.armed_keys().len(), MAX_ARMED_KEYS);
    }

    #[test]
    fn a_keys_track_takes_every_keyboard_until_one_is_chosen() {
        let mut s = song(1);
        let t = ids(&s)[0];
        assert_eq!(s.keys_from(t), None);
        assert!(s.set_keys_from(t, Some("Keystation:MIDI 1".into())));
        assert!(!s.set_keys_from(t, Some("Keystation:MIDI 1".into())));
        assert_eq!(s.keys_from(t), Some("Keystation:MIDI 1"));
        assert!(s.set_keys_from(t, None));
        assert!(!s.set_keys_from(t, Some(String::new())), "all already");
        assert!(!s.set_keys_from(TrackId(999), Some("x".into())));
    }
}
