//! The piano roll's 「パターン ▾」: a drum pattern is heard once with ▶ and its notes are
//! written into the drum rows with 「置く」 (Enter).

use std::collections::BTreeSet;

use meloet_model::notes::{self, WriteAt};
use meloet_model::{
    BuiltinInstrument, Edit, InstrumentGroup, InstrumentRef, MAX_TICK, Meter, StepKind, Track,
    TrackId,
};
use meloet_protocol::{NoteAt, PatternSampleView, PatternView, SamplePlaying, StatusMessage};
use meloet_sound::phrases::Hits;

use super::{ClipPick, Play};
use crate::catalog::Catalog;
use crate::patterns::{self, Pattern};
use crate::state::Effect;

const STUDIO_KIT: InstrumentRef = InstrumentRef::Builtin(BuiltinInstrument::StudioKit);

impl Play {
    /// The piano roll shows the track's clips with drum rows: a kit of meloet, an SF2 kit, or a
    /// plugin that names its keys.
    fn shows_drums(&self, track: &Track) -> bool {
        !track.kind.is_vocal()
            && (track.instrument.group() == InstrumentGroup::Drums
                || self.instrument_key_names(track.id).is_some())
    }

    /// The keys the kit has when its drum rows are those keys (an SF2 kit the catalog knows, a
    /// plugin that names its keys); `None` when every key of a pattern is a row.
    fn kit_keys(&self, track: &Track, catalog: &Catalog) -> Option<BTreeSet<u8>> {
        match &track.instrument {
            InstrumentRef::Sf2(s) => (catalog.sf2_preset(&s.file, s.bank, s.program))
                .map(|(_, preset)| preset.keys.iter().copied().collect()),
            InstrumentRef::Plugin(_) => (self.instrument_key_names(track.id))
                .map(|names| names.iter().map(|n| n.key).collect()),
            InstrumentRef::Sampler(s) => s.drum_rows().map(|keys| keys.into_iter().collect()),
            InstrumentRef::Sfz(s) if s.kit => {
                (catalog.sfz(&s.file)).map(|info| info.keys.iter().copied().collect())
            }
            InstrumentRef::Builtin(_) | InstrumentRef::Sfz(_) | InstrumentRef::Outside(_) => None,
        }
    }

    /// Every bar that `[start, end)` touches is 4/4.
    fn four_four(&self, start: u64, end: u64) -> bool {
        let map = self.map();
        let mut at = start;
        while at < end {
            let bar = map.meter_at(at);
            if bar.meter != Meter::FOUR_FOUR {
                return false;
            }
            at = map.tick_of_bar(bar.bar + 1);
        }
        true
    }

    /// The rows of 「パターン ▾」.
    pub(super) fn pattern_views(&self) -> Vec<PatternView> {
        patterns::all().iter().map(Pattern::view).collect()
    }

    pub(super) fn pattern_sample_view(&self) -> Option<PatternSampleView> {
        let playing = self.shelf.sample.as_ref().and_then(|s| {
            let p = s.pattern.as_ref()?;
            Some(PatternSampleView {
                id: p.id.clone(),
                playing: Some(SamplePlaying {
                    started_us: s.started_us,
                    length_us: p.length_us,
                }),
            })
        });
        let waiting = self.shelf.sample_waiting.as_ref().and_then(|w| {
            Some(PatternSampleView {
                id: w.pattern.clone()?,
                playing: None,
            })
        });
        playing.or(waiting)
    }

    /// A drum pattern plays, or waits for its kit to be read.
    pub(super) fn plays_pattern(&self) -> bool {
        self.pattern_sample_view().is_some()
    }

    /// The notes of `p` in seconds from its head, and its length, at the tempo of the bar of
    /// the play line.
    pub(super) fn pattern_hits(&self, p: &Pattern) -> (Hits, u64) {
        let map = self.map();
        let head = self.bar_head(self.play_line());
        let from = map.seconds_at(head as f64);
        let at = |ticks: u64| map.seconds_at((head + ticks) as f64) - from;
        let hits = (p.notes.iter())
            .map(|h| {
                let start = at(h.at);
                let length = at(h.at + h.length) - start;
                (start, length, h.piece.note(), h.velocity)
            })
            .collect();
        (hits, (at(p.ticks()) * 1e6).round() as u64)
    }

    /// `PlayPattern`: with the kit of `track` when it is a kit the sample can play (one of
    /// meloet's or an SF2 kit), else with the studio kit. Nothing without the kit's sound, or
    /// without an output.
    pub fn play_pattern(
        &mut self,
        id: &str,
        track: Option<u32>,
        open: bool,
        latency_us: u64,
        effects: &mut Vec<Effect>,
    ) {
        if !open || patterns::find(id).is_none() {
            return;
        }
        let available = self.sounds.available();
        let can = |i: &InstrumentRef| match i {
            InstrumentRef::Builtin(b) => available.contains(b),
            InstrumentRef::Sf2(_) | InstrumentRef::Sampler(_) | InstrumentRef::Sfz(_) => true,
            InstrumentRef::Plugin(_) | InstrumentRef::Outside(_) => false,
        };
        let own = (track.and_then(|t| self.doc().track(TrackId(t))))
            .map(|t| t.instrument.clone())
            .filter(|i| i.group() == InstrumentGroup::Drums && can(i));
        let Some(kit) = own.or(Some(STUDIO_KIT).filter(can)) else {
            return;
        };
        self.sample_when_read(kit, latency_us, Some(id.to_owned()), effects);
    }

    /// `AddPattern`: the notes of `p` from `start`, as `add_notes_at` writes them, as one step
    /// 「パターンを置く」. Returns the notice to show.
    pub(crate) fn add_pattern(
        &mut self,
        take: Option<u32>,
        p: &Pattern,
        start: u64,
        catalog: &Catalog,
        effects: &mut Vec<Effect>,
    ) -> Option<StatusMessage> {
        if self.busy() {
            return None;
        }
        let at = self.write_at(take)?;
        let track = match at {
            WriteAt::Clip(clip) => self.doc().clip(clip).map(|(t, _)| t),
            WriteAt::Track(track) => self.doc().track(track),
        }?;
        if !self.shows_drums(track) {
            return None;
        }
        let end = start
            .checked_add(p.ticks())
            .filter(|&end| end <= MAX_TICK)?;
        if !self.four_four(start, end) {
            return Some(StatusMessage::PatternNeedsFourFour);
        }
        let keys = self.kit_keys(track, catalog);
        let (given, left_out): (Vec<NoteAt>, Vec<NoteAt>) = (p.notes_at(start).into_iter())
            .map(|n| NoteAt {
                start: n.start,
                length: n.length,
                key: n.key,
                velocity: n.velocity,
            })
            .partition(|n| keys.as_ref().is_none_or(|k| k.contains(&n.key)));
        let missing = (!left_out.is_empty()).then_some(StatusMessage::PatternKeysMissing {
            count: left_out.len() as u32,
        });
        let Some(first) = given.iter().map(|n| n.start).min() else {
            return missing;
        };
        // Into the clip that is there, so that the notes it has are known and not doubled.
        let into = match at {
            WriteAt::Clip(clip) => self.doc().clip(clip).map(|(_, c)| c),
            WriteAt::Track(_) => (track.clips.iter()).find(|c| c.start <= first && first < c.end),
        };
        let there: BTreeSet<(i64, u8)> = into.map_or_else(BTreeSet::new, |c| {
            let Some(shown) = c.keys().get(c.active) else {
                return BTreeSet::new();
            };
            let zero = c.zero(shown);
            (shown.take.notes.iter())
                .map(|n| (zero + n.start as i64, n.key))
                .collect()
        });
        let write = into.map_or(at, |c| WriteAt::Clip(c.id));
        let given: Vec<NoteAt> = (given.into_iter())
            .filter(|n| !there.contains(&(n.start as i64, n.key)))
            .collect();
        let Some(fitting) = self.fitting_notes(write, &given) else {
            return missing;
        };
        let Ok(written) = notes::write_notes(self.doc(), write, &fitting) else {
            return missing;
        };
        let clip = written.clip;
        let track = written.edit.doc.clip(clip).map(|(t, _)| t.id)?;
        let e = Edit {
            doc: written.edit.doc,
            step: StepKind::PlacePattern { track, clip },
        };
        let pick = matches!(at, WriteAt::Track(_)).then(|| ClipPick::one(clip));
        if !self.apply_selecting(e, Some((written.selected, false)), pick, effects) {
            return None;
        }
        self.locate(end, effects);
        missing
    }
}

#[cfg(test)]
mod tests;
