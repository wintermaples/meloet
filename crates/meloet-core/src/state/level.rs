//! 「大きさをそろえる」 (round 14, R5; docs/architecture.md 27-16) as the rules see it. The
//! words of each take the clip sounds are found on a thread (`Effect::ListenLevel`, kept by
//! the range of their file); into the clip the line is written at once, into the lane a
//! job of the export first renders the song without the clip's track over the clip (and
//! 1.5 s around it) and measures it every 100 ms. One at a time. The step is made only
//! when the song still has the clip as it was.

use std::sync::Arc;

use meloet_model::song::{Clip, Track};
use meloet_model::{Doc, TickRange, TrackId};
use meloet_protocol::{EvenLevelAsk, ExportTail, LevelInto, LevelingView, StatusMessage};

use super::{Effect, Model};
use crate::export::{ExportAsk, ExportJob, ExportNews, Measuring};
use crate::level::{
    ClipWord, LevelDone, LevelFileAsk, LevelKey, Word, beside_words, changes, level_points,
};
use crate::play::level::LevelTake;

/// The ids of the export's jobs that measure the accompaniment start here, below the ones
/// of `bounce`.
pub(crate) const LEVEL_JOBS: u64 = 1 << 46;
const LEVEL_JOBS_END: u64 = super::bounce::BOUNCE_JOBS;
/// The words of this many file ranges are kept (more than the takes of a clip's 「いいとこ取り」
/// are likely to be).
const KEPT: usize = 32;
/// The accompaniment is heard this far around a word, in seconds…
const REACH_S: f64 = 1.5;
/// …in parts this long.
const PART_S: f64 = 0.1;

#[derive(Debug, Default)]
pub(super) struct LevelSide {
    found: Vec<(LevelKey, Arc<[Word]>)>,
    now: Option<Leveling>,
    last: u64,
}

#[derive(Debug)]
struct Leveling {
    serial: u32,
    track: TrackId,
    /// The clip as it was when asked.
    clip: Arc<Clip>,
    ask: EvenLevelAsk,
    takes: Vec<LevelTake>,
    /// The ranges whose words are still to come; the first one is asked for.
    waiting: Vec<LevelFileAsk>,
    phase: Phase,
}

#[derive(Debug)]
enum Phase {
    Listening,
    Accompaniment {
        job: u64,
        percent: u8,
        words: Vec<ClipWord>,
    },
}

impl LevelSide {
    fn words(&self, key: &LevelKey) -> Option<Arc<[Word]>> {
        (self.found.iter())
            .find(|(k, _)| k == key)
            .map(|(_, w)| w.clone())
    }
}

/// The song as the accompaniment of `track` sounds: the track without its clips.
fn without_clips(song: &Doc, track: TrackId) -> Option<Doc> {
    let at = song.tracks.iter().position(|t| t.id == track)?;
    let mut doc = song.clone();
    doc.tracks[at] = Arc::new(Track {
        clips: Vec::new(),
        ..Track::clone(&song.tracks[at])
    });
    Some(doc)
}

impl Model {
    /// `SelectedClip::leveling`.
    pub(super) fn leveling_view(&self, clip: u32) -> Option<LevelingView> {
        let now = self.level.now.as_ref().filter(|l| l.clip.id.0 == clip)?;
        Some(match now.phase {
            Phase::Listening => LevelingView::Listening,
            Phase::Accompaniment { percent, .. } => LevelingView::Accompaniment { percent },
        })
    }

    /// `Command::EvenLevel`.
    pub(super) fn even_level(&mut self, clip: u32, ask: EvenLevelAsk, effects: &mut Vec<Effect>) {
        if self.play.busy() || self.level.now.is_some() {
            return;
        }
        let Some((track, c)) = self.play.vocal_clip(clip) else {
            return;
        };
        if ask.into == LevelInto::TrackVolume
            && (self.bouncing() || self.export.dialog_open() || self.export.running())
        {
            self.notice = Some(StatusMessage::BounceBusy);
            return;
        }
        let Some(takes) = self.play.level_asks(&c) else {
            self.notice = Some(StatusMessage::LevelFailed {
                clip: c.name.clone(),
            });
            return;
        };
        let mut waiting: Vec<LevelFileAsk> = Vec::new();
        for t in &takes {
            if self.level.words(&t.ask.key).is_none() && !waiting.iter().any(|w| w.key == t.ask.key)
            {
                waiting.push(t.ask);
            }
        }
        self.level.now = Some(Leveling {
            serial: self.play.serial(),
            track,
            clip: c,
            ask,
            takes,
            waiting,
            phase: Phase::Listening,
        });
        self.level_go_on(effects);
    }

    /// The answer to `Effect::ListenLevel`.
    pub(super) fn level_listened(
        &mut self,
        key: LevelKey,
        done: LevelDone,
        effects: &mut Vec<Effect>,
    ) {
        let words = match done {
            LevelDone::Found(words) => Some(words),
            LevelDone::Unreadable | LevelDone::GivenUp => None,
        };
        if let Some(words) = &words {
            let side = &mut self.level;
            side.found.retain(|(k, _)| *k != key);
            side.found.push((key, words.clone().into()));
            if side.found.len() > KEPT {
                side.found.remove(0);
            }
        }
        let Some(now) = self.level.now.as_mut() else {
            return;
        };
        if now.waiting.first().map(|w| w.key) != Some(key) {
            return;
        }
        now.waiting.remove(0);
        if words.is_none() {
            self.level_failed();
            return;
        }
        self.level_go_on(effects);
    }

    fn level_failed(&mut self) {
        if let Some(now) = self.level.now.take() {
            self.notice = Some(StatusMessage::LevelFailed {
                clip: now.clip.name.clone(),
            });
        }
    }

    /// The next thing to do for the leveling going on.
    fn level_go_on(&mut self, effects: &mut Vec<Effect>) {
        let Some(now) = self.level.now.as_ref() else {
            return;
        };
        if now.serial != self.play.serial() || !self.play.still(&now.clip) {
            self.level.now = None;
            return;
        }
        if let Some(ask) = now.waiting.first() {
            effects.push(Effect::ListenLevel(*ask));
            return;
        }
        let into = now.ask.into;
        let found = |key: &LevelKey| self.level.words(key);
        let words = self.play.clip_words(&now.clip, &now.takes, found);
        let Some(words) = words else {
            self.level_failed();
            return;
        };
        if words.is_empty() {
            if let Some(now) = self.level.now.take() {
                self.notice = Some(StatusMessage::LevelNoWords {
                    clip: now.clip.name.clone(),
                });
            }
            return;
        }
        match into {
            LevelInto::Clip => self.level_write(words, None, effects),
            LevelInto::TrackVolume => self.level_render(words, effects),
        }
    }

    /// The job that measures the accompaniment of the words.
    fn level_render(&mut self, words: Vec<ClipWord>, effects: &mut Vec<Effect>) {
        let Some(now) = self.level.now.as_ref() else {
            return;
        };
        let (clip, track) = (now.clip.clone(), now.track);
        let Some(doc) = without_clips(&self.play.song().doc, track) else {
            self.level.now = None;
            return;
        };
        let head = self.play.seconds_at(clip.start as f64) - REACH_S;
        let foot = self.play.seconds_at(clip.end as f64) + REACH_S;
        let tick = |s: f64| self.play.tick_at(s.max(0.0)).round().max(0.0) as u64;
        let Some(span) = TickRange::new(tick(head), tick(foot)) else {
            self.level_failed();
            return;
        };
        let mut cuts: Vec<u64> = Vec::new();
        let mut at = head.max(0.0) + PART_S;
        while at < foot {
            let t = tick(at);
            if t > span.start() && t < span.end() && cuts.last().is_none_or(|&c| c < t) {
                cuts.push(t);
            }
            at += PART_S;
        }
        self.level.last += 1;
        let job = LEVEL_JOBS + self.level.last;
        let scene = self.export_scene();
        let ask = ExportJob {
            id: job,
            doc: Arc::new(doc),
            span,
            per_track: false,
            tail: ExportTail::Off,
            realtime: false,
            skip: scene.stopped_plugins.iter().map(|p| p.slot).collect(),
            sample_rate: scene.sample_rate,
            measure: Some(Measuring {
                alone: Vec::new(),
                ignore_mute: false,
                bands: None,
                compare: Vec::new(),
                cuts,
                capture: None,
                clash: None,
            }),
        };
        effects.push(Effect::Export(ExportAsk::Render(Box::new(ask))));
        if let Some(now) = self.level.now.as_mut() {
            now.phase = Phase::Accompaniment {
                job,
                percent: 0,
                words,
            };
        }
    }

    /// News of a job of the export. Returns whether it was one of the leveling's.
    pub(super) fn level_export_news(
        &mut self,
        news: &ExportNews,
        effects: &mut Vec<Effect>,
    ) -> bool {
        let job = match news {
            ExportNews::Counted { job, .. }
            | ExportNews::MustBeRealtime { job }
            | ExportNews::Finished { job, .. }
            | ExportNews::Failed { job, .. }
            | ExportNews::Measured { job, .. } => *job,
            ExportNews::PlacePicked(_) | ExportNews::PicturePicked(_) => return false,
        };
        if !(LEVEL_JOBS..LEVEL_JOBS_END).contains(&job) {
            return false;
        }
        let ours = (self.level.now.as_ref())
            .is_some_and(|l| matches!(l.phase, Phase::Accompaniment { job: j, .. } if j == job));
        if !ours {
            return true;
        }
        match news {
            ExportNews::Counted { percent: p, .. } => {
                if let Some(Leveling {
                    phase: Phase::Accompaniment { percent, .. },
                    ..
                }) = self.level.now.as_mut()
                {
                    *percent = (*p).min(99);
                }
            }
            ExportNews::Failed { .. } => self.level_failed(),
            ExportNews::Measured { analysis, .. } => {
                let parts: Vec<(f64, f64, f64)> = (analysis.iter())
                    .flat_map(|a| a.sections.iter())
                    .map(|s| {
                        let power = s.passes.first().map_or(0.0, |p| f64::from(p.rms).powi(2));
                        (
                            self.play.seconds_at(s.start as f64),
                            self.play.seconds_at(s.end as f64),
                            power,
                        )
                    })
                    .collect();
                let Some(Leveling {
                    phase: Phase::Accompaniment { words, .. },
                    clip,
                    ..
                }) = self.level.now.as_mut()
                else {
                    return true;
                };
                let words = std::mem::take(words);
                let start = clip.start as f64;
                let secs: Vec<(f64, f64)> = (words.iter())
                    .map(|w| {
                        (
                            self.play.seconds_at(start + w.from),
                            self.play.seconds_at(start + w.to),
                        )
                    })
                    .collect();
                if parts.is_empty() {
                    self.level_failed();
                    return true;
                }
                let beside = beside_words(&secs, &parts, REACH_S);
                self.level_write(words, Some(beside), effects);
            }
            _ => {}
        }
        true
    }

    /// The line of the words, into the clip or the lane, as one step.
    fn level_write(
        &mut self,
        words: Vec<ClipWord>,
        beside: Option<Vec<f64>>,
        effects: &mut Vec<Effect>,
    ) {
        let Some(now) = self.level.now.take() else {
            return;
        };
        if now.serial != self.play.serial() {
            return;
        }
        let clip = &now.clip;
        let length = clip.end - clip.start;
        let changes = changes(&words, &now.ask, beside.as_deref());
        let points = level_points(&words, &changes, length);
        let made = match now.ask.into {
            LevelInto::Clip => self.play.put_even_level(clip, points, effects),
            LevelInto::TrackVolume => {
                let on_song: Vec<(u64, f64)> = (points.iter())
                    .map(|p| (clip.start + p.tick, p.gain.db()))
                    .collect();
                let range = clip.range();
                self.play
                    .put_even_volume(clip, now.track, range, &on_song, effects)
            }
        };
        if made {
            self.notice = Some(StatusMessage::LevelEvened {
                clip: clip.name.clone(),
                words: words.len() as u32,
            });
        }
    }
}
