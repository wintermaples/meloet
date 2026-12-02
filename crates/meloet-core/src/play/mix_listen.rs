//! Mix snapshots, and the song heard with the mix of a step of its history or of a snapshot
//! (spec 3, docs/architecture.md 27-18). An arm of the listen-only state of
//! `listen.rs`: the song, its history and an export never see what is heard.
//!
//! What a mix means for the song is `meloet_model::mix_snapshots::mix_diff`, for hearing it
//! (its changes laid over the song's values for the engine) and for
//! 「この時のミックスにする」 (the same changes as one step): what is applied is what was heard.
//!
//! A mix is heard for as long as the song's own mix stays as it was when the hearing began.
//! Notes, clips and takes may change under it; a fader moved, an effect put in or a track
//! added is the song's mix changed, and the song's mix is heard again.

use std::sync::Arc;

use meloet_model::mix_snapshots::{
    self, Mix, MixChange, MixDiff, MixSnapshotError, apply_mix, mix_diff,
};
use meloet_model::{Doc, StripId};
use meloet_protocol::{MixFrom, MixListenView, MixSnapshotView, StripRef};

use super::Play;
use super::listen::{Listen, ListenChange, Listening};
use super::mix_level::MixLevel;
use super::mixer::strip_id;
use crate::state::Effect;

/// Which mix is heard, as the screen named it.
#[derive(Debug, Clone, PartialEq)]
enum Source {
    /// Row `index` of the history band (from 1) while it is the step numbered `step`.
    Step {
        index: usize,
        step: u64,
    },
    Snapshot {
        name: String,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct MixListen {
    from: Source,
    mix: Arc<Mix>,
    /// 「この時」 is heard; else the song's own mix, with the box still open.
    then: bool,
    /// The number of the `Doc` (`History::version`) the rest was worked out for.
    version: u64,
    /// The song's own mix when the hearing began.
    song_mix: Mix,
    /// What the mix means for the song as it is now.
    diff: MixDiff,
    /// Its loudness against the song's own mix (`mix_level.rs`).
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

impl MixListen {
    pub(super) fn listen(&self) -> Listen {
        let heard = self.diff.changes.iter().filter(|_| self.then);
        Listen {
            changes: heard.copied().map(listen_change).collect(),
            slot: None,
            trim: self.level.trim(self.then),
        }
    }

    pub(super) fn diff_is_empty(&self) -> bool {
        self.diff.changes.is_empty()
    }

    pub(super) fn mix(&self) -> &Mix {
        &self.mix
    }
}

fn count(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

impl Play {
    /// The mix `from` names now, with the snapshot's index when it is one.
    fn mix_of(&self, from: &Source) -> Option<(Arc<Mix>, Option<usize>)> {
        let doc = self.doc();
        match from {
            Source::Step { index, step } => {
                let row = self.history.row(doc, index.checked_sub(1)?)?;
                (row.number == *step).then(|| (Arc::new(Mix::of(row.after)), None))
            }
            Source::Snapshot { name } => {
                let at = (doc.mix_snapshots.iter()).position(|s| s.name == name.trim())?;
                Some((doc.mix_snapshots[at].mix.clone(), Some(at)))
            }
        }
    }

    pub(super) fn mix_listen(&self) -> Option<&MixListen> {
        match self.listening()? {
            Listening::Mix(listen) => Some(listen),
            _ => None,
        }
    }

    pub(super) fn mix_listen_mut(&mut self) -> Option<&mut MixListen> {
        match self.listening_mut()? {
            Listening::Mix(listen) => Some(listen),
            _ => None,
        }
    }

    /// `MixerCommand::ListenMix`. False when `from` names nothing.
    pub fn listen_mix(&mut self, from: MixFrom) -> bool {
        let from = match from {
            MixFrom::Step { index, step } => Source::Step {
                index: index as usize,
                step,
            },
            MixFrom::Snapshot { name } => Source::Snapshot {
                name: name.trim().to_owned(),
            },
        };
        let Some((mix, _)) = self.mix_of(&from) else {
            return false;
        };
        let doc = self.doc();
        let listen = MixListen {
            from,
            then: true,
            version: self.history.version(),
            song_mix: Mix::of(doc),
            diff: mix_diff(doc, &mix, None),
            mix,
            level: self.level_at_first(),
        };
        self.listen_to(Listening::Mix(listen));
        self.level_again();
        true
    }

    /// 「この時」 (`true`) and 「今」.
    pub fn set_listen_mix_then(&mut self, then: bool) {
        if let Some(listen) = self.mix_listen_mut() {
            listen.then = then;
        }
    }

    /// 「やめる」. False when no mix was heard.
    pub fn end_listen_mix(&mut self) -> bool {
        self.mix_listen().is_some() && self.end_listening()
    }

    /// The song is another `Doc` than the one the heard mix was worked out for: when the
    /// song's own mix is as it was and what was named is still there, the mix is worked out
    /// for the song as it is now; else the hearing ends.
    pub(super) fn mix_follows(&mut self) {
        let version = self.history.version();
        let Some(listen) = self.mix_listen().filter(|l| l.version != version) else {
            return;
        };
        let doc = self.doc();
        let next = (self.mix_of(&listen.from))
            .filter(|_| Mix::of(doc) == listen.song_mix)
            .map(|(mix, _)| (mix_diff(doc, &mix, None), mix));
        match (next, self.mix_listen_mut()) {
            (Some((diff, mix)), Some(listen)) => {
                listen.version = version;
                listen.diff = diff;
                listen.mix = mix;
                self.level_again();
            }
            _ => {
                self.end_listening();
            }
        }
    }

    /// `WorkspaceView::mix_listen`.
    pub fn mix_listen_view(&self) -> Option<MixListenView> {
        let listen = self.mix_listen()?;
        Some(MixListenView {
            from: match &listen.from {
                Source::Step { index, step } => MixFrom::Step {
                    index: count(*index),
                    step: *step,
                },
                Source::Snapshot { name } => MixFrom::Snapshot { name: name.clone() },
            },
            then: listen.then,
            strips: count(listen.diff.strips),
            passed: count(listen.diff.passed),
            lost: count(listen.diff.lost),
            level: self.level_view(&listen.level),
        })
    }

    /// `MixerCommand::ApplyMix`: one step of everything the mix changes, or of `strip` only. The
    /// hearing ends when the step is made.
    pub fn apply_mix(&mut self, from: MixFrom, strip: Option<StripRef>, effects: &mut Vec<Effect>) {
        if self.busy() {
            return;
        }
        let from = match from {
            MixFrom::Step { index, step } => Source::Step {
                index: index as usize,
                step,
            },
            MixFrom::Snapshot { name } => Source::Snapshot { name },
        };
        let Some((mix, snapshot)) = self.mix_of(&from) else {
            return;
        };
        let only: Option<StripId> = strip.map(strip_id);
        if let Ok(edit) = apply_mix(self.doc(), &mix, only, snapshot) {
            let before = self.history.version();
            self.apply(edit, effects);
            if self.history.version() != before {
                self.end_listen_mix();
            }
        }
    }

    /// `SongView::mix_snapshots`.
    pub(crate) fn mix_snapshots_view(&self) -> Vec<MixSnapshotView> {
        let doc: &Doc = self.doc();
        (doc.mix_snapshots.iter())
            .map(|s| MixSnapshotView {
                name: s.name.clone(),
                as_now: mix_diff(doc, &s.mix, None).changes.is_empty(),
            })
            .collect()
    }

    /// `MixerCommand::SaveMixSnapshot`. Like the mute sets, nothing while counting in or
    /// recording, and nothing (with no status line) when it does not fit.
    pub fn save_mix_snapshot(&mut self, name: &str, overwrite: bool, effects: &mut Vec<Effect>) {
        if !self.busy() {
            let edit = mix_snapshots::save_mix_snapshot(self.doc(), name, overwrite);
            self.apply_snapshot_edit(edit, effects);
        }
    }

    /// `MixerCommand::DeleteMixSnapshot`.
    pub fn delete_mix_snapshot(&mut self, name: &str, effects: &mut Vec<Effect>) {
        if !self.busy() {
            let edit = mix_snapshots::delete_mix_snapshot(self.doc(), name);
            self.apply_snapshot_edit(edit, effects);
        }
    }

    /// `MixerCommand::RenameMixSnapshot`. A snapshot that is heard is heard on under its new name.
    pub fn rename_mix_snapshot(&mut self, name: &str, to: &str, effects: &mut Vec<Effect>) {
        if self.busy() {
            return;
        }
        let Ok(edit) = mix_snapshots::rename_mix_snapshot(self.doc(), name, to) else {
            return;
        };
        // The step looks the heard snapshot up (`mix_follows`): it has its new name first.
        let (old, new) = (name.trim(), to.trim());
        let heard = self.heard_snapshot_named(old, new);
        let before = self.history.version();
        self.apply(edit, effects);
        if heard && self.history.version() == before {
            self.heard_snapshot_named(new, old);
        }
    }

    /// The heard snapshot `name` is called `to` from now on. False when it is not heard.
    fn heard_snapshot_named(&mut self, name: &str, to: &str) -> bool {
        if let Some(listen) = self.mix_listen_mut()
            && let Source::Snapshot { name: heard } = &mut listen.from
            && heard == name
        {
            *heard = to.to_owned();
            return true;
        }
        false
    }

    fn apply_snapshot_edit(
        &mut self,
        edit: Result<meloet_model::edit::Edit, MixSnapshotError>,
        effects: &mut Vec<Effect>,
    ) {
        if let Ok(edit) = edit {
            self.apply(edit, effects);
        }
    }
}

#[cfg(test)]
mod tests;
