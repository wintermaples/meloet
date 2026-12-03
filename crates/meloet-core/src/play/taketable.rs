//! The take table (docs/architecture.md 27-33): 「歌詞の行 × テイク」 of a vocal
//! clip. The table and what is heard of it are neither a step nor part of the song; a cell
//! is chosen with `AudioCommand::SetComp` (`comp.rs`).
//!
//! The rules of the rows, the cuts and the take a row is filled with are
//! `meloet_model::audio::comp::table`; the marks of a cell are those of 「歌い直しリスト」
//! (`meloet_model::retake::line_marks`, each take placed with `retake::sung_of`). This keeps
//! the voices of the clip's takes (found as the list's are, one at a time, after the shown
//! clip's, the lead's and the list's) and what is heard:
//!
//! - **Hearing a cell** tells the engine the clips of the track with the heard clip playing
//!   the row in that take (`EngineOp::Clips`, as a step that set that comp would), turns the
//!   engine's loop off and plays from the head of the bar before the row's bar. The song is
//!   not touched. It ends when the play line is [`HEARD_TAIL`] past the row (the song stops
//!   and the play line goes back to where it played from), when the song stops or records,
//!   and when the table closes; then the engine is told the song's clips again, unless a
//!   step told it them since (the clips of the track are other ones than when it was told).

use std::sync::Arc;

use meloet_model::song::{Clip, ClipTake};
use meloet_model::{
    AudioTake, CellScore, ClipId, CompPiece, LineMarks, LineSpan, LyricId, Sung, TICKS_PER_QUARTER,
    TakeId, TrackId, best_take, comp_with, guide_notes, line_marks, line_spans, sung_there,
    table_rows, take_over,
};
use meloet_protocol::{
    AudioClipState, RetakeLate, RetakeOff, TakeCell, TakeColumn, TakeHeard, TakeRow,
    TakeTableState, TakeTableView, TransportState,
};

use super::retake::sung_of;
use super::told::HeardBy;
use super::voice::key_of;
use super::{HEARD_CATCH_UP_US, Play};
use crate::feed::EngineOp;
use crate::state::Effect;
use crate::voice::{Voice, VoiceAsk, VoiceKey};

/// What is heard of a cell goes on this far past its row, so the join with the next row is
/// heard.
pub const HEARD_TAIL: u64 = TICKS_PER_QUARTER;

/// What the table keeps between inputs.
#[derive(Debug, Default)]
pub(crate) struct TableBook {
    /// The vocal clip whose table is open.
    open: Option<ClipId>,
    /// The voices of the takes of the open clip.
    voices: Vec<(VoiceKey, Arc<Voice>)>,
    /// Takes whose audio could not be read; not asked for again until the files change.
    failed: Vec<VoiceKey>,
    /// Bumped when `voices` or `failed` change.
    generation: u64,
    /// The table as last worked out, and what it was worked out from.
    table: Option<(TableKey, Table)>,
    heard: Option<HeardLine>,
    /// The song (`Play::serial`) the open table belongs to.
    serial: u32,
}

impl TableBook {
    /// The files of the song are found, read or lost: what could not be read may be now.
    pub(super) fn files_changed(&mut self) {
        if !self.failed.is_empty() {
            self.failed.clear();
            self.generation += 1;
        }
    }
}

/// What the table depends on: the clip, whether its track is frozen, the guide's notes, the
/// lines, the tempo, the voices.
#[derive(Debug, Clone, PartialEq, Eq)]
struct TableKey {
    clip: usize,
    frozen: bool,
    guide: Option<usize>,
    lyrics: usize,
    timeline: usize,
    generation: u64,
    /// The takes whose audio can be read now.
    readable: usize,
}

#[derive(Debug)]
struct Table {
    /// Without `heard`.
    view: TakeTableView,
    /// Where each row's line starts, in ticks of the song.
    starts: Vec<u64>,
}

/// The cell that is heard.
#[derive(Debug)]
struct HeardLine {
    clip: ClipId,
    track: TrackId,
    /// `TakeRow::from` of the row.
    from: u64,
    take: TakeId,
    /// The clips of the song's track when the engine was told other ones in their place;
    /// `None` when it has the song's.
    told: Option<Vec<Arc<Clip>>>,
    /// The engine's loop was turned off for it.
    unlooped: bool,
    /// Where it plays from and where it stops, in ticks of the song.
    lead: u64,
    stop: u64,
    started_us: u64,
    /// The play line was seen between `lead` and `stop` since it started.
    rolling: bool,
}

fn same_clips(a: &[Arc<Clip>], b: &[Arc<Clip>]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| Arc::ptr_eq(a, b))
}

impl Play {
    pub fn take_table_view(&self) -> Option<TakeTableView> {
        self.table.open?;
        let (_, table) = self.table.table.as_ref()?;
        let heard = (self.table.heard.as_ref()).map(|h| TakeHeard {
            from: h.from,
            take: h.take.0,
        });
        Some(TakeTableView {
            heard,
            ..table.view.clone()
        })
    }

    /// `ArrangeCommand::OpenTakeTable`: of a vocal clip of two takes or more.
    pub fn open_take_table(&mut self, clip: u32) {
        let id = ClipId(clip);
        let fits = (self.doc().clip(id)).is_some_and(|(_, c)| c.takes.vocal().len() >= 2);
        if fits {
            self.table.open = Some(id);
            self.table.serial = self.serial;
        }
    }

    /// `ArrangeCommand::CloseTakeTable`, and Esc: what is heard stops. False when no table was
    /// open.
    pub fn close_take_table(&mut self, effects: &mut Vec<Effect>) -> bool {
        if self.table.open.take().is_none() {
            return false;
        }
        self.stop_take_hearing(effects);
        true
    }

    /// The table that is open, when its clip is still one a table can be open for.
    fn table_clip(&self) -> Option<(&Arc<meloet_model::Track>, &Arc<Clip>)> {
        let (track, clip) = self.doc().clip(self.table.open?)?;
        (clip.takes.vocal().len() >= 2).then_some((track, clip))
    }

    fn table_voice(&self, key: &VoiceKey) -> Option<&Arc<Voice>> {
        (self.table.voices.iter())
            .find(|(k, _)| k == key)
            .map(|(_, v)| v)
            .or_else(|| self.voice.get(key))
    }

    /// After every input, after `follow_retake`: asks for the voice of a take of the open
    /// clip when nothing else is asked for, keeps the voices found, works the table out
    /// again when what it stands on changed, and ends what is heard when it is over.
    pub fn follow_take_table(&mut self, effects: &mut Vec<Effect>) {
        // Another song: its clips are not those the table named.
        if self.table.serial != self.serial {
            self.table.serial = self.serial;
            self.table.open = None;
            self.table.failed.clear();
        }
        if self.table.open.is_some() && self.table_clip().is_none() {
            self.table.open = None;
        }
        let Some((_, clip)) = self.table_clip() else {
            self.table.voices.clear();
            self.table.table = None;
            self.stop_take_hearing(effects);
            return;
        };
        // The voices found since, from the book of the piano roll; what is not wanted goes.
        let wanted: Vec<(VoiceKey, u32, AudioClipState)> = (clip.takes.vocal().iter())
            .map(|t| {
                let source = &t.take.source;
                (
                    key_of(&t.take),
                    source.sample_rate,
                    self.audio_state(source),
                )
            })
            .collect();
        let mut changed = false;
        for (key, ..) in &wanted {
            if !self.table.voices.iter().any(|(k, _)| k == key)
                && let Some(v) = self.voice.get(key)
            {
                self.table.voices.push((*key, v.clone()));
                changed = true;
            }
            if self.voice.failed(key) && !self.table.failed.contains(key) {
                self.table.failed.push(*key);
                changed = true;
            }
        }
        let before = self.table.voices.len();
        (self.table.voices).retain(|(k, _)| wanted.iter().any(|(w, ..)| w == k));
        if changed || before != self.table.voices.len() {
            self.table.generation += 1;
        }
        if self.voice.asked.is_none() {
            let open = wanted.iter().find(|(key, _, state)| {
                *state == AudioClipState::Ready
                    && self.table_voice(key).is_none()
                    && !self.table.failed.contains(key)
            });
            if let Some(&(key, source_rate, _)) = open {
                let ask = VoiceAsk {
                    key,
                    source_rate,
                    sample_rate: self.audio_rate().unwrap_or(source_rate),
                };
                self.voice.asked = Some(key);
                effects.push(Effect::ListenVoice(ask));
            }
        }
        self.work_out_table();
        self.follow_take_hearing(effects);
    }

    fn work_out_table(&mut self) {
        let Some((track, clip)) = self.table_clip() else {
            return;
        };
        let doc = self.doc();
        let guide = self.guide_track().and_then(|g| doc.track(g));
        let key = TableKey {
            clip: Arc::as_ptr(clip) as usize,
            frozen: doc.is_frozen(track.id),
            guide: guide.map(|g| Arc::as_ptr(g) as usize),
            lyrics: Arc::as_ptr(&doc.lyrics) as usize,
            timeline: Arc::as_ptr(&doc.timeline) as usize,
            generation: self.table.generation,
            readable: (clip.takes.vocal().iter())
                .filter(|t| self.audio_state(&t.take.source) == AudioClipState::Ready)
                .count(),
        };
        if self.table.table.as_ref().is_some_and(|(k, _)| *k == key) {
            return;
        }
        let guide = guide.map(|g| guide_notes(g)).unwrap_or_default();
        let table = self.table_of(track.id, clip, key.frozen, &guide);
        self.table.table = Some((key, table));
    }

    fn table_of(
        &self,
        track: TrackId,
        clip: &Clip,
        frozen: bool,
        guide: &[meloet_model::GuideNote],
    ) -> Table {
        let doc = self.doc();
        let map = self.map();
        let takes = clip.takes.vocal();
        let mut view = TakeTableView {
            clip: clip.id.0,
            track: track.0,
            state: TakeTableState::Listening,
            lines: false,
            guide: !guide.is_empty(),
            frozen,
            takes: (takes.iter().enumerate())
                .map(|(i, t)| TakeColumn {
                    take_id: t.take.id.0,
                    number: i as u32 + 1,
                })
                .collect(),
            rows: Vec::new(),
            heard: None,
        };
        // What each take sings over the clip; `None` for one that cannot be read.
        let mut listening = false;
        let sung: Vec<Option<Sung>> = (takes.iter())
            .map(|take| self.take_sung(clip, take, &mut listening))
            .collect();
        if listening {
            return Table {
                view,
                starts: Vec::new(),
            };
        }
        let words: Vec<&[(f64, f64)]> = (sung.iter())
            .map(|s| s.as_ref().map_or(&[][..], |s| &s.words[..]))
            .collect();
        let lines = line_spans(&doc.lyrics, &map);
        let rows = table_rows(&lines, (clip.start, clip.end), &words, &map);
        // The marks of each take, measured over the rows as they are cut.
        let spans: Vec<LineSpan> = (rows.iter().enumerate())
            .map(|(i, r)| LineSpan {
                line: LyricId(i as u32),
                start: r.from,
                end: r.to,
            })
            .collect();
        let marks: Vec<Option<Vec<LineMarks>>> = (sung.iter())
            .map(|s| s.as_ref().map(|s| line_marks(&spans, guide, s, &map)))
            .collect();
        view.state = TakeTableState::Ready;
        view.lines = rows.iter().any(|r| r.line.is_some());
        view.rows = (rows.iter().enumerate())
            .map(|(i, row)| {
                let sings = sung_there(&words, row.from, row.to);
                let found: Vec<Option<&LineMarks>> = (marks.iter().zip(&sings))
                    .map(|(m, &sings)| m.as_ref().filter(|_| sings).map(|m| &m[i]))
                    .collect();
                let scores: Vec<CellScore> = found.iter().map(|m| score_of(*m)).collect();
                let (from, to) = (row.from - clip.start, row.to - clip.start);
                let chosen = take_over(&clip.comp, clip.active, from, to);
                let best = best_take(&scores, chosen);
                TakeRow {
                    line: row.line.map(|l| l.0),
                    text: (row.line.and_then(|l| doc.lyric(l)))
                        .map_or_else(String::new, |l| l.text.clone()),
                    bar: map.meter_at(row.start).bar + 1,
                    from,
                    to,
                    chosen: chosen.and_then(|t| takes.get(t)).map(|t| t.take.id.0),
                    cells: (found.iter().enumerate())
                        .map(|(t, m)| cell_of(*m, best == Some(t)))
                        .collect(),
                }
            })
            .collect();
        Table {
            view,
            starts: rows.iter().map(|r| r.start).collect(),
        }
    }

    /// What `take` sings over `clip`. `None` for a take that does not read, or whose file is
    /// not found or still read in; `listening` is set for one whose voice is still looked
    /// for.
    fn take_sung(
        &self,
        clip: &Clip,
        take: &ClipTake<AudioTake>,
        listening: &mut bool,
    ) -> Option<Sung> {
        let key = key_of(&take.take);
        match self.table_voice(&key) {
            Some(voice) => Some(sung_of(
                voice,
                clip,
                take,
                clip.start,
                clip.end,
                &self.map(),
            )),
            None => {
                let ready = self.audio_state(&take.take.source) == AudioClipState::Ready;
                *listening |= ready && !self.table.failed.contains(&key);
                None
            }
        }
    }

    /// `ArrangeCommand::HearTakeLine`. The rules of what is heard are at the top of this module.
    pub fn hear_take_line(
        &mut self,
        clip: u32,
        from: u64,
        take: u32,
        can_play: bool,
        effects: &mut Vec<Effect>,
    ) {
        if self.busy() || !can_play || self.auditioning() {
            return;
        }
        let Some((_, table)) = &self.table.table else {
            return;
        };
        let view = &table.view;
        let found = (view.rows.iter().position(|r| r.from == from))
            .zip(view.takes.iter().position(|t| t.take_id == take));
        let Some((row, column)) = found else {
            return;
        };
        let (to, start) = (view.rows[row].to, table.starts[row]);
        if self.table.open != Some(ClipId(clip))
            || view.clip != clip
            || view.frozen
            || !view.rows[row].cells[column].sung
        {
            return;
        }
        let Some((track, c)) = self.table_clip() else {
            return;
        };
        let (track_id, clip_start, length) = (track.id, c.start, c.end - c.start);
        // The song's clips of the track, the heard one playing the row in the take.
        let whole = [CompPiece {
            from: 0,
            take: c.active,
        }];
        let plays = if c.comp.is_empty() {
            &whole[..]
        } else {
            &c.comp
        };
        let pieces = comp_with(plays, length, from, to, column);
        let heard: Option<Vec<Arc<Clip>>> = (pieces.as_slice() != plays).then(|| {
            (track.clips.iter())
                .map(|other| match other.id == c.id {
                    true => Arc::new(Clip {
                        comp: pieces.clone(),
                        ..Clip::clone(other)
                    }),
                    false => Arc::clone(other),
                })
                .collect()
        });
        let songs = track.clips.clone();

        // The position is a place of the song, not of another order that is heard, and the
        // clips are the song's, not those of a proposal.
        self.leave_heard(HeardBy::TakeLine, effects);
        if self.state == TransportState::Playing {
            self.stop(effects);
        }
        let was = self.table.heard.take();
        let had = was.as_ref().is_some_and(|w| w.told.is_some());
        let unlooped = was.as_ref().is_some_and(|w| w.unlooped) || self.loop_on().is_some();
        let seat = self.seats.of(track_id);
        let told = match (heard, seat) {
            (Some(clips), Some(seat)) => {
                let clips = super::audiosync::audio_clips_of(&clips);
                effects.push(Effect::Engine(EngineOp::Clips { seat, clips }));
                Some(songs)
            }
            // The cell that plays already: the song's clips, if the engine has other ones.
            (None, Some(seat)) if had => {
                let clips = super::audiosync::audio_clips_of(&songs);
                effects.push(Effect::Engine(EngineOp::Clips { seat, clips }));
                None
            }
            _ => None,
        };
        if unlooped {
            effects.push(Effect::Engine(EngineOp::Loop {
                start: 0,
                end: 0,
                on: false,
            }));
        }
        let map = self.map();
        let lead = map.tick_of_bar(map.meter_at(start).bar.saturating_sub(1));
        self.table.heard = Some(HeardLine {
            clip: ClipId(clip),
            track: track_id,
            from,
            take: TakeId(take),
            told,
            unlooped,
            lead,
            stop: clip_start + to + HEARD_TAIL,
            started_us: self.now_us,
            rolling: false,
        });
        self.sections_located();
        self.position = lead;
        self.homed_at_us = None;
        self.located_at_us = None;
        self.state = TransportState::Playing;
        self.last_heard = None;
        effects.push(Effect::Engine(EngineOp::Play { from: lead }));
    }

    /// Whether a cell of the table is heard.
    pub fn hears_take_line(&self) -> bool {
        self.table.heard.is_some()
    }

    /// The engine has the song's clips and its loop again; the transport is left as it is.
    /// False when nothing was heard.
    pub(super) fn end_take_hearing(&mut self, effects: &mut Vec<Effect>) -> bool {
        let Some(heard) = self.table.heard.take() else {
            return false;
        };
        let doc = self.doc();
        // A step that changed the clips of the track told the engine the song's already;
        // a frozen track plays its baked sound.
        if let Some(told) = &heard.told
            && let Some(track) = doc.track(heard.track)
            && same_clips(&track.clips, told)
            && !doc.is_frozen(heard.track)
            && let Some(seat) = self.seats.of(heard.track)
        {
            let clips = super::audiosync::audio_clips_of(&track.clips);
            effects.push(Effect::Engine(EngineOp::Clips { seat, clips }));
        }
        if heard.unlooped {
            self.send_loop(effects);
        }
        true
    }

    /// What is heard ends, and the song stops if it still plays for it.
    fn stop_take_hearing(&mut self, effects: &mut Vec<Effect>) {
        if self.table.heard.is_some() && self.state == TransportState::Playing {
            self.stop(effects);
        }
        self.end_take_hearing(effects);
    }

    fn follow_take_hearing(&mut self, effects: &mut Vec<Effect>) {
        let Some(heard) = &self.table.heard else {
            return;
        };
        let (clip, track, lead, stop) = (heard.clip, heard.track, heard.lead, heard.stop);
        // The song stopped or records, or the play line was put somewhere by hand.
        if self.state != TransportState::Playing || self.located_at_us.is_some() {
            self.end_take_hearing(effects);
            return;
        }
        if self.table.open != Some(clip) || self.doc().is_frozen(track) {
            self.stop_take_hearing(effects);
            return;
        }
        // A step changed the clips of the track: the engine was told the song's.
        let stale = heard.told.as_ref().is_some_and(|told| {
            let clips = self.doc().track(track).map(|t| &t.clips);
            !clips.is_some_and(|clips| same_clips(clips, told))
        });
        // Just after the start the heard line still shows where the song was before.
        let caught_up = self.now_us >= heard.started_us + HEARD_CATCH_UP_US;
        let now = (self.heard.and_then(|h| h.moving_tick())).filter(|_| caught_up);
        let Some(heard) = &mut self.table.heard else {
            return;
        };
        if stale {
            heard.told = None;
        }
        let Some(now) = now else {
            return;
        };
        if (lead..stop).contains(&now) {
            heard.rolling = true;
        } else if heard.rolling && now >= stop {
            self.stop(effects);
            self.end_take_hearing(effects);
            self.locate(lead, effects);
        }
    }
}

fn score_of(marks: Option<&LineMarks>) -> CellScore {
    match marks {
        Some(m) => CellScore {
            sung: true,
            marks: m.off.len() + m.late.len() + m.clipped.len(),
            measured: m.measured,
            mean_cents: m.mean_cents,
        },
        None => CellScore {
            sung: false,
            marks: 0,
            measured: 0,
            mean_cents: 0.0,
        },
    }
}

fn cell_of(marks: Option<&LineMarks>, best: bool) -> TakeCell {
    let Some(m) = marks else {
        return TakeCell {
            sung: false,
            off: None,
            off_more: 0,
            late: None,
            late_more: 0,
            clipped: 0,
            measured: false,
            best: false,
        };
    };
    TakeCell {
        sung: true,
        off: m.off.first().map(|o| RetakeOff {
            tick: o.tick,
            key: o.key,
            cents: o.cents,
        }),
        off_more: m.off.len().saturating_sub(1) as u32,
        late: m.late.first().map(|l| RetakeLate {
            tick: l.tick,
            key: l.key,
            ms: l.ms,
        }),
        late_more: m.late.len().saturating_sub(1) as u32,
        clipped: m.clipped.len() as u32,
        measured: m.measured > 0,
        best,
    }
}

#[cfg(test)]
mod tests;
