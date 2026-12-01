//! Round 14 M11 「聞きくらべ」 (spec 3, docs/architecture.md 27-9): one insert heard in and out
//! in turn, the louder of the two brought down to the loudness of the other, and how much
//! louder the insert made the sound. Listening only, on the seam of `listen.rs`.
//!
//! The two are measured at once on the sound itself: what goes into the slot and what comes
//! out of its effect, whichever is heard (the effect runs while it is passed by). The analysis
//! thread works out the integrated loudness (BS.1770, gated) of both from when the insert last
//! changed (`crate::analysis::compare`); once both have had `COMPARE_MEASURE_S` of sound over
//! the gates, the difference comes here (`Input::CompareLoudness`) and keeps coming as it
//! settles. Silence is under the gates: it counts for nothing, the number does not move, and
//! the gains stay where they were (none before the first number).

use meloet_model::{Doc, Gain, Insert, InsertId, PluginPlace, StripId, TrackId};
use meloet_protocol::{COMPARE_MATCH_MOST_DB, CompareView, InsertRef, PluginState};

use super::Play;
use super::listen::{Listen, ListenChange, ListenSlot, Listening};
use super::mixer::{Preview, strip_id, strip_ref};

#[derive(Debug, Clone, PartialEq)]
pub struct Compare {
    strip: StripId,
    insert: InsertId,
    /// 「入れる」 is heard.
    heard_in: bool,
    /// 「音量をそろえる」.
    matched: bool,
    /// How many dB louder the insert makes the sound, to 0.1 dB, as last measured.
    louder: Option<f32>,
    /// Measured anew under `serial`; `louder` is from before.
    measuring: bool,
    serial: u32,
    /// The song's 「とばす」 of the insert as last seen: when it changes, what is heard follows.
    song_bypassed: bool,
    /// What the measurement is of.
    measured_with: Measured,
}

/// What the loudness of an insert's two sounds goes with: where it is, the values it is heard
/// with, and the track it listens to.
#[derive(Debug, Clone, PartialEq)]
struct Measured {
    slot: usize,
    values: Vec<f32>,
    key: Option<TrackId>,
}

/// The insert `id` of `strip`, with its slot.
fn find(doc: &Doc, strip: StripId, id: InsertId) -> Option<(usize, &Insert)> {
    let inserts = &doc.channel(strip)?.inserts;
    inserts.iter().enumerate().find_map(|(slot, insert)| {
        let insert = insert.as_ref().filter(|i| i.id == id)?;
        Some((slot, insert))
    })
}

fn measured(strip: StripId, slot: usize, insert: &Insert, previews: &[Preview]) -> Measured {
    let mut values = insert.values().to_vec();
    for p in previews {
        if let Preview::Param {
            strip: s,
            slot: at,
            kind,
            param,
            value,
        } = *p
            && (s, at) == (strip, slot)
            && Some(kind) == insert.kind()
            && let Some(v) = values.get_mut(param as usize)
        {
            *v = value;
        }
    }
    Measured {
        slot,
        values,
        key: insert.key,
    }
}

fn tenths(db: f32) -> f32 {
    (db * 10.0).round() / 10.0
}

impl Compare {
    /// The listen-only gains of the insert's sound while heard, and while passed by: the
    /// louder of the two comes down by the difference, at most `COMPARE_MATCH_MOST_DB`.
    fn gains(&self) -> (Gain, Gain) {
        let Some(louder) = self.louder.filter(|_| self.matched) else {
            return (Gain::UNITY, Gain::UNITY);
        };
        let by = f64::from(louder.clamp(-COMPARE_MATCH_MOST_DB, COMPARE_MATCH_MOST_DB));
        if by > 0.0 {
            (Gain::from_db(-by), Gain::UNITY)
        } else {
            (Gain::UNITY, Gain::from_db(by))
        }
    }

    pub(super) fn listen(&self, doc: &Doc) -> Option<Listen> {
        find(doc, self.strip, self.insert)?;
        let (heard, passed) = self.gains();
        Some(Listen {
            // Never passed by with 「とばす」 while compared: its delay counts all the while,
            // and 「切る」 is the slot's own pass that keeps it.
            changes: vec![ListenChange::Bypass(self.strip, self.insert, false)],
            slot: Some(ListenSlot {
                strip: self.strip,
                insert: self.insert,
                out: !self.heard_in,
                heard,
                passed,
                serial: self.serial,
            }),
        })
    }
}

impl Play {
    /// A slot of `strip` is compared now.
    pub(super) fn compares_on(&self, strip: StripId) -> bool {
        self.compare().is_some_and(|c| c.strip == strip)
    }

    fn compare(&self) -> Option<&Compare> {
        match self.listening()? {
            Listening::Compare(compare) => Some(compare),
            Listening::Sections(_) => None,
            #[cfg(test)]
            Listening::Fixed(_) => None,
        }
    }

    fn compare_mut(&mut self) -> Option<&mut Compare> {
        match self.listening_mut()? {
            Listening::Compare(compare) => Some(compare),
            Listening::Sections(_) => None,
            #[cfg(test)]
            Listening::Fixed(_) => None,
        }
    }

    /// `CompareInsert`: the box opens for the insert at `insert`, in place of what was heard.
    /// False for an empty slot, and for a plugin that is stopped or not on this PC.
    pub fn compare_insert(&mut self, insert: InsertRef) -> bool {
        let (strip, slot) = (strip_id(insert.strip), usize::from(insert.slot));
        let Some(held) = self.doc().insert(strip, slot) else {
            return false;
        };
        let id = held.id;
        // The slots of a frozen track do not run (round 14 M7): there is nothing to compare.
        if matches!(strip, StripId::Track(track) if self.doc().is_frozen(track)) {
            return false;
        }
        if self
            .compare()
            .is_some_and(|c| (c.strip, c.insert) == (strip, id))
        {
            return true;
        }
        if held.plugin_ref().is_some()
            && matches!(
                self.plugin_state(PluginPlace::Insert(strip, slot)),
                PluginState::Stopped | PluginState::Missing
            )
        {
            return false;
        }
        let measured_with = measured(strip, slot, held, self.mixer.previews());
        let song_bypassed = held.bypassed;
        let serial = self.next_listen_serial();
        self.listen_to(Listening::Compare(Compare {
            strip,
            insert: id,
            heard_in: !song_bypassed,
            matched: true,
            louder: None,
            measuring: true,
            serial,
            song_bypassed,
            measured_with,
        }));
        true
    }

    /// 「入れる」 (`true`) and 「切る」.
    pub fn set_compare_in(&mut self, heard_in: bool) {
        if let Some(compare) = self.compare_mut() {
            compare.heard_in = heard_in;
        }
    }

    /// 「音量をそろえる」.
    pub fn set_compare_match(&mut self, on: bool) {
        if let Some(compare) = self.compare_mut() {
            compare.matched = on;
        }
    }

    /// The box closes. False when it was not open.
    pub fn end_compare(&mut self) -> bool {
        self.compare().is_some() && self.end_listening()
    }

    /// From the analysis thread: the insert measured under `serial` makes the sound this many
    /// dB louder. A number of an earlier measurement is not taken.
    pub fn compare_loudness(&mut self, serial: u32, louder_db: f32) {
        if let Some(compare) = self.compare_mut()
            && compare.serial == serial
            && louder_db.is_finite()
        {
            compare.louder = Some(tenths(louder_db));
            compare.measuring = false;
        }
    }

    pub fn compare_view(&self) -> Option<CompareView> {
        let compare = self.compare()?;
        let (slot, _) = find(self.doc(), compare.strip, compare.insert)?;
        Some(CompareView {
            insert: InsertRef {
                strip: strip_ref(compare.strip),
                slot: slot as u8,
            },
            heard_in: compare.heard_in,
            matched: compare.matched,
            louder_db: compare.louder,
            measuring: compare.measuring,
        })
    }

    /// The song or a drag changed under the comparison: a change of the insert's 「とばす」 is
    /// what is heard from now on, and a change of its values, its place or what it listens to
    /// is measured anew (the number shown until then is the one before).
    pub(super) fn compare_follows(&mut self) {
        let Some(compare) = self.compare() else {
            return;
        };
        let Some((slot, insert)) = find(self.doc(), compare.strip, compare.insert) else {
            return;
        };
        let bypassed = insert.bypassed;
        let with = measured(compare.strip, slot, insert, self.mixer.previews());
        let again = with != compare.measured_with;
        let serial = again.then(|| self.next_listen_serial());
        let Some(compare) = self.compare_mut() else {
            return;
        };
        if bypassed != compare.song_bypassed {
            compare.song_bypassed = bypassed;
            compare.heard_in = !bypassed;
        }
        if let Some(serial) = serial {
            compare.measured_with = with;
            compare.serial = serial;
            compare.measuring = true;
        }
    }
}

#[cfg(test)]
mod tests;
