//! 「お手本」 and 「歌い直しリスト」 (docs/architecture.md 27-21): which keys track
//! is the guide melody, and the lyric lines a vocal track should sing again. Neither is a step
//! or part of the song.
//!
//! The rules of a line are `meloet_model::retake`; this places what a take sang in the song
//! ([`sung_of`], which the take table uses too) and keeps the voices the list needs. The
//! voices are found as those of 「音程を直す」 are (`Effect::ListenVoice`, one at a time,
//! after the shown clip's and the lead's), and kept here while the list is open, however many clips the track has.

use std::sync::Arc;

use meloet_model::audio::warp::WarpMap;
use meloet_model::song::{Clip, ClipTake, ClipTakes};
use meloet_model::{
    AudioTake, FileClock, LineMarks, Sung, SungPoint, TempoMap, TrackId, TrackKind, guide_notes,
    line_marks, line_spans, melody_height, pick_melody,
};
use meloet_protocol::{
    AudioClipState, GuideChoice, RetakeLate, RetakeOff, RetakeRow, RetakeState, RetakeView,
    SingGuideView,
};

use super::Play;
use super::voice::key_of;
use crate::state::Effect;
use crate::voice::{Voice, VoiceAsk, VoiceKey};

/// What the list and the guide keep between inputs.
#[derive(Debug)]
pub(crate) struct RetakeBook {
    pub(super) guide: GuideChoice,
    /// The vocal track whose list is open.
    pub(super) open: Option<TrackId>,
    /// The voices of the takes the open list measures.
    voices: Vec<(VoiceKey, Arc<Voice>)>,
    /// Takes whose audio could not be read; not asked for again until the files change.
    failed: Vec<VoiceKey>,
    /// Bumped when `voices` or `failed` change.
    generation: u64,
    /// How high the melody of each track is (`meloet_model::melody_height`), by the track as
    /// it was (a pointer): an edit works out only the track it changed.
    heights: Vec<(usize, TrackId, Option<f64>)>,
    /// The guide 「自動」 picked from them.
    auto: Option<TrackId>,
    /// The list as last worked out, and what it was worked out from.
    list: Option<(ListKey, RetakeView)>,
    /// The song (`Play::serial`) the choice of the guide and the open list belong to.
    serial: u32,
}

impl Default for RetakeBook {
    fn default() -> RetakeBook {
        RetakeBook {
            guide: GuideChoice::Auto,
            open: None,
            voices: Vec::new(),
            failed: Vec::new(),
            generation: 0,
            heights: Vec::new(),
            auto: None,
            list: None,
            serial: 0,
        }
    }
}

/// What the list depends on: the track's clips, the guide's notes, the lines, the tempo, the
/// voices.
#[derive(Debug, Clone, PartialEq, Eq)]
struct ListKey {
    track: usize,
    guide: Option<usize>,
    lyrics: usize,
    timeline: usize,
    generation: u64,
    /// The takes whose audio can be read now.
    readable: usize,
}

impl RetakeBook {
    /// The files of the song are found, read or lost: what could not be read may be now.
    pub(super) fn files_changed(&mut self) {
        if !self.failed.is_empty() {
            self.failed.clear();
            self.generation += 1;
        }
    }
}

/// One piece of a vocal clip: the take that sounds there and the ticks.
struct Piece<'a> {
    take: &'a ClipTake<AudioTake>,
    from: u64,
    to: u64,
}

/// The pieces of `clip`: its shown take over the whole clip, or the takes of 「いいとこ取り」.
fn pieces(clip: &Clip) -> Vec<Piece<'_>> {
    let ClipTakes::Vocal { takes, .. } = &clip.takes else {
        return Vec::new();
    };
    if clip.comp.is_empty() {
        return (takes.get(clip.active).into_iter())
            .map(|take| Piece {
                take,
                from: clip.start,
                to: clip.end,
            })
            .collect();
    }
    (clip.comp.iter().enumerate())
        .filter_map(|(i, p)| {
            let to = clip
                .comp
                .get(i + 1)
                .map_or(clip.end, |n| clip.start + n.from);
            Some(Piece {
                take: takes.get(p.take)?,
                from: clip.start + p.from,
                to,
            })
        })
        .filter(|p| p.from < p.to)
        .collect()
}

/// What `take` (its voice `voice`) sings in `clip` over the ticks `from..to`, placed in the song
/// as it sounds: through the clip's place, its tempo when it follows the song's, and the
/// take's warp markers.
pub(crate) fn sung_of(
    voice: &Voice,
    clip: &Clip,
    take: &ClipTake<AudioTake>,
    from: u64,
    to: u64,
    map: &TempoMap,
) -> Sung {
    let follow = clip.takes.shape().is_some_and(|s| s.follow);
    let audio = &take.take;
    let clock = FileClock::new(
        clip.zero(take),
        audio.first_frame as f64,
        f64::from(audio.source.sample_rate),
        audio.sync.as_ref().filter(|_| follow),
    );
    let warp = WarpMap::new(&audio.warp, 1.0);
    let tick_of = |frame: f64| clock.tick_at(map, warp.at_of(frame));
    let inside = |t: f64| (from as f64..to as f64).contains(&t);
    let r = voice.to_source();
    let track = &voice.track;
    let points = (track.notes.iter().enumerate())
        .map(|(i, &note)| SungPoint {
            tick: tick_of((track.first + (i * track.hop) as i64) as f64 * r),
            note,
        })
        .filter(|p| inside(p.tick))
        .collect();
    let words = (voice.words.iter())
        .map(|&(a, b)| {
            let a = tick_of(a as f64).max(from as f64);
            (a, tick_of(b as f64).min(to as f64))
        })
        .filter(|(a, b)| a < b)
        .collect();
    let clipped = (voice.clipped.iter())
        .map(|&f| tick_of(f as f64))
        .filter(|&t| inside(t))
        .collect();
    let mut sung = Sung {
        points,
        words,
        clipped,
        spans: vec![(from, to)],
    };
    sung.points.sort_by(|a, b| a.tick.total_cmp(&b.tick));
    sung
}

impl Play {
    /// The keys track the guide is now (`SingGuideView::track`).
    pub(crate) fn guide_track(&self) -> Option<TrackId> {
        match self.retake.guide {
            GuideChoice::Off => None,
            GuideChoice::Track { track } => {
                let t = self.doc().track(TrackId(track))?;
                matches!(t.kind, TrackKind::Keys).then_some(t.id)
            }
            // Worked out after each input (`follow_retake`).
            GuideChoice::Auto => self.retake.auto.filter(|t| self.doc().track(*t).is_some()),
        }
    }

    pub fn sing_guide_view(&self) -> SingGuideView {
        SingGuideView {
            choice: self.retake.guide,
            track: self.guide_track().map(|t| t.0),
        }
    }

    pub fn retake_view(&self) -> Option<RetakeView> {
        self.retake.open?;
        self.retake.list.as_ref().map(|(_, view)| view.clone())
    }

    /// `AudioCommand::SetSingGuide`: a track must be a keys track of the song.
    pub fn set_sing_guide(&mut self, guide: GuideChoice) {
        if let GuideChoice::Track { track } = guide {
            let keys = self.doc().track(TrackId(track)).map(|t| t.kind);
            if !matches!(keys, Some(TrackKind::Keys)) {
                return;
            }
        }
        self.retake.guide = guide;
        self.retake.serial = self.serial;
    }

    /// `AudioCommand::OpenRetakeList`: of a vocal track.
    pub fn open_retake_list(&mut self, track: u32) {
        let id = TrackId(track);
        if self.doc().track(id).is_some_and(|t| t.kind.is_vocal()) {
            self.retake.open = Some(id);
            self.retake.serial = self.serial;
        }
    }

    pub fn close_retake_list(&mut self) {
        self.retake.open = None;
    }

    /// A vocal recording on `track` went into the song: its list opens when the song has
    /// lyric lines.
    pub(super) fn retake_after_recording(&mut self, track: Option<TrackId>) {
        if track.is_some() && !self.doc().lyrics.is_empty() {
            self.retake.open = track;
            self.retake.serial = self.serial;
        }
    }

    /// `AudioCommand::RetakeLine`, its part in the song: 「録音の範囲」 becomes the line and
    /// 「パンチ」 is on. Returns the list's track and where to play from (the head of the bar
    /// before the line's bar); `None` while counting in or recording, and for a line that is
    /// not on the list.
    pub fn retake_line(&mut self, line: u32) -> Option<(TrackId, u64)> {
        if self.busy() {
            return None;
        }
        let track = self.retake.open?;
        let (_, view) = self.retake.list.as_ref()?;
        let row = view.rows.iter().find(|r| r.line == line)?;
        let (start, end) = (row.start, row.end);
        self.set_punch_range(start, end);
        let map = self.map();
        let bar = map.meter_at(start).bar;
        Some((track, map.tick_of_bar(bar.saturating_sub(1))))
    }

    /// The takes the open list measures, with where each sounds: of every vocal clip of the
    /// track that reaches a lyric line.
    fn listed_pieces(&self) -> Vec<(&Clip, Piece<'_>)> {
        let Some(track) = self.retake.open.and_then(|t| self.doc().track(t)) else {
            return Vec::new();
        };
        let lyrics = &self.doc().lyrics;
        let (Some(first), Some(last)) = (lyrics.first(), lyrics.last()) else {
            return Vec::new();
        };
        let map = self.map();
        let at = map.meter_at(last.tick);
        let end =
            map.tick_of_bar(at.bar + meloet_model::LAST_LINE_BARS) + (last.tick - at.bar_tick);
        (track.clips.iter())
            .filter(|c| c.end > first.tick && c.start < end)
            .flat_map(|c| pieces(c).into_iter().map(move |p| (&**c, p)))
            .collect()
    }

    fn retake_voice(&self, key: &VoiceKey) -> Option<&Arc<Voice>> {
        (self.retake.voices.iter())
            .find(|(k, _)| k == key)
            .map(|(_, v)| v)
            .or_else(|| self.voice.get(key))
    }

    /// After every input, after `want_voice`: asks for the voice of a take the open list
    /// needs when nothing else is asked for, keeps the voices found, picks the guide of
    /// 「自動」 again when the tracks changed, and works the list out again when what it
    /// stands on changed.
    pub fn follow_retake(&mut self, effects: &mut Vec<Effect>) {
        // Another song: its tracks are not those the choice and the list named.
        if self.retake.serial != self.serial {
            self.retake.serial = self.serial;
            self.retake.guide = GuideChoice::Auto;
            self.retake.open = None;
            self.retake.failed.clear();
        }
        self.follow_auto_guide();
        if self
            .retake
            .open
            .is_some_and(|t| !self.doc().track(t).is_some_and(|t| t.kind.is_vocal()))
        {
            self.retake.open = None;
        }
        if self.retake.open.is_none() {
            self.retake.voices.clear();
            self.retake.list = None;
            return;
        }
        // The voices found since, from the book of the piano roll; what is not wanted goes.
        let wanted: Vec<(VoiceKey, AudioClipState)> = (self.listed_pieces().iter())
            .map(|(_, p)| (key_of(&p.take.take), self.audio_state(&p.take.take.source)))
            .collect();
        let mut changed = false;
        for (key, _) in &wanted {
            if !self.retake.voices.iter().any(|(k, _)| k == key)
                && let Some(v) = self.voice.get(key)
            {
                self.retake.voices.push((*key, v.clone()));
                changed = true;
            }
            if self.voice.failed(key) && !self.retake.failed.contains(key) {
                self.retake.failed.push(*key);
                changed = true;
            }
        }
        let before = self.retake.voices.len();
        self.retake
            .voices
            .retain(|(k, _)| wanted.iter().any(|(w, _)| w == k));
        if changed || before != self.retake.voices.len() {
            self.retake.generation += 1;
        }
        self.ask_listed_voice(&wanted, effects);
        self.work_out_list();
    }

    fn ask_listed_voice(
        &mut self,
        wanted: &[(VoiceKey, AudioClipState)],
        effects: &mut Vec<Effect>,
    ) {
        if self.voice.asked.is_some() {
            return;
        }
        let open = wanted.iter().find(|(key, state)| {
            *state == AudioClipState::Ready
                && self.retake_voice(key).is_none()
                && !self.retake.failed.contains(key)
        });
        let Some((key, _)) = open else {
            return;
        };
        let Some(source) = (self.listed_pieces().into_iter())
            .map(|(_, p)| &p.take.take)
            .find(|t| key_of(t) == *key)
            .map(|t| t.source.sample_rate)
        else {
            return;
        };
        let ask = VoiceAsk {
            key: *key,
            source_rate: source,
            sample_rate: self.audio_rate().unwrap_or(source),
        };
        self.voice.asked = Some(*key);
        effects.push(Effect::ListenVoice(ask));
    }

    fn follow_auto_guide(&mut self) {
        let same = self.retake.heights.len() == self.doc().tracks.len()
            && (self.retake.heights.iter().zip(&self.doc().tracks))
                .all(|(h, t)| h.0 == Arc::as_ptr(t) as usize);
        if same {
            return;
        }
        let old = std::mem::take(&mut self.retake.heights);
        let heights: Vec<(usize, TrackId, Option<f64>)> = (self.doc().tracks.iter())
            .map(|t| {
                let at = Arc::as_ptr(t) as usize;
                let kept = old.iter().find(|h| h.0 == at).map(|h| h.2);
                (at, t.id, kept.unwrap_or_else(|| melody_height(t)))
            })
            .collect();
        self.retake.auto = pick_melody(heights.iter().map(|h| (h.1, h.2)));
        self.retake.heights = heights;
    }

    fn work_out_list(&mut self) {
        let Some(track) = self.retake.open.and_then(|t| self.doc().track(t)) else {
            return;
        };
        let doc = self.doc();
        let guide = self.guide_track().and_then(|g| doc.track(g));
        let key = ListKey {
            track: Arc::as_ptr(track) as usize,
            guide: guide.map(|g| Arc::as_ptr(g) as usize),
            lyrics: Arc::as_ptr(&doc.lyrics) as usize,
            timeline: Arc::as_ptr(&doc.timeline) as usize,
            generation: self.retake.generation,
            readable: (self.listed_pieces().iter())
                .filter(|(_, p)| self.audio_state(&p.take.take.source) == AudioClipState::Ready)
                .count(),
        };
        if self.retake.list.as_ref().is_some_and(|(k, _)| *k == key) {
            return;
        }
        let view = self.list_view(track.id, guide.map(|g| guide_notes(g)).unwrap_or_default());
        self.retake.list = Some((key, view));
    }

    fn list_view(&self, track: TrackId, guide: Vec<meloet_model::GuideNote>) -> RetakeView {
        let doc = self.doc();
        let map = self.map();
        let empty = |state| RetakeView {
            track: track.0,
            state,
            sung: 0,
            rows: Vec::new(),
        };
        if doc.lyrics.is_empty() {
            return empty(RetakeState::NoLyrics);
        }
        let mut sung = Sung::default();
        let mut listening = false;
        for (clip, piece) in self.listed_pieces() {
            let key = key_of(&piece.take.take);
            match self.retake_voice(&key) {
                Some(voice) => {
                    sung.join(sung_of(voice, clip, piece.take, piece.from, piece.to, &map))
                }
                None if self.retake.failed.contains(&key) => {}
                // A file not found or still being read in: measured once it is.
                None if self.audio_state(&piece.take.take.source) != AudioClipState::Ready => {}
                None => listening = true,
            }
        }
        if listening {
            return empty(RetakeState::Listening);
        }
        let lines = line_spans(&doc.lyrics, &map);
        let marks = line_marks(&lines, &guide, &sung, &map);
        let count = marks.iter().filter(|m| m.covered > 0.0).count() as u32;
        if count == 0 {
            return empty(RetakeState::NothingSung);
        }
        let rows = (marks.iter().zip(doc.lyrics.iter()))
            .filter(|(m, _)| m.to_sing_again())
            .map(|(m, l)| row_of(m, &l.text, map.meter_at(m.start).bar + 1))
            .collect();
        RetakeView {
            track: track.0,
            state: RetakeState::Ready,
            sung: count,
            rows,
        }
    }
}

fn row_of(marks: &LineMarks, text: &str, bar: u64) -> RetakeRow {
    RetakeRow {
        line: marks.line.0,
        start: marks.start,
        end: marks.end,
        bar,
        text: text.to_owned(),
        off: marks.off.first().map(|o| RetakeOff {
            tick: o.tick,
            key: o.key,
            cents: o.cents,
        }),
        off_more: marks.off.len().saturating_sub(1) as u32,
        late: marks.late.first().map(|l| RetakeLate {
            tick: l.tick,
            key: l.key,
            ms: l.ms,
        }),
        late_more: marks.late.len().saturating_sub(1) as u32,
        clipped: marks.clipped.len() as u32,
    }
}

#[cfg(test)]
mod tests;
