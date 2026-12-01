//! Round 14 E12, 「耳コピ」, as the rules see it: the desk open or not, what it listens to,
//! its speed and focus, what was found and made for which part of the song, and what the
//! sample seat plays of it. Nothing of it is a step or is saved; the screen writes a note it
//! shows with `AddNote`.
//!
//! The part is the loop's range. What is found and made belongs to a [`Part`]: the source's
//! audio (the reference's file, or the clips of the track over the range), the rate, the
//! range in song frames and the focus. When any of it changes, the notes are looked for again
//! (and the sound made again while it is heard); the speed only makes the sound again.

use std::path::PathBuf;
use std::sync::Arc;

use meloet_model::TempoMap;
use meloet_model::song::Clip;
use meloet_protocol::{
    EAR_MOST_S, EAR_SPEED_LEAST, EAR_SPEED_MOST, EAR_SPEED_START, EarCopyView, EarFocus,
    EarNoteView, EarSource, EarSourceView, EarState, MaterialTrial, ReferenceState,
};
use meloet_sound::material::MaterialSound;
use meloet_stretch::Focus;

use super::{Effect, Model};
use crate::earcopy::{EarAsk, EarFrom, EarNews, EarProblem};
use crate::layout::BottomBand;
use crate::play::EngineOp;

/// What the notes and the sound of a part are made from.
#[derive(Debug, Clone, PartialEq)]
struct Part {
    audio: PartAudio,
    rate: u32,
    /// The loop's range in song frames at `rate`.
    from: u64,
    to: u64,
    focus: Focus,
    /// The clips among them whose made audio is not there yet (they are read as their files
    /// are until it is).
    waiting: Vec<u32>,
    /// `EarSide::made_turn`: another each time `waiting` changes, so that what was found
    /// before a clip's audio was made is not taken for what is heard after.
    turn: u32,
}

/// How a part is heard: the speed in percent and the gain (its bits, so that it compares
/// exactly).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Heard {
    speed: u8,
    gain: u32,
}

#[derive(Debug, Clone, PartialEq)]
enum PartAudio {
    Reference {
        uid: [u8; 16],
        pcm: PathBuf,
    },
    /// The audio clips of the track that lie over the range.
    Clips(Vec<Arc<Clip>>),
}

#[derive(Debug)]
struct Asked {
    ticket: u64,
    part: Part,
    find: bool,
    heard: Option<Heard>,
}

#[derive(Debug)]
pub(super) struct EarSide {
    on: bool,
    /// What the person chose; another source is listened to while it is not in the song.
    chosen: Option<EarSource>,
    speed: u8,
    focus: EarFocus,
    /// ▶ is on.
    playing: bool,
    /// `Play::serial` of the song the rest is about.
    song: Option<u32>,
    last_ticket: u64,
    asked: Option<Asked>,
    /// The notes found for a part, at their ticks; `Err`: it did not read.
    found: Option<(Part, Result<Vec<EarNoteView>, ()>)>,
    /// The part heard at a speed.
    sound: Option<(Part, Heard, Arc<MaterialSound>)>,
    /// What the sample seat was told to play.
    told: Option<(Part, Heard)>,
    serial: u32,
    /// A sample of the shelf or a material tried had the seat after the last input.
    seat_taken: bool,
    /// `Part::waiting` as last seen, and the turn it is at.
    waiting: Vec<u32>,
    made_turn: u32,
}

impl Default for EarSide {
    fn default() -> EarSide {
        EarSide {
            on: false,
            chosen: None,
            speed: EAR_SPEED_START,
            focus: EarFocus::All,
            playing: false,
            song: None,
            last_ticket: 0,
            asked: None,
            found: None,
            sound: None,
            told: None,
            serial: 0,
            seat_taken: false,
            waiting: Vec::new(),
            made_turn: 0,
        }
    }
}

fn focus_of(focus: EarFocus) -> Focus {
    match focus {
        EarFocus::All => Focus::All,
        EarFocus::Low => Focus::Low,
        EarFocus::Middle => Focus::Middle,
    }
}

impl Model {
    /// The desk is open and the piano roll it is in is shown.
    fn ear_shown(&self) -> bool {
        self.ear.on && self.bands.bottom_is_open(BottomBand::PianoRoll)
    }

    pub(super) fn set_ear_copy(&mut self, on: bool) {
        self.ear.on = on;
        if !on {
            self.ear.playing = false;
        }
    }

    pub(super) fn set_ear_source(&mut self, source: EarSource) {
        if self.ear_sources().iter().any(|s| s.source == source) {
            self.ear.chosen = Some(source);
        }
    }

    pub(super) fn set_ear_speed(&mut self, percent: u8) {
        self.ear.speed = percent.clamp(EAR_SPEED_LEAST, EAR_SPEED_MOST);
    }

    pub(super) fn set_ear_focus(&mut self, focus: EarFocus) {
        self.ear.focus = focus;
    }

    /// `can_play`: an output is open and nothing is measured.
    pub(super) fn play_ear_copy(&mut self, on: bool, can_play: bool) {
        self.ear.playing =
            on && can_play && self.ear_shown() && !self.play.is_moving() && !self.play.busy();
    }

    /// A stream opened: the engine's sample seat is empty.
    pub(super) fn ear_opened(&mut self) {
        self.ear.told = None;
    }

    /// The reference while the song has one, then its vocal tracks.
    fn ear_sources(&self) -> Vec<EarSourceView> {
        let song = self.play.song();
        let reference = song.session.reference.as_deref().map(|path| EarSourceView {
            source: EarSource::Reference,
            name: (path.file_name())
                .map_or_else(|| path.to_string_lossy(), |n| n.to_string_lossy())
                .into_owned(),
        });
        let tracks = (song.doc.tracks.iter())
            .filter(|t| t.kind.is_vocal())
            .map(|t| EarSourceView {
                source: EarSource::Track { id: t.id.0 },
                name: t.name.clone(),
            });
        reference.into_iter().chain(tracks).collect()
    }

    /// The one chosen while it is there; else the reference, else the first vocal track with
    /// audio over the loop's range, else the first vocal track.
    fn ear_source(&self, sources: &[EarSourceView]) -> Option<EarSource> {
        if let Some(chosen) = self.ear.chosen
            && sources.iter().any(|s| s.source == chosen)
        {
            return Some(chosen);
        }
        let doc = &self.play.song().doc;
        let range = doc.loop_range;
        let sounds = |source: &EarSource| match (source, range) {
            (EarSource::Reference, _) => true,
            (EarSource::Track { id }, Some(range)) => (doc.track(meloet_model::TrackId(*id)))
                .is_some_and(|t| {
                    (t.clips.iter()).any(|c| !c.is_keys() && c.range().overlaps(range))
                }),
            (EarSource::Track { .. }, None) => false,
        };
        (sources.iter().map(|s| s.source))
            .find(sounds)
            .or_else(|| sources.first().map(|s| s.source))
    }

    /// The part that is to be listened to now, with how it is heard; or why there is none.
    fn ear_part(&self) -> Result<(Part, Heard), EarState> {
        let sources = self.ear_sources();
        let source = self.ear_source(&sources).ok_or(EarState::NoSource)?;
        let doc = &self.play.song().doc;
        let range = doc.loop_range.ok_or(EarState::NoRange)?;
        let map = TempoMap::new(&doc.timeline);
        let (a, b) = (
            map.seconds_at(range.start() as f64),
            map.seconds_at(range.end() as f64),
        );
        if b - a > f64::from(EAR_MOST_S) {
            return Err(EarState::TooLong);
        }
        let rate = self.open.as_ref().map(|o| o.sample_rate);
        let rate = rate.ok_or(EarState::NoOutput)?;
        let frame = |s: f64| (s.max(0.0) * f64::from(rate)).round() as u64;
        let (audio, gain) = match source {
            EarSource::Reference => match self.reference_view().state {
                ReferenceState::Missing | ReferenceState::Unreadable => {
                    return Err(EarState::Unreadable);
                }
                _ => {
                    let (prepared, gain) = self.reference_for_ear().ok_or(EarState::Finding)?;
                    let audio = PartAudio::Reference {
                        uid: prepared.uid,
                        pcm: prepared.pcm.clone(),
                    };
                    (audio, gain)
                }
            },
            EarSource::Track { id } => {
                let track = doc.track(meloet_model::TrackId(id));
                let clips = (track.into_iter())
                    .flat_map(|t| t.clips.iter())
                    .filter(|c| !c.is_keys() && c.range().overlaps(range))
                    .cloned()
                    .collect();
                (PartAudio::Clips(clips), 1.0)
            }
        };
        let waiting = match &audio {
            PartAudio::Clips(clips) => (clips.iter())
                .map(|c| c.id.0)
                .filter(|&id| self.play.audio_being_made(id))
                .collect(),
            PartAudio::Reference { .. } => Vec::new(),
        };
        let part = Part {
            audio,
            rate,
            from: frame(a),
            to: frame(b),
            focus: focus_of(self.ear.focus),
            waiting,
            turn: self.ear.made_turn,
        };
        let heard = Heard {
            speed: self.ear.speed,
            gain: gain.to_bits(),
        };
        Ok((part, heard))
    }

    /// A sample of the shelf or a material tried took the seat.
    fn ear_seat_taken(&self) -> bool {
        self.play.sample_playing()
            || (self.material_pick_view()).is_some_and(|p| p.state == MaterialTrial::Playing)
    }

    /// After every input: the notes and the sound follow the part, and the sample seat
    /// follows ▶.
    pub(super) fn ear_follow(&mut self, effects: &mut Vec<Effect>) {
        let serial = self.play.serial();
        if self.ear.song != Some(serial) {
            self.ear.song = Some(serial);
            self.ear.chosen = None;
            self.ear.playing = false;
        }
        // Another took the seat since the last input: it was started after ▶ (▶ puts what had
        // the seat away), so it wins, also while the part is still being made.
        if self.ear_seat_taken() && !self.ear.seat_taken {
            self.ear.told = None;
            self.ear.playing = false;
        }
        self.ear_follow_part(effects);
        self.ear.seat_taken = self.ear_seat_taken();
    }

    fn ear_follow_part(&mut self, effects: &mut Vec<Effect>) {
        let shown = self.ear_shown();
        if !shown || self.play.is_moving() || self.play.busy() || self.measuring() {
            self.ear.playing = false;
        }
        let wanted = if shown {
            self.ear_part()
        } else {
            if !self.ear.on {
                self.ear.sound = None;
            }
            Err(EarState::NoSource)
        };
        let Ok((mut part, heard)) = wanted else {
            // Only a reference still being made ready is heard once it is.
            if wanted != Err(EarState::Finding) {
                self.ear.playing = false;
            }
            self.ear_tell(None, effects);
            if self.ear.asked.take().is_some() {
                self.ear.last_ticket += 1;
                effects.push(Effect::EarCopy {
                    ticket: self.ear.last_ticket,
                    ask: None,
                });
            }
            return;
        };
        if part.waiting != self.ear.waiting {
            self.ear.waiting = part.waiting.clone();
            self.ear.made_turn = self.ear.made_turn.wrapping_add(1);
            part.turn = self.ear.made_turn;
        }
        let unreadable = matches!(&self.ear.found, Some((p, Err(()))) if *p == part);
        if unreadable {
            self.ear.playing = false;
        }
        let need_find = !matches!(&self.ear.found, Some((p, _)) if *p == part);
        let have_sound = matches!(&self.ear.sound, Some((p, h, _)) if *p == part && *h == heard);
        let need_sound = self.ear.playing && !have_sound;
        let covered = self.ear.asked.as_ref().is_some_and(|a| {
            a.part == part && (a.find || !need_find) && (a.heard == Some(heard) || !need_sound)
        });
        if (need_find || need_sound) && !covered {
            self.ear.last_ticket += 1;
            let ticket = self.ear.last_ticket;
            let from_audio = match &part.audio {
                PartAudio::Reference { pcm, .. } => EarFrom::Reference { pcm: pcm.clone() },
                PartAudio::Clips(clips) => EarFrom::Clips(clips.clone()),
            };
            effects.push(Effect::EarCopy {
                ticket,
                ask: Some(EarAsk {
                    from_audio,
                    rate: part.rate,
                    from: part.from,
                    to: part.to,
                    focus: part.focus,
                    find: need_find,
                    speed: need_sound.then_some(heard.speed),
                    gain: f32::from_bits(heard.gain),
                }),
            });
            self.ear.asked = Some(Asked {
                ticket,
                part: part.clone(),
                find: need_find,
                heard: need_sound.then_some(heard),
            });
        }
        let on_seat = (self.ear.playing && have_sound).then_some((part, heard));
        self.ear_tell(on_seat, effects);
    }

    /// The sample seat plays `heard` (the sound made for it), or what the desk had on it
    /// stops.
    fn ear_tell(&mut self, heard: Option<(Part, Heard)>, effects: &mut Vec<Effect>) {
        if self.ear.told == heard {
            return;
        }
        match &heard {
            Some(_) => {
                let Some((_, _, sound)) = &self.ear.sound else {
                    return;
                };
                let sound = sound.clone();
                self.play.stop_sample(effects);
                if self.ear_seat_taken() {
                    self.stop_material(effects);
                }
                effects.push(Effect::PlayEarCopy(sound));
                self.ear.serial = self.ear.serial.wrapping_add(1);
            }
            None => effects.push(Effect::Engine(EngineOp::StopSample)),
        }
        self.ear.told = heard;
    }

    pub(super) fn ear_news(&mut self, news: EarNews) {
        let Some(asked) = self.ear.asked.take_if(|a| a.ticket == news.ticket) else {
            return;
        };
        match news.result {
            Ok(made) => {
                if let Some(notes) = made.notes {
                    let map = TempoMap::new(&self.play.song().doc.timeline);
                    let rate = f64::from(asked.part.rate.max(1));
                    let tick = |frame: i64| {
                        let s = (asked.part.from as f64 + frame as f64) / rate;
                        map.tick_at(s.max(0.0)).round().max(0.0) as u64
                    };
                    let views = (notes.iter())
                        .map(|n| EarNoteView {
                            start: tick(n.from),
                            end: tick(n.to),
                            cents: (f64::from(n.note) * 100.0).round() as i32,
                        })
                        .filter(|n| n.end > n.start)
                        .collect();
                    self.ear.found = Some((asked.part.clone(), Ok(views)));
                }
                if let (Some(sound), Some(heard)) = (made.sound, asked.heard) {
                    self.ear.sound = Some((asked.part, heard, sound));
                }
            }
            Err(EarProblem::Unreadable) => {
                self.ear.found = Some((asked.part, Err(())));
                self.ear.playing = false;
            }
            Err(EarProblem::Stopped) => {}
        }
    }

    pub(super) fn ear_view(&self) -> Option<EarCopyView> {
        if !self.ear_shown() {
            return None;
        }
        let sources = self.ear_sources();
        let source = self.ear_source(&sources);
        let wanted = self.ear_part();
        let (state, notes) = match &wanted {
            Err(state) => (*state, Vec::new()),
            Ok((part, _)) => match &self.ear.found {
                Some((p, Ok(notes))) if p == part => (EarState::Ready, notes.clone()),
                Some((p, Err(()))) if p == part => (EarState::Unreadable, Vec::new()),
                _ => (EarState::Finding, Vec::new()),
            },
        };
        let range = self.play.song().doc.loop_range;
        let heard_ms = match (&self.ear.told, &self.ear.sound) {
            (Some((part, heard)), Some((p, h, sound))) if part == p && heard == h => {
                (sound.frames() as u64 * 1000 / u64::from(part.rate.max(1))) as u32
            }
            _ => 0,
        };
        Some(EarCopyView {
            source,
            sources,
            speed: self.ear.speed,
            focus: self.ear.focus,
            state,
            from: range.map(|r| r.start()),
            to: range.map(|r| r.end()),
            playing: self.ear.playing,
            serial: self.ear.serial,
            heard_ms,
            notes,
        })
    }
}

#[cfg(test)]
mod tests;
