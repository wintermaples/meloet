//! The proposals of an AI (spec 3, docs/architecture.md 27-38). A proposal is
//! the `Doc` a batch made, kept after the batch was taken back; the song and its history are
//! as they were. The person hears the song with parts of it and takes parts of it as one
//! step (`meloet_model::proposal` says what a part is and what taking it makes).
//!
//! Every proposal that waits was made from the same song at the same place of its history
//! (`ProposalSide::base`). While the song is anywhere else they are stale: not heard, not
//! taken. Undo or redo back to that place makes them usable again; another song drops them.
//!
//! Hearing is an arm of the listen-only state (`listen.rs`), told to the engine in two ways:
//! what plays (clips, lanes, the tempo) as another `Doc` in place of the song
//! (`Play::tell_doc`, the song swap of another order of the sections;
//! [`Play::sync_heard_proposal`] keeps the engine with what the arm says), and the mixer as changes over the song's values (`mix_diff`).

use std::collections::VecDeque;
use std::sync::Arc;

use meloet_model::mix_snapshots::{Mix, MixChange, MixDiff, apply_mix, mix_diff};
use meloet_model::proposal::{self, Part, PartKey, PartKind, PartOf};
use meloet_model::{Author, Doc, StripId};
use meloet_protocol::{
    PROPOSALS_MAX, ProposalHeardView, ProposalPartKind, ProposalPartView, ProposalView,
    ProposalsView,
};

use super::Play;
use super::listen::{Listen, ListenChange, Listening};
use super::mix_level::MixLevel;
use super::mixer::strip_ref;
use crate::ai::{ProposalEnd, ProposalPartTold, ProposalTold};
use crate::state::Effect;

/// How many proposals that ended are kept for the AI to read of.
const ENDED: usize = 8;

#[derive(Debug)]
struct Proposal {
    id: u32,
    /// The song the batch made.
    to: Arc<Doc>,
    /// What it differs from the song in. Never empty.
    parts: Vec<Part>,
    /// For each part, whether it can be heard.
    audible: Vec<bool>,
    /// For each part, whether it leaves the song as it is when it is taken alone
    /// (`ProposalPartView::empty`).
    empty: Vec<bool>,
    /// The parts as the AI is told of them, written when the proposal was made (the tracks
    /// have their numbers of then).
    told: Vec<String>,
}

impl Proposal {
    fn keys(&self, indexes: &[u32]) -> Vec<PartKey> {
        (indexes.iter())
            .filter_map(|&i| self.parts.get(i as usize).map(|p| p.key))
            .collect()
    }

    fn index(&self, key: PartKey) -> Option<u32> {
        (self.parts.iter().position(|p| p.key == key)).map(|i| i as u32)
    }

    fn told_parts(&self, taken: Option<&[PartKey]>) -> Vec<ProposalPartTold> {
        (self.parts.iter().zip(&self.told))
            .map(|(part, told)| ProposalPartTold {
                what: told.clone(),
                taken: taken.map(|t| t.contains(&part.key)),
            })
            .collect()
    }
}

/// A proposal heard in place of the song.
#[derive(Debug, Clone, PartialEq)]
pub struct ProposalHeard {
    id: u32,
    /// The parts heard.
    parts: Vec<PartKey>,
    /// The proposal is heard (`false`: the song, with the proposal still compared).
    then: bool,
    /// The song with what plays of the parts: the engine has it in place of the song while
    /// `then`.
    plays: Arc<Doc>,
    /// The mixer of the parts over the song's.
    diff: MixDiff,
    /// The song as it is heard, for the loudness to be measured by rendering.
    whole: Arc<Doc>,
    /// Nothing of the parts can be heard: the song is heard as it is.
    as_song: bool,
    pub(super) level: MixLevel,
}

fn listen_change(change: MixChange) -> ListenChange {
    match change {
        MixChange::Gain(strip, gain) => ListenChange::Gain(strip, gain),
        MixChange::Pan(strip, pan) => ListenChange::Pan(strip, pan),
        MixChange::Send(track, bus, gain) => ListenChange::Send(track, bus, gain),
        MixChange::SendPre(track, bus, pre) => ListenChange::SendPre(track, bus, pre),
        MixChange::Bypass(strip, insert, bypassed) => ListenChange::Bypass(strip, insert, bypassed),
        MixChange::Param(strip, insert, param, value) => {
            ListenChange::Param(strip, insert, param, value)
        }
    }
}

impl ProposalHeard {
    pub(super) fn listen(&self) -> Listen {
        let heard = self.diff.changes.iter().filter(|_| self.then);
        Listen {
            changes: heard.copied().map(listen_change).collect(),
            slot: None,
            trim: self.level.trim(self.then),
        }
    }

    pub(super) fn as_song(&self) -> bool {
        self.as_song
    }

    /// The song as the proposal is heard.
    pub(super) fn whole(&self) -> &Arc<Doc> {
        &self.whole
    }
}

/// What became of a proposal.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Ended {
    /// The parts taken.
    Accepted(Vec<PartKey>),
    Dropped(ProposalEnd),
}

/// The parts of a proposal that went into the song with one step, for what keeps a record of
/// the AI's help: the step is the last of the history, and everything it changed is of
/// the AI.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ProposalTaken {
    pub id: u32,
    /// The song before the step.
    pub before: Arc<Doc>,
    /// The parts taken, with the parts they needed.
    pub parts: Vec<Part>,
}

#[derive(Debug, Default)]
pub(crate) struct ProposalSide {
    /// In the order they came, at most `PROPOSALS_MAX`.
    list: Vec<Proposal>,
    /// `Play::song_place` of the song they were all made from.
    base: (u32, u64),
    /// The `Doc` the engine has in place of the song.
    told: Option<Arc<Doc>>,
    last: u32,
    /// Those that ended, the newest last.
    ended: VecDeque<ProposalTold>,
}

/// Why no proposal was made of a batch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NoProposal {
    /// The batch left the song as it was.
    Nothing,
    /// `PROPOSALS_MAX` wait already.
    Full,
}

fn count(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

fn kind_view(kind: PartKind) -> ProposalPartKind {
    match kind {
        PartKind::Notes => ProposalPartKind::Notes,
        PartKind::Clips => ProposalPartKind::Clips,
        PartKind::Mix => ProposalPartKind::Mix,
        PartKind::Effects => ProposalPartKind::Effects,
        PartKind::Automation => ProposalPartKind::Automation,
        PartKind::Sound => ProposalPartKind::Sound,
        PartKind::Name => ProposalPartKind::Name,
        PartKind::Rest => ProposalPartKind::Rest,
        PartKind::NewTrack => ProposalPartKind::NewTrack,
        PartKind::RemovedTrack => ProposalPartKind::RemovedTrack,
        PartKind::Tempo => ProposalPartKind::Tempo,
        PartKind::Markers => ProposalPartKind::Markers,
        PartKind::Other => ProposalPartKind::Other,
    }
}

fn strip_of(of: PartOf) -> Option<StripId> {
    match of {
        PartOf::Track(id) => Some(StripId::Track(id)),
        PartOf::Return(bus) => Some(StripId::Return(bus)),
        PartOf::Master => Some(StripId::Master),
        PartOf::Song => None,
    }
}

/// What a part says it changes is what taking it alone (with the parts it needs) changes:
/// a mix of the two songs lets go of what names a thing that did not come (a send to a
/// return of the proposal, a lane of its effect), so a part can bring less than the two
/// songs differ in, and nothing at all. Returns whether it brings nothing: the song is the
/// same with it taken (`proposal::brings_nothing`).
fn count_alone(song: &Doc, to: &Doc, part: &mut Part) -> bool {
    let alone = proposal::take(song, to, &[part.key]);
    let brings = proposal::parts(song, &alone);
    let own = brings.iter().find(|p| p.key == part.key);
    (part.added, part.removed, part.changed) =
        own.map_or((0, 0, 0), |p| (p.added, p.removed, p.changed));
    brings.is_empty()
}

/// A part in words for the AI.
fn told(song: &Doc, to: &Doc, part: &Part) -> String {
    let of = match part.key.of {
        PartOf::Track(id) => {
            let number = |doc: &Doc| doc.tracks.iter().position(|t| t.id == id);
            match (number(to), number(song)) {
                (Some(n), _) => format!("track {} \"{}\"", n + 1, part.name),
                (None, Some(n)) => format!("track {} \"{}\" of the song", n + 1, part.name),
                (None, None) => format!("track \"{}\"", part.name),
            }
        }
        PartOf::Return(bus) => format!("return {}", bus.letter()),
        PartOf::Master => "master".to_owned(),
        PartOf::Song => "song".to_owned(),
    };
    let kind = match part.key.kind {
        PartKind::Notes => "notes",
        PartKind::Clips => "clips",
        PartKind::Mix => "mix",
        PartKind::Effects => "effects",
        PartKind::Automation => "automation",
        PartKind::Sound => "instrument",
        PartKind::Name => "name",
        PartKind::Rest => "other settings",
        PartKind::NewTrack => "new track",
        PartKind::RemovedTrack => "track taken out",
        PartKind::Tempo => "tempo and meter",
        PartKind::Markers => "markers",
        PartKind::Other => "other (track order, folders, loop range …)",
    };
    match (part.added, part.removed, part.changed) {
        (0, 0, 0) => format!("{of}: {kind}"),
        (a, r, c) => format!("{of}: {kind} (+{a} −{r} ~{c})"),
    }
}

impl Play {
    fn proposal(&self, id: u32) -> Option<&Proposal> {
        self.proposals.list.iter().find(|p| p.id == id)
    }

    /// Whether proposals wait.
    pub(crate) fn has_proposals(&self) -> bool {
        !self.proposals.list.is_empty()
    }

    /// The song is not where the proposals were made from.
    fn proposals_stale(&self) -> bool {
        self.has_proposals() && self.proposals.base != self.song_place()
    }

    fn proposal_heard(&self) -> Option<&ProposalHeard> {
        match self.listening()? {
            Listening::Proposal(heard) => Some(heard),
            _ => None,
        }
    }

    fn proposal_ended(&mut self, proposal: &Proposal, how: Ended) {
        let (state, taken) = match &how {
            Ended::Accepted(taken) => (ProposalEnd::Accepted, Some(&taken[..])),
            Ended::Dropped(why) => (*why, None),
        };
        if self.proposals.ended.len() >= ENDED {
            self.proposals.ended.pop_front();
        }
        self.proposals.ended.push_back(ProposalTold {
            id: proposal.id,
            parts: proposal.told_parts(taken),
            end: Some(state),
            stale: false,
        });
    }

    fn drop_all_proposals(&mut self, why: ProposalEnd) {
        for proposal in std::mem::take(&mut self.proposals.list) {
            self.proposal_ended(&proposal, Ended::Dropped(why));
        }
        if self.proposal_heard().is_some() {
            self.end_listening();
        }
    }

    /// A batch made `to` of the song and was taken back: `to` waits as a proposal. Returns
    /// its id. Proposals made from another song, or another place of the history, are
    /// dropped first.
    pub(crate) fn propose(&mut self, to: Doc) -> Result<u32, NoProposal> {
        let place = self.song_place();
        if self.has_proposals() && self.proposals.base != place {
            self.drop_all_proposals(ProposalEnd::SongChanged);
        }
        let song = self.doc();
        let mut parts = proposal::parts(song, &to);
        if parts.is_empty() {
            return Err(NoProposal::Nothing);
        }
        if self.proposals.list.len() >= PROPOSALS_MAX {
            return Err(NoProposal::Full);
        }
        let empty = (parts.iter_mut())
            .map(|part| count_alone(song, &to, part))
            .collect();
        let audible = (parts.iter())
            .map(|p| proposal::audible(&parts, &[p.key]).contains(&p.key))
            .collect();
        let told = parts.iter().map(|p| told(song, &to, p)).collect();
        self.proposals.last += 1;
        let id = self.proposals.last;
        self.proposals.base = place;
        self.proposals.list.push(Proposal {
            id,
            to: Arc::new(to),
            parts,
            audible,
            empty,
            told,
        });
        Ok(id)
    }

    /// `AiCommand::HearProposal`. Returns whether it is heard now.
    pub fn hear_proposal(&mut self, id: u32, parts: &[u32]) -> bool {
        if self.busy() || self.proposals_stale() {
            return false;
        }
        let Some(proposal) = self.proposal(id) else {
            return false;
        };
        let song = self.doc();
        let heard = proposal::heard(song, &proposal.to, &proposal.keys(parts));
        let diff = mix_diff(song, &Mix::of(&heard.mixed), None);
        // What is heard as one song: what plays, under the mixer that is heard.
        let whole = match apply_mix(&heard.plays, &Mix::of(&heard.mixed), None, None) {
            Ok(edit) => edit.doc,
            Err(_) => heard.plays.clone(),
        };
        let as_song = heard.parts.is_empty() || (diff.changes.is_empty() && heard.plays == *song);
        // The switch and the stretch of 「音量をそろえる」 stay while proposals are compared.
        let level = match self.proposal_heard() {
            Some(was) => was.level.clone(),
            None => self.level_at_first(),
        };
        self.listen_to(Listening::Proposal(ProposalHeard {
            id,
            parts: heard.parts,
            then: true,
            plays: Arc::new(heard.plays),
            diff,
            whole: Arc::new(whole),
            as_song,
            level,
        }));
        self.level_again();
        true
    }

    /// `AiCommand::HearProposalSong`.
    pub fn hear_proposal_song(&mut self) {
        if let Some(Listening::Proposal(heard)) = self.listening_mut() {
            heard.then = false;
        }
    }

    /// `AiCommand::EndHearProposal`, and `Back`. False when none was heard.
    pub fn end_hear_proposal(&mut self) -> bool {
        self.proposal_heard().is_some() && self.end_listening()
    }

    /// A proposal is heard only while the song is the one it was made from, and it waits.
    pub(super) fn proposal_follows(&mut self) {
        let Some(heard) = self.proposal_heard() else {
            return;
        };
        if self.proposals_stale() || self.proposal(heard.id).is_none() {
            self.end_listening();
        }
    }

    /// After every input, before `sync_mix`: the engine has what plays of the proposal
    /// heard in place of the song, or the song again.
    pub fn sync_heard_proposal(&mut self, effects: &mut Vec<Effect>) {
        self.proposal_follows();
        let want = (self.proposal_heard())
            .filter(|h| h.then && !h.as_song)
            .map(|h| h.plays.clone());
        let same = match (&self.proposals.told, &want) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        };
        if same {
            return;
        }
        let song = Arc::new(self.doc().clone());
        let was = self.proposals.told.take().unwrap_or_else(|| song.clone());
        let to = want.clone().unwrap_or(song);
        self.tell_doc(&was, &to, effects);
        self.proposals.told = want;
    }

    /// The song is about to be told to the engine anew by a step (`after_change`): the
    /// engine is first given the song from before the step back, so that the step is told
    /// from what it was made from. (An id the proposal gave out can be given out again by
    /// the step, to something else.)
    pub(super) fn leave_heard_proposal(&mut self, before: &Doc, effects: &mut Vec<Effect>) {
        if let Some(told) = self.proposals.told.take() {
            self.tell_doc(&told, before, effects);
        }
    }

    /// The engine was told the whole song anew (a new stream), or will be (another song).
    pub(super) fn proposal_untold(&mut self) {
        self.proposals.told = None;
        if self.proposal_heard().is_some() {
            self.end_listening();
        }
    }

    /// Whether the engine has something else in place of the song.
    pub(super) fn hears_proposal(&self) -> bool {
        self.proposals.told.is_some()
    }

    /// Another song: its proposals are not of it.
    pub(super) fn proposals_of_another_song(&mut self) {
        self.proposals.told = None;
        self.drop_all_proposals(ProposalEnd::SongChanged);
    }

    /// `AiCommand::AcceptProposal`: one step. Returns what was taken; `None` when nothing
    /// changed: refused (while busy, stale, a frozen track), no such proposal, no part, or
    /// parts that together leave the song as it is (each of them `empty`). The proposals
    /// wait then as they did.
    pub(crate) fn accept_proposal(
        &mut self,
        id: u32,
        parts: &[u32],
        effects: &mut Vec<Effect>,
    ) -> Option<ProposalTaken> {
        if self.busy() || self.proposals_stale() {
            return None;
        }
        let proposal = self.proposal(id)?;
        let picked = proposal::closed(&proposal.parts, &proposal.keys(parts));
        let edit = proposal::accept(self.doc(), &proposal.to, &picked).ok()?;
        let before = Arc::new(self.doc().clone());
        // What the person takes was written by the AI link: the step marks it so.
        if !self.by(Author::Ai, |play| play.apply(edit, effects)) {
            // Refused (a frozen track): the proposals wait as they did.
            return None;
        }
        let list = std::mem::take(&mut self.proposals.list);
        let mut taken = None;
        for proposal in list {
            if proposal.id == id {
                let parts = (proposal.parts.iter())
                    .filter(|p| picked.contains(&p.key))
                    .cloned()
                    .collect();
                taken = Some(ProposalTaken {
                    id,
                    before: before.clone(),
                    parts,
                });
                self.proposal_ended(&proposal, Ended::Accepted(picked.clone()));
            } else {
                self.proposal_ended(&proposal, Ended::Dropped(ProposalEnd::AnotherTaken));
            }
        }
        if self.proposal_heard().is_some() {
            self.end_listening();
        }
        taken
    }

    /// `AiCommand::DropProposals`.
    pub fn drop_proposals(&mut self, id: Option<u32>) {
        let Some(id) = id else {
            self.drop_all_proposals(ProposalEnd::Declined);
            return;
        };
        let Some(at) = self.proposals.list.iter().position(|p| p.id == id) else {
            return;
        };
        let proposal = self.proposals.list.remove(at);
        self.proposal_ended(&proposal, Ended::Dropped(ProposalEnd::Declined));
        if self.proposal_heard().is_some_and(|h| h.id == id) {
            self.end_listening();
        }
    }

    /// `batch_open`: a batch of the AI is under way; the song is back where it was once it
    /// is closed, so the proposals are not shown as stale meanwhile.
    pub(crate) fn proposals_view(&self, batch_open: bool) -> Option<ProposalsView> {
        if !self.has_proposals() {
            return None;
        }
        let list = (self.proposals.list.iter())
            .map(|proposal| ProposalView {
                id: proposal.id,
                parts: (proposal.parts.iter().enumerate())
                    .map(|(at, part)| ProposalPartView {
                        strip: strip_of(part.key.of).map(strip_ref),
                        kind: kind_view(part.key.kind),
                        name: part.name.clone(),
                        added: part.added,
                        removed: part.removed,
                        changed: part.changed,
                        needs: (part.needs.iter())
                            .filter_map(|&n| proposal.index(n))
                            .collect(),
                        heard: proposal.audible[at],
                        empty: proposal.empty[at],
                    })
                    .collect(),
            })
            .collect();
        let heard = self.proposal_heard().and_then(|heard| {
            let proposal = self.proposal(heard.id)?;
            Some(ProposalHeardView {
                id: heard.id,
                parts: (heard.parts.iter())
                    .filter_map(|&k| proposal.index(k))
                    .collect(),
                then: heard.then,
                lost: count(heard.diff.lost),
                level: self.level_view(&heard.level),
            })
        });
        Some(ProposalsView {
            list,
            stale: !batch_open && self.proposals_stale(),
            heard,
        })
    }

    /// The proposals for the AI to read of: those that ended (a few are kept), then those
    /// that wait.
    pub(crate) fn proposals_told(&self) -> Vec<ProposalTold> {
        let stale = self.proposals_stale();
        let waiting = self.proposals.list.iter().map(|p| ProposalTold {
            id: p.id,
            parts: p.told_parts(None),
            end: None,
            stale,
        });
        (self.proposals.ended.iter().cloned())
            .chain(waiting)
            .collect()
    }
}

#[cfg(test)]
mod tests;
