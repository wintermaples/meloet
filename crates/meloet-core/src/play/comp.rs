//! 「いいとこ取り」 of a vocal clip: the two intents of the band. What a comp
//! is and what happens to it when the clip changes is `meloet_model::audio::comp`; how it
//! sounds is `pcm::feed_pieces`.

use meloet_model::song::Clip;
use meloet_model::{ClipId, CompPiece, TakeId, clear_comp, set_comp};
use meloet_protocol::{AudioClipView, AudioTakeView, SourceTempoView, TempoPointView, TickSpan};

use super::Play;
use crate::state::Effect;

impl Play {
    /// The end of a drag over a take's row: the pieces name their takes by id. Nothing for
    /// a clip that is gone, a take the clip does not have, or pieces laid out for other
    /// edges than the clip has now.
    pub fn set_comp(
        &mut self,
        clip: u32,
        span: TickSpan,
        pieces: &[meloet_protocol::CompPiece],
        effects: &mut Vec<Effect>,
    ) {
        if self.busy() {
            return;
        }
        let Some((_, c)) = self.doc().clip(ClipId(clip)) else {
            return;
        };
        let takes = c.takes.vocal();
        let named: Option<Vec<CompPiece>> = (pieces.iter())
            .map(|p| {
                let take = takes.iter().position(|t| t.take.id == TakeId(p.take))?;
                Some(CompPiece { from: p.from, take })
            })
            .collect();
        let Some(named) = named else {
            return;
        };
        if let Ok(e) = set_comp(self.doc(), ClipId(clip), (span.start, span.end), &named) {
            let _made = self.apply(e, effects);
        }
    }

    /// 「もとに戻す」 of the band.
    pub fn clear_comp(&mut self, clip: u32, effects: &mut Vec<Effect>) {
        if self.busy() {
            return;
        }
        if let Ok(e) = clear_comp(self.doc(), ClipId(clip)) {
            let _made = self.apply(e, effects);
        }
    }
}

/// `ClipView::comp`: the pieces, each naming its take by id.
pub(crate) fn comp_view(clip: &Clip) -> Vec<meloet_protocol::CompPiece> {
    (clip.comp.iter())
        .filter_map(|p| {
            Some(meloet_protocol::CompPiece {
                from: p.from,
                take: clip.takes.id(p.take)?.0,
            })
        })
        .collect()
}

impl Play {
    /// `AudioClipView::takes`: every take of the vocal clip, for the rows of 「いいとこ取り」.
    pub(super) fn with_takes(&self, mut view: AudioClipView, clip: &Clip) -> AudioClipView {
        view.takes = (clip.takes.vocal().iter().enumerate())
            .map(|(i, ct)| {
                let take = &ct.take;
                let follows = clip.takes.shape().is_some_and(|s| s.follow);
                AudioTakeView {
                    take_id: take.id.0,
                    number: i as u32 + 1,
                    audio: take.source.id.0,
                    first_frame: take.first_frame,
                    frames: take.frames,
                    take_offset: ct.offset,
                    source_tempo: (take.sync.as_ref().filter(|_| follows)).map(|s| {
                        SourceTempoView {
                            tempo_bpm: s.tempo.bpm(),
                            head_ramp: s.head_ramp,
                            tempo_points: (s.points.iter())
                                .map(|p| TempoPointView {
                                    tick: p.tick,
                                    tempo_bpm: p.tempo.bpm(),
                                    ramp: p.ramp,
                                })
                                .collect(),
                        }
                    }),
                    state: self.audio_state(&take.source),
                }
            })
            .collect();
        view
    }
}

#[cfg(test)]
mod tests;
