//! Mute and solo: which tracks the song plays. Mute is part of the song (a step); solo is only
//! for listening, kept in the session.

use meloet_model::edit::{self, EditError};
use meloet_model::{AutoTarget, TrackId};

use super::Play;
use crate::feed::EngineOp;
use crate::state::Effect;

impl Play {
    /// Also while counting in or recording: it does not move where the take is recorded.
    /// A lane of the mute takes the press as the mixer's controls do (docs/architecture.md
    /// 21-11): with 「● 書く」 on while the song plays, a point where it was pressed; else,
    /// when it moves the mute, the opposite of what it gives at the play line and its rest
    /// as one step.
    pub fn toggle_mute(&mut self, track: u32, effects: &mut Vec<Effect>) {
        self.press_mute(track, true, effects);
    }

    /// The AI's `set_mute`: as M, but the mute put by hand (what `get_mixer` shows) always
    /// flips, whatever a lane gives at the play line.
    pub(crate) fn ai_toggle_mute(&mut self, track: u32, effects: &mut Vec<Effect>) {
        self.press_mute(track, false, effects);
    }

    /// `heard`: the press is on what the lane makes heard, not on the mute put by hand.
    fn press_mute(&mut self, track: u32, heard: bool, effects: &mut Vec<Effect>) {
        let track = TrackId(track);
        if self.mute_pressed(track, effects) {
            return;
        }
        let edit = edit::toggle_mute(self.doc(), track);
        let key = (track.into(), AutoTarget::Mute);
        let lane = self.lane_at(key).filter(|l| l.moves());
        if let Some(lane) = lane {
            let hand = self.hand_place(key);
            let wanted = lane.value_at(self.play_line()).unwrap_or(hand) < 0.5;
            let edit = if heard && (hand >= 0.5) == wanted {
                Err(EditError::Unchanged)
            } else {
                edit
            };
            self.rest_with(key, edit, effects);
        } else if let Ok(e) = edit {
            let _made = self.apply(e, effects);
        }
    }

    pub fn toggle_solo(&mut self, track: u32) {
        let id = TrackId(track);
        if self.doc().track(id).is_none() {
            return;
        }
        let soloed = &mut self.song.session.soloed;
        if !soloed.remove(&id) {
            soloed.insert(id);
        }
    }

    pub fn is_soloed(&self, track: TrackId) -> bool {
        self.song.session.soloed.contains(&track)
    }

    /// The seats of the tracks that do not play, in order of seat. A lane of the mute that
    /// moves it takes the place of the mute put by hand; solo stays, but for the tracks only
    /// the keys hear.
    fn silent_tracks(&self) -> Vec<usize> {
        let doc = self.doc();
        let soloed = &self.song.session.soloed;
        let any_solo = doc.tracks.iter().any(|t| soloed.contains(&t.id));
        let key_only = self.key_only_tracks();
        let mut seats: Vec<usize> = doc
            .tracks
            .iter()
            .filter(|t| {
                let laned = t.lane(AutoTarget::Mute).is_some_and(|l| l.moves());
                (t.muted && !laned)
                    || self.folder_muted(t.id)
                    || (any_solo && !soloed.contains(&t.id))
            })
            .filter_map(|t| self.seats.of(t.id))
            .filter(|seat| !key_only.contains(seat))
            .collect();
        seats.sort_unstable();
        seats
    }

    pub(super) fn send_silent(&mut self, effects: &mut Vec<Effect>) {
        self.silent_sent = self.silent_tracks();
        effects.push(Effect::Engine(EngineOp::SilentTracks {
            tracks: self.silent_sent.clone(),
        }));
    }

    /// Tells the engine when the tracks that play changed (mute, solo, undo, another song).
    pub fn sync_silent(&mut self, effects: &mut Vec<Effect>) {
        if self.silent_tracks() != self.silent_sent {
            self.send_silent(effects);
        }
        if self.key_only_tracks() != self.key_only_sent {
            self.send_key_only(effects);
        }
    }

    /// The seats of the tracks only the keys hear, in order of seat: solo
    /// silences them (not mute), and a track that is heard listens to them, or to a track
    /// that listens to them. Their song plays on for the keys, so a track soloed sounds as
    /// it does in the whole song, and so does each file of 「トラックごと」.
    fn key_only_tracks(&self) -> Vec<usize> {
        let doc = self.doc();
        let soloed = &self.song.session.soloed;
        if !doc.tracks.iter().any(|t| soloed.contains(&t.id)) {
            return Vec::new();
        }
        let muted = |t: &meloet_model::Track| {
            let laned = t.lane(AutoTarget::Mute).is_some_and(|l| l.moves());
            t.muted && !laned || self.folder_muted(t.id)
        };
        // From the tracks that are heard, along what they listen to.
        let mut next: Vec<TrackId> = (doc.tracks.iter())
            .filter(|t| soloed.contains(&t.id) && !muted(t))
            .map(|t| t.id)
            .collect();
        let mut seen = next.clone();
        let mut only = Vec::new();
        while let Some(at) = next.pop() {
            let Some(t) = doc.track(at) else {
                continue;
            };
            for source in t.channel.inserts.iter().flatten().filter_map(|i| i.key) {
                if seen.contains(&source) {
                    continue;
                }
                seen.push(source);
                if let Some(s) = doc.track(source).filter(|s| !muted(s)) {
                    only.extend(self.seats.of(s.id));
                    next.push(source);
                }
            }
        }
        only.sort_unstable();
        only
    }

    pub(super) fn send_key_only(&mut self, effects: &mut Vec<Effect>) {
        self.key_only_sent = self.key_only_tracks();
        effects.push(Effect::Engine(EngineOp::KeyOnly {
            tracks: self.key_only_sent.clone(),
        }));
    }
}

#[cfg(test)]
pub(super) mod tests;
