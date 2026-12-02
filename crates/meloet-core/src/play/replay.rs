//! 「弾き直し」: what is played over a keys clip replaces only the old notes it
//! replays (`meloet_model::record::replay` has the rule).
//!
//! Three ways in, one rule: a recording with 「弾き直し」 on (each pass of a loop, as with
//! 「重ねる」), 「さっきのを、弾き直しとして入れる」 for what was played along with the song
//! without recording ([`Play::replay_played`]), and 「さっきのを残す」 while 「弾き直し」 is
//! on. The notes that go are said before they do: [`Play::replay_view`] for what was played,
//! [`Play::replay_going`] while recording.

use std::collections::HashMap;

use meloet_model::edit::{Edit, EditError, NewTake, RecordingAdded};
use meloet_model::record::replay::{Heard, replaced_in};
use meloet_model::record::{overdub_recording, replay_recording};
use meloet_model::song::{Clip, Doc, Track};
use meloet_model::{InstrumentGroup, StepKind, TrackId};
use meloet_protocol::{ReplayGoing, ReplayNote, ReplayView, StatusMessage};

use super::Play;
use crate::state::Effect;

/// One take on top of what the clips of `track` there hold: as 「重ねる」, or with `replay`
/// (whether the track plays a kit) as 「弾き直し」.
pub(super) fn layer(
    doc: &Doc,
    track: TrackId,
    take: NewTake,
    replay: Option<bool>,
) -> Result<(Edit, RecordingAdded), EditError> {
    match replay {
        Some(drums) => replay_recording(doc, track, take, drums),
        None => overdub_recording(doc, track, take),
    }
}

/// The passes of a recording, each on top of the one before: one edit. Its step is a
/// `Replay` when any pass replayed into a clip.
pub(super) fn layer_takes(
    base: &Doc,
    track: TrackId,
    takes: Vec<NewTake>,
    replay: Option<bool>,
) -> Result<(Edit, RecordingAdded), EditError> {
    let mut done: Option<(Edit, RecordingAdded)> = None;
    let mut replayed = false;
    for take in takes {
        let on = done.as_ref().map_or(base, |(e, _)| &e.doc);
        if let Ok(d) = layer(on, track, take, replay) {
            replayed |= matches!(d.0.step, StepKind::Replay { .. });
            done = Some(d);
        }
    }
    let (mut edit, added) = done.ok_or(EditError::NoTakes)?;
    if replayed {
        edit.step = StepKind::Replay {
            track,
            clip: added.clip,
        };
    }
    Ok((edit, added))
}

/// A note as it sounds: where it starts in the song, its length, key and velocity.
type Sounding = (i64, u64, u8, u8);

/// The notes the shown takes of the track's keys clips sound.
fn sounding(track: &Track) -> impl Iterator<Item = Sounding> + '_ {
    (track.clips.iter())
        .filter(|c| c.is_keys())
        .flat_map(|c| sounding_in(c).map(|(_, n)| n))
}

/// The notes of the clip's shown take that start inside it, with their index in the take.
fn sounding_in(clip: &Clip) -> impl Iterator<Item = (usize, Sounding)> + '_ {
    let shown = clip.active_take();
    let zero = clip.zero(shown);
    (shown.take.notes.iter().enumerate())
        .filter(|(_, n)| clip.holds(n.start))
        .map(move |(i, n)| (i, (zero + n.start as i64, n.length, n.key, n.velocity)))
}

/// What turns `before` into `after` for the eyes: the notes of `clip`'s shown take that are
/// not in `after` any more, and the notes of `after` that `before` did not have.
fn diff(before: &Track, after: &Track, clip: &Clip) -> ReplayView {
    let count = |notes: &mut dyn Iterator<Item = Sounding>| {
        let mut held: HashMap<Sounding, u32> = HashMap::new();
        notes.for_each(|n| *held.entry(n).or_default() += 1);
        held
    };
    let take_one = |held: &mut HashMap<Sounding, u32>, n: &Sounding| match held.get_mut(n) {
        Some(left) if *left > 0 => {
            *left -= 1;
            true
        }
        _ => false,
    };
    let mut left = count(&mut sounding(after));
    let goes = sounding_in(clip)
        .filter(|(_, n)| !take_one(&mut left, n))
        .map(|(i, _)| i as u32)
        .collect();
    let mut had = count(&mut sounding(before));
    let mut comes: Vec<ReplayNote> = sounding(after)
        .filter(|n| !take_one(&mut had, n))
        .map(|(start, length, key, velocity)| ReplayNote {
            start: start.max(0) as u64,
            length,
            key,
            velocity,
        })
        .collect();
    comes.sort_by_key(|n| (n.start, n.key));
    ReplayView { goes, comes }
}

impl Play {
    pub fn replay(&self) -> bool {
        self.replay
    }

    /// 「弾き直し」 (`TransportCommand::SetReplay`): as [`Play::set_overdub`], takes effect at the
    /// next pass of a loop recording going on, else at the next recording. Returns whether
    /// 「重ねる」 went off with it.
    pub fn set_replay(&mut self, on: bool) -> bool {
        self.replay = on;
        on && std::mem::take(&mut self.overdub)
    }

    /// Whether the track shows as a kit: a drum sound, or a plugin that names its keys.
    pub(super) fn is_kit(&self, track: TrackId) -> bool {
        (self.doc().track(track)).is_some_and(|t| t.instrument.group() == InstrumentGroup::Drums)
            || self.instrument_key_names(track).is_some()
    }

    pub(super) fn kit_tracks(&self) -> Vec<TrackId> {
        (self.doc().tracks.iter().map(|t| t.id))
            .filter(|&t| self.is_kit(t))
            .collect()
    }

    /// `ReplayModeView::can_put_played`.
    pub(super) fn can_replay_played(&self) -> bool {
        !self.busy() && (self.recent.played_along(self.song.keys_target())).is_some()
    }

    /// 「さっきのを、弾き直しとして入れる」 (`TransportCommand::ReplayPlayed`): what was played along
    /// with the song goes in as a recording with 「弾き直し」 on does, and is forgotten.
    /// What was played while the song stood still has no place of its own to replace at, and
    /// stays for 「さっきのを残す」.
    pub fn replay_played(&mut self, effects: &mut Vec<Effect>) -> Option<StatusMessage> {
        if self.busy() {
            return None;
        }
        self.recent_follow_target();
        if !self.can_replay_played() {
            return Some(StatusMessage::NothingToKeep);
        }
        self.keep_played_as(true, effects)
    }

    /// `PianoRollView::replay`: what [`Play::replay_played`] would do to the clip shown,
    /// once the phrase is over.
    pub(super) fn replay_view(&self) -> Option<ReplayView> {
        let track = self.song.keys_target()?;
        if self.busy() || self.recent.played_along(Some(track)) != Some(true) {
            return None;
        }
        let (on, clip) = self.doc().clip(self.piano_roll?)?;
        if on.id != track || !clip.is_keys() {
            return None;
        }
        let recorded = self.recent_recorded()?;
        let replay = Some(self.is_kit(track));
        let (edit, _) = layer_takes(self.doc(), track, recorded.takes, replay).ok()?;
        let view = diff(on, edit.doc.track(track)?, clip);
        // Played somewhere else on the track: nothing to show on this clip.
        let here = |n: &ReplayNote| (clip.start..clip.end).contains(&n.start);
        (!view.goes.is_empty() || view.comes.iter().any(here)).then_some(view)
    }

    /// While recording with 「弾き直し」: says which notes of the clip shown the keys of
    /// this pass replace so far, when that changed.
    pub(super) fn replay_going(&mut self, effects: &mut Vec<Effect>) {
        let Some(rec) = self.rec.as_ref().filter(|r| r.replay) else {
            return;
        };
        let shown = (self.piano_roll)
            .and_then(|c| self.doc().clip(c))
            .filter(|(t, c)| Some(t.id) == rec.track && c.is_keys());
        let Some((track, clip)) = shown else {
            return;
        };
        let played: Vec<Heard> = (rec.live.iter())
            .filter(|n| n.lap == rec.live_lap)
            .map(|n| Heard {
                start: n.start as i64,
                end: (n.start + n.length.unwrap_or(1)) as i64,
                key: n.key,
            })
            .collect();
        let gone = replaced_in(clip, &played, self.is_kit(track.id));
        let going = ReplayGoing {
            recording: rec.id,
            take: clip.active_take_id().0,
            notes: gone.goes.into_iter().map(|i| i as u32).collect(),
        };
        if rec.going.as_ref() == Some(&going) || (rec.going.is_none() && going.notes.is_empty()) {
            return;
        }
        effects.push(Effect::ReplayGoing(going.clone()));
        self.rec.as_mut().expect("there").going = Some(going);
    }
}

#[cfg(test)]
mod tests;
