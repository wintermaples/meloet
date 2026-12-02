//! Grooves: 「型」 of the quantize panel, 「ノリを取り出す」 and 「ノリの親」.
//! What a groove is and how a quantize uses it: `meloet_model::groove`,
//! `meloet_model::quantize`.
//!
//! The model does not hear audio. Where a vocal clip is the source (a groove taken out of
//! one, a parent track with vocal clips), the intent waits here as a [`Job`] until the onsets
//! of the takes it needs are found (`crate::onsets`, through the book of `play/warp.rs`), and
//! is then done as one step. A job names its take by id: when that take is not the shown one
//! any more, or the song may not change, it is dropped and nothing happens.

use std::sync::Arc;

use meloet_model::groove::{self, GrooveError, MAX_GROOVES};
use meloet_model::song::Clip;
use meloet_model::{
    AudioTake, BuiltinGroove, ClipId, GrooveChoice as Choice, GrooveId, TakeId, TrackId, quantize,
};
use meloet_protocol::{GrooveChoice, GrooveRefused, GrooveView, GroovesView, StatusMessage};

use super::warp::OnsetsOf;
use super::{Play, indexes};
use crate::onsets::Onsets;
use crate::state::Effect;

/// An intent that waits for onsets.
#[derive(Debug, Clone, PartialEq)]
enum Job {
    /// `NotesCommand::ExtractGroove` of a vocal clip that showed `take`.
    Extract { clip: ClipId, take: TakeId },
    /// `NotesCommand::Quantize` toward a parent with vocal clips.
    Quantize { take: u32, picked: Vec<u32> },
}

#[derive(Debug, Default)]
pub(super) struct GrooveWork {
    job: Option<Job>,
    /// The onsets found for the job so far, by the take they are of; `None`: its audio does
    /// not read. Kept here because the warp book keeps only the last few.
    have: Vec<(TakeId, Option<Arc<Onsets>>)>,
    notice: Option<StatusMessage>,
}

impl Play {
    /// `PianoRollView::grooves`.
    pub fn grooves_view(&self) -> GroovesView {
        let q = self.song.session.roll.quantize;
        let doc = self.doc();
        GroovesView {
            choice: match self.usable(q.groove) {
                Choice::Grid => GrooveChoice::Grid,
                Choice::Builtin(b) => GrooveChoice::Builtin {
                    id: b.id().to_owned(),
                },
                Choice::Stored(id) => GrooveChoice::Stored { id: id.0 },
                Choice::Parent => GrooveChoice::Parent,
            },
            velocity: q.groove_velocity,
            builtin: BuiltinGroove::all().map(|b| b.id().to_owned()).collect(),
            stored: (doc.grooves.stored.iter())
                .map(|g| GrooveView {
                    id: g.id.0,
                    name: g.name.clone(),
                })
                .collect(),
            parent: doc.groove_parent().map(|t| t.0),
        }
    }

    /// `choice`, or the grid when the song does not have what it names.
    fn usable(&self, choice: Choice) -> Choice {
        let doc = self.doc();
        match choice {
            Choice::Stored(id) if doc.grooves.get(id).is_none() => Choice::Grid,
            Choice::Parent if doc.groove_parent().is_none() => Choice::Grid,
            c => c,
        }
    }

    /// `NotesCommand::SetGroove`.
    pub fn set_groove(&mut self, choice: GrooveChoice, velocity: bool) {
        let choice = match choice {
            GrooveChoice::Grid => Some(Choice::Grid),
            GrooveChoice::Builtin { id } => BuiltinGroove::from_id(&id).map(Choice::Builtin),
            GrooveChoice::Stored { id } => Some(Choice::Stored(GrooveId(id))),
            GrooveChoice::Parent => Some(Choice::Parent),
        };
        let Some(choice) = choice.filter(|&c| self.usable(c) == c) else {
            return;
        };
        let q = &mut self.song.session.roll.quantize;
        *q = q.with_groove(choice, velocity);
    }

    /// `NotesCommand::SetGrooveParent`.
    pub fn set_groove_parent(&mut self, track: Option<u32>, effects: &mut Vec<Effect>) {
        if self.busy() {
            return;
        }
        if let Ok(e) = groove::set_groove_parent(self.doc(), track.map(TrackId)) {
            self.apply(e, effects);
        }
    }

    /// `NotesCommand::DeleteGroove`.
    pub fn delete_groove(&mut self, id: u32, effects: &mut Vec<Effect>) {
        if self.busy() {
            return;
        }
        if let Ok(e) = groove::delete_groove(self.doc(), GrooveId(id)) {
            self.apply(e, effects);
        }
    }

    /// `NotesCommand::ExtractGroove`. A keys clip is done at once; a vocal clip waits for its
    /// onsets ([`Play::groove_follow`]).
    pub fn extract_groove(&mut self, clip: u32, effects: &mut Vec<Effect>) {
        if self.busy() {
            return;
        }
        let Some((_, c)) = self.doc().clip(ClipId(clip)) else {
            return;
        };
        match c.active_audio() {
            None => self.keep_groove(c.id, &[], effects),
            Some(shown) => {
                let take = shown.take.id;
                self.groove_job(Job::Extract { clip: c.id, take });
            }
        }
    }

    fn groove_job(&mut self, job: Job) {
        self.groove.job = Some(job);
        self.groove.have.clear();
    }

    /// The name a groove taken out of `clip` gets: the clip's (the track's when it has none),
    /// with a number when a kept groove has that name.
    fn groove_name(&self, clip: ClipId) -> Option<String> {
        let (track, c) = self.doc().clip(clip)?;
        let base = match c.name.trim() {
            "" => track.name.trim(),
            name => name,
        };
        let taken = |name: &str| self.doc().grooves.stored.iter().any(|g| g.name == name);
        if !taken(base) {
            return Some(base.to_owned());
        }
        (2..=MAX_GROOVES + 1)
            .map(|n| format!("{base} {n}"))
            .find(|name| !taken(name))
    }

    /// Keeps the groove of `clip` (its `onsets` when it is a vocal clip) as one step, makes
    /// it the chosen 「型」, and says how it went.
    fn keep_groove(&mut self, clip: ClipId, onsets: &[u64], effects: &mut Vec<Effect>) {
        let Some(name) = self.groove_name(clip) else {
            return;
        };
        let grid = self.song.session.roll.quantize.grid;
        let refused = |why| Some(StatusMessage::GrooveNotTaken { why });
        match groove::extract_groove(self.doc(), clip, grid, &name, onsets) {
            Ok((e, id)) => {
                self.apply(e, effects);
                // A frozen track does not refuse this, but whatever does: say nothing then.
                if let Some(kept) = self.doc().grooves.get(id) {
                    let name = kept.name.clone();
                    let q = &mut self.song.session.roll.quantize;
                    *q = q.with_groove(Choice::Stored(id), q.groove_velocity);
                    self.groove.notice = Some(StatusMessage::GrooveTaken { name });
                }
            }
            Err(GrooveError::NoHits | GrooveError::TooFine) => {
                self.groove.notice = refused(GrooveRefused::NoHits);
            }
            Err(GrooveError::TooMany) => self.groove.notice = refused(GrooveRefused::Full),
            Err(_) => {}
        }
    }

    /// The vocal clips of 「ノリの親」 whose sounds a quantize of `clip` can reach (the clip's
    /// range and one step of the grid around it); none when the settings do not follow the
    /// parent, or `clip` is on the parent track.
    fn parent_vocals(&self, clip: ClipId) -> Vec<Arc<Clip>> {
        let q = self.song.session.roll.quantize;
        let doc = self.doc();
        let (Choice::Parent, Some(parent), Some((own, c))) =
            (q.groove, doc.groove_parent(), doc.clip(clip))
        else {
            return Vec::new();
        };
        if own.id == parent {
            return Vec::new();
        }
        let reach = q.grid.ticks(self.map().meter_at(c.start).meter);
        let (from, to) = (c.start.saturating_sub(reach), c.end.saturating_add(reach));
        (doc.track(parent).into_iter())
            .flat_map(|t| t.clips.iter())
            .filter(|p| p.active_audio().is_some() && p.start < to && from < p.end)
            .cloned()
            .collect()
    }

    /// Q and "かけなおす", with the settings of the quantize panel. Returns the notice to show;
    /// a quantize that first has to hear the parent's audio says it later
    /// ([`Play::take_groove_notice`]).
    pub fn quantize(
        &mut self,
        take: u32,
        picked: &[u32],
        effects: &mut Vec<Effect>,
    ) -> Option<StatusMessage> {
        let clip = self.aimed(take)?;
        if !self.parent_vocals(clip).is_empty() {
            let picked = picked.to_vec();
            self.groove_job(Job::Quantize { take, picked });
            return None;
        }
        self.quantize_hearing(clip, picked, &[], effects)
    }

    fn quantize_hearing(
        &mut self,
        clip: ClipId,
        picked: &[u32],
        parent_audio: &[u64],
        effects: &mut Vec<Effect>,
    ) -> Option<StatusMessage> {
        let settings = self.song.session.roll.quantize;
        let (edited, count) =
            quantize::quantize_hearing(self.doc(), clip, &indexes(picked), settings, parent_audio)
                .ok()?;
        self.apply_notes(Ok(edited), effects);
        Some(StatusMessage::Quantized {
            division: settings.grid.division(),
            triplet: settings.grid.triplet,
            strength: settings.strength(),
            count: count as u32,
        })
    }

    /// The onsets of the shown take of `c` for the job: from what was found already, else
    /// asked for.
    fn job_onsets(&mut self, c: &Clip, effects: &mut Vec<Effect>) -> OnsetsOf {
        let Some(shown) = c.active_audio() else {
            return OnsetsOf::Unreadable;
        };
        let take: Arc<AudioTake> = shown.take.clone();
        if let Some((_, had)) = self.groove.have.iter().find(|(id, _)| *id == take.id) {
            return match had {
                Some(o) => OnsetsOf::Here(o.clone()),
                None => OnsetsOf::Unreadable,
            };
        }
        let found = self.onsets_for(&take, effects);
        match &found {
            OnsetsOf::Here(o) => self.groove.have.push((take.id, Some(o.clone()))),
            OnsetsOf::Unreadable => self.groove.have.push((take.id, None)),
            OnsetsOf::Waiting => {}
        }
        found
    }

    /// After every input: a 「型」 that names something the song no longer has is the grid
    /// again, and the waiting job is done when the onsets it needs are here.
    pub fn groove_follow(&mut self, effects: &mut Vec<Effect>) {
        let q = self.song.session.roll.quantize;
        if self.usable(q.groove) != q.groove {
            self.song.session.roll.quantize = q.with_groove(Choice::Grid, q.groove_velocity);
        }
        let Some(job) = self.groove.job.clone() else {
            return;
        };
        // What the job needs to hear; `None`: what it named is gone, or the song may not
        // change now.
        let needs: Option<Vec<Arc<Clip>>> = match &job {
            _ if self.busy() => None,
            Job::Extract { clip, take } => (self.doc().clip(*clip))
                .filter(|(_, c)| c.active_audio().is_some_and(|a| a.take.id == *take))
                .map(|(_, c)| vec![c.clone()]),
            Job::Quantize { take, .. } => self.aimed(*take).map(|c| self.parent_vocals(c)),
        };
        let Some(needs) = needs else {
            self.groove.job = None;
            self.groove.have.clear();
            return;
        };
        let map = self.map();
        let mut ticks = Vec::new();
        let mut unreadable = false;
        for c in &needs {
            match self.job_onsets(c, effects) {
                OnsetsOf::Waiting => return,
                OnsetsOf::Unreadable => unreadable = true,
                OnsetsOf::Here(o) => ticks.extend(super::warp::onset_ticks(&map, c, &o)),
            }
        }
        self.groove.job = None;
        self.groove.have.clear();
        match job {
            Job::Extract { .. } if unreadable => {
                self.groove.notice = Some(StatusMessage::GrooveNotTaken {
                    why: GrooveRefused::Unreadable,
                });
            }
            Job::Extract { clip, .. } => self.keep_groove(clip, &ticks, effects),
            // A parent clip that does not read is silent: nothing follows it.
            Job::Quantize { take, picked } => {
                if let Some(clip) = self.aimed(take) {
                    let said = self.quantize_hearing(clip, &picked, &ticks, effects);
                    self.groove.notice = said.or(self.groove.notice.take());
                }
            }
        }
    }

    /// What the status line is to say of a groove, once.
    pub fn take_groove_notice(&mut self) -> Option<StatusMessage> {
        self.groove.notice.take()
    }
}

#[cfg(test)]
mod tests;
