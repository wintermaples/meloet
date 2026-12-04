//! 「音のクリップにする」 and 「このトラックを音にする」 as the rules see them, and
//! 「クリップをつなげる」 of vocal clips (the owner's decision), which goes the same way.
//! One at a time, a job of the export (with ids of its own) renders the track alone (or the
//! clips alone) into a file of the work place; the thread that reads audio files in gives
//! the file its name and its peaks; then the step is made, once the song may change, if the
//! song and the track (the clips as they were) are still there. What is not used is taken
//! out of the work place.

use std::path::PathBuf;
use std::sync::Arc;

use meloet_model::{AudioJoin, Doc, NewAudio, TickRange, TrackId};
use meloet_protocol::{
    BounceView, ExportFailure, ExportTail, RecordFormat, StatusMessage, TrackRef,
};

use super::freeze::Baking;
use super::{Effect, Model};
use crate::exporting::{ExportAsk, ExportJob, ExportNews};
use crate::play::MAX_TRACKS;
use crate::play::bounce::{BounceRange, bounce_doc};
use crate::play::join::{JOIN_BITS, join_doc};

/// The ids of the export's jobs that make audio of a track start here, far from the rules'
/// own and below the AI link's.
pub(crate) const BOUNCE_JOBS: u64 = 1 << 47;
/// Where the AI link's jobs start (`service/export.rs`).
const AI_JOBS: u64 = 1 << 48;
/// The jobs that make the baked sound of a track start here, among the ones
/// above: they render with the states the song has for its plugins, not with what the
/// plugins say now, so that the baked sound is the sound of what its key is the key of.
pub(crate) const BAKE_JOBS: u64 = BOUNCE_JOBS + (1 << 46);

/// A job whose song is one track's, with the tracks its effects hear after it
/// (`play::bounce::in_the_file`).
pub(crate) fn is_alone_job(job: u64) -> bool {
    (BOUNCE_JOBS..AI_JOBS).contains(&job)
}

/// A job that makes a baked sound.
pub(crate) fn is_bake_job(job: u64) -> bool {
    (BAKE_JOBS..AI_JOBS).contains(&job)
}

#[derive(Debug)]
enum Phase {
    /// The job renders, then writes the file into the work place.
    Rendering,
    /// The file is in the work place under a name of its own: the thread that reads audio
    /// files in is to be asked to take it.
    Written(PathBuf),
    Taking,
    /// The audio is the song's to use: the step waits until the song may change.
    Made(NewAudio),
}

/// What the audio is rendered for.
#[derive(Debug)]
pub(super) enum Purpose {
    /// 「音のクリップにする」 (with the clips that were chosen), 「このトラックを音にする」.
    Bounce(BounceRange, Option<Vec<u32>>),
    /// 「クリップをつなげる」 of vocal clips.
    Join(AudioJoin),
    /// The baked sound of a track (`state/freeze.rs`).
    Bake(Baking),
}

impl Purpose {
    fn track(&self) -> TrackId {
        match self {
            Purpose::Bounce(range, _) => range.track,
            Purpose::Join(join) => join.track,
            Purpose::Bake(baking) => baking.track,
        }
    }

    fn span(&self) -> TickRange {
        match self {
            Purpose::Bounce(range, _) => range.span,
            Purpose::Join(join) => join.span(),
            Purpose::Bake(baking) => baking.span,
        }
    }
}

#[derive(Debug)]
struct Bouncing {
    job: u64,
    /// `Play::serial` of the song.
    serial: u32,
    purpose: Purpose,
    /// The song the job renders.
    heard: Arc<Doc>,
    /// The track as it was when the job started.
    shown: TrackRef,
    /// The name the file is asked for.
    wanted: String,
    percent: u8,
    phase: Phase,
}

#[derive(Debug, Default)]
pub(super) struct BounceSide {
    last: u64,
    now: Option<Bouncing>,
    /// Names of files in the work place that nothing uses, to take out.
    unused: Vec<String>,
    /// Jobs that render and are let go of.
    dropped: Vec<u64>,
}

/// What the job is to write into the work place, as the export writes a file.
#[derive(Debug, Clone, PartialEq)]
pub struct BounceAsk {
    pub job: Box<ExportJob>,
    /// The settings' 「録音の形」.
    pub bits: RecordFormat,
}

/// Whether two songs a bounce renders ([`bounce_doc`]) give the same file: the tracks, what
/// they play from, and the tempo and the meter.
fn same_heard(a: &Doc, b: &Doc) -> bool {
    a.tracks == b.tracks && a.timeline == b.timeline && a.audio == b.audio
}

fn name_of(path: &std::path::Path) -> Option<String> {
    Some(path.file_name()?.to_string_lossy().into_owned())
}

impl Model {
    pub(super) fn bouncing(&self) -> bool {
        self.bounce.now.is_some()
    }

    /// 「音のクリップにする」 of the keys clips among `clips` (of one track).
    pub(super) fn bounce_clips(&mut self, clips: &[u32], effects: &mut Vec<Effect>) {
        if self.play.busy() {
            return;
        }
        if let Some(range) = self.play.bounce_clips_range(clips) {
            self.start_bounce(range, Some(clips.to_vec()), effects);
        }
    }

    /// 「このトラックを音にする」.
    pub(super) fn bounce_whole_track(&mut self, track: u32, effects: &mut Vec<Effect>) {
        if self.play.busy() {
            return;
        }
        match self.play.bounce_track_range(track) {
            None => {}
            Some(None) => self.notice = Some(StatusMessage::NothingToBounce),
            Some(Some(range)) => self.start_bounce(range, None, effects),
        }
    }

    /// Mod J, 「つなげる」 and 「編集 ▸ クリップをつなげる」: keys clips are joined at once; vocal
    /// clips once their sound is written into a new file of the work place.
    pub(super) fn join_clips(&mut self, clips: &[u32], effects: &mut Vec<Effect>) {
        if self.play.busy() {
            return;
        }
        match self.play.audio_join(clips) {
            None => self.play.join_clips(clips, effects),
            Some(Err(notice)) => self.notice = Some(notice),
            Some(Ok(join)) => {
                if self.second_engine_free() {
                    let doc = join_doc(&self.play.song().doc, &join);
                    let wanted = self.play.join_file_name(&join);
                    let purpose = Purpose::Join(join);
                    self.start_render(purpose, doc, ExportTail::Off, wanted, effects);
                }
            }
        }
    }

    /// Nothing else renders with a second engine; else that is said.
    fn second_engine_free(&mut self) -> bool {
        // What a person asks for comes before a baked sound made by itself.
        self.drop_bake();
        let busy = self.bouncing() || self.export.dialog_open() || self.export.running();
        if busy {
            self.notice = Some(StatusMessage::BounceBusy);
        }
        !busy
    }

    /// `clips`: the clips chosen, for 「音のクリップにする」.
    fn start_bounce(
        &mut self,
        range: BounceRange,
        clips: Option<Vec<u32>>,
        effects: &mut Vec<Effect>,
    ) {
        if !self.second_engine_free() {
            return;
        }
        let song = &self.play.song().doc;
        if song.tracks.len() >= MAX_TRACKS {
            self.notice = Some(StatusMessage::TooManyTracks);
            return;
        }
        let doc = bounce_doc(song, range.track);
        let wanted = self.play.bounce_file_name(range.track);
        let purpose = Purpose::Bounce(range, clips);
        self.start_render(purpose, doc, ExportTail::UntilSilent, wanted, effects);
    }

    /// The baked sound being made, if one is.
    pub(super) fn baking(&self) -> Option<Baking> {
        match self.bounce.now.as_ref()?.purpose {
            Purpose::Bake(baking) => Some(baking),
            _ => None,
        }
    }

    /// [`Model::baking`], with how far it is.
    pub(super) fn baking_percent(&self) -> Option<(Baking, u8)> {
        let percent = self.bounce.now.as_ref()?.percent;
        Some((self.baking()?, percent))
    }

    /// Files of baked sounds that nothing uses any more.
    pub(super) fn drop_baked_files(&mut self, names: Vec<String>) {
        self.bounce.unused.extend(names);
    }

    /// The baked sound being made is not wanted: its job is let go of, and nothing is said.
    /// It is asked for again when its turn comes.
    pub(super) fn drop_bake(&mut self) {
        let Some(b) = (self.bounce.now).take_if(|b| matches!(b.purpose, Purpose::Bake(_))) else {
            return;
        };

        match b.phase {
            Phase::Rendering => self.bounce.dropped.push(b.job),
            Phase::Written(path) => self.bounce.unused.extend(name_of(&path)),
            Phase::Taking => {}
            Phase::Made(audio) => self.bounce.unused.push(audio.file),
        }
    }

    /// `doc`: the song the job renders (`None`: the track is not there, and nothing starts).
    pub(super) fn start_render(
        &mut self,
        purpose: Purpose,
        doc: Option<Doc>,
        tail: ExportTail,
        wanted: String,
        effects: &mut Vec<Effect>,
    ) {
        let song = &self.play.song().doc;
        let Some(at) = song.tracks.iter().position(|t| t.id == purpose.track()) else {
            return;
        };
        let Some(doc) = doc else {
            return;
        };
        let shown = TrackRef {
            number: at as u32 + 1,
            name: song.tracks[at].name.clone(),
        };
        self.bounce.last += 1;
        let job = match purpose {
            Purpose::Bake(_) => BAKE_JOBS + self.bounce.last,
            _ => BOUNCE_JOBS + self.bounce.last,
        };
        let scene = self.export_scene();
        let heard = Arc::new(doc);
        let ask = ExportJob {
            id: job,
            doc: heard.clone(),
            span: purpose.span(),
            per_track: false,
            tail,
            realtime: false,
            skip: scene.stopped_plugins.iter().map(|p| p.slot).collect(),
            sample_rate: match purpose {
                // At the rate the engine plays it at: it is played as it is.
                Purpose::Bake(_) => self.play.engine_rate(),
                _ => scene.sample_rate,
            },
            measure: None,
        };
        let bits = match purpose {
            Purpose::Bounce(..) => self.sound.record_format,
            Purpose::Join(_) => JOIN_BITS,
            // As it is, in 32-bit float.
            Purpose::Bake(_) => RecordFormat::Bits32,
        };
        effects.push(Effect::Bounce(BounceAsk {
            job: Box::new(ask),
            bits,
        }));
        self.bounce.now = Some(Bouncing {
            job,
            serial: self.play.serial(),
            purpose,
            heard,
            shown,
            wanted,
            percent: 0,
            phase: Phase::Rendering,
        });
    }

    /// 「やめる」 of 「音にしています…」; a join is not stopped.
    pub(super) fn cancel_bounce(&mut self, effects: &mut Vec<Effect>) {
        let bouncing = (self.bounce.now).take_if(|b| matches!(b.purpose, Purpose::Bounce(..)));
        let Some(bouncing) = bouncing else {
            return;
        };
        match bouncing.phase {
            Phase::Rendering => effects.push(Effect::Export(ExportAsk::Drop { job: bouncing.job })),
            Phase::Written(path) => self.bounce.unused.extend(name_of(&path)),
            // The answer is let go of when it comes.
            Phase::Taking => {}
            Phase::Made(audio) => self.bounce.unused.push(audio.file),
        }
        self.notice = Some(StatusMessage::BounceCancelled);
    }

    /// News of a job of the export. Returns whether it was a bounce's.
    pub(super) fn bounce_export_news(&mut self, news: &ExportNews) -> bool {
        let job = match news {
            ExportNews::Counted { job, .. }
            | ExportNews::MustBeRealtime { job }
            | ExportNews::Finished { job, .. }
            | ExportNews::Failed { job, .. }
            | ExportNews::Measured { job, .. } => *job,
            ExportNews::PlacePicked(_) | ExportNews::PicturePicked(_) => return false,
        };
        if !(BOUNCE_JOBS..AI_JOBS).contains(&job) {
            return false;
        }
        let now = self.bounce.now.as_mut().filter(|b| b.job == job);
        match (news, now) {
            (ExportNews::Counted { percent, .. }, Some(b)) => b.percent = (*percent).min(99),
            (ExportNews::Finished { files, .. }, Some(b))
                if matches!(b.phase, Phase::Rendering) =>
            {
                match files.first() {
                    Some(path) => {
                        b.percent = 99;
                        b.phase = Phase::Written(path.clone());
                    }
                    None => self.render_failed(ExportFailure::CannotWrite),
                }
            }
            // Of a job that was let go of meanwhile.
            (ExportNews::Finished { files, .. }, _) => {
                let names = files.iter().filter_map(|f| name_of(f));
                self.bounce.unused.extend(names);
            }
            (ExportNews::Failed { reason, .. }, Some(_)) => self.render_failed(reason.clone()),
            _ => {}
        }
        true
    }

    /// The job, or the taking of its file, failed: the song stays as it is, and that is said.
    fn render_failed(&mut self, reason: ExportFailure) {
        let Some(b) = self.bounce.now.take() else {
            return;
        };
        self.notice = Some(match b.purpose {
            Purpose::Bounce(..) => StatusMessage::BounceFailed { reason },
            Purpose::Join(join) => StatusMessage::ClipWorkFailed {
                count: join.clips.len() as u32,
            },
            Purpose::Bake(baking) => return self.bake_failed(baking),
        });
    }

    /// The worker did not start the job: the AI link's export runs.
    pub(super) fn bounce_refused(&mut self, job: u64) {
        match self.bounce.now.take_if(|b| b.job == job) {
            Some(b) if matches!(b.purpose, Purpose::Bake(_)) => self.bake_later(),
            Some(_) => self.notice = Some(StatusMessage::BounceBusy),
            None => {}
        }
    }

    /// The answer of the thread that reads audio files in.
    pub(super) fn bounce_taken(&mut self, ticket: u64, audio: Option<NewAudio>) {
        let now = (self.bounce.now.as_mut())
            .filter(|b| b.job == ticket && matches!(b.phase, Phase::Taking));
        match (now, audio) {
            (Some(b), Some(audio)) => b.phase = Phase::Made(audio),
            (Some(_), None) => self.render_failed(ExportFailure::CannotWrite),
            (None, Some(audio)) => self.bounce.unused.push(audio.file),
            (None, None) => {}
        }
    }

    /// After every input: asks what is to be asked, makes the step once the song may change,
    /// and takes out of the work place what nothing uses.
    pub(super) fn bounce_follow(&mut self, effects: &mut Vec<Effect>) {
        let free = !self.play.busy() && !self.batch_open();
        if let Some(b) = &mut self.bounce.now {
            match std::mem::replace(&mut b.phase, Phase::Taking) {
                Phase::Written(temp) => {
                    let doc = &self.play.song().doc;
                    effects.push(Effect::TakeBounced {
                        ticket: b.job,
                        temp,
                        wanted: b.wanted.clone(),
                        taken: doc.audio.iter().map(|s| s.file.clone()).collect(),
                    });
                }
                Phase::Made(audio) if free || matches!(b.purpose, Purpose::Bake(_)) => {
                    let b = self.bounce.now.take().expect("matched above");
                    self.bounce_in(b, audio, effects);
                }
                phase => b.phase = phase,
            }
        }
        for job in std::mem::take(&mut self.bounce.dropped) {
            effects.push(Effect::Export(ExportAsk::Drop { job }));
        }
        if !self.bounce.unused.is_empty() {
            let names = std::mem::take(&mut self.bounce.unused);
            effects.push(Effect::DropVocalFiles(names));
        }
    }

    fn bounce_in(&mut self, b: Bouncing, audio: NewAudio, effects: &mut Vec<Effect>) {
        let same_song = b.serial == self.play.serial();
        let file = audio.file.clone();
        let (range, clips) = match b.purpose {
            Purpose::Bounce(range, clips) => (range, clips),
            // Clips that are gone or other now leave the song as it is, and nothing is said.
            Purpose::Join(join) => {
                if !(same_song && self.play.join_made(&join, audio, effects)) {
                    self.bounce.unused.push(file);
                }
                return;
            }
            // Not a step: the song keeps the baked sound beside itself.
            Purpose::Bake(baking) => {
                let unused = match same_song {
                    true => self.bake_in(baking, audio),
                    false => Some(file),
                };
                self.bounce.unused.extend(unused);
                return;
            }
        };
        if !same_song {
            self.bounce.unused.push(file);
            self.notice = Some(StatusMessage::BounceGone);
            return;
        }
        if self.play.song().doc.track(range.track).is_some() {
            // The file is the sound of the song as the job was given it. Of another song
            // by now (the notes, the clips, the sound, the tempo, a track its effects
            // hear), it is made again from the song as it is, and only that is the step.
            let now = match &clips {
                Some(clips) => self.play.bounce_clips_range(clips),
                None => self.play.bounce_track_range(range.track.0).flatten(),
            };
            let song = &self.play.song().doc;
            let doc = now.and_then(|now| bounce_doc(song, now.track));
            if now != Some(range) || doc.as_ref().is_none_or(|doc| !same_heard(doc, &b.heard)) {
                self.bounce.unused.push(file);
                match now {
                    Some(now) => {
                        let wanted = self.play.bounce_file_name(now.track);
                        let purpose = Purpose::Bounce(now, clips);
                        self.start_render(purpose, doc, ExportTail::UntilSilent, wanted, effects);
                    }
                    None if clips.is_none() => self.notice = Some(StatusMessage::NothingToBounce),
                    // As a join whose clips are gone: nothing is said.
                    None => {}
                }
                return;
            }
        }
        let before = self.play.undo_count();
        let notice = (self.play).bounce_made(range.track, audio, range.span.start(), effects);
        if self.play.undo_count() == before {
            self.bounce.unused.push(file);
        }
        if notice.is_some() {
            self.notice = notice;
        }
    }

    /// `AudioWorkView::bounce`.
    pub(super) fn bounce_view(&self) -> Option<BounceView> {
        let b = self.bounce.now.as_ref()?;
        matches!(b.purpose, Purpose::Bounce(..)).then(|| BounceView {
            track: b.shown.clone(),
            percent: b.percent.min(99),
        })
    }

    /// `AudioWorkView::joining`: 「つなげています…」.
    pub(super) fn joining(&self) -> bool {
        (self.bounce.now.as_ref()).is_some_and(|b| matches!(b.purpose, Purpose::Join(_)))
    }
}

#[cfg(test)]
mod join_tests;
#[cfg(test)]
mod tests;
