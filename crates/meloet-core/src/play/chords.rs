//! The 「コード」 lane: chords, key changes, the tracks that follow the chords,
//! 「ノートから読む」 and 「進行から並べる」 into the lane. Each change to the song is one step,
//! and none happens while counting in or recording. Writing, changing and moving select the
//! chord or the key change, as a part of the step; deleting is `delete_timeline`.

use meloet_model::chords::{self as edits, Chord, ChordQuality, SongKey};
use meloet_model::edit::EditError;
use meloet_model::notes::{self, WriteAt};
use meloet_model::{ChordId, Doc, Edit, KeyChangeId, MAX_TICK, StepKind, TrackId};
use meloet_protocol as p;
use meloet_protocol::{ChordAt, NoteAt, StatusMessage, TimelineRef};

use super::{ClipPick, Play};
use crate::state::Effect;

pub(super) fn quality_of(q: p::ChordQuality) -> ChordQuality {
    match q {
        p::ChordQuality::Major => ChordQuality::Major,
        p::ChordQuality::Minor => ChordQuality::Minor,
        p::ChordQuality::Seventh => ChordQuality::Seventh,
        p::ChordQuality::MajorSeventh => ChordQuality::MajorSeventh,
        p::ChordQuality::MinorSeventh => ChordQuality::MinorSeventh,
        p::ChordQuality::Sus4 => ChordQuality::Sus4,
        p::ChordQuality::Sus2 => ChordQuality::Sus2,
        p::ChordQuality::Dim => ChordQuality::Dim,
        p::ChordQuality::Aug => ChordQuality::Aug,
        p::ChordQuality::HalfDim => ChordQuality::HalfDim,
        p::ChordQuality::DimSeventh => ChordQuality::DimSeventh,
        p::ChordQuality::Add9 => ChordQuality::Add9,
    }
}

pub(super) fn quality_view(q: ChordQuality) -> p::ChordQuality {
    match q {
        ChordQuality::Major => p::ChordQuality::Major,
        ChordQuality::Minor => p::ChordQuality::Minor,
        ChordQuality::Seventh => p::ChordQuality::Seventh,
        ChordQuality::MajorSeventh => p::ChordQuality::MajorSeventh,
        ChordQuality::MinorSeventh => p::ChordQuality::MinorSeventh,
        ChordQuality::Sus4 => p::ChordQuality::Sus4,
        ChordQuality::Sus2 => p::ChordQuality::Sus2,
        ChordQuality::Dim => p::ChordQuality::Dim,
        ChordQuality::Aug => p::ChordQuality::Aug,
        ChordQuality::HalfDim => p::ChordQuality::HalfDim,
        ChordQuality::DimSeventh => p::ChordQuality::DimSeventh,
        ChordQuality::Add9 => p::ChordQuality::Add9,
    }
}

pub(super) fn chord_of(c: p::ChordName) -> Option<Chord> {
    Chord::new(c.root, quality_of(c.quality))
}

pub(super) fn chord_view(c: Chord) -> p::ChordName {
    p::ChordName {
        root: c.root(),
        quality: quality_view(c.quality),
    }
}

fn key_of(k: p::KeyName) -> Option<SongKey> {
    SongKey::new(k.root, super::model_scale_mode(k.mode))
}

pub(super) fn key_view(k: SongKey) -> p::KeyName {
    p::KeyName {
        root: k.root(),
        mode: super::scale_mode(k.mode),
    }
}

pub(super) fn view(doc: &Doc) -> p::ChordLaneView {
    let map = meloet_model::TempoMap::new(&doc.timeline);
    p::ChordLaneView {
        chords: (edits::chord_spans(doc, &map).into_iter())
            .map(|s| p::ChordView {
                id: s.id.0,
                tick: s.tick,
                end: s.end,
                chord: chord_view(s.chord),
            })
            .collect(),
        keys: (doc.chords.keys.iter())
            .map(|k| p::KeyChangeView {
                id: k.id.0,
                tick: k.tick,
                key: key_view(k.key),
            })
            .collect(),
        followers: (doc.chords.followers.iter())
            .filter(|&&t| doc.track(t).is_some())
            .map(|t| t.0)
            .collect(),
    }
}

/// The key where the lane has no key change: the piano roll's scale while it is locked.
fn scale_key(play: &Play) -> Option<SongKey> {
    let scale = play.song.session.roll.scale;
    scale
        .lock
        .then(|| SongKey::new(scale.root(), scale.mode))
        .flatten()
}

impl Play {
    /// A new chord at the head of the beat `tick` is in.
    pub fn add_chord(&mut self, tick: u64, chord: p::ChordName, effects: &mut Vec<Effect>) {
        if self.busy() {
            return;
        }
        let Some(chord) = chord_of(chord) else {
            return;
        };
        let map = self.map();
        let at = map.meter_at(tick.min(MAX_TICK));
        let per_beat = at.meter.ticks_per_beat();
        let head = at.bar_tick + (tick.min(MAX_TICK) - at.bar_tick) / per_beat * per_beat;
        let Ok((e, id)) = edits::add_chord(self.doc(), head, chord) else {
            return;
        };
        if self.apply(e, effects) {
            self.select_in_step(TimelineRef::Chord { id: id.0 }, true);
        }
    }

    pub fn set_chord(&mut self, id: u32, chord: p::ChordName, effects: &mut Vec<Effect>) {
        if self.busy() {
            return;
        }
        let Some(chord) = chord_of(chord) else {
            return;
        };
        let edited = edits::set_chord(self.doc(), ChordId(id), chord, scale_key(self));
        self.timeline_step(edited, TimelineRef::Chord { id }, effects);
    }

    /// `tick` as the screen snapped it to the grid.
    pub fn move_chord(&mut self, id: u32, tick: u64, effects: &mut Vec<Effect>) {
        if self.busy() {
            return;
        }
        let edited =
            edits::move_chord(self.doc(), ChordId(id), tick.min(MAX_TICK), scale_key(self));
        self.timeline_step(edited, TimelineRef::Chord { id }, effects);
    }

    /// For `delete_timeline`.
    pub(super) fn chord_deleted(&self, id: u32) -> Result<Edit, EditError> {
        edits::delete_chord(self.doc(), ChordId(id), scale_key(self))
    }

    /// A key change at the head of the bar `tick` is in.
    pub fn add_key_change(&mut self, tick: u64, key: p::KeyName, effects: &mut Vec<Effect>) {
        if self.busy() {
            return;
        }
        let Some(key) = key_of(key) else {
            return;
        };
        let head = self.map().meter_at(tick.min(MAX_TICK)).bar_tick;
        let Ok((e, id)) = edits::add_key_change(self.doc(), head, key) else {
            return;
        };
        if self.apply(e, effects) {
            self.select_in_step(TimelineRef::KeyChange { id: id.0 }, true);
        }
    }

    pub fn set_key_change(&mut self, id: u32, key: p::KeyName, effects: &mut Vec<Effect>) {
        if self.busy() {
            return;
        }
        let Some(key) = key_of(key) else {
            return;
        };
        let edited = edits::set_key_change(self.doc(), KeyChangeId(id), key);
        self.timeline_step(edited, TimelineRef::KeyChange { id }, effects);
    }

    pub fn move_key_change(&mut self, id: u32, tick: u64, effects: &mut Vec<Effect>) {
        if self.busy() {
            return;
        }
        let edited = edits::move_key_change(self.doc(), KeyChangeId(id), tick.min(MAX_TICK));
        self.timeline_step(edited, TimelineRef::KeyChange { id }, effects);
    }

    /// 「ノートから読む」. Returns the notice to show.
    pub fn read_chords(&mut self, track: u32, effects: &mut Vec<Effect>) -> Option<StatusMessage> {
        if self.busy() {
            return None;
        }
        match edits::read_chords(self.doc(), TrackId(track), scale_key(self)) {
            Ok((e, _)) => {
                let _made = self.apply(e, effects);
                None
            }
            Err(EditError::Unchanged) => Some(StatusMessage::NoChordsRead),
            Err(_) => None,
        }
    }

    /// 「並べる」 of 「進行から並べる ▾」: the notes as `add_notes_at`, and `chords` into the lane
    /// from the first one to where the notes end, one step. Returns the notice to show.
    pub fn place_progression(
        &mut self,
        take: Option<u32>,
        given: &[NoteAt],
        chords: &[ChordAt],
        effects: &mut Vec<Effect>,
    ) -> Option<StatusMessage> {
        if self.busy() {
            return None;
        }
        let at = self.write_at(take)?;
        let notes = self.fitting_notes(at, given)?;
        let written = match notes::write_notes(self.doc(), at, &notes) {
            Ok(w) => w,
            Err(EditError::Overlap) => return Some(StatusMessage::NotesNotWritten),
            Err(_) => return None,
        };
        let chords: Vec<(u64, Chord)> = (chords.iter())
            .filter_map(|c| Some((c.tick, chord_of(c.chord)?)))
            .collect();
        let from = chords.iter().map(|&(t, _)| t).min();
        let to = notes.iter().map(|n| n.end()).max();
        let (doc, count) = match (from, to) {
            (Some(from), Some(to)) if from < to => {
                edits::place_chords(&written.edit.doc, from, to, &chords).ok()?
            }
            _ => (written.edit.doc, 0),
        };
        let edit = Edit {
            doc,
            step: StepKind::PlaceProgression {
                clip: written.clip,
                count,
            },
        };
        let pick = matches!(at, WriteAt::Track(_)).then(|| ClipPick::one(written.clip));
        let _made = self.apply_selecting(edit, Some((written.selected, false)), pick, effects);
        None
    }

    /// 「コードについて行く」 of a track's menu.
    pub fn set_follow_chords(&mut self, track: u32, on: bool, effects: &mut Vec<Effect>) {
        if self.busy() {
            return;
        }
        if let Ok(e) = edits::set_follow(self.doc(), TrackId(track), on) {
            let _made = self.apply(e, effects);
        }
    }
}

#[cfg(test)]
mod tests;
