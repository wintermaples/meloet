//! Round 14 AI1: what the AI link reads of a vocal clip's voice, 「ノートを加工する」 on any
//! take a clip shows, and why the screen's intents it may send since round 14 did nothing.

use meloet_model::edit::EditError;
use meloet_model::notes::{self, NotesEdited};
use meloet_model::{ChordId, ClipId, Doc, FileClock, FolderId, WarpMap};
use meloet_protocol::{AudioClipState, Command, NoteShape, PitchMethod, StrumFrom};

use super::Play;
use super::voice::key_of;
use crate::ai::{AiBlob, AiRefusal, AiVoice, AiVoiceState};
use crate::state::Effect;
use crate::voice::VoiceAsk;

fn cannot(why: &str) -> AiRefusal {
    AiRefusal::Cannot(why.to_owned())
}

/// `Command::ShapeNotes` on the notes `picked` of `clip`'s shown take, as the piano roll's
/// right panel does it on the clip it shows.
pub(super) fn shaped(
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

impl Play {
    /// `AiAsk::Voice`: the voice of the take `clip` shows, asked for when it is neither found
    /// nor being looked for. Another voice being looked for goes first.
    pub(crate) fn ai_voice(
        &mut self,
        clip: u32,
        effects: &mut Vec<Effect>,
    ) -> Result<AiVoice, AiRefusal> {
        let (_, c) = self
            .doc()
            .clip(ClipId(clip))
            .ok_or(AiRefusal::NoSuchClip(clip))?;
        let c = c.clone();
        let (Some(shown), Some(shape)) = (c.active_audio(), c.takes.shape()) else {
            return Err(cannot(
                "that is a keys clip; only a vocal clip (audio) has a voice",
            ));
        };
        let take = &shown.take;
        let key = key_of(take);
        let method = match shape.method {
            meloet_model::PitchMethod::Psola => PitchMethod::Psola,
            meloet_model::PitchMethod::Stretch => PitchMethod::Stretch,
        };
        let mut voice = AiVoice {
            clip,
            take: take.id.0,
            state: AiVoiceState::Listening,
            blobs: Vec::new(),
            semitones: shape.semitones,
            cents: shape.cents,
            method,
            psola: crate::made::voice_usable(&self.doc().timeline, &c),
        };
        if let Some(found) = self.voice.get(&key).cloned() {
            self.voice.touch(&key);
            let map = self.map();
            let warp = WarpMap::new(&take.warp, 1.0);
            let tick = |frame: u64| match FileClock::of_clip(&c) {
                Some(clock) => clock.tick_at(&map, warp.at_of(frame as f64)),
                None => f64::NAN,
            };
            voice.state = AiVoiceState::Ready;
            voice.blobs = (found.shown(&take.fixes).into_iter())
                .map(|b| AiBlob {
                    from: b.from,
                    to: b.to,
                    start: tick(b.from),
                    end: tick(b.to),
                    note: b.note,
                    cents: b.cents,
                    flatten: b.flatten,
                })
                .collect();
            return Ok(voice);
        }
        match self.audio_state(&take.source) {
            AudioClipState::Missing => voice.state = AiVoiceState::Unreadable,
            AudioClipState::Loading => {}
            AudioClipState::Ready if self.voice.failed(&key) => {
                voice.state = AiVoiceState::Unreadable;
            }
            AudioClipState::Ready if self.voice.asked.is_none() => {
                let source_rate = take.source.sample_rate;
                self.voice.asked = Some(key);
                effects.push(Effect::ListenVoice(VoiceAsk {
                    key,
                    source_rate,
                    sample_rate: self.audio_rate().unwrap_or(source_rate),
                }));
            }
            AudioClipState::Ready => {}
        }
        Ok(voice)
    }

    /// Whether the switch an intent of round 14 AI1 flips is on now (`ai_switch`).
    pub(super) fn ai1_switch(&self, command: &Command) -> Option<bool> {
        let doc = self.doc();
        let session = &self.song.session;
        match command {
            Command::ToggleFolderMute { folder } => doc.folder(FolderId(*folder)).map(|f| f.muted),
            Command::ToggleFolderSolo { folder } => {
                let f = doc.folder(FolderId(*folder))?;
                Some(f.tracks.iter().all(|t| session.soloed.contains(t)))
            }
            Command::TogglePunch => Some(session.punch_on),
            _ => None,
        }
    }

    /// Why an intent the AI link may send since round 14 did nothing (`ai_why_not`). What
    /// the line said wins; the link checks most of these before it sends.
    pub(super) fn ai1_why_not(&self, command: &Command, said: Option<String>) -> AiRefusal {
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
}
