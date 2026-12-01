//! Round 14 M11: a listen-only other state (docs/architecture.md 27-9). While one is on, the
//! engine hears the mixer as the state changes it, over the song's values and under the drags
//! (`mixsync.rs`). The song, its history, what the screen is shown of the song and an export
//! never see it; nothing of it is a step or is saved. Leaving it is telling the engine the
//! song's values again: `sync_mix` sends what differs, so the sound is where the song has it.
//!
//! One state at a time, held by what put it on ([`Listening`]): putting another on ends it, and
//! so do another song and what it names going away. M11 compares one insert in and out at the
//! same loudness (`compare.rs`); a step's mix (M10), an AI's proposal (AI3) and another order of
//! sections (K1) are to be arms of their own.

use meloet_model::{Bus, Doc, Gain, InsertId, Pan, StripId, TrackId};

use super::Play;
use super::compare::Compare;
use super::mix_listen::MixListen;

/// What the engine hears in place of the song's mixer. An insert is named by its id, so what
/// names it stays with it when the slots of its strip move; what names something the song
/// does not have is passed over.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Listen {
    /// Over the song's values; a drag (`Preview`) still goes over them.
    pub changes: Vec<ListenChange>,
    /// The one insert heard in and out in turn, at most one.
    pub slot: Option<ListenSlot>,
    // round 14 M10
    /// A gain on what comes out of the master's inserts (the louder of two mixes brought
    /// down); `None`: none.
    pub trim: Option<Gain>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ListenChange {
    Gain(StripId, Gain),
    Pan(StripId, Pan),
    Send(TrackId, Bus, Gain),
    /// 「とばす」 heard as this, whatever the song has. A plugin's slot too: the plugin keeps
    /// running and its state is not touched.
    Bypass(StripId, InsertId, bool),
    /// A parameter of an effect of meloet heard at this value (its own unit).
    Param(StripId, InsertId, u32, f32),
    // round 14 M10
    /// The send heard as taken before the fader (`true`) or after it.
    SendPre(TrackId, Bus, bool),
}

/// The insert heard in and out in turn: `out` passes it by with its delay kept (the sound
/// around it is delayed as much, so nothing moves in time), `heard` and `passed` are the
/// listen-only gains of what it gives while heard and while passed by, and its sound going in
/// and coming out is measured under `serial` (`crate::analysis::compare`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ListenSlot {
    pub strip: StripId,
    pub insert: InsertId,
    pub out: bool,
    pub heard: Gain,
    pub passed: Gain,
    pub serial: u32,
}

impl Listen {
    pub(super) fn gain(&self, strip: StripId) -> Option<Gain> {
        self.changes.iter().rev().find_map(|c| match *c {
            ListenChange::Gain(s, g) if s == strip => Some(g),
            _ => None,
        })
    }

    pub(super) fn pan(&self, strip: StripId) -> Option<Pan> {
        self.changes.iter().rev().find_map(|c| match *c {
            ListenChange::Pan(s, p) if s == strip => Some(p),
            _ => None,
        })
    }

    pub(super) fn send(&self, track: TrackId, bus: Bus) -> Option<Gain> {
        self.changes.iter().rev().find_map(|c| match *c {
            ListenChange::Send(t, b, g) if (t, b) == (track, bus) => Some(g),
            _ => None,
        })
    }

    pub(super) fn send_pre(&self, track: TrackId, bus: Bus) -> Option<bool> {
        self.changes.iter().rev().find_map(|c| match *c {
            ListenChange::SendPre(t, b, pre) if (t, b) == (track, bus) => Some(pre),
            _ => None,
        })
    }

    pub(super) fn bypassed(&self, strip: StripId, insert: InsertId) -> Option<bool> {
        self.changes.iter().rev().find_map(|c| match *c {
            ListenChange::Bypass(s, i, b) if (s, i) == (strip, insert) => Some(b),
            _ => None,
        })
    }

    pub(super) fn param(&self, strip: StripId, insert: InsertId, param: u32) -> Option<f32> {
        self.changes.iter().rev().find_map(|c| match *c {
            ListenChange::Param(s, i, n, v) if (s, i, n) == (strip, insert, param) => Some(v),
            _ => None,
        })
    }
}

/// What has an other state on.
#[derive(Debug, Clone, PartialEq)]
pub enum Listening {
    /// M11 「聞きくらべ」.
    Compare(Compare),
    /// M10 「ミックスだけこの時にして聞く」 (`mix_listen.rs`).
    Mix(MixListen),
    /// K1 「並べかえの試し聞き」: the engine plays another order of the song
    /// (`sections.rs`). The mixer is the song's.
    Sections(super::sections::SectionsHeard),
    /// AI3: the song with parts of an AI's proposal (`proposal.rs`).
    Proposal(super::proposal::ProposalHeard),
    /// For tests of the seam: these, as they are.
    #[cfg(test)]
    Fixed(Listen),
}

impl Listening {
    /// What the engine is to hear over `doc`; `None`: what it names is gone, and it ends.
    fn listen(&self, doc: &Doc) -> Option<Listen> {
        match self {
            Listening::Compare(compare) => compare.listen(doc),
            Listening::Mix(mix) => Some(mix.listen()),
            Listening::Sections(_) => Some(Listen::default()),
            Listening::Proposal(heard) => Some(heard.listen()),
            #[cfg(test)]
            Listening::Fixed(listen) => Some(listen.clone()),
        }
    }
}

#[derive(Debug, Default)]
pub(crate) struct ListenSide {
    on: Option<Listening>,
    /// The last number given to a measurement: one is never given twice while meloet runs,
    /// so a reading of an earlier one is told apart.
    serials: u32,
}

impl Play {
    pub(super) fn listening(&self) -> Option<&Listening> {
        self.listen.on.as_ref()
    }

    pub(super) fn listening_mut(&mut self) -> Option<&mut Listening> {
        self.listen.on.as_mut()
    }

    /// `listening` is heard from now on, in place of what was.
    pub(crate) fn listen_to(&mut self, listening: Listening) {
        self.listen.on = Some(listening);
    }

    /// The song's mixer is heard again. False when it was already.
    pub fn end_listening(&mut self) -> bool {
        self.listen.on.take().is_some()
    }

    /// A number no measurement had.
    pub(super) fn next_listen_serial(&mut self) -> u32 {
        self.listen.serials = self.listen.serials.wrapping_add(1).max(1);
        self.listen.serials
    }

    /// For tests: what the engine was to hear at the last `sync_mix`.
    #[cfg(test)]
    pub(crate) fn listen_now(&self) -> Listen {
        let doc = &self.song.doc;
        (self.listen.on.as_ref())
            .and_then(|on| on.listen(doc))
            .unwrap_or_default()
    }

    /// What the engine is to hear in place of the song's mixer now (`sync_mix`). What is
    /// heard first follows the song; a state whose insert or strip is gone ends here.
    pub(super) fn heard_listen(&mut self) -> Listen {
        self.compare_follows();
        self.mix_follows();
        self.proposal_follows();
        let doc = &self.song.doc;
        match self.listen.on.as_ref().map(|on| on.listen(doc)) {
            Some(Some(listen)) => listen,
            Some(None) => {
                self.listen.on = None;
                Listen::default()
            }
            None => Listen::default(),
        }
    }
}

#[cfg(test)]
mod tests;
