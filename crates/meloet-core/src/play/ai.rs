//! The AI link's writes (`crate::ai`). Each is one step through `apply`, as the screen's
//! intents are, with the step names those already have. Nothing is selected or opened on
//! the screen: the AI is not the one looking at it.

use std::collections::BTreeSet;
use std::sync::Arc;

use meloet_model::automation as auto_edit;
use meloet_model::edit::{self, EditError, MAX_TICK};
use meloet_model::effects::EffectKind;
use meloet_model::history::{Mark, StepKind};
use meloet_model::notes::{self, CutAt, NotesEdited, WriteAt, WriteTold};
use meloet_model::{
    AutoPoint, AutoTarget, ChordId, ClipGain, ClipId, Doc, FadeEnd, FolderId, Gain, INSERT_SLOTS,
    InstrumentRef, MarkerId, Meter, Note, Pan, PluginPlace, PluginRef, StripId, TakeId, Tempo,
    TempoMap, TrackId, arrange, mixer, quantize, timeline as timeline_edit,
};
use meloet_protocol::{
    ClipField, Command, LaneHome, NoteShape, PluginState, StrumFrom, TimelineRef,
};

use super::automation::model_target;
use super::history::StepNotes;
use super::mixer::strip_id;
use super::voice::key_of;
use super::{MAX_TRACKS, Play, Sel};
use crate::ai::{
    AiNote, AiNoteCut, AiNoteEdit, AiNoteNot, AiNoteWhy, AiNotesDone, AiPick, AiPlace, AiRefusal,
    AiShift, MAX_TOLD,
};
use crate::convert::model_effect;
use crate::state::Effect;

/// Where the song and its history were when a batch of the AI link began.
#[derive(Debug)]
pub(crate) struct AiMark {
    history: Mark,
    sel_redo: Vec<(Sel, Sel)>,
    step_notes: StepNotes,
    loop_on: bool,
    soloed: BTreeSet<TrackId>,
}

impl AiMark {
    /// Steps done when the batch began.
    pub(crate) fn undo_count(&self) -> u32 {
        self.history.undo_count() as u32
    }
}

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

/// The notes left out and cut, the lists kept short.
#[derive(Default)]
struct Told {
    not_written: Vec<AiNoteNot>,
    not_written_count: u32,
}

impl Told {
    fn not(&mut self, index: u32, note: AiNote, why: AiNoteWhy) {
        self.not_written_count += 1;
        if self.not_written.len() < MAX_TOLD {
            self.not_written.push(AiNoteNot { index, note, why });
        }
    }
}

fn as_asked(n: &Note) -> AiNote {
    AiNote {
        start: n.start as i64,
        length: n.length,
        key: i32::from(n.key),
        velocity: n.velocity,
    }
}

/// Where the notes start and end, each as long as the song lets it be.
fn reach_of(notes: &[Note]) -> (u64, u64) {
    let first = notes.iter().map(|n| n.start).min().unwrap_or(0);
    let last = (notes.iter())
        .map(|n| n.start + n.length.min(MAX_TICK.saturating_sub(n.start)))
        .max()
        .unwrap_or(0);
    (first, last)
}

fn refusal(e: EditError) -> AiRefusal {
    match e {
        EditError::NoSuchTrack(t) => AiRefusal::NoSuchTrack(t.0),
        EditError::NoSuchClip(c) => AiRefusal::NoSuchClip(c.0),
        EditError::NoSuchNote(i) => AiRefusal::NoSuchNote(i as u32),
        EditError::NotKeys | EditError::WrongKind => AiRefusal::NotKeys,
        EditError::Overlap => AiRefusal::Overlap,
        EditError::OffTheSong | EditError::OutOfClip => AiRefusal::OffTheSong,
        EditError::BadNote => AiRefusal::BadNote,
        EditError::NoSuchInsert => AiRefusal::SlotEmpty,
        EditError::SlotTaken => AiRefusal::SlotTaken,
        EditError::NoSuchPlugin => AiRefusal::NoSuchPlugin,
        EditError::NoSuchPoint => AiRefusal::NoSuchPoint,
        EditError::Unchanged => AiRefusal::Unchanged,
        EditError::NoSuchReturn => cannot("the song has no such return; get_mixer lists them"),
        e => AiRefusal::Cannot(format!("meloet could not do it ({e:?})")),
    }
}

fn cannot(why: &str) -> AiRefusal {
    AiRefusal::Cannot(why.to_owned())
}

/// `Command::ShapeNotes` on the notes `picked` of `clip`'s shown take, as the piano roll's
/// right panel does it on the clip it shows.
fn shaped(
    doc: &Doc,
    clip: ClipId,
    picked: &[usize],
    shape: NoteShape,
) -> Result<NotesEdited, EditError> {
    match shape {
        NoteShape::Strum { ms, from } => {
            let from = match from {
                StrumFrom::Top => notes::StrumFrom::Top,
                StrumFrom::Bottom => notes::StrumFrom::Bottom,
            };
            notes::strum(doc, clip, picked, ms, from)
        }
        NoteShape::Jitter { ms, seed } => notes::jitter_starts(doc, clip, picked, ms, seed),
        NoteShape::Transpose { semitones } => notes::transpose(doc, clip, picked, semitones),
        NoteShape::Mirror => notes::mirror_keys(doc, clip, picked),
        NoteShape::Reverse => notes::reverse_starts(doc, clip, picked),
    }
}

use super::mixer::bus_of;

fn gain_of(db: Option<f32>) -> Gain {
    db.map_or(Gain::SILENT, |db| Gain::from_db(f64::from(db)))
}

impl Play {
    pub fn counting_in(&self) -> bool {
        self.state == meloet_protocol::TransportState::CountIn
    }

    /// The steps made inside `f` come from the AI link: what they make or change is marked
    /// as its (`meloet_model::made`). Every way a change of the AI link, or one the person
    /// accepts from it, becomes a step goes through here.
    pub(crate) fn by_ai<R>(&mut self, f: impl FnOnce(&mut Play) -> R) -> R {
        let was = self.history.author();
        self.history.set_author(meloet_model::Author::Ai);
        let out = f(self);
        self.history.set_author(was);
        out
    }

    /// Whose the steps made from now on are; [`Play::by_ai`] where a closure will do.
    pub(crate) fn set_author(&mut self, author: meloet_model::Author) {
        self.history.set_author(author);
    }

    /// The song, and the place in its history: another value once anyone has changed the
    /// song, undone or redone a step, or put another song in its place.
    pub(crate) fn ai_place(&self) -> (u32, u64) {
        (self.serial, self.history.version())
    }

    /// What of the session an intent of the screen can change with no step.
    pub(crate) fn ai_session(&self) -> (bool, BTreeSet<TrackId>) {
        let session = &self.song.session;
        (session.loop_on, session.soloed.clone())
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

    /// A batch begins here. The name field of a marker just made is no part of that
    /// marker's step any more: a rename in the batch is a step of the batch.
    pub(crate) fn ai_mark(&mut self) -> AiMark {
        self.tl.forget_fresh();
        let (loop_on, soloed) = self.ai_session();
        AiMark {
            history: self.history.mark(),
            sel_redo: self.sel_redo.clone(),
            step_notes: self.step_notes.clone(),
            loop_on,
            soloed,
        }
    }

    /// Makes one step of the steps made since `mark`, when the song is at `end` still:
    /// its row says how many they were (「まとめて変える（N 個）」), and undoing it brings back
    /// what was selected before the first. Returns how many steps they were (0: none, or not
    /// at `end`).
    pub(crate) fn ai_merge(&mut self, mark: &AiMark, end: (u32, u64)) -> usize {
        if end != self.ai_place() {
            return 0;
        }
        let steps = self.history.merge(&mark.history, end.1);
        if steps < 2 {
            return steps;
        }
        let first = mark.history.undo_count();
        if let Some((_, after)) = self.sel_undo.last().cloned()
            && self.sel_undo.len() == first + steps
        {
            self.sel_undo.truncate(first + 1);
            self.sel_undo[first].1 = after;
        }
        // The same song under another number.
        let now = self.history.version();
        for version in [&mut self.saving, &mut self.saved_too] {
            if *version == Some(end.1) {
                *version = Some(now);
            }
        }
        steps
    }

    /// Takes back every step made since `mark`, and the solo marks and the loop's switch,
    /// when the song is at `end` still and meloet does not record: the engine, the plugins
    /// and the selection hear of it once, as of a jump in the history. The steps are not
    /// kept to redo; the steps that could be redone when the batch began can be again.
    /// Returns whether it was done.
    pub(crate) fn ai_rewind(
        &mut self,
        mark: AiMark,
        end: (u32, u64),
        effects: &mut Vec<Effect>,
    ) -> bool {
        if end != self.ai_place() || self.busy() {
            return false;
        }
        let AiMark {
            history,
            sel_redo,
            step_notes,
            loop_on,
            soloed,
        } = mark;
        let first = history.undo_count();
        let before = self.doc().clone();
        if !self.history.rewind(&mut self.song.doc, history, end.1) {
            return false;
        }
        self.tl.forget_fresh();
        self.song.doc.name.clone_from(&before.name);
        let session = &mut self.song.session;
        session.loop_on = loop_on;
        session.soloed = soloed;
        if self.sel_undo.len() > first {
            self.after_change(&before, effects);
            let sel = self.sel_undo.drain(first..).next();
            self.sel_redo = sel_redo;
            self.step_notes = step_notes;
            if let Some((sel, _)) = sel {
                self.put_sel(sel, effects);
            }
        }
        self.send_loop(effects);
        self.sync_silent(effects);
        true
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

    /// The clip of the track that holds `tick`.
    fn clip_holding(&self, track: TrackId, tick: u64) -> Option<ClipId> {
        let t = self.doc().track(track)?;
        (t.clips.iter())
            .find(|c| c.start <= tick && tick < c.end)
            .map(|c| c.id)
    }

    /// Why `clip` cannot grow by bars to hold `first..last`: the clip of its track it would
    /// run into.
    fn in_the_way(&self, clip: ClipId, (first, last): (u64, u64)) -> AiRefusal {
        let doc = self.doc();
        let Some((track, c)) = doc.clip(clip) else {
            return AiRefusal::Overlap;
        };
        let map = TempoMap::new(&doc.timeline);
        let start = c.start.min(map.meter_at(first).bar_tick);
        let end = c.end.max(map.bar_at_or_after(last).min(MAX_TICK));
        (track.clips.iter())
            .find(|o| o.id != clip && o.start < end && start < o.end)
            .map_or(AiRefusal::Overlap, |o| AiRefusal::OverlapsClip {
                clip: o.id.0,
                start: o.start,
                end: o.end,
            })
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

    /// Applies a write of notes as its one step, and says what became of `asked` (the
    /// notes given to the model, each with the index it is told by).
    fn ai_notes_written(
        &mut self,
        (edited, wrote): (NotesEdited, WriteTold),
        was: Option<(u64, u64)>,
        asked: &[(u32, AiNote)],
        mut told: Told,
        effects: &mut Vec<Effect>,
    ) -> (AiWrote, AiNotesDone) {
        for &i in &wrote.dropped {
            let (index, note) = asked[i];
            told.not(index, note, AiNoteWhy::PastClipEnd);
        }
        let cut = (wrote.cut.iter().take(MAX_TOLD))
            .map(|c| AiNoteCut {
                index: asked[c.index].0,
                note: asked[c.index].1,
                length: c.length,
                at_clip_end: c.at == CutAt::ClipEnd,
            })
            .collect();
        let clip = edited.clip;
        self.apply(edited.edit, effects);
        let doc = self.doc();
        let track = (doc.tracks.iter())
            .position(|t| t.clips.iter().any(|c| c.id == clip))
            .map_or(0, |i| i as u32 + 1);
        let now = (doc.clip(clip)).map_or((0, 0), |(_, c)| (c.start, c.end));
        let done = AiNotesDone {
            clip: clip.0,
            track,
            clip_made: wrote.clip_made,
            was: was.filter(|_| !wrote.clip_made),
            now,
            written: (asked.len() - wrote.dropped.len()) as u32,
            not_written: told.not_written,
            not_written_count: told.not_written_count,
            cut,
            cut_count: wrote.cut.len() as u32,
        };
        let wrote = AiWrote {
            clip: Some(clip),
            track: None,
        };
        (wrote, done)
    }

    pub(crate) fn ai_write_notes(
        &mut self,
        at: AiPlace,
        notes: &[Note],
        effects: &mut Vec<Effect>,
    ) -> Result<(AiWrote, AiNotesDone), AiRefusal> {
        let reach = reach_of(notes);
        let (at, target) = match at {
            AiPlace::Track(number) => {
                let track = self.track_numbered(number)?;
                (WriteAt::Track(track), self.clip_holding(track, reach.0))
            }
            AiPlace::Clip(clip) => (WriteAt::Clip(ClipId(clip)), Some(ClipId(clip))),
        };
        let was = target
            .and_then(|c| self.doc().clip(c))
            .map(|(_, c)| (c.start, c.end));
        let written = match (at, target) {
            (WriteAt::Track(track), None) => self.ai_in_new_clip(track, reach, notes, true)?,
            _ => notes::write_notes_told(self.doc(), at, notes).map_err(|e| match e {
                EditError::Overlap => {
                    target.map_or(AiRefusal::Overlap, |c| self.in_the_way(c, reach))
                }
                e => refusal(e),
            })?,
        };
        let asked: Vec<(u32, AiNote)> = (notes.iter().enumerate())
            .map(|(i, n)| (i as u32, as_asked(n)))
            .collect();
        Ok(self.ai_notes_written(written, was, &asked, Told::default(), effects))
    }

    /// The notes in a clip made for them on `track`, as long as they need: from the head of
    /// the bar of the earliest start (`reach.0`) to the end of the bar that holds the last
    /// end (`reach.1`). With `usual` it is no shorter than a clip the write tool makes
    /// there (`NEW_CLIP_BARS` bars, or up to the next clip). Refused, naming the clip, when
    /// a clip of the track is in the way of the notes.
    fn ai_in_new_clip(
        &self,
        track: TrackId,
        reach: (u64, u64),
        notes: &[Note],
        usual: bool,
    ) -> Result<(NotesEdited, WriteTold), AiRefusal> {
        if notes.is_empty() {
            return Err(AiRefusal::Unchanged);
        }
        let doc = self.doc();
        let map = TempoMap::new(&doc.timeline);
        let needed = map.bar_at_or_after(reach.1).min(MAX_TICK);
        let next = (doc.track(track).into_iter())
            .flat_map(|t| t.clips.iter())
            .filter(|c| c.start > reach.0)
            .map(|c| c.start)
            .fold(MAX_TICK, u64::min);
        let end = if usual && reach.1 <= next {
            let bars = map.tick_of_bar(map.meter_at(reach.0).bar + notes::NEW_CLIP_BARS);
            needed.max(bars).min(next)
        } else {
            needed
        };
        self.ai_free(track, reach.0, end)?;
        let (made, clip) = notes::create_clip_to(doc, track, reach.0, end).map_err(refusal)?;
        let (mut edited, mut wrote) =
            notes::write_notes_told(&made.doc, WriteAt::Clip(clip), notes).map_err(refusal)?;
        edited.edit.step = StepKind::WriteNote {
            clip,
            clip_made: true,
            count: notes.len(),
        };
        wrote.clip_made = true;
        Ok((edited, wrote))
    }

    /// Many notes as one step; `labels` are the indexes they are told by (else their place
    /// in `notes`). A note that cannot be in the song is left out and told; a clip made for
    /// the notes is as long as they need, to the end of a bar. Nothing is written when a
    /// clip of the track is in the way.
    pub(crate) fn ai_put_notes(
        &mut self,
        at: AiPlace,
        notes: &[AiNote],
        labels: Option<&[u32]>,
        effects: &mut Vec<Effect>,
    ) -> Result<(AiWrote, AiNotesDone), AiRefusal> {
        let mut told = Told::default();
        let mut asked = Vec::with_capacity(notes.len());
        let mut fits = Vec::with_capacity(notes.len());
        for (i, n) in notes.iter().enumerate() {
            if n.length == 0 || !(1..=127).contains(&n.velocity) {
                return Err(AiRefusal::BadNote);
            }
            let index = labels.map_or(i as u32, |l| l[i]);
            let why = if n.start < 0 {
                Some(AiNoteWhy::BeforeSongStart)
            } else if n.start as u64 >= MAX_TICK {
                Some(AiNoteWhy::PastSongEnd)
            } else if !(0..=127).contains(&n.key) {
                Some(AiNoteWhy::KeyOutOfRange)
            } else {
                None
            };
            match why {
                Some(why) => told.not(index, *n, why),
                None => {
                    asked.push((index, *n));
                    fits.push(Note {
                        start: n.start as u64,
                        length: n.length,
                        key: n.key as u8,
                        velocity: n.velocity,
                        from: None,
                        made: meloet_model::Made::New,
                    });
                }
            }
        }
        if fits.is_empty() {
            return Err((told.not_written.first())
                .map_or(AiRefusal::Unchanged, |n| AiRefusal::NoNoteFits(n.why)));
        }
        let reach = reach_of(&fits);
        let (track, target) = match at {
            AiPlace::Clip(clip) => (None, Some(ClipId(clip))),
            AiPlace::Track(number) => {
                let track = self.track_numbered(number)?;
                (Some(track), self.clip_holding(track, reach.0))
            }
        };
        let doc = self.doc();
        let (written, was) = match (target, track) {
            (Some(clip), _) => {
                let was = doc.clip(clip).map(|(_, c)| (c.start, c.end));
                let written = notes::write_notes_told(doc, WriteAt::Clip(clip), &fits);
                let written = written.map_err(|e| match e {
                    EditError::Overlap => self.in_the_way(clip, reach),
                    e => refusal(e),
                })?;
                (written, was)
            }
            (None, Some(track)) => (self.ai_in_new_clip(track, reach, &fits, false)?, None),
            (None, None) => return Err(AiRefusal::Unchanged),
        };
        Ok(self.ai_notes_written(written, was, &asked, told, effects))
    }

    /// Notes of the take `clip` shows, as they sound, moved and transposed into `to`.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn ai_copy_notes(
        &mut self,
        clip: u32,
        take: Option<u32>,
        pick: &AiPick,
        to: AiPlace,
        shift: AiShift,
        transpose: i32,
        effects: &mut Vec<Effect>,
    ) -> Result<(AiWrote, AiNotesDone), AiRefusal> {
        let doc = self.doc();
        let (track, c) = doc.clip(ClipId(clip)).ok_or(AiRefusal::NoSuchClip(clip))?;
        if !c.is_keys() {
            return Err(AiRefusal::NotKeys);
        }
        let shown = c.active_take();
        if let Some(take) = take.filter(|&t| shown.take.id != TakeId(t)) {
            return Err(AiRefusal::NoSuchTake(take));
        }
        let zero = c.zero(shown);
        let (start, end) = (c.start as i64, c.end as i64);
        let all: Vec<&Note> = shown.take.notes.iter().collect();
        let mut picked: Vec<u32> = match pick {
            AiPick::Notes(indexes) => indexes.clone(),
            _ => (0..all.len() as u32).collect(),
        };
        picked.sort_unstable();
        picked.dedup();
        if let Some(&i) = picked.iter().find(|&&i| i as usize >= all.len()) {
            return Err(AiRefusal::NoSuchNote(i));
        }
        let mut sounding = Vec::new();
        // Asked for by index, but trimmed off.
        let mut silent = Vec::new();
        for &i in &picked {
            let n = all[i as usize];
            let at = zero + n.start as i64;
            let source = AiNote {
                start: at,
                length: n.length,
                key: i32::from(n.key),
                velocity: n.velocity,
            };
            if at < start || at >= end {
                if matches!(pick, AiPick::Notes(_)) {
                    silent.push((i, source));
                }
                continue;
            }
            if let AiPick::Range { from, to } = *pick
                && !(from as i64..to as i64).contains(&at)
            {
                continue;
            }
            let length = n.length.min((end - at) as u64);
            sounding.push((i, AiNote { length, ..source }));
        }
        let first = sounding.iter().map(|(_, n)| n.start).min();
        let delta = match shift {
            AiShift::Ticks(ticks) => ticks,
            AiShift::To(tick) => {
                let from = match *pick {
                    AiPick::Range { from, .. } => from as i64,
                    _ => start,
                };
                (tick as i64).saturating_sub(from)
            }
            AiShift::Bars(bars) => {
                let map = TempoMap::new(&doc.timeline);
                let bar = map.meter_at(first.unwrap_or(start) as u64).bar as i64;
                let to = bar.saturating_add(bars);
                if to < 0 {
                    return Err(AiRefusal::NoNoteFits(AiNoteWhy::BeforeSongStart));
                }
                map.tick_of_bar(to as u64).min(MAX_TICK) as i64 - map.tick_of_bar(bar as u64) as i64
            }
        };
        let same_place = match to {
            AiPlace::Clip(to) => to == clip,
            AiPlace::Track(number) => self.track_numbered(number)? == track.id,
        };
        if same_place && delta == 0 && transpose == 0 {
            return Err(AiRefusal::Unchanged);
        }
        let labels: Vec<u32> = sounding.iter().map(|(i, _)| *i).collect();
        let notes: Vec<AiNote> = (sounding.iter())
            .map(|(_, n)| AiNote {
                start: n.start.saturating_add(delta),
                key: n.key.saturating_add(transpose),
                ..*n
            })
            .collect();
        if notes.is_empty() {
            return Err(match silent.first() {
                Some(_) => AiRefusal::NoNoteFits(AiNoteWhy::OutsideSourceClip),
                None => AiRefusal::Unchanged,
            });
        }
        let (wrote, mut done) = self.ai_put_notes(to, &notes, Some(&labels), effects)?;
        done.not_written_count += silent.len() as u32;
        let room = MAX_TOLD.saturating_sub(done.not_written.len());
        let silent = silent
            .into_iter()
            .take(room)
            .map(|(index, note)| AiNoteNot {
                index,
                note,
                why: AiNoteWhy::OutsideSourceClip,
            });
        done.not_written.extend(silent);
        Ok((wrote, done))
    }

    /// The keys clip that shows `take` now.
    fn clip_showing(&self, take: u32) -> Result<ClipId, AiRefusal> {
        (self.doc().tracks.iter())
            .flat_map(|t| t.clips.iter())
            .find(|c| c.is_keys() && c.active_take().take.id == TakeId(take))
            .map(|c| c.id)
            .ok_or(AiRefusal::NoSuchTake(take))
    }

    pub(crate) fn ai_delete_notes(
        &mut self,
        take: u32,
        picked: &[u32],
        effects: &mut Vec<Effect>,
    ) -> Result<AiWrote, AiRefusal> {
        let clip = self.clip_showing(take)?;
        let picked: Vec<usize> = picked.iter().map(|&i| i as usize).collect();
        let deleted = notes::delete_notes(self.doc(), clip, &picked, false).map_err(refusal)?;
        self.apply(deleted.edit, effects);
        Ok(AiWrote {
            clip: Some(clip),
            track: None,
        })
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

    pub(crate) fn ai_edit_notes(
        &mut self,
        take: u32,
        picked: &[u32],
        how: &AiNoteEdit,
        effects: &mut Vec<Effect>,
    ) -> Result<AiWrote, AiRefusal> {
        let clip = self.clip_showing(take)?;
        let picked: Vec<usize> = picked.iter().map(|&i| i as usize).collect();
        let doc = self.doc();
        let edited = match *how {
            AiNoteEdit::Move { ticks, keys, copy } => {
                notes::move_notes(doc, clip, &picked, ticks, keys, copy)
            }
            AiNoteEdit::Resize { edge, ticks } => {
                notes::resize_notes(doc, clip, &picked, edge, ticks)
            }
            AiNoteEdit::Velocity { delta } => notes::change_velocity(doc, clip, &picked, delta),
            AiNoteEdit::Set { field, value } => {
                notes::set_notes_field(doc, clip, &picked, field, value)
            }
            AiNoteEdit::Quantize(settings) => {
                quantize::quantize(doc, clip, &picked, settings).map(|(e, _)| e)
            }
            AiNoteEdit::Unquantize => quantize::unquantize(doc, clip, &picked),
            AiNoteEdit::Shape(shape) => shaped(doc, clip, &picked, shape),
        };
        self.apply(edited.map_err(refusal)?.edit, effects);
        Ok(AiWrote {
            clip: Some(clip),
            track: None,
        })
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
