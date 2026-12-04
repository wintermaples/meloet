//! When the recovery file is written and removed, and what the start does with one (spec 3:
//! "なおすためのファイル"). The file itself is written by [`meloet_songfile::recovery`] on a
//! thread of its own.

use std::path::PathBuf;

use meloet_model::{Doc, Song};
use meloet_protocol::{KeptVocals, RecoveryCause, RecoveryView, StatusMessage};
use meloet_songfile::recovery::Cause;

use super::{Effect, Model};

/// How long the song stays unchanged before it is written every now and then.
pub const QUIET_US: u64 = 2_000_000;

/// What the start found in the recovery folder, with the song's file read beside it.
#[derive(Debug, Clone, PartialEq)]
pub enum RecoveryStart {
    Read {
        song: Box<Song>,
        /// The song's file; `None` for a song never saved.
        path: Option<PathBuf>,
        cause: RecoveryCause,
        written_ms: u64,
        /// The song as its file has it now; `None` when never saved, or when the file does not
        /// read.
        saved: Option<Box<Song>>,
        /// Vocals that were being recorded when meloet ended: they are clips of `song` now,
        /// which the recovery file does not hold yet.
        vocals: Option<KeptVocals>,
        /// The kept file beside this one (changes dropped with "戻さない" before), read the
        /// same way: a `Read` with no kept one of its own. "戻さない" brings it back.
        kept: Option<Box<RecoveryStart>>,
    },
    Unreadable {
        /// Where the file that did not read was kept.
        kept: PathBuf,
        /// The song last saved, from the file the recovery file named, when that reads.
        saved: Option<(PathBuf, Box<Song>)>,
        /// The kept file beside it, read as a `Read` with no kept one of its own: closing
        /// the hint brings it back.
        behind: Option<Box<RecoveryStart>>,
    },
}

/// The recovery file's cause as the screen names it.
pub(crate) fn cause_view(cause: Cause) -> RecoveryCause {
    match cause {
        Cause::PcEnding => RecoveryCause::PcEnding,
        Cause::Sudden => RecoveryCause::Sudden,
    }
}

/// The cause as the recovery file writes it.
pub(crate) fn cause_file(cause: RecoveryCause) -> Cause {
    match cause {
        RecoveryCause::PcEnding => Cause::PcEnding,
        RecoveryCause::Sudden => Cause::Sudden,
    }
}

#[derive(Debug, Default)]
pub(super) struct Recovery {
    /// `Play::changes` as last seen.
    seen: u64,
    /// When a change not written yet was seen.
    changed_at_us: Option<u64>,
    /// `Play::changes` and the cause of what the file holds now.
    written: Option<(u64, RecoveryCause)>,
    view: Option<RecoveryView>,
    /// What "戻さない" puts back.
    saved: Option<Doc>,
    /// The kept file of the start, not brought back yet ("戻さない" or "閉じる" brings it).
    second: Option<Box<RecoveryStart>>,
    /// The file that did not read.
    kept: Option<PathBuf>,
    /// The PC is ending: write once the song is free (a recording stopped and in the song).
    ending: bool,
    /// `Play::busy` as last seen.
    was_busy: bool,
}

impl Model {
    pub(super) fn recovery_view(&self) -> Option<RecoveryView> {
        self.recovery.view.clone()
    }

    /// The song changed and waits to be written: the core thread comes back with
    /// [`super::Input::Tick`].
    pub fn recovery_waiting(&self) -> bool {
        self.recovery.changed_at_us.is_some()
    }

    pub(super) fn recovery_start(&mut self, start: RecoveryStart, effects: &mut Vec<Effect>) {
        match start {
            RecoveryStart::Read {
                song,
                path,
                cause,
                written_ms,
                saved,
                vocals,
                kept,
            } => {
                self.recovery.second = kept;
                let takes = song
                    .doc
                    .tracks
                    .iter()
                    .flat_map(|t| &t.clips)
                    .map(|c| c.takes.len() as u32)
                    .sum();
                let name = song.doc.name.clone();
                let base = match (saved, &path) {
                    (Some(saved), _) => saved.doc,
                    (None, None) => self.play.new_song().doc,
                    // The file is gone or broken: what "戻さない" gives keeps the name only.
                    (None, Some(_)) => Doc {
                        name: name.clone(),
                        ..self.play.new_song().doc
                    },
                };
                self.recovery.saved = Some(base.clone());
                self.recovery.view = Some(RecoveryView::Recovered {
                    written_ms,
                    cause,
                    song: path.is_some().then_some(name),
                    takes,
                    vocals,
                });
                self.files.path = path;
                let Song { doc, session } = *song;
                self.replace_song(Song { doc: base, session }, false, effects);
                self.play.recovered(doc, effects);
                self.notice = Some(StatusMessage::Recovered);
                // The file holds this song already. With vocals kept it does not: it is
                // written at once, since only the note of the recording knows where the
                // clips belong until it is (the note goes when the file is written).
                self.recovery.seen = self.play.changes();
                self.recovery.written = Some((self.recovery.seen, cause));
                if vocals.is_some() {
                    self.recovery.written = None;
                    if !self.write_recovery(RecoveryCause::Sudden, effects) {
                        self.recovery.changed_at_us = Some(self.now_us);
                    }
                }
            }
            RecoveryStart::Unreadable {
                kept,
                saved,
                behind,
            } => {
                let song = saved.map(|(path, song)| {
                    let name = song.doc.name.clone();
                    self.files.path = Some(path);
                    self.replace_song(*song, false, effects);
                    name
                });
                self.notice = Some(StatusMessage::RecoveryUnreadable {
                    saved_song: song.is_some(),
                });
                self.recovery.view = Some(RecoveryView::Unreadable { song });
                self.recovery.kept = Some(kept);
                self.recovery.second = behind;
                self.recovery.seen = self.play.changes();
            }
        }
        self.new_song_unsaid = false;
    }

    /// "戻さない".
    pub(super) fn discard_recovered(&mut self, effects: &mut Vec<Effect>) {
        if !matches!(self.recovery.view, Some(RecoveryView::Recovered { .. }))
            || self.play.busy()
            || !self.song_free()
        {
            return;
        }
        let Some(saved) = self.recovery.saved.take() else {
            return;
        };
        // The kept file of the start comes back in place of the question. The two files
        // change places: the one let go of now is the kept one from here on. Its song has
        // ids of its own, so it starts over the song as saved, as at the start.
        if let Some(second) = self.recovery.second.take() {
            self.recovery.changed_at_us = None;
            effects.push(Effect::SwapRecovery);
            self.recovery_start(*second, effects);
            return;
        }
        self.play.discard_recovered(saved, effects);
        self.recovery.view = None;
        // What the file holds is kept as it is; a change from here on makes a new file.
        self.recovery.written = None;
        effects.push(Effect::SetRecoveryAside);
        self.notice = Some(StatusMessage::RecoveryDiscarded);
        self.ask_delete_recovery();
    }

    /// "消す", asked right after "戻さない": the kept file goes, not a file written since.
    /// The song stays as it is: undo still brings the changes back, and they are written
    /// again as any other change.
    pub(super) fn delete_recovery(&mut self, effects: &mut Vec<Effect>) {
        effects.push(Effect::RemoveKeptRecovery);
    }

    /// "ファイルの場所をひらく".
    pub(super) fn show_recovery_file(&mut self, effects: &mut Vec<Effect>) {
        if let (Some(RecoveryView::Unreadable { .. }), Some(kept)) =
            (&self.recovery.view, &self.recovery.kept)
        {
            effects.push(Effect::ShowFile(kept.clone()));
        }
    }

    /// "閉じる". Returns whether a recovery hint took it; the one about a song brought back
    /// has no "閉じる" and stays. Closing the one about a file that did not read brings back
    /// the kept file found beside it, as a start with only that file does.
    pub(super) fn dismiss_recovery(&mut self, effects: &mut Vec<Effect>) -> bool {
        match self.recovery.view {
            Some(RecoveryView::Unreadable { .. }) => {
                if self.recovery.second.is_some() && (self.play.busy() || !self.song_free()) {
                    return true;
                }
                self.recovery.view = None;
                self.recovery.kept = None;
                if let Some(second) = self.recovery.second.take() {
                    // The song let go of is written first, to be the kept file once the
                    // two change places.
                    self.write_recovery(RecoveryCause::Sudden, effects);
                    self.recovery.changed_at_us = None;
                    effects.push(Effect::SwapRecovery);
                    self.recovery_start(*second, effects);
                }
                true
            }
            Some(RecoveryView::Recovered { .. }) => true,
            None => false,
        }
    }

    /// The song is in its file, or let go: the file is no longer needed, nor the hint.
    pub(super) fn recovery_done(&mut self, effects: &mut Vec<Effect>) {
        self.recovery.view = None;
        self.recovery.saved = None;
        self.recovery.second = None;
        self.recovery.kept = None;
        self.recovery.written = None;
        effects.push(Effect::RemoveRecovery);
    }

    /// The song has changes its file does not have, though it was just saved (they came
    /// while the save went on): they are written as any other change.
    pub(super) fn recovery_changed_again(&mut self) {
        if self.play.has_unsaved_changes() {
            self.recovery.changed_at_us = Some(self.now_us);
        }
    }

    /// The PC is ending: the song is written as soon as it is free.
    pub(super) fn pc_ending(&mut self, effects: &mut Vec<Effect>) {
        self.commit_keyboard(effects);
        self.recovery.ending = true;
        self.play.stop_recording(effects);
    }

    /// After every input: writes what is due.
    pub(super) fn recovery_tick(&mut self, effects: &mut Vec<Effect>) {
        let changes = self.play.changes();
        if changes != self.recovery.seen {
            self.recovery.seen = changes;
            self.recovery.changed_at_us = Some(self.now_us);
        }
        let busy = self.play.busy();
        let was_busy = std::mem::replace(&mut self.recovery.was_busy, busy);
        let started = busy && !was_busy;
        if busy {
            // A recording starts over a change that still waits: the song is written now.
            // The voice recorded from here on is placed on this song, and a start after
            // meloet ended in the middle must find it, not the song before the change.
            if started && self.recovery.changed_at_us.take().is_some() && !self.files.exiting() {
                self.write_recovery(RecoveryCause::Sudden, effects);
            }
            return;
        }
        if self.recovery.ending {
            self.recovery.ending = false;
            self.recovery.changed_at_us = None;
            // Ending the usual way already: what was not saved was let go of on purpose.
            if self.files.exiting() {
                effects.push(Effect::EndingReady);
                return;
            }
            if !self.write_recovery(RecoveryCause::PcEnding, effects) {
                effects.push(Effect::EndingReady);
            }
            return;
        }
        if self
            .recovery
            .changed_at_us
            .is_some_and(|at| self.now_us.saturating_sub(at) >= QUIET_US)
        {
            self.recovery.changed_at_us = None;
            if !self.files.exiting() {
                self.write_recovery(RecoveryCause::Sudden, effects);
            }
        }
    }

    /// Returns whether a write was asked for. Nothing is written without unsaved changes, nor
    /// again what the file holds already.
    fn write_recovery(&mut self, cause: RecoveryCause, effects: &mut Vec<Effect>) -> bool {
        let now = (self.play.changes(), cause);
        if !self.play.has_unsaved_changes() || self.recovery.written == Some(now) {
            return false;
        }
        self.recovery.written = Some(now);
        effects.push(Effect::WriteRecovery {
            song: Box::new(self.play.song().clone()),
            path: self.files.path.clone(),
            cause,
            ending: cause == RecoveryCause::PcEnding,
        });
        true
    }
}

#[cfg(test)]
mod tests;
