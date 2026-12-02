//! Which of the engine's tracks ("seats") holds which track of the song. A track keeps its
//! seat for as long as it is in the song, wherever it moves in the order: the instrument on
//! the seat, and what it is sounding, is then never made anew for a move or for a change to
//! another track.

use std::sync::Arc;

use meloet_model::playback::track_events;
use meloet_model::{Doc, InstrumentRef, Track, TrackId};

use super::Play;
use super::mixsync::MixTold;
use crate::feed::EngineOp;
use crate::state::Effect;

/// A song has at most this many tracks: the seats of the engine (user).
pub const MAX_TRACKS: usize = meloet_model::MAX_TRACKS;
/// The engine's track after the seats: where an instrument is tried out before it is on a
/// track of the song (the shelf's "新しいトラックの音源をえらぶ").
pub const AUDITION_SEAT: usize = MAX_TRACKS;

#[derive(Debug, Clone, PartialEq, Eq)]
struct Held {
    track: TrackId,
    /// The track's own instrument as the engine has it.
    instrument: InstrumentRef,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Seats {
    held: Vec<Option<Held>>,
}

impl Seats {
    pub fn empty() -> Seats {
        Seats {
            held: vec![None; MAX_TRACKS],
        }
    }

    /// The tracks of `doc` on the first seats, in their order.
    pub fn for_song(doc: &Doc) -> Seats {
        let mut seats = Seats::empty();
        for (slot, t) in seats.held.iter_mut().zip(&doc.tracks) {
            *slot = Some(Held {
                track: t.id,
                instrument: t.instrument.clone(),
            });
        }
        seats
    }

    pub fn of(&self, track: TrackId) -> Option<usize> {
        self.held
            .iter()
            .position(|h| h.as_ref().is_some_and(|h| h.track == track))
    }

    pub fn instrument(&self, seat: usize) -> Option<&InstrumentRef> {
        self.held.get(seat)?.as_ref().map(|h| &h.instrument)
    }

    /// Gives `track` the first free seat. `None` when every seat is taken.
    pub fn take(&mut self, track: TrackId, instrument: InstrumentRef) -> Option<usize> {
        let seat = self.held.iter().position(Option::is_none)?;
        self.held[seat] = Some(Held { track, instrument });
        Some(seat)
    }

    pub fn set_instrument(&mut self, seat: usize, instrument: InstrumentRef) {
        if let Some(Some(held)) = self.held.get_mut(seat) {
            held.instrument = instrument;
        }
    }

    fn free(&mut self, seat: usize) {
        self.held[seat] = None;
    }

    /// (seat, track, instrument) of every seat taken.
    pub(super) fn taken(&self) -> impl Iterator<Item = (usize, TrackId, &InstrumentRef)> {
        self.held
            .iter()
            .enumerate()
            .filter_map(|(seat, h)| h.as_ref().map(|h| (seat, h.track, &h.instrument)))
    }
}

impl Play {
    /// The seat of each track, in the order of the song. `None`: a track past the last seat,
    /// which makes no sound.
    pub fn track_seats(&self) -> Vec<Option<usize>> {
        let seats = &self.seats;
        self.doc().tracks.iter().map(|t| seats.of(t.id)).collect()
    }

    /// The instruments, the play target and the mixer, for an engine that has none yet.
    pub fn engine_seats(&mut self) -> Vec<EngineOp> {
        let mut ops: Vec<EngineOp> = self
            .seats
            .taken()
            .map(|(seat, _, instrument)| EngineOp::Instrument {
                seat,
                instrument: self.engine_instrument(instrument),
            })
            .collect();
        ops.push(EngineOp::PlayTarget {
            seat: self.target_seat(),
        });
        let mut mixer = Vec::new();
        self.mix_told = MixTold::new();
        self.freeze_retell();
        self.sync_mix(&mut mixer);
        self.send_audio(true, &mut mixer);
        self.sync_freeze(&mut mixer);
        ops.extend(mixer.into_iter().filter_map(|e| match e {
            Effect::Engine(op) => Some(op),
            _ => None,
        }));
        ops
    }

    /// Where the keys sound: the selected track, or what the shelf auditions.
    pub(super) fn target_seat(&self) -> Option<usize> {
        self.audition_seat()
            .or_else(|| self.seats.of(self.song.keys_target()?))
    }

    /// Tells the engine when the keys sound somewhere else now.
    pub fn sync_target(&mut self, effects: &mut Vec<Effect>) {
        let seat = self.target_seat();
        if seat != self.target_sent {
            self.send_target(effects);
        }
        self.sync_key_routes(effects);
    }

    pub(super) fn send_target(&mut self, effects: &mut Vec<Effect>) {
        self.target_sent = self.target_seat();
        effects.push(Effect::Engine(EngineOp::PlayTarget {
            seat: self.target_sent,
        }));
    }

    /// After the `Doc` changed: seats of tracks that are gone are emptied, new tracks get a
    /// seat, and a seat is sent again only what changed for it. `before`: the `Doc` the
    /// tracks are compared with, to send the notes of the changed ones only.
    pub(super) fn sync_seats(&mut self, before: &Doc, effects: &mut Vec<Effect>) {
        self.end_stale_audition(effects);
        self.sync_audio_sources(before, effects);
        let doc = self.song.doc.clone();
        let gone: Vec<usize> = self
            .seats
            .taken()
            .filter(|(_, track, _)| doc.track(*track).is_none())
            .map(|(seat, _, _)| seat)
            .collect();
        for seat in gone {
            self.seats.free(seat);
            self.clear_seat(seat, effects);
        }
        for t in &doc.tracks {
            let seat = match self.seats.of(t.id) {
                Some(seat) => {
                    if self.seats.instrument(seat) != Some(&t.instrument) {
                        self.seats.set_instrument(seat, t.instrument.clone());
                        self.seat_instrument(seat, &t.instrument, effects);
                    }
                    // The mixer's values are not in the events: a fader that moves must not
                    // cut the notes that sound.
                    let same_clips = |b: &Arc<Track>| {
                        b.clips.len() == t.clips.len()
                            && b.clips.iter().zip(&t.clips).all(|(b, c)| Arc::ptr_eq(b, c))
                    };
                    if before.track(t.id).is_some_and(same_clips) {
                        continue;
                    }
                    seat
                }
                None => {
                    let Some(seat) = self.seats.take(t.id, t.instrument.clone()) else {
                        continue;
                    };
                    self.seat_instrument(seat, &t.instrument, effects);
                    seat
                }
            };
            effects.push(Effect::Engine(EngineOp::Sequence {
                track: seat,
                events: track_events(&doc, t.id),
            }));
            self.sync_seat_audio(seat, t, before.track(t.id), effects);
        }
    }

    /// Another song: its tracks take the first seats, each with an instrument made anew, and
    /// the seats left over are emptied. A plugin that is on its seat already, the same one
    /// in the same state, stays: loading one takes long.
    pub(super) fn reseat(&mut self, effects: &mut Vec<Effect>) {
        let old: Vec<usize> = self.seats.taken().map(|(seat, _, _)| seat).collect();
        self.seats = Seats::for_song(&self.song.doc);
        self.freeze_reseated();
        let taken: Vec<(usize, InstrumentRef)> = (self.seats.taken())
            .map(|(seat, _, instrument)| (seat, instrument.clone()))
            .collect();
        for (seat, instrument) in taken {
            self.seat_instrument(seat, &instrument, effects);
        }
        for seat in old {
            if self.seats.instrument(seat).is_none() {
                self.clear_seat(seat, effects);
            }
        }
        self.send_audio(false, effects);
    }
}

#[cfg(test)]
pub(super) mod tests;
