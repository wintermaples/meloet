//! 「参考曲」, as the rules see it: the place the song keeps, the file made ready
//! for the rate of the open stream (`crate::reference`), the toggle, and the gain that makes
//! the reference as loud as the song. None of it is a step.
//!
//! The song's loudness is its integrated loudness (BS.1770, gated) over the play going on, as
//! the analysis thread hears the master, once 3 s of the play were measured; between plays
//! the last one of this song holds. Until the song has one, the reference is brought to
//! `EXPORT_MATCH_LUFS` instead and the status line says that the gain comes with playing.

use std::path::{Path, PathBuf};

use meloet_protocol::{ReferenceState, ReferenceView, StatusMessage};

use super::{Effect, Model};
use crate::reference::{Prepared, ReferenceNews, factor, match_gain_db};

#[derive(Debug, Clone, PartialEq)]
enum Found {
    /// The song has no reference, or no stream is open to make it ready for.
    Nothing,
    /// The file at `path` is being made ready for `rate` (ticket `ticket`).
    Loading {
        path: PathBuf,
        rate: u32,
        ticket: u64,
    },
    Ready {
        path: PathBuf,
        prepared: Prepared,
    },
    Missing {
        path: PathBuf,
    },
    Unreadable {
        path: PathBuf,
    },
    /// No stream is open: the file is there, and is made ready once one is.
    Waiting {
        path: PathBuf,
    },
}

impl Found {
    fn path(&self) -> Option<&Path> {
        match self {
            Found::Nothing => None,
            Found::Loading { path, .. }
            | Found::Ready { path, .. }
            | Found::Missing { path }
            | Found::Unreadable { path }
            | Found::Waiting { path } => Some(path),
        }
    }
}

#[derive(Debug)]
pub(super) struct ReferenceSide {
    found: Found,
    /// The toggle; off with every other song and every other file.
    on: bool,
    /// The PC's window is open for it.
    picking: bool,
    last_ticket: u64,
    /// `Play::serial` of the song the rest is about.
    serial: Option<u32>,
    /// The song's loudness as last measured while it played, with `Play::serial`.
    song_lufs: Option<(u32, f32)>,
    /// The song took another's place and has not played yet: a loudness that comes now was
    /// measured of the song before.
    unplayed: bool,
    /// The rate of the open stream as last seen; `None`: none is open.
    rate: Option<u32>,
    /// What the engine was told: the reference's audio, and the toggle with the gain
    /// (`None`: nothing yet, which is no reference, off, 1.0).
    audio_told: Option<([u8; 16], u32)>,
    heard_told: Option<(bool, f32)>,
    /// A stream opened since: its rings are new, and the engine may be. What the engine had
    /// is said again, or taken away.
    resend: bool,
}

impl Default for ReferenceSide {
    fn default() -> ReferenceSide {
        ReferenceSide {
            found: Found::Nothing,
            on: false,
            picking: false,
            last_ticket: 0,
            serial: None,
            song_lufs: None,
            unplayed: false,
            rate: None,
            audio_told: None,
            heard_told: None,
            resend: false,
        }
    }
}

/// The file's name, as the status line and the ▾ say it.
fn file_name(path: &Path) -> String {
    (path.file_name()).map_or_else(
        || path.to_string_lossy().into_owned(),
        |n| n.to_string_lossy().into_owned(),
    )
}

impl Model {
    fn reference_prepared(&self) -> Option<&Prepared> {
        match &self.reference.found {
            Found::Ready { prepared, .. } => Some(prepared),
            _ => None,
        }
    }

    /// The reference can be heard at the rate of the stream that is open.
    pub(super) fn reference_ready(&self) -> bool {
        self.reference_prepared().is_some() && self.open.is_some()
    }

    /// The toggle is on, and the reference can be heard.
    pub(super) fn reference_heard(&self) -> bool {
        self.reference.on && self.reference_ready()
    }

    /// The song's loudness, when it was measured.
    fn song_lufs(&self) -> Option<f32> {
        let serial = self.play.serial();
        (self.reference.song_lufs).and_then(|(s, lufs)| (s == serial).then_some(lufs))
    }

    /// The gain shown: `None` while the song is not measured.
    fn reference_gain_db(&self) -> Option<f32> {
        let prepared = self.reference_prepared()?;
        let song = self.song_lufs()?;
        match_gain_db(Some(song), prepared.lufs, prepared.true_peak)
    }

    pub(super) fn choose_reference(&mut self, effects: &mut Vec<Effect>) {
        if !self.reference.picking {
            self.reference.picking = true;
            effects.push(Effect::PickReference);
        }
    }

    pub(super) fn reference_picked(&mut self, path: Option<PathBuf>) {
        self.reference.picking = false;
        if let Some(path) = path {
            self.play.set_reference(Some(path));
        }
    }

    pub(super) fn remove_reference(&mut self) {
        self.play.set_reference(None);
    }

    pub(super) fn set_reference_on(&mut self, on: bool) {
        self.reference.on = on && self.reference_ready();
    }

    pub(super) fn song_loudness(&mut self, lufs: f32) {
        if lufs.is_finite() && !self.reference.unplayed {
            self.reference.song_lufs = Some((self.play.serial(), lufs));
        }
    }

    /// A stream opened: its rings are new, and the engine may be.
    pub(super) fn reference_opened(&mut self) {
        self.reference.resend = true;
    }

    pub(super) fn reference_news(&mut self, news: ReferenceNews) {
        let (ticket, found) = match news {
            ReferenceNews::Ready { ticket, prepared } => (ticket, Ok(prepared)),
            ReferenceNews::Missing { ticket } => (ticket, Err(true)),
            ReferenceNews::Unreadable { ticket } => (ticket, Err(false)),
        };
        let Found::Loading {
            path,
            ticket: asked,
            ..
        } = &self.reference.found
        else {
            return;
        };
        if *asked != ticket {
            return;
        }
        let path = path.clone();
        let file = file_name(&path);
        self.reference.found = match found {
            Ok(prepared) => Found::Ready { path, prepared },
            Err(true) => {
                self.notice = Some(StatusMessage::ReferenceMissing { file });
                Found::Missing { path }
            }
            Err(false) => {
                self.notice = Some(StatusMessage::ReferenceUnreadable { file });
                Found::Unreadable { path }
            }
        };
    }

    /// After every input: the reference follows the song, the file it names and the rate of
    /// the stream, and the engine follows the reference.
    pub(super) fn reference_follow(&mut self, effects: &mut Vec<Effect>) {
        let serial = self.play.serial();
        if self.reference.serial != Some(serial) {
            self.reference.unplayed = self.reference.serial.is_some();
            self.reference.serial = Some(serial);
            self.reference.on = false;
        }
        if self.play.is_moving() {
            self.reference.unplayed = false;
        }
        let rate = self.open.as_ref().map(|o| o.sample_rate);
        let rate_changed = std::mem::replace(&mut self.reference.rate, rate) != rate;
        let wanted = self.play.song().session.reference.clone();
        let same_file = wanted.as_deref() == self.reference.found.path();
        let again = match &self.reference.found {
            Found::Loading { rate: was, .. } => Some(*was) != rate,
            Found::Ready { prepared, .. } => Some(prepared.rate) != rate,
            Found::Waiting { .. } => rate.is_some(),
            // A file that was not there may be by the time another stream opens.
            Found::Missing { .. } | Found::Unreadable { .. } => rate_changed && rate.is_some(),
            Found::Nothing => wanted.is_some(),
        };
        if !same_file || again {
            self.reference.on &= same_file;
            self.reference.found = match (wanted, rate) {
                (None, _) => Found::Nothing,
                (Some(path), None) if path.is_file() => Found::Waiting { path },
                (Some(path), None) => {
                    if !same_file {
                        self.notice = Some(StatusMessage::ReferenceMissing {
                            file: file_name(&path),
                        });
                    }
                    Found::Missing { path }
                }
                (Some(path), Some(rate)) => {
                    self.reference.last_ticket += 1;
                    let ticket = self.reference.last_ticket;
                    effects.push(Effect::PrepareReference {
                        ticket,
                        path: path.clone(),
                        rate,
                    });
                    Found::Loading { path, rate, ticket }
                }
            };
        }
        self.reference.on &= self.reference_ready();
        // With no stream nothing reaches the engine; the next one that opens is told.
        if rate.is_none() {
            return;
        }
        let resend = std::mem::take(&mut self.reference.resend);
        let audio = self.reference_prepared().map(|p| (p.uid, p.rate));
        let told = &mut self.reference.audio_told;
        if audio != *told || resend {
            if audio.is_some() || told.is_some() {
                effects.push(Effect::ReferenceAudio(self.reference_prepared().cloned()));
            }
            self.reference.audio_told = audio;
        }
        let gain = (self.reference_prepared())
            .and_then(|p| match_gain_db(self.song_lufs(), p.lufs, p.true_peak))
            .map_or(1.0, factor);
        let heard = (self.reference.on, gain);
        let told = self.reference.heard_told;
        if (told != Some(heard) || resend) && (told.is_some() || heard != (false, 1.0)) {
            effects.push(Effect::ReferenceHeard {
                on: heard.0,
                gain: heard.1,
            });
            self.reference.heard_told = Some(heard);
        }
    }

    pub(super) fn reference_view(&self) -> ReferenceView {
        let found = &self.reference.found;
        let file = self.play.song().session.reference.as_deref().map(file_name);
        let state = match found {
            _ if file.is_none() => ReferenceState::None,
            Found::Nothing | Found::Loading { .. } | Found::Waiting { .. } => {
                ReferenceState::Loading
            }
            Found::Ready { .. } if self.open.is_none() => ReferenceState::Loading,
            Found::Ready { .. } => ReferenceState::Ready,
            Found::Missing { .. } => ReferenceState::Missing,
            Found::Unreadable { .. } => ReferenceState::Unreadable,
        };
        ReferenceView {
            file,
            state,
            on: self.reference_heard(),
            gain_db: self.reference_gain_db(),
        }
    }

    /// The reference made ready for the stream that is open, and the factor that
    /// makes it as loud as the song (as the toggle hears it).
    pub(super) fn reference_for_ear(&self) -> Option<(&Prepared, f32)> {
        let prepared = self.reference_prepared().filter(|_| self.open.is_some())?;
        let gain = match_gain_db(self.song_lufs(), prepared.lufs, prepared.true_peak);
        Some((prepared, gain.map_or(1.0, factor)))
    }

    /// While the toggle is on, in place of the summary.
    pub(super) fn reference_status(&self) -> Option<StatusMessage> {
        self.reference_heard()
            .then(|| StatusMessage::ReferenceMatched {
                gain_db: self.reference_gain_db(),
            })
    }
}

#[cfg(test)]
mod tests;
