//! The AI link's writes (`crate::ai`). Each is one step through `apply`, as the screen's
//! intents are, with the step names those already have. Nothing is selected or opened on
//! the screen: the AI is not the one looking at it.

use std::sync::Arc;

use meloet_model::automation as auto_edit;
use meloet_model::edit::{self, Edit, EditError};
use meloet_model::effects::EffectKind;
use meloet_model::{
    AutoTarget, ChordId, ClipGain, ClipId, FadeEnd, FolderId, Gain, INSERT_SLOTS, InstrumentRef,
    MarkerId, Meter, Pan, PluginPlace, PluginRef, StripId, Tempo, TrackId, arrange, mixer,
    timeline as timeline_edit,
};
use meloet_protocol::{
    ArrangeCommand, AudioCommand, AutomationCommand, ClipField, Command, EffectsCommand, LaneHome,
    MixerCommand, NotesCommand, PluginState, TimelineCommand, TimelineRef, TracksCommand,
    TransportCommand,
};

use super::automation::model_target;
use super::mixer::strip_id;
use super::voice::key_of;
use super::{MAX_TRACKS, Play};
use crate::ai::{AiFrozen, AiRefusal, Rule, RuleView, refusal};
use crate::convert::model_effect;
use crate::state::Effect;

/// What an AI puts into an insert slot, as the song takes it.
pub(crate) enum AiPut {
    Builtin(EffectKind),
    Plugin(Arc<PluginRef>),
}

/// What a write left: the track added.
#[derive(Debug, Default)]
pub(crate) struct AiWrote {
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
    /// taken (a frozen track) leaves no step, and is refused.
    pub(crate) fn run_rule(
        &mut self,
        rule: &Rule,
        effects: &mut Vec<Effect>,
    ) -> Result<(), AiRefusal> {
        let edit = rule.run(&RuleView::of(self.doc()))?;
        let edit = self.rule_on_plugin_steps(edit).map_err(refusal)?;
        self.ai_step(edit, effects)
    }

    /// Makes `edit` one step for the AI link, or says which frozen track refused it.
    pub(super) fn ai_step(
        &mut self,
        edit: Edit,
        effects: &mut Vec<Effect>,
    ) -> Result<(), AiRefusal> {
        match self.apply(edit, effects) {
            true => Ok(()),
            false => Err(self.ai_frozen_refusal().unwrap_or(AiRefusal::Unchanged)),
        }
    }

    /// `track`, a frozen one, as the AI link is told of it.
    pub(super) fn ai_frozen(&self, track: TrackId) -> AiFrozen {
        let number = self.track_index(track).map_or(0, |index| index as u32 + 1);
        let name = (self.doc().track(track)).map_or_else(String::new, |t| t.name.clone());
        AiFrozen {
            track: number,
            name,
        }
    }

    /// The refusal of the AI link's ask when a frozen track refused a step inside this
    /// input.
    pub(crate) fn ai_frozen_refusal(&self) -> Option<AiRefusal> {
        let track = self.frozen_refusal()?;
        Some(AiRefusal::Frozen(self.ai_frozen(track)))
    }

    /// Why the plugin at `place`, which is in the song, has no ticket: the plugins of a
    /// frozen track are let go of once it sounds baked.
    pub(super) fn ai_not_loaded(&self, place: PluginPlace) -> AiRefusal {
        match self.frozen_place(place) {
            Some(track) => AiRefusal::PluginFrozen(self.ai_frozen(track)),
            None => AiRefusal::PluginNotLoaded,
        }
    }

    /// The plugin at `place` may be changed by the AI link: it is there, and its track is
    /// not frozen. Asked before anything is sent to the plugin.
    pub(super) fn ai_plugin_door(&self, place: PluginPlace) -> Result<(), AiRefusal> {
        self.doc().plugin(place).ok_or(AiRefusal::NoSuchPlugin)?;
        match self.frozen_place(place) {
            Some(track) => Err(AiRefusal::Frozen(self.ai_frozen(track))),
            None => Ok(()),
        }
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
            Command::Mixer(MixerCommand::ToggleMute { track }) => {
                doc.track(TrackId(*track)).map(|t| t.muted)
            }
            Command::Mixer(MixerCommand::ToggleReturnMute { bus }) => {
                doc.returns.get(bus_of(*bus)).map(|r| r.muted)
            }
            Command::Mixer(MixerCommand::ToggleSolo { track }) => {
                (doc.track(TrackId(*track))).map(|_| session.soloed.contains(&TrackId(*track)))
            }
            Command::Effects(EffectsCommand::ToggleBypass { insert }) => {
                let slot = usize::from(insert.slot);
                doc.insert(strip_id(insert.strip), slot).map(|i| i.bypassed)
            }
            Command::Transport(TransportCommand::ToggleLoop) => Some(session.loop_on),
            Command::Tracks(TracksCommand::ToggleFolderMute { folder }) => {
                doc.folder(FolderId(*folder)).map(|f| f.muted)
            }
            Command::Tracks(TracksCommand::ToggleFolderSolo { folder }) => {
                let f = doc.folder(FolderId(*folder))?;
                Some(f.tracks.iter().all(|t| session.soloed.contains(t)))
            }
            Command::Transport(TransportCommand::TogglePunch) => Some(session.punch_on),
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
            C::Mixer(MixerCommand::SetGain { strip, db, .. }) => {
                mixer::set_gain(doc, strip_id(*strip), gain_of(*db)).map(drop)
            }
            C::Mixer(MixerCommand::SetPan { strip, pan, .. }) => {
                mixer::set_pan(doc, strip_id(*strip), Pan::new(*pan)).map(drop)
            }
            C::Mixer(MixerCommand::SetSend { track, bus, db, .. }) => {
                mixer::set_send(doc, TrackId(*track), bus_of(*bus), gain_of(*db)).map(drop)
            }
            C::Effects(EffectsCommand::SetParam {
                insert,
                effect,
                param,
                value,
                ..
            }) => {
                let (strip, slot) = slot_of(insert);
                let kind = model_effect(*effect);
                let Some(value) = kind.clamp(*param, *value) else {
                    return cannot("the effect has no such parameter");
                };
                mixer::set_param(doc, strip, slot, kind, *param, value).map(drop)
            }
            C::Mixer(MixerCommand::ToggleMute { track }) => {
                edit::toggle_mute(doc, TrackId(*track)).map(drop)
            }
            C::Mixer(MixerCommand::ToggleSolo { track }) => match doc.track(TrackId(*track)) {
                Some(_) => Ok(()),
                None => Err(EditError::NoSuchTrack(TrackId(*track))),
            },
            C::Effects(EffectsCommand::RemoveEffect { insert }) => {
                let (strip, slot) = slot_of(insert);
                mixer::remove_effect(doc, strip, slot).map(drop)
            }
            C::Effects(EffectsCommand::ToggleBypass { insert }) => {
                let (strip, slot) = slot_of(insert);
                let place = PluginPlace::Insert(strip, slot);
                let plugin = (doc.insert(strip, slot)).is_some_and(|i| i.plugin_ref().is_some());
                if plugin && self.plugin_state(place) == PluginState::Stopped {
                    return AiRefusal::PluginNotLoaded;
                }
                mixer::toggle_bypass(doc, strip, slot).map(drop)
            }
            C::Effects(EffectsCommand::MoveInsert { insert, to }) => {
                let (strip, slot) = slot_of(insert);
                mixer::move_insert(doc, strip, slot, usize::from(*to)).map(drop)
            }
            // The meter in force at the play line, which is there.
            C::Timeline(TimelineCommand::SetMeter { num, den }) => {
                meter(*num, *den).and(Err(EditError::Unchanged))
            }
            C::Timeline(TimelineCommand::AddMeterChange { bar, num, den }) => meter(*num, *den)
                .and_then(|m| timeline_edit::add_meter_change(doc, *bar, m).map(drop)),
            C::Timeline(TimelineCommand::SetMeterChange { bar, num, den }) => {
                meter(*num, *den).and_then(|m| timeline_edit::set_meter_at(doc, *bar, m).map(drop))
            }
            C::Timeline(TimelineCommand::MoveMeterChange { bar: 0, .. }) => {
                return cannot("the meter of bar 1 does not move; set it with set_meter");
            }
            C::Timeline(TimelineCommand::MoveMeterChange { bar, to_bar }) => {
                timeline_edit::move_meter_change(doc, *bar, (*to_bar).max(1)).map(drop)
            }
            C::Timeline(TimelineCommand::MoveTempoPoint { tick, bpm, .. }) => {
                let points = &doc.timeline.tempo_points;
                if Tempo::from_bpm(*bpm).is_none() {
                    return AiRefusal::BadTempo;
                }
                match *tick == 0 || points.iter().any(|p| p.tick == *tick) {
                    true => Err(EditError::Unchanged),
                    false => Err(EditError::NoSuchPoint),
                }
            }
            C::Timeline(TimelineCommand::SetTempoRamp { tick, on }) => {
                timeline_edit::set_tempo_ramp(doc, *tick, *on).map(drop)
            }
            C::Timeline(TimelineCommand::DeleteTimeline { target }) => match *target {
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
            C::Timeline(TimelineCommand::RenameMarker { id, name }) => {
                timeline_edit::rename_marker(doc, MarkerId(*id), name).map(drop)
            }
            C::Timeline(TimelineCommand::MoveMarker { id, tick }) => {
                timeline_edit::move_marker(doc, MarkerId(*id), self.snapped(*tick)).map(drop)
            }
            // The range is the loop's range already, and the loop is on.
            C::Transport(TransportCommand::SetLoop { .. }) => Err(EditError::Unchanged),
            C::Transport(TransportCommand::ToggleLoop) => Ok(()),
            C::Tracks(TracksCommand::DeleteTrack { track }) => {
                edit::delete_track(doc, TrackId(*track)).map(drop)
            }
            C::Tracks(TracksCommand::RenameTrack { track, name }) => {
                edit::rename_track(doc, TrackId(*track), name).map(drop)
            }
            C::Tracks(TracksCommand::MoveTrack { track, to }) => {
                edit::move_track(doc, TrackId(*track), *to as usize).map(drop)
            }
            C::Tracks(TracksCommand::AddVocalTrack) if doc.tracks.len() >= MAX_TRACKS => {
                return AiRefusal::TooManyTracks;
            }
            C::Tracks(TracksCommand::AddVocalTrack) => {
                edit::add_vocal_track(doc, None, self.names).map(drop)
            }
            C::Arrange(ArrangeCommand::MoveClips {
                clips,
                ticks,
                tracks,
                copy,
            }) => {
                arrange::move_clips(doc, &Self::clip_ids(clips), *ticks, *tracks, *copy).map(drop)
            }
            C::Arrange(ArrangeCommand::DuplicateClips { clips }) => {
                arrange::duplicate_clips(doc, &Self::clip_ids(clips)).map(drop)
            }
            C::Arrange(ArrangeCommand::SplitClipAt { clip, tick }) => {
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
            C::Arrange(ArrangeCommand::JoinClips { clips }) => {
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
            C::Audio(AudioCommand::SetClipField { clip, field, value }) => {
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
            C::Audio(AudioCommand::SetClipStretch { clip, .. }) => match doc.clip(ClipId(*clip)) {
                None => return AiRefusal::NoSuchClip(*clip),
                Some((_, c)) if c.is_keys() => Err(EditError::WrongKind),
                // A value that is no number, or the value the clip has.
                Some(_) => Err(EditError::Unchanged),
            },
            C::Automation(AutomationCommand::AddLane {
                home: LaneHome::Track { track },
                target,
            }) => {
                let (track, target) = (TrackId(*track), model_target(*target));
                match doc.track(track) {
                    None => Err(EditError::NoSuchTrack(track)),
                    // Unfolded, which is no step.
                    Some(t) if t.lane(target).is_some() => Err(EditError::Unchanged),
                    Some(_) => auto_edit::add_lane(doc, track, target, false).map(drop),
                }
            }
            C::Automation(AutomationCommand::DeleteLane {
                home: LaneHome::Track { track },
                target,
            }) => auto_edit::delete_lane(doc, TrackId(*track), model_target(*target)).map(drop),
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
                C::Effects(EffectsCommand::SetParam { .. }) => {
                    cannot("that slot does not hold that effect, or it has no such parameter")
                }
                C::Automation(AutomationCommand::AddLane { .. }) => cannot(
                    "the track cannot have a lane for that: a vocal track has no instrument, \
                     a built-in sound does not use every knob, and an insert lane needs an \
                     effect in that slot with that parameter",
                ),
                C::Automation(AutomationCommand::DeleteLane { .. }) => AiRefusal::NoSuchLane,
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
            C::Timeline(TimelineCommand::AddLyric { .. }) => {
                "no line was written: the text is empty, or that bar has a line"
            }
            C::Timeline(TimelineCommand::SetLyric { .. })
            | C::Timeline(TimelineCommand::MoveLyric { .. }) => {
                "there is no such lyric line, or it is like that already; call get_lyrics"
            }
            C::Timeline(TimelineCommand::PasteLyrics { .. }) => {
                "no line was written: the text has no line, or it would \
                go past the end of the song meloet can hold"
            }
            C::Tracks(TracksCommand::GroupTracks { .. }) => {
                "a track is in a folder already, the song has as many \
                folders as it can, or there is no such track"
            }
            C::Tracks(TracksCommand::UngroupFolder { .. })
            | C::Tracks(TracksCommand::RenameFolder { .. })
            | C::Tracks(TracksCommand::ToggleFolderMute { .. }) => {
                "there is no such folder, or it is like that already; call get_mixer"
            }
            C::Tracks(TracksCommand::PlaceTrack { .. }) => "the track cannot go there",
            C::Tracks(TracksCommand::ToggleFolderSolo { .. }) => {
                "there is no such folder; call get_mixer"
            }
            C::Effects(EffectsCommand::SetKey { .. }) => {
                "only a compressor or a gate of a track can listen to another \
                track, and not to a track whose sound comes back to it"
            }
            C::Mixer(MixerCommand::SetVoicePreset { .. })
            | C::Mixer(MixerCommand::SetVoiceStrength { .. }) => {
                "only a vocal track has a voice preset, and 「強さ」 needs a preset chosen"
            }
            C::Transport(TransportCommand::TogglePunch)
            | C::Transport(TransportCommand::SetPunchRange { .. }) => "the punch range was not set",
            C::Audio(AudioCommand::FixPitch {
                clip, take, blobs, ..
            }) => {
                let found = (self.doc().clip(ClipId(*clip)))
                    .and_then(|(_, c)| c.active_audio().map(|t| t.take.clone()));
                let t = match found {
                    None => return AiRefusal::NoSuchClip(*clip),
                    Some(t) if t.id.0 != *take => return AiRefusal::NoSuchTake(*take),
                    Some(t) => t,
                };
                let Some(voice) = self.voice.get(&key_of(&t)) else {
                    return cannot("the voice of the clip is not found yet; call get_voice first");
                };
                let shown = voice.shown(&t.fixes);
                let gone = blobs.iter().find(|f| !shown.iter().any(|b| b.from == **f));
                return match gone {
                    Some(gone) => AiRefusal::Cannot(format!(
                        "clip {clip} has no blob from {gone}; call get_voice"
                    )),
                    None => AiRefusal::Unchanged,
                };
            }
            C::Audio(AudioCommand::SetPitchMethod { .. }) => "only a vocal clip has a pitch method",
            C::Audio(AudioCommand::MakeHarmony { .. }) => {
                "no harmony was made: the voice is not found yet (call \
                get_voice), the clip shows another take, or it is a clip of 「いいとこ取り」"
            }
            C::Timeline(TimelineCommand::AddChord { .. })
            | C::Timeline(TimelineCommand::AddKeyChange { .. }) => {
                "that place has one already, or it is past the end of the song"
            }
            C::Timeline(TimelineCommand::SetChord { id, chord }) => {
                match self.doc().chord_mark(ChordId(*id)) {
                    Some(c) if super::chords::chord_view(c.chord) == *chord => {
                        return AiRefusal::Unchanged;
                    }
                    _ => "there is no such chord; call get_chords",
                }
            }
            C::Timeline(TimelineCommand::MoveChord { .. }) => {
                "there is no such chord; call get_chords"
            }
            C::Timeline(TimelineCommand::SetKeyChange { .. }) => {
                "there is no such key change; call get_chords"
            }
            C::Timeline(TimelineCommand::ReadChords { .. }) => {
                "only a keys track that is not drums can be read"
            }
            C::Timeline(TimelineCommand::SetFollowChords { .. }) => {
                "only a keys track that is not drums follows the chords"
            }
            C::Mixer(MixerCommand::AddReturn) => "the song has as many returns as it can",
            C::Mixer(MixerCommand::RemoveReturn { .. }) => {
                "returns A and B stay; the others go only when the song \
                has them"
            }
            C::Mixer(MixerCommand::SetSendPre { .. }) => "there is no such track or return",
            C::Mixer(MixerCommand::SetTrackOutput { .. })
            | C::Mixer(MixerCommand::SetFolderOutput { .. }) => {
                "there is no such track or folder, or the sound would come back to itself"
            }
            C::Automation(AutomationCommand::SetAutoCurve { .. }) => {
                "a lane of steps, and the last point, have no curve"
            }
            C::Automation(AutomationCommand::InsertAutoShape { .. }) => {
                "the shape does not fit: too short, too many turns, or \
                on a lane of steps only 「stairs」"
            }
            C::Timeline(TimelineCommand::DuplicateSection { .. })
            | C::Timeline(TimelineCommand::DeleteSection { .. })
            | C::Timeline(TimelineCommand::InsertSpace { .. })
            | C::Timeline(TimelineCommand::MoveSection { .. })
            | C::Timeline(TimelineCommand::ReorderSections { .. }) => {
                "the sections must start and end at heads of bars (call get_sections), and the \
                 song must not get longer than meloet can hold"
            }
            C::Notes(NotesCommand::ExtractGroove { .. }) => "no groove was taken from the clip",
            C::Notes(NotesCommand::DeleteGroove { .. }) => {
                "there is no such groove; call list_grooves"
            }
            C::Notes(NotesCommand::SetGrooveParent { .. }) => "there is no such track",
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
            C::Mixer(MixerCommand::SetGain { strip, .. }) => {
                track_of(strip_id(*strip)).map(|t| (t, AutoTarget::Volume))
            }
            C::Mixer(MixerCommand::SetPan { strip, .. }) => {
                track_of(strip_id(*strip)).map(|t| (t, AutoTarget::Pan))
            }
            C::Mixer(MixerCommand::SetSend { track, bus, .. }) => {
                Some((TrackId(*track), AutoTarget::Send(bus_of(*bus))))
            }
            C::Mixer(MixerCommand::ToggleMute { track }) => {
                Some((TrackId(*track), AutoTarget::Mute))
            }
            C::Effects(EffectsCommand::SetParam { insert, param, .. }) => {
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
        self.ai_step(e, effects)?;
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
        self.ai_step(e.map_err(refusal)?, effects)?;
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
        self.ai_step(e, effects)?;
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
        self.ai_step(e, effects)?;
        Ok(AiWrote { track: Some(id) })
    }
}
