//! What several tools share. A screen's intent asked as the
//! AI's step, and several asks made one step as `batch` makes them (the core's batch:
//! begin, the asks, commit; taken back when one is refused).

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use meloet_core::ai::{AiAnswer, AiAsk, AiDone, AiRefusal};
use meloet_protocol::Command;
use rmcp::model::CallToolResult;

use super::{Tools, closing, failed, refusal_text};
use crate::Meloet;

/// Batches of these tools count from here, far from those of `batch`.
static NEXT: AtomicU64 = AtomicU64::new(1 << 62);

/// The batch begun for one call. Dropped before it was closed (the call was given up), it
/// is taken back.
struct Begun {
    meloet: Arc<dyn Meloet>,
    batch: u64,
    closed: bool,
}

impl Drop for Begun {
    fn drop(&mut self) {
        if self.closed {
            return;
        }
        let (meloet, batch) = (self.meloet.clone(), self.batch);
        if let Ok(runtime) = tokio::runtime::Handle::try_current() {
            runtime.spawn_blocking(move || meloet.ask(AiAsk::Rollback { batch }));
        }
    }
}

impl Tools {
    /// A screen's intent as one step; "no change" is the success it is elsewhere.
    pub(super) async fn ask_screen(
        &self,
        command: impl Into<Command>,
    ) -> Result<AiDone, CallToolResult> {
        self.ask(AiAsk::Screen(command.into())).await
    }

    /// A toggle of the screen's for the state `on`, as `screen_when`.
    pub(super) async fn ask_screen_when(
        &self,
        command: impl Into<Command>,
        on: bool,
    ) -> Result<AiDone, CallToolResult> {
        self.ask(AiAsk::ScreenWhen {
            command: command.into(),
            on,
        })
        .await
    }

    /// `asks` as ONE step, in order: all of them, or none when one is refused (then the
    /// error names it, counted from 1, with `what`). Inside a `batch` they are asks of that
    /// batch already. Returns the step and how many of the asks changed the song.
    pub(super) async fn as_one_step(
        &self,
        what: &str,
        asks: Vec<AiAsk>,
    ) -> Result<(AiDone, usize), CallToolResult> {
        let batch = NEXT.fetch_add(1, Ordering::Relaxed);
        let inside = match self.answer(AiAsk::Begin { batch }).await? {
            AiAnswer::Done(_) => false,
            // A tool of a `batch`: its asks are wrapped already, and a batch holds no batch.
            AiAnswer::Refused(AiRefusal::NotInBatch) => true,
            AiAnswer::Refused(r) => {
                return Err(failed(format!("Could not {what}: {}.", refusal_text(&r))));
            }
            _ => return Err(closing()),
        };
        let mut begun = Begun {
            meloet: self.meloet.clone(),
            batch,
            closed: inside,
        };
        let count = asks.len();
        let mut changed = 0;
        let mut last = None;
        for (i, ask) in asks.into_iter().enumerate() {
            let ask = match inside {
                true => ask,
                false => AiAsk::InBatch {
                    batch,
                    ask: Box::new(ask),
                },
            };
            match self.answer(ask).await? {
                AiAnswer::Done(d) => {
                    changed += 1;
                    last = Some(*d);
                }
                AiAnswer::Refused(AiRefusal::Unchanged) => {}
                answer => {
                    if !inside {
                        begun.closed = true;
                        let _ = self.answer(AiAsk::Rollback { batch }).await;
                    }
                    let why = match answer {
                        AiAnswer::Refused(r) => refusal_text(&r),
                        _ => "meloet is closing or does not answer".to_owned(),
                    };
                    let part = match count {
                        1 => String::new(),
                        _ => format!(" (part {} of {count})", i + 1),
                    };
                    return Err(failed(format!(
                        "Could not {what}{part}: {why}. Nothing was changed."
                    )));
                }
            }
        }
        if inside {
            return match last {
                Some(d) => Ok((d, changed)),
                None => Err(self.no_change().await),
            };
        }
        begun.closed = true;
        match self.answer(AiAsk::Commit { batch }).await? {
            AiAnswer::Done(d) if changed > 0 => Ok((*d, changed)),
            AiAnswer::Done(_) => Err(self.no_change().await),
            AiAnswer::Refused(r) => Err(failed(format!(
                "Could not {what}: {}. Call song_overview to see the song.",
                refusal_text(&r)
            ))),
            _ => Err(closing()),
        }
    }
}
