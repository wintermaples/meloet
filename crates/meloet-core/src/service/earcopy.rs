//! Round 14 E12, the ear-copy desk, on the core thread's side: the thread that reads a part
//! of the song, finds its notes and makes it heard slower (`crate::earcopy::make`), and the
//! part put on the engine's sample seat. An export's engine is never told of it.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

use meloet_model::song::Clip;
use meloet_sound::material::{MaterialLoop, MaterialSound};

use super::{Audio, Msg, Worker};
use crate::earcopy::{EarAsk, EarAudio, EarFrom, EarNews, EarProblem, make};
use crate::made::seat_audio;
use crate::pcm::FeedClip;
use crate::state::Input;

impl Worker {
    /// [`crate::state::Effect::EarCopy`]: what was asked before is given up; `ask` is made
    /// on a thread of its own.
    pub(super) fn ear_copy(&mut self, ticket: u64, ask: Option<EarAsk>) {
        if let Some(stop) = self.ear_stop.take() {
            stop.store(true, Relaxed);
        }
        let Some(ask) = ask else {
            return;
        };
        let audio = match &ask.from_audio {
            EarFrom::Reference { pcm } => EarAudio::Reference { pcm: pcm.clone() },
            EarFrom::Clips(clips) => EarAudio::Clips(self.audio.ear_feeds(clips, ask.rate)),
        };
        let stop = Arc::new(AtomicBool::new(false));
        let cancel = stop.clone();
        let store = self.audio_store.clone();
        let tx = self.links.tx.clone();
        let spawned = std::thread::Builder::new()
            .name("meloet-earcopy".into())
            .spawn(move || {
                let result = make(&*store, &audio, &ask, &cancel);
                if result == Err(EarProblem::Stopped) {
                    return;
                }
                let news = EarNews { ticket, result };
                let _ = tx.send(Msg::Input(Input::EarCopy(news), None));
            });
        match spawned {
            Ok(_) => self.ear_stop = Some(stop),
            Err(e) => {
                eprintln!("meloet: cannot start the ear-copy desk's work: {e}");
                let news = EarNews {
                    ticket,
                    result: Err(EarProblem::Unreadable),
                };
                let _ = (self.links.tx).send(Msg::Input(Input::EarCopy(news), None));
            }
        }
    }
}

impl Audio {
    /// The clips as the read-ahead thread plays them at `rate`: made audio where it is there,
    /// else the file as it is.
    fn ear_feeds(&self, clips: &[Arc<Clip>], rate: u32) -> Vec<FeedClip> {
        let map = self.handle.tempo_map().0.clone();
        seat_audio(self.timeline.as_deref(), &map, rate, clips, &self.made).feeds
    }

    /// [`crate::state::Effect::PlayEarCopy`]: the part on the sample seat, again and again.
    /// Only while a stream runs.
    pub(super) fn play_ear_copy(&mut self, sound: Arc<MaterialSound>) {
        if self.running().is_none() {
            return;
        }
        if self
            .handle
            .play_sample(Box::new(MaterialLoop::new(sound)))
            .is_err()
        {
            eprintln!("meloet: the engine did not take the ear-copy desk's part");
        }
    }
}
