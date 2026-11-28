//! Round 13 P3, 「参考曲」, on the core thread's side: the thread that makes the file ready,
//! and the reference's ring and clip for the read-ahead thread and the engine that plays.
//! An export's engine is never told of it.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

use meloet_engine::{ClipRegion, ClipTable, EngineCommand, REFERENCE_SEAT, stream_ring};

use super::{Audio, Msg, Worker};
use crate::pcm::FeedClip;
use crate::reference::{Prepared, Problem, ReferenceNews, prepare};
use crate::state::Input;

impl Worker {
    /// [`crate::state::Effect::PrepareReference`]: on a thread of its own; a later ticket gives
    /// up the one before (`current`).
    pub(super) fn prepare_reference(
        &self,
        current: &Arc<AtomicU64>,
        ticket: u64,
        path: PathBuf,
        rate: u32,
    ) {
        current.store(ticket, Relaxed);
        let cache = self.audio_store.cache_dir();
        let tx = self.links.tx.clone();
        let current = current.clone();
        let spawned = std::thread::Builder::new()
            .name("meloet-reference".into())
            .spawn(move || {
                let stop = || current.load(Relaxed) != ticket;
                let news = match prepare(&path, rate, cache.as_deref(), &stop) {
                    Ok(prepared) => ReferenceNews::Ready { ticket, prepared },
                    Err(Problem::Missing) => ReferenceNews::Missing { ticket },
                    Err(Problem::Unreadable) => ReferenceNews::Unreadable { ticket },
                    Err(Problem::Stopped) => return,
                };
                let _ = tx.send(Msg::Input(Input::Reference(news), None));
            });
        if let Err(e) = spawned {
            eprintln!("meloet: cannot start reading the reference: {e}");
            let news = ReferenceNews::Unreadable { ticket };
            let _ = self.links.tx.send(Msg::Input(Input::Reference(news), None));
        }
    }
}

impl Audio {
    /// [`crate::state::Effect::ReferenceAudio`]: the one clip of the reference, from the
    /// song's head; `None`, or audio at another rate than the stream's: none. Its ring stays
    /// while the stream runs, so another file, or none, comes in over what sounds as the
    /// audio of a track does.
    pub(super) fn set_reference(&mut self, prepared: Option<Prepared>) {
        let Some(rate) = self.running() else {
            return;
        };
        let seat = REFERENCE_SEAT;
        match prepared.filter(|p| p.rate == rate && p.frames > 0) {
            Some(p) => {
                self.store.set_reference(Some((p.uid, p.pcm.clone())));
                let feed = FeedClip {
                    start: 0,
                    end: p.frames,
                    uid: p.uid,
                    made: None,
                    file_frame: 0,
                    file_end: i64::try_from(p.frames).unwrap_or(i64::MAX),
                    lead: 0,
                    tail: 0,
                };
                // The thread first: it has the clip when the engine asks for it.
                if self.reference_live {
                    self.readahead.set_clips(seat, vec![feed]);
                } else {
                    let (writer, reader) = stream_ring(rate);
                    self.readahead
                        .set_track(seat, Some((writer, rate)), vec![feed]);
                    self.push(EngineCommand::SetStream {
                        track: seat,
                        reader: Some(Box::new(reader)),
                    });
                    self.reference_live = true;
                }
                let whole = ClipRegion {
                    start: 0,
                    end: p.frames,
                    fade_in: 0,
                    fade_out: 0,
                    gain: 1.0,
                };
                self.push(EngineCommand::SetClips {
                    track: seat,
                    table: ClipTable::new(vec![whole]).map(Box::new),
                    refeed: true,
                });
            }
            None => {
                if self.reference_live {
                    self.readahead.set_clips(seat, Vec::new());
                    self.push(EngineCommand::SetClips {
                        track: seat,
                        table: None,
                        refeed: true,
                    });
                }
                self.store.set_reference(None);
            }
        }
    }
}
