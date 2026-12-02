//! The clash map (docs/architecture.md 27-27) as the rules see it. 「ぶつかりを
//! 見る」 starts a job of the export that renders the chosen track and the tracks that sound
//! with it, each alone, over the bars of the chosen track's clips, and hears the octave
//! bands of every window (`export/analysis/clash.rs`, on the job's thread). One map at a
//! time; it is not part of the song, and asking again or closing gives the job up.

use std::sync::Arc;

use meloet_analysis::hearing::clash::{ClashAsk, ClashFound};
use meloet_model::TrackId;
use meloet_protocol::{
    CLASH_ABSENT, CLASH_NOBODY, ClashFix, ClashPartnerView, ClashState, ClashView, ExportTail,
    StatusMessage,
};

use super::{Effect, Model};
use crate::ai::AiBandLayout;
use crate::exporting::{ExportAsk, ExportJob, ExportNews, Measuring};
use crate::play::clash::ClashFixed;

/// The ids of the export's jobs that measure a clash map start here, below the ones of the
/// leveling.
pub(crate) const CLASH_JOBS: u64 = 1 << 44;
const CLASH_JOBS_END: u64 = super::mix_match::MIX_MATCH_JOBS;

#[derive(Debug, Default)]
pub(super) struct ClashSide {
    now: Option<Clashing>,
    last: u64,
}

#[derive(Debug)]
struct Clashing {
    serial: u32,
    track: TrackId,
    /// The song's version when the map was asked for.
    version: u64,
    edges: Vec<u64>,
    partners: Vec<TrackId>,
    left_out: u32,
    phase: Phase,
}

#[derive(Debug)]
enum Phase {
    Measuring {
        job: u64,
        percent: u8,
    },
    /// What was found, and the map as the screen gets it (made once).
    Ready(Box<ClashFound>, Box<ClashView>),
    Nothing,
    Failed,
}

fn percent_of(amount: f64) -> u8 {
    (amount * 100.0).round().clamp(0.0, 100.0) as u8
}

fn place(at: Option<usize>) -> u16 {
    at.and_then(|p| u16::try_from(p).ok())
        .unwrap_or(CLASH_NOBODY)
}

impl Clashing {
    /// The map with nothing measured yet, in `state`.
    fn bare(&self, state: ClashState) -> ClashView {
        ClashView {
            track: self.track.0,
            state,
            edges: Vec::new(),
            amounts: Vec::new(),
            firsts: Vec::new(),
            seconds: Vec::new(),
            partners: Vec::new(),
            left_out: self.left_out,
            stale: false,
        }
    }

    fn ready(&self, found: &ClashFound) -> ClashView {
        let mut view = self.bare(ClashState::Ready);
        view.edges = self.edges.clone();
        for cell in &found.cells {
            view.amounts
                .push(cell.amount.map_or(CLASH_ABSENT, percent_of));
            view.firsts.push(place(cell.first));
            view.seconds.push(place(cell.second));
        }
        view.partners = (self.partners.iter().zip(&found.partners))
            .map(|(track, p)| ClashPartnerView {
                track: track.0,
                amounts: p.bands.map(|b| b.amount.map_or(CLASH_ABSENT, percent_of)),
                hz: p.bands.map(|b| b.hz as f32),
                duck: p.bands.map(|b| b.duck),
            })
            .collect();
        view
    }
}

impl Model {
    /// `AppState::clash`.
    pub(super) fn clash_view(&self) -> Option<ClashView> {
        let now = self.clash.now.as_ref()?;
        if now.serial != self.play.serial() || self.play.song().doc.track(now.track).is_none() {
            return None;
        }
        let mut view = match &now.phase {
            Phase::Measuring { percent, .. } => {
                now.bare(ClashState::Measuring { percent: *percent })
            }
            Phase::Nothing => now.bare(ClashState::Nothing),
            Phase::Failed => now.bare(ClashState::Failed),
            Phase::Ready(_, shown) => ClashView::clone(shown),
        };
        view.stale = now.version != self.play.song_version();
        Some(view)
    }

    /// `MixerCommand::ShowClash`.
    pub(super) fn show_clash(&mut self, track: u32, effects: &mut Vec<Effect>) {
        let track = TrackId(track);
        if self.play.busy() || self.play.song().doc.track(track).is_none() {
            return;
        }
        if self.bouncing() || self.export.dialog_open() || self.export.running() {
            self.notice = Some(StatusMessage::BounceBusy);
            return;
        }
        self.close_clash(effects);
        let scene = self.export_scene();
        let rate = scene.sample_rate;
        let skip = scene.stopped_plugins.iter().map(|p| p.slot).collect();
        let Some(plan) = self.play.clash_plan(track, rate) else {
            return;
        };
        let mut now = Clashing {
            serial: self.play.serial(),
            track,
            version: self.play.song_version(),
            edges: plan.edges,
            partners: plan.partners,
            left_out: plan.left_out,
            phase: Phase::Nothing,
        };
        if !now.partners.is_empty() {
            self.clash.last += 1;
            let job = CLASH_JOBS + self.clash.last;
            let mut alone = vec![track];
            alone.extend(&now.partners);
            effects.push(Effect::Export(ExportAsk::Render(Box::new(ExportJob {
                id: job,
                doc: Arc::new(plan.doc),
                span: plan.span,
                per_track: true,
                tail: ExportTail::Off,
                realtime: false,
                skip,
                sample_rate: rate,
                measure: Some(Measuring {
                    alone,
                    ignore_mute: true,
                    bands: Some(AiBandLayout::Octave),
                    clash: Some(ClashAsk {
                        chosen: 0,
                        cuts: plan.cuts,
                    }),
                    ..Measuring::default()
                }),
            }))));
            now.phase = Phase::Measuring { job, percent: 0 };
        }
        self.clash.now = Some(now);
    }

    /// `MixerCommand::CloseClash`, and before another map.
    pub(super) fn close_clash(&mut self, effects: &mut Vec<Effect>) {
        if let Some(Clashing {
            phase: Phase::Measuring { job, .. },
            ..
        }) = self.clash.now.take()
        {
            effects.push(Effect::Export(ExportAsk::Drop { job }));
        }
    }

    /// News of a job of the export. Returns whether it was one of the map's.
    pub(super) fn clash_export_news(&mut self, news: &ExportNews) -> bool {
        let job = match news {
            ExportNews::Counted { job, .. }
            | ExportNews::MustBeRealtime { job }
            | ExportNews::Finished { job, .. }
            | ExportNews::Failed { job, .. }
            | ExportNews::Measured { job, .. } => *job,
            ExportNews::PlacePicked(_) | ExportNews::PicturePicked(_) => return false,
        };
        if !(CLASH_JOBS..CLASH_JOBS_END).contains(&job) {
            return false;
        }
        let Some(now) = self.clash.now.as_mut() else {
            return true;
        };
        let Phase::Measuring { job: ours, percent } = &mut now.phase else {
            return true;
        };
        if *ours != job {
            return true;
        }
        match news {
            ExportNews::Counted { percent: p, .. } => *percent = (*p).min(99),
            ExportNews::Failed { .. } => now.phase = Phase::Failed,
            ExportNews::Measured { clash, .. } => {
                now.phase = match clash {
                    Some(found) if found.partners.len() == now.partners.len() => {
                        let shown = Box::new(now.ready(found));
                        Phase::Ready(found.clone(), shown)
                    }
                    _ => Phase::Failed,
                };
            }
            _ => {}
        }
        true
    }

    /// `MixerCommand::FixClash`.
    pub(super) fn fix_clash(
        &mut self,
        partner: u32,
        band: u8,
        fix: ClashFix,
        effects: &mut Vec<Effect>,
    ) {
        let partner = TrackId(partner);
        let Some(now) = self.clash.now.as_ref() else {
            return;
        };
        let Phase::Ready(found, _) = &now.phase else {
            return;
        };
        if now.serial != self.play.serial() {
            return;
        }
        let Some(at) = (now.partners.iter().position(|&p| p == partner))
            .and_then(|p| found.partners.get(p))
            .and_then(|p| p.bands.get(usize::from(band)))
            .copied()
        else {
            return;
        };
        let chosen = now.track;
        let name = |m: &Model| {
            (m.play.song().doc.track(partner))
                .map(|t| t.name.clone())
                .unwrap_or_default()
        };
        match (self.play).fix_clash(chosen, partner, usize::from(band), fix, &at, effects) {
            ClashFixed::Made { insert, row } => {
                let selecting = self.play.select_insert(Some(insert));
                self.selected(selecting, effects);
                self.play.select_param(Some(row));
                self.notice = Some(StatusMessage::ClashFixed {
                    track: name(self),
                    fix,
                    hz: at.hz.round() as u32,
                });
            }
            ClashFixed::NoSlot => {
                self.notice = Some(StatusMessage::ClashNoSlot { track: name(self) });
            }
            ClashFixed::CannotDuck => {
                self.notice = Some(StatusMessage::ClashCannotDuck { track: name(self) });
            }
            ClashFixed::Not => {}
        }
    }
}

#[cfg(test)]
mod tests;
