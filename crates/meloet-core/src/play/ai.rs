//! The AI link's writes (`crate::ai`). Each is one step through `apply`, as the screen's
//! intents are, with the step names those already have. Nothing is selected or opened on
//! the screen: the AI is not the one looking at it.

use std::sync::Arc;

use meloet_model::automation as auto_edit;
use meloet_model::edit::{self, EditError, MAX_TICK};
use meloet_model::effects::EffectKind;
use meloet_model::notes;
use meloet_model::{
    AutoPoint, AutoTarget, ChordId, ClipGain, ClipId, FadeEnd, FolderId, Gain, INSERT_SLOTS,
    InstrumentRef, MarkerId, Meter, Pan, PluginPlace, PluginRef, StripId, Tempo, TempoMap, TrackId,
    arrange, mixer, timeline as timeline_edit,
};
use meloet_protocol::{ClipField, Command, LaneHome, PluginState, TimelineRef};

use super::automation::model_target;
use super::mixer::strip_id;
use super::voice::key_of;
use super::{MAX_TRACKS, Play};
use crate::ai::{AiRefusal, Rule, RuleView, refusal};
use crate::convert::model_effect;
use crate::state::Effect;

/// What an AI puts into an insert slot, as the song takes it.
pub(crate) enum AiPut {
    Builtin(EffectKind),
    Plugin(Arc<PluginRef>),
}

/// Which change of the points of a lane.
pub(crate) enum AiPoints {
    Put(Vec<AutoPoint>),
    Move {
        picked: Vec<u32>,
        ticks: i64,
        value: f32,
    },
    Delete(Vec<u32>),
}

/// What a write left: the clip it was about and the track added.
#[derive(Debug, Default)]
pub(crate) struct AiWrote {
    pub clip: Option<ClipId>,
    pub track: Option<TrackId>,
}

fn cannot(why: &str) -> AiRefusal {
    AiRefusal::Cannot(why.to_owned())
}

use super::mixer::bus_of;

fn gain_of(db: Option<f32>) -> Gain {
    db.map_or(Gain::SILENT, |db| Gain::from_db(f64::from(db)))
}

impl Play {
    /// Runs `rule` on the song as it is and makes its edit one step. An edit that is not
    /// taken (a frozen track) leaves no step.
    pub(crate) fn run_rule(
        &mut self,
        rule: &Rule,
        effects: &mut Vec<Effect>,
    ) -> Result<(), AiRefusal> {
        let edit = rule.run(&RuleView::of(self.doc()))?;
        self.apply(edit, effects);
        Ok(())
    }

    pub fn counting_in(&self) -> bool {
        self.state == meloet_protocol::TransportState::CountIn
    }

    /// Whether the switch a toggle intent flips is on now; `None` for another intent, or
    /// when the switch is not there.
    pub(crate) fn ai_switch(&self, command: &Command) -> Option<bool> {
        let doc = self.doc();
        let session = &self.song.session;
        match command {
            Command::ToggleMute { track } => doc.track(TrackId(*track)).map(|t| t.muted),
            Command::ToggleReturnMute { bus } => doc.returns.get(bus_of(*bus)).map(|r| r.muted),
            Command::ToggleSolo { track } => {
                (doc.track(TrackId(*track))).map(|_| session.soloed.contains(&TrackId(*track)))
            }
            Command::ToggleBypass { insert } => {
                let slot = usize::from(insert.slot);
                doc.insert(strip_id(insert.strip), slot).map(|i| i.bypassed)
            }
            Command::ToggleLoop => Some(session.loop_on),
            Command::ToggleFolderMute { folder } => doc.folder(FolderId(*folder)).map(|f| f.muted),
            Command::ToggleFolderSolo { folder } => {
                let f = doc.folder(FolderId(*folder))?;
                Some(f.tracks.iter().all(|t| session.soloed.contains(t)))
            }
            Command::TogglePunch => Some(session.punch_on),
            _ => None,
        }
    }

    /// Why an intent of the screen changed nothing, found by trying its edit on the song as
    /// it is: the song is so already (`Unchanged`), or what is wrong. `said`: what the
    /// status line said of the intent.
    pub(crate) fn ai_why_not(&self, command: &Command, said: Option<String>) -> AiRefusal {
        use Command as C;
        let doc = self.doc();
        let slot_of = |insert: &meloet_protocol::InsertRef| {
            (strip_id(insert.strip), usize::from(insert.slot))
        };
        let meter = |num: u8, den: u8| Meter::new(num, den).ok_or(EditError::BadNote);
        // `Ok`: the edit can be made, and yet the intent did not make it.
        let tried: Result<(), EditError> = match command {
            C::SetGain { strip, db, .. } => {
                mixer::set_gain(doc, strip_id(*strip), gain_of(*db)).map(drop)
            }
            C::SetPan { strip, pan, .. } => {
                mixer::set_pan(doc, strip_id(*strip), Pan::new(*pan)).map(drop)
            }
            C::SetSend { track, bus, db, .. } => {
                mixer::set_send(doc, TrackId(*track), bus_of(*bus), gain_of(*db)).map(drop)
            }
            C::SetParam {
                insert,
                effect,
                param,
                value,
                ..
            } => {
                let (strip, slot) = slot_of(insert);
                let kind = model_effect(*effect);
                let Some(value) = kind.clamp(*param, *value) else {
                    return cannot("the effect has no such parameter");
                };
                mixer::set_param(doc, strip, slot, kind, *param, value).map(drop)
            }
            C::ToggleMute { track } => edit::toggle_mute(doc, TrackId(*track)).map(drop),
            C::ToggleSolo { track } => match doc.track(TrackId(*track)) {
                Some(_) => Ok(()),
                None => Err(EditError::NoSuchTrack(TrackId(*track))),
            },
            C::RemoveEffect { insert } => {
                let (strip, slot) = slot_of(insert);
                mixer::remove_effect(doc, strip, slot).map(drop)
            }
            C::ToggleBypass { insert } => {
                let (strip, slot) = slot_of(insert);
                let place = PluginPlace::Insert(strip, slot);
                let plugin = (doc.insert(strip, slot)).is_some_and(|i| i.plugin_ref().is_some());
                if plugin && self.plugin_state(place) == PluginState::Stopped {
                    return AiRefusal::PluginNotLoaded;
                }
                mixer::toggle_bypass(doc, strip, slot).map(drop)
            }
            C::MoveInsert { insert, to } => {
                let (strip, slot) = slot_of(insert);
                mixer::move_insert(doc, strip, slot, usize::from(*to)).map(drop)
            }
            // The meter in force at the play line, which is there.
            C::SetMeter { num, den } => meter(*num, *den).and(Err(EditError::Unchanged)),
            C::AddMeterChange { bar, num, den } => meter(*num, *den)
                .and_then(|m| timeline_edit::add_meter_change(doc, *bar, m).map(drop)),
            C::SetMeterChange { bar, num, den } => {
                meter(*num, *den).and_then(|m| timeline_edit::set_meter_at(doc, *bar, m).map(drop))
            }
            C::MoveMeterChange { bar: 0, .. } => {
                return cannot("the meter of bar 1 does not move; set it with set_meter");
            }
            C::MoveMeterChange { bar, to_bar } => {
                timeline_edit::move_meter_change(doc, *bar, (*to_bar).max(1)).map(drop)
            }
            C::MoveTempoPoint { tick, bpm, .. } => {
                let points = &doc.timeline.tempo_points;
                if Tempo::from_bpm(*bpm).is_none() {
                    return AiRefusal::BadTempo;
                }
                match *tick == 0 || points.iter().any(|p| p.tick == *tick) {
                    true => Err(EditError::Unchanged),
                    false => Err(EditError::NoSuchPoint),
                }
            }
            C::SetTempoRamp { tick, on } => {
                timeline_edit::set_tempo_ramp(doc, *tick, *on).map(drop)
            }
            C::DeleteTimeline { target } => match *target {
                TimelineRef::TempoPoint { tick } => timeline_edit::delete_tempo_point(doc, tick),
                TimelineRef::MeterChange { bar } => timeline_edit::delete_meter_change(doc, bar),
                TimelineRef::Marker { id } => timeline_edit::delete_marker(doc, MarkerId(id)),
                TimelineRef::Lyric { id } => {
                    meloet_model::lyrics::delete_lyric(doc, meloet_model::LyricId(id))
                }
                TimelineRef::Chord { id } => {
                    meloet_model::chords::delete_chord(doc, meloet_model::ChordId(id), None)
                }
                TimelineRef::KeyChange { id } => {
                    meloet_model::chords::delete_key_change(doc, meloet_model::KeyChangeId(id))
                }
            }
            .map(drop),
            C::RenameMarker { id, name } => {
                timeline_edit::rename_marker(doc, MarkerId(*id), name).map(drop)
            }
            C::MoveMarker { id, tick } => {
                timeline_edit::move_marker(doc, MarkerId(*id), self.snapped(*tick)).map(drop)
            }
            // The range is the loop's range already, and the loop is on.
            C::SetLoop { .. } => Err(EditError::Unchanged),
            C::ToggleLoop => Ok(()),
            C::DeleteTrack { track } => edit::delete_track(doc, TrackId(*track)).map(drop),
            C::RenameTrack { track, name } => {
                edit::rename_track(doc, TrackId(*track), name).map(drop)
            }
            C::MoveTrack { track, to } => {
                edit::move_track(doc, TrackId(*track), *to as usize).map(drop)
            }
            C::AddVocalTrack if doc.tracks.len() >= MAX_TRACKS => {
                return AiRefusal::TooManyTracks;
            }
            C::AddVocalTrack => edit::add_vocal_track(doc, None, self.names).map(drop),
            C::MoveClips {
                clips,
                ticks,
                tracks,
                copy,
            } => arrange::move_clips(doc, &Self::clip_ids(clips), *ticks, *tracks, *copy).map(drop),
            C::DuplicateClips { clips } => {
                arrange::duplicate_clips(doc, &Self::clip_ids(clips)).map(drop)
            }
            C::SplitClipAt { clip, tick } => {
                if doc.clip(ClipId(*clip)).is_none() {
                    return AiRefusal::NoSuchClip(*clip);
                }
                match arrange::split_clips(doc, &[ClipId(*clip)], *tick) {
                    Err(EditError::Unchanged) => {
                        return cannot("the place is not inside the clip (its edges are not)");
                    }
                    tried => tried.map(drop),
                }
            }
            C::JoinClips { clips } => {
                if let Some(&gone) = clips.iter().find(|&&c| doc.clip(ClipId(c)).is_none()) {
                    return AiRefusal::NoSuchClip(gone);
                }
                match arrange::join_clips(doc, &Self::clip_ids(clips)) {
                    Err(EditError::Unchanged) => {
                        return cannot(
                            "give two or more keys clips of one track with no other clip of \
                             the track between them",
                        );
                    }
                    tried => tried.map(drop),
                }
            }
            C::SetClipField { clip, field, value } => {
                let id = ClipId(*clip);
                let Some((_, c)) = doc.clip(id) else {
                    return AiRefusal::NoSuchClip(*clip);
                };
                if value.is_nan() {
                    return cannot("the value is not a number");
                }
                let ticks = value.round().clamp(0.0, edit::MAX_TICK as f64) as u64;
                match field {
                    ClipField::Start => {
                        let last = edit::MAX_TICK - (c.end - c.start);
                        arrange::set_clip_start(doc, id, ticks.min(last)).map(drop)
                    }
                    ClipField::Length => arrange::set_clip_length(doc, id, ticks).map(drop),
                    ClipField::GainDb => match ClipGain::from_db(*value) {
                        Some(gain) => meloet_model::set_clip_gain(doc, id, gain).map(drop),
                        None => return cannot("the gain is out of range"),
                    },
                    ClipField::FadeIn => {
                        meloet_model::set_clip_fade(doc, id, FadeEnd::In, ticks).map(drop)
                    }
                    ClipField::FadeOut => {
                        meloet_model::set_clip_fade(doc, id, FadeEnd::Out, ticks).map(drop)
                    }
                }
            }
            C::SetClipStretch { clip, .. } => match doc.clip(ClipId(*clip)) {
                None => return AiRefusal::NoSuchClip(*clip),
                Some((_, c)) if c.is_keys() => Err(EditError::WrongKind),
                // A value that is no number, or the value the clip has.
                Some(_) => Err(EditError::Unchanged),
            },
            C::AddLane {
                home: LaneHome::Track { track },
                target,
            } => {
                let (track, target) = (TrackId(*track), model_target(*target));
                match doc.track(track) {
                    None => Err(EditError::NoSuchTrack(track)),
                    // Unfolded, which is no step.
                    Some(t) if t.lane(target).is_some() => Err(EditError::Unchanged),
                    Some(_) => auto_edit::add_lane(doc, track, target, false).map(drop),
                }
            }
            C::DeleteLane {
                home: LaneHome::Track { track },
                target,
            } => auto_edit::delete_lane(doc, TrackId(*track), model_target(*target)).map(drop),
            _ => return self.why_not_by_kind(command, said),
        };
        match tried {
            Err(EditError::NoSuchPoint) => cannot(
                "there is no such thing in the song (no tempo change at that place, no meter \
                 change at that bar, or no marker of that id); call song_overview",
            ),
            Err(EditError::BadNote) => cannot("there is no such meter"),
            Err(EditError::WrongKind | EditError::NotKeys) => {
                cannot("that does not fit the kind of the clip or the track (keys or vocal)")
            }
            Err(EditError::NoSuchInsert) => match command {
                C::SetParam { .. } => {
                    cannot("that slot does not hold that effect, or it has no such parameter")
                }
                C::AddLane { .. } => cannot(
                    "the track cannot have a lane for that: a vocal track has no instrument, \
                     a built-in sound does not use every knob, and an insert lane needs an \
                     effect in that slot with that parameter",
                ),
                C::DeleteLane { .. } => AiRefusal::NoSuchLane,
                _ => AiRefusal::SlotEmpty,
            },
            Err(e) => refusal(e),
            // A lane of the control took the value, or is being written.
            Ok(()) if self.ai_lane_of(command) => AiRefusal::HasLane,
            Ok(()) => match said {
                Some(said) => AiRefusal::Said(said),
                None => cannot("meloet did not do it"),
            },
        }
    }

    /// Why an intent the AI link may send did nothing, by its kind, where
    /// `ai_why_not` cannot tell by trying it. What the line said wins; the link checks
    /// most of these before it sends.
    fn why_not_by_kind(&self, command: &Command, said: Option<String>) -> AiRefusal {
        use Command as C;
        if let Some(said) = said {
            return AiRefusal::Said(said);
        }
        let why = match command {
            C::AddLyric { .. } => "no line was written: the text is empty, or that bar has a line",
            C::SetLyric { .. } | C::MoveLyric { .. } => {
                "there is no such lyric line, or it is like that already; call get_lyrics"
            }
            C::PasteLyrics { .. } => {
                "no line was written: the text has no line, or it would \
                go past the end of the song meloet can hold"
            }
            C::GroupTracks { .. } => {
                "a track is in a folder already, the song has as many \
                folders as it can, or there is no such track"
            }
            C::UngroupFolder { .. } | C::RenameFolder { .. } | C::ToggleFolderMute { .. } => {
                "there is no such folder, or it is like that already; call get_mixer"
            }
            C::PlaceTrack { .. } => "the track cannot go there",
            C::ToggleFolderSolo { .. } => "there is no such folder; call get_mixer",
            C::SetKey { .. } => {
                "only a compressor or a gate of a track can listen to another \
                track, and not to a track whose sound comes back to it"
            }
            C::SetVoicePreset { .. } | C::SetVoiceStrength { .. } => {
                "only a vocal track has a voice preset, and 「強さ」 needs a preset chosen"
            }
            C::TogglePunch | C::SetPunchRange { .. } => "the punch range was not set",
            C::FixPitch { clip, take, .. } => {
                let found = (self.doc().clip(ClipId(*clip)))
                    .and_then(|(_, c)| c.active_audio().map(|t| t.take.clone()));
                match found {
                    None => return AiRefusal::NoSuchClip(*clip),
                    Some(t) if t.id.0 != *take => return AiRefusal::NoSuchTake(*take),
                    Some(t) if self.voice.get(&key_of(&t)).is_none() => {
                        "the voice of the clip is not found yet; call get_voice first"
                    }
                    Some(_) => return AiRefusal::Unchanged,
                }
            }
            C::SetPitchMethod { .. } => "only a vocal clip has a pitch method",
            C::MakeHarmony { .. } => {
                "no harmony was made: the voice is not found yet (call \
                get_voice), the clip shows another take, or it is a clip of 「いいとこ取り」"
            }
            C::AddChord { .. } | C::AddKeyChange { .. } => {
                "that place has one already, or it is past the end of the song"
            }
            C::SetChord { id, chord } => match self.doc().chord_mark(ChordId(*id)) {
                Some(c) if super::chords::chord_view(c.chord) == *chord => {
                    return AiRefusal::Unchanged;
                }
                _ => "there is no such chord; call get_chords",
            },
            C::MoveChord { .. } => "there is no such chord; call get_chords",
            C::SetKeyChange { .. } => "there is no such key change; call get_chords",
            C::ReadChords { .. } => "only a keys track that is not drums can be read",
            C::SetFollowChords { .. } => "only a keys track that is not drums follows the chords",
            C::AddReturn => "the song has as many returns as it can",
            C::RemoveReturn { .. } => {
                "returns A and B stay; the others go only when the song \
                has them"
            }
            C::SetSendPre { .. } => "there is no such track or return",
            C::SetTrackOutput { .. } | C::SetFolderOutput { .. } => {
                "there is no such track or folder, or the sound would come back to itself"
            }
            C::SetAutoCurve { .. } => "a lane of steps, and the last point, have no curve",
            C::InsertAutoShape { .. } => {
                "the shape does not fit: too short, too many turns, or \
                on a lane of steps only 「stairs」"
            }
            C::DuplicateSection { .. }
            | C::DeleteSection { .. }
            | C::InsertSpace { .. }
            | C::MoveSection { .. }
            | C::ReorderSections { .. } => {
                "the sections must start and end at heads of bars (call get_sections), and the \
                 song must not get longer than meloet can hold"
            }
            C::ExtractGroove { .. } => "no groove was taken from the clip",
            C::DeleteGroove { .. } => "there is no such groove; call list_grooves",
            C::SetGrooveParent { .. } => "there is no such track",
            _ => "an AI may not send that intent",
        };
        cannot(why)
    }

    /// The control the intent sets has an automation lane.
    fn ai_lane_of(&self, command: &Command) -> bool {
        use Command as C;
        let doc = self.doc();
        let track_of = |strip: StripId| match strip {
            StripId::Track(track) => Some(track),
            _ => None,
        };
        let lane = match command {
            C::SetGain { strip, .. } => track_of(strip_id(*strip)).map(|t| (t, AutoTarget::Volume)),
            C::SetPan { strip, .. } => track_of(strip_id(*strip)).map(|t| (t, AutoTarget::Pan)),
            C::SetSend { track, bus, .. } => {
                Some((TrackId(*track), AutoTarget::Send(bus_of(*bus))))
            }
            C::ToggleMute { track } => Some((TrackId(*track), AutoTarget::Mute)),
            C::SetParam { insert, param, .. } => {
                let strip = strip_id(insert.strip);
                let id = doc.insert(strip, usize::from(insert.slot)).map(|i| i.id);
                track_of(strip).zip(id).map(|(t, insert)| {
                    let param = *param;
                    (t, AutoTarget::Insert { insert, param })
                })
            }
            _ => None,
        };
        lane.is_some_and(|(track, target)| self.lane_at((track.into(), target)).is_some())
    }

    /// The id of the track of number `number` (from 1).
    fn track_numbered(&self, number: u32) -> Result<TrackId, AiRefusal> {
        let index = number
            .checked_sub(1)
            .ok_or(AiRefusal::NoSuchTrack(number))?;
        (self.doc().tracks.get(index as usize))
            .map(|t| t.id)
            .ok_or(AiRefusal::NoSuchTrack(number))
    }

    /// Refuses, naming the clip, when a clip of `track` holds `tick` or starts after it
    /// before `end`.
    fn ai_free(&self, track: TrackId, tick: u64, end: u64) -> Result<(), AiRefusal> {
        let t = (self.doc().track(track)).ok_or(AiRefusal::NoSuchTrack(track.0))?;
        if t.kind.is_vocal() {
            return Err(AiRefusal::NotKeys);
        }
        let in_the_way = (t.clips.iter()).find(|c| c.start < end.max(tick + 1) && tick < c.end);
        match in_the_way {
            Some(c) => Err(AiRefusal::OverlapsClip {
                clip: c.id.0,
                start: c.start,
                end: c.end,
            }),
            None => Ok(()),
        }
    }

    pub(crate) fn ai_create_clip(
        &mut self,
        track: u32,
        tick: u64,
        effects: &mut Vec<Effect>,
    ) -> Result<AiWrote, AiRefusal> {
        let track = self.track_numbered(track)?;
        self.ai_free(track, tick, tick)?;
        let (e, clip) = notes::create_clip(self.doc(), track, tick).map_err(refusal)?;
        self.apply(e, effects);
        Ok(AiWrote {
            clip: Some(clip),
            track: None,
        })
    }

    /// A clip from the head of the bar of `tick` to the first head of a bar at `end` or
    /// after it.
    pub(crate) fn ai_create_clip_to(
        &mut self,
        track: u32,
        tick: u64,
        end: u64,
        effects: &mut Vec<Effect>,
    ) -> Result<AiWrote, AiRefusal> {
        let track = self.track_numbered(track)?;
        if tick >= MAX_TICK || end > MAX_TICK {
            return Err(AiRefusal::OffTheSong);
        }
        if end <= tick {
            return Err(AiRefusal::Unchanged);
        }
        let end = TempoMap::new(&self.doc().timeline)
            .bar_at_or_after(end)
            .min(MAX_TICK);
        self.ai_free(track, tick, end)?;
        let (e, clip) = notes::create_clip_to(self.doc(), track, tick, end).map_err(refusal)?;
        self.apply(e, effects);
        Ok(AiWrote {
            clip: Some(clip),
            track: None,
        })
    }

    pub(crate) fn ai_rename_clip(
        &mut self,
        clip: u32,
        name: &str,
        effects: &mut Vec<Effect>,
    ) -> Result<AiWrote, AiRefusal> {
        let e = arrange::rename_clip(self.doc(), ClipId(clip), name).map_err(refusal)?;
        self.apply(e, effects);
        Ok(AiWrote {
            clip: Some(ClipId(clip)),
            track: None,
        })
    }

    pub(crate) fn ai_set_tempo(
        &mut self,
        tick: u64,
        bpm: f64,
        effects: &mut Vec<Effect>,
    ) -> Result<AiWrote, AiRefusal> {
        let tempo = Tempo::from_bpm(bpm).ok_or(AiRefusal::BadTempo)?;
        let tick = self.snapped(tick);
        let e = timeline_edit::add_tempo_point(self.doc(), tick, tempo).map_err(refusal)?;
        self.apply(e, effects);
        Ok(AiWrote::default())
    }

    pub(crate) fn ai_add_marker(
        &mut self,
        tick: u64,
        name: &str,
        effects: &mut Vec<Effect>,
    ) -> Result<AiWrote, AiRefusal> {
        let tick = self.snapped(tick);
        let (e, _) = timeline_edit::add_marker(self.doc(), tick, name).map_err(refusal)?;
        self.apply(e, effects);
        Ok(AiWrote::default())
    }

    pub(crate) fn ai_delete_clips(
        &mut self,
        clips: &[u32],
        effects: &mut Vec<Effect>,
    ) -> Result<AiWrote, AiRefusal> {
        let ids: Vec<ClipId> = clips.iter().map(|&c| ClipId(c)).collect();
        let e = edit::delete_clips(self.doc(), &ids, false).map_err(refusal)?;
        self.apply(e, effects);
        Ok(AiWrote::default())
    }

    pub(crate) fn ai_switch_take(
        &mut self,
        clip: u32,
        index: u32,
        effects: &mut Vec<Effect>,
    ) -> Result<AiWrote, AiRefusal> {
        let e = match edit::switch_take(self.doc(), ClipId(clip), index as usize) {
            Err(EditError::NoSuchTake(_)) => return Err(AiRefusal::NoSuchTake(index)),
            e => e.map_err(refusal)?,
        };
        self.apply(e, effects);
        Ok(AiWrote {
            clip: Some(ClipId(clip)),
            track: None,
        })
    }

    pub(crate) fn ai_set_instrument(
        &mut self,
        track: TrackId,
        instrument: InstrumentRef,
        effects: &mut Vec<Effect>,
    ) -> Result<AiWrote, AiRefusal> {
        let t = (self.doc().track(track)).ok_or(AiRefusal::NoSuchTrack(track.0))?;
        if t.kind.is_vocal() {
            return Err(AiRefusal::NotKeys);
        }
        let e = edit::set_instrument(self.doc(), track, instrument).map_err(refusal)?;
        self.apply(e, effects);
        Ok(AiWrote::default())
    }

    pub(crate) fn ai_put_effect(
        &mut self,
        strip: StripId,
        slot: usize,
        put: AiPut,
        replace: bool,
        effects: &mut Vec<Effect>,
    ) -> Result<AiWrote, AiRefusal> {
        let doc = self.doc();
        if doc.channel(strip).is_none() {
            return Err(match strip {
                StripId::Track(t) => AiRefusal::NoSuchTrack(t.0),
                _ => cannot("there is no such strip"),
            });
        }
        if slot >= INSERT_SLOTS {
            return Err(AiRefusal::SlotEmpty);
        }
        match (doc.insert(strip, slot).is_some(), replace) {
            (true, false) => return Err(AiRefusal::SlotTaken),
            (false, true) => return Err(AiRefusal::SlotEmpty),
            _ => {}
        }
        let e = match (put, replace) {
            (AiPut::Builtin(kind), false) => mixer::add_effect(doc, strip, slot, kind),
            (AiPut::Plugin(plugin), false) => mixer::add_plugin_effect(doc, strip, slot, plugin),
            (AiPut::Builtin(kind), true) => mixer::replace_effect(doc, strip, slot, kind),
            (AiPut::Plugin(plugin), true) => mixer::replace_plugin_effect(doc, strip, slot, plugin),
        };
        self.apply(e.map_err(refusal)?, effects);
        Ok(AiWrote::default())
    }

    pub(crate) fn ai_points(
        &mut self,
        track: TrackId,
        target: AutoTarget,
        change: AiPoints,
        effects: &mut Vec<Effect>,
    ) -> Result<AiWrote, AiRefusal> {
        let t = (self.doc().track(track)).ok_or(AiRefusal::NoSuchTrack(track.0))?;
        let lane = t.lane(target).ok_or(AiRefusal::NoSuchLane)?.id;
        let picked = |p: &[u32]| p.iter().map(|&i| i as usize).collect::<Vec<_>>();
        let doc = self.doc();
        let point = |e: EditError| match e {
            EditError::NoSuchPoint => AiRefusal::NoSuchPoint,
            e => refusal(e),
        };
        let e = match change {
            AiPoints::Put(points) => auto_edit::put_points(doc, track, target, &points)
                .map(|(e, _)| e)
                .map_err(refusal)?,
            AiPoints::Move {
                picked: p,
                ticks,
                value,
            } => auto_edit::move_points(doc, lane, &picked(&p), ticks, value)
                .map(|(e, _, _)| e)
                .map_err(point)?,
            AiPoints::Delete(p) => auto_edit::delete_points(doc, lane, &picked(&p))
                .map(|(e, _)| e)
                .map_err(point)?,
        };
        self.apply(e, effects);
        Ok(AiWrote::default())
    }

    /// One output set of the track's instrument plugin. While the plugin is not loaded any id
    /// goes; once it is, one of its sets or one the song keeps a setting of (to change or
    /// reset what was kept for a set it no longer has).
    pub(crate) fn ai_set_plugin_output(
        &mut self,
        track: TrackId,
        id: &str,
        change: meloet_model::OutputChange,
        effects: &mut Vec<Effect>,
    ) -> Result<AiWrote, AiRefusal> {
        let t = (self.doc().track(track)).ok_or(AiRefusal::NoSuchTrack(track.0))?;
        let InstrumentRef::Plugin(plugin) = &t.instrument else {
            return Err(AiRefusal::NoSuchPlugin);
        };
        if let Some(sets) = self.instrument_sets(track)
            && !sets.iter().any(|s| s.id == id)
            && plugin.outputs.get(id).is_none()
        {
            return Err(AiRefusal::NoSuchOutput {
                asked: id.to_owned(),
                ids: sets.iter().map(|s| s.id.clone()).collect(),
            });
        }
        let e = edit::set_plugin_output(self.doc(), track, id, change).map_err(refusal)?;
        self.apply(e, effects);
        Ok(AiWrote::default())
    }

    pub(crate) fn ai_add_track(
        &mut self,
        instrument: meloet_model::InstrumentRef,
        effects: &mut Vec<Effect>,
    ) -> Result<AiWrote, AiRefusal> {
        if self.doc().tracks.len() >= MAX_TRACKS {
            return Err(AiRefusal::TooManyTracks);
        }
        let below = self.doc().tracks.last().map(|t| t.id);
        let (e, id) =
            edit::add_track(self.doc(), below, instrument, self.names).map_err(refusal)?;
        self.apply(e, effects);
        Ok(AiWrote {
            clip: None,
            track: Some(id),
        })
    }
}
