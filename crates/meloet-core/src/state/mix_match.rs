//! The whole-mix level match as the rules run it (docs/architecture.md 27-18):
//! the measurement the mix heard waits for (`Play::mix_measure_wanted`) is two jobs of the
//! export, one after the other, that render the stretch with the song's own mix and then with
//! the mix heard, and measure their integrated loudness (no file is kept, nothing sounds). One
//! measurement at a time: another number drops the one under way, and so does the end of the
//! hearing. Nothing starts while counting in or recording.

use std::sync::Arc;

use meloet_model::{Doc, TickRange};
use meloet_protocol::ExportTail;

use super::level::LEVEL_JOBS;
use super::{Effect, Model};
use crate::exporting::{ExportAsk, ExportJob, ExportNews, Measuring, Scene};

/// The ids of the export's jobs that measure a mix start here, below the ones of
/// 「大きさをそろえる」.
pub(crate) const MIX_MATCH_JOBS: u64 = 1 << 45;

#[derive(Debug, Default)]
pub(super) struct MixMatchSide {
    now: Option<Running>,
    last: u64,
}

#[derive(Debug)]
struct Running {
    serial: u32,
    span: TickRange,
    /// The song with the mix heard: rendered once the song's own mix is measured.
    then: Arc<Doc>,
    job: u64,
    /// The loudness of the song's own mix, once it is measured.
    own: Option<Option<f32>>,
}

/// A job that renders `doc` over `span` for its loudness only, as the playing engine runs
/// (its rate, the plugins that stopped passed by), with no tail.
pub(crate) fn measure_job(id: u64, doc: Arc<Doc>, span: TickRange, scene: &Scene) -> ExportJob {
    ExportJob {
        id,
        doc,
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
            cuts: Vec::new(),
            capture: None,
            clash: None,
        }),
    }
}

impl Model {
    fn mix_match_job(&mut self, doc: Arc<Doc>, span: TickRange, effects: &mut Vec<Effect>) -> u64 {
        self.mix_match.last += 1;
        let job = MIX_MATCH_JOBS + self.mix_match.last;
        let ask = measure_job(job, doc, span, &self.export_scene());
        effects.push(Effect::Export(ExportAsk::Render(Box::new(ask))));
        job
    }

    /// After every input: the measurement wanted is under way, and no other.
    pub(super) fn mix_match_follow(&mut self, effects: &mut Vec<Effect>) {
        let wanted = self.play.mix_measure_wanted();
        if let Some(now) = self.mix_match.now.take_if(|n| Some(n.serial) != wanted) {
            effects.push(Effect::Export(ExportAsk::Drop { job: now.job }));
        }
        if self.mix_match.now.is_some() || self.play.busy() {
            return;
        }
        let Some(measure) = wanted.and_then(|serial| self.play.mix_measure(serial)) else {
            return;
        };
        let job = self.mix_match_job(measure.own, measure.span, effects);
        self.mix_match.now = Some(Running {
            serial: measure.serial,
            span: measure.span,
            then: measure.then,
            job,
            own: None,
        });
    }

    /// News of a job of the export. Returns whether it was one of the mix match's.
    pub(super) fn mix_match_news(&mut self, news: &ExportNews, effects: &mut Vec<Effect>) -> bool {
        let job = match news {
            ExportNews::Counted { job, .. }
            | ExportNews::MustBeRealtime { job }
            | ExportNews::Finished { job, .. }
            | ExportNews::Failed { job, .. }
            | ExportNews::Measured { job, .. } => *job,
            ExportNews::PlacePicked(_) | ExportNews::PicturePicked(_) => return false,
        };
        if !(MIX_MATCH_JOBS..LEVEL_JOBS).contains(&job) {
            return false;
        }
        let Some(now) = self.mix_match.now.as_ref().filter(|n| n.job == job) else {
            return true;
        };
        let (serial, half) = (now.serial, u8::from(now.own.is_some()) * 50);
        match news {
            ExportNews::Counted { percent, .. } => {
                self.play
                    .mix_measure_progress(serial, half + (*percent).min(99) / 2);
            }
            ExportNews::Failed { .. } => {
                self.mix_match.now = None;
                self.play.mix_measure_failed(serial);
            }
            ExportNews::Measured { passes, .. } => {
                let lufs = passes.first().and_then(|p| p.lufs);
                let Some(now) = self.mix_match.now.take() else {
                    return true;
                };
                match now.own {
                    // The song's own mix is silent there: nothing to compare.
                    None if lufs.is_none() => self.play.mix_measured(serial, None, None),
                    None => {
                        let job = self.mix_match_job(now.then.clone(), now.span, effects);
                        self.mix_match.now = Some(Running {
                            job,
                            own: Some(lufs),
                            ..now
                        });
                        self.play.mix_measure_progress(serial, 50);
                    }
                    Some(own) => self.play.mix_measured(serial, own, lufs),
                }
            }
            _ => {}
        }
        true
    }
}

#[cfg(test)]
#[cfg(target_os = "linux")]
mod tests;
