//! A rule: a pure function of the song that a crate above core hands to the core thread
//! ([`super::AiAsk::Rule`]). It reads the song as it is when its turn comes and gives back
//! one edit, which core makes one undoable step under the conditions of every other write
//! of the AI link. It never gets the state itself, so it can break nothing an `Edit` cannot.

use std::fmt;
use std::sync::Arc;

use meloet_model::{Doc, Edit};

use super::AiRefusal;

/// What a rule may read.
#[non_exhaustive]
pub struct RuleView<'a> {
    pub doc: &'a Doc,
}

impl<'a> RuleView<'a> {
    /// The view of a song that is only `doc`, as a rule's own tests need it.
    pub fn of(doc: &'a Doc) -> RuleView<'a> {
        RuleView { doc }
    }
}

type Run = dyn Fn(&RuleView<'_>) -> Result<Edit, AiRefusal> + Send + Sync;

/// Runs on the core thread, once: it must not wait. What it has to tell besides the edit
/// (a clip made, notes left out) it keeps for its asker by itself; it is told before the
/// edit is taken, so the asker reads it only when the answer is `Done`.
///
/// Two rules are equal when they are the same function.
#[derive(Clone)]
pub struct Rule {
    name: &'static str,
    run: Arc<Run>,
}

impl Rule {
    /// `name`: what the rule does, as [`super::AiAsk::name`] says it ("write notes").
    pub fn new(
        name: &'static str,
        run: impl Fn(&RuleView<'_>) -> Result<Edit, AiRefusal> + Send + Sync + 'static,
    ) -> Rule {
        Rule {
            name,
            run: Arc::new(run),
        }
    }

    pub fn name(&self) -> &'static str {
        self.name
    }

    pub(crate) fn run(&self, view: &RuleView<'_>) -> Result<Edit, AiRefusal> {
        (self.run)(view)
    }
}

impl fmt::Debug for Rule {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Rule").field(&self.name).finish()
    }
}

impl PartialEq for Rule {
    fn eq(&self, other: &Rule) -> bool {
        Arc::ptr_eq(&self.run, &other.run)
    }
}

/// Rules for core's own tests of what a write of the AI link is.
#[cfg(test)]
pub(crate) mod testing {
    use meloet_model::notes::{self, WriteAt};
    use meloet_model::{ClipId, Note, Tempo, timeline};

    use super::Rule;
    use crate::ai::{AiAsk, AiRefusal, refusal};

    /// Notes into the track of number `track` (from 1), as the model writes them.
    pub(crate) fn write_track(track: u32, notes: Vec<Note>) -> AiAsk {
        AiAsk::Rule(Rule::new("write notes", move |view| {
            let t =
                (view.doc.tracks.get(track as usize - 1)).ok_or(AiRefusal::NoSuchTrack(track))?;
            let edited = notes::write_notes(view.doc, WriteAt::Track(t.id), &notes);
            Ok(edited.map_err(refusal)?.edit)
        }))
    }

    pub(crate) fn write_clip(clip: u32, notes: Vec<Note>) -> AiAsk {
        AiAsk::Rule(Rule::new("write notes", move |view| {
            let edited = notes::write_notes(view.doc, WriteAt::Clip(ClipId(clip)), &notes);
            Ok(edited.map_err(refusal)?.edit)
        }))
    }

    /// An empty clip on the track of number `track` (from 1), as the model makes it.
    pub(crate) fn create_clip(track: u32, tick: u64) -> AiAsk {
        AiAsk::Rule(Rule::new("create a clip", move |view| {
            let t =
                (view.doc.tracks.get(track as usize - 1)).ok_or(AiRefusal::NoSuchTrack(track))?;
            let (edit, _) = notes::create_clip(view.doc, t.id, tick).map_err(refusal)?;
            Ok(edit)
        }))
    }

    /// The tempo of the song's head.
    pub(crate) fn set_tempo(bpm: f64) -> AiAsk {
        AiAsk::Rule(Rule::new("set the tempo", move |view| {
            let tempo = Tempo::from_bpm(bpm).ok_or(AiRefusal::BadTempo)?;
            timeline::set_tempo_at(view.doc, 0, tempo).map_err(refusal)
        }))
    }

    pub(crate) fn add_marker(tick: u64, name: &str) -> AiAsk {
        let name = name.to_owned();
        AiAsk::Rule(Rule::new("add a marker", move |view| {
            let (edit, _) = timeline::add_marker(view.doc, tick, &name).map_err(refusal)?;
            Ok(edit)
        }))
    }

    pub(crate) fn delete_clips(clips: Vec<u32>) -> AiAsk {
        AiAsk::Rule(Rule::new("delete clips", move |view| {
            let ids: Vec<ClipId> = clips.iter().map(|&c| ClipId(c)).collect();
            meloet_model::edit::delete_clips(view.doc, &ids, false).map_err(refusal)
        }))
    }
}
