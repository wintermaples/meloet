//! 「ファイル ▸ MIDI を読みこむ…」, MIDI files dropped on the window and those a plugin
//! dragged out, as the rules see them; the question about the file's tempo and meter
//! (docs/architecture.md 27-5, 20-17).

use std::path::PathBuf;

use meloet_model::{TempoMap, TrackId};
use meloet_protocol::{MidiAskView, StatusMessage};
use meloet_smf::smf::Smf;

use super::{Effect, Model};

/// Where a MIDI file being read goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MidiGoes {
    /// New keys tracks; the question comes first when the file's tempo or meter differ from
    /// the song's (X1).
    Asking,
    /// New keys tracks, the song's tempo and meter kept.
    NewTracks,
    /// Into this keys track as one clip, the song's tempo and meter kept; on new keys tracks
    /// when it is no keys track or a clip of it is in the way.
    Into(TrackId),
}

/// A file read and held while the question is up.
#[derive(Debug)]
pub(super) struct HeldMidi {
    view: MidiAskView,
    file: Box<Smf>,
    origin: u64,
    /// The song it was read for (`Play::serial`).
    serial: u32,
}

#[derive(Debug, Default)]
pub(super) struct MidiSide {
    held: Option<HeldMidi>,
    last_ask: u32,
}

impl MidiSide {
    pub(super) fn view(&self) -> Option<MidiAskView> {
        self.held.as_ref().map(|h| h.view.clone())
    }
}

impl Model {
    /// 「MIDI を読みこむ…」: the PC's open window.
    pub(super) fn import_midi(&mut self, effects: &mut Vec<Effect>) {
        if !self.play.busy() && self.midi.held.is_none() {
            effects.push(Effect::PickMidi);
        }
    }

    pub(super) fn midi_picked(&mut self, path: Option<PathBuf>, effects: &mut Vec<Effect>) {
        if let Some(path) = path {
            let serial = self.play.serial();
            effects.push(Effect::ReadMidi {
                path,
                origin: 0,
                goes: MidiGoes::Asking,
                serial,
            });
        }
    }

    /// A MIDI file let go of over the window at `tick`: it goes in at the head of that bar.
    pub(super) fn drop_midi(&mut self, path: PathBuf, tick: u64, effects: &mut Vec<Effect>) {
        if self.play.busy() || self.midi.held.is_some() {
            return;
        }
        let map = TempoMap::new(&self.play.song().doc.timeline);
        let origin = map.meter_at(tick).bar_tick;
        let serial = self.play.serial();
        effects.push(Effect::ReadMidi {
            path,
            origin,
            goes: MidiGoes::Asking,
            serial,
        });
    }

    /// `PluginsCommand::PlacePluginDrop`: the MIDI file a plugin dragged out was let go of
    /// over the window where the pointer was at `tick`, over `track` (a keys track, or
    /// another: new tracks). It goes in at the head of that bar, never asking about its
    /// tempo and meter. Two or more files go nowhere, as two or more dropped on the window.
    pub(super) fn place_plugin_drop(
        &mut self,
        drop: u32,
        track: Option<u32>,
        tick: u64,
        effects: &mut Vec<Effect>,
    ) {
        let Some(dropped) = self.play.take_plugin_drop(drop) else {
            return;
        };
        if self.play.busy() || self.midi.held.is_some() {
            return;
        }
        let Ok([path]) = <[PathBuf; 1]>::try_from(dropped.paths) else {
            return;
        };
        let doc = &self.play.song().doc;
        let goes = match track.map(TrackId) {
            None => MidiGoes::NewTracks,
            Some(id) => match doc.track(id) {
                None => return,
                Some(t) if t.kind.is_vocal() => MidiGoes::NewTracks,
                Some(_) => MidiGoes::Into(id),
            },
        };
        let origin = TempoMap::new(&doc.timeline).meter_at(tick).bar_tick;
        let serial = self.play.serial();
        effects.push(Effect::ReadMidi {
            path,
            origin,
            goes,
            serial,
        });
    }

    /// The file was read (`None`: it is no MIDI file meloet reads; `too_many`: because it
    /// holds too many notes). It goes in at once when `goes` does not ask, or its tempo and
    /// meter are the song's where it goes; else the question is put up.
    pub(super) fn midi_read(
        &mut self,
        name: String,
        origin: u64,
        goes: MidiGoes,
        file: Option<Box<Smf>>,
        too_many: bool,
        effects: &mut Vec<Effect>,
    ) {
        if self.play.busy() || self.midi.held.is_some() {
            return;
        }
        let Some(file) = file else {
            self.notice = Some(if too_many {
                StatusMessage::MidiTooManyNotes {
                    file: name,
                    max: meloet_smf::import::MAX_IMPORT_NOTES as u32,
                }
            } else {
                StatusMessage::MidiUnreadable { file: name }
            });
            return;
        };
        let asked = match goes {
            MidiGoes::Asking => self.play.midi_timelines(&file, origin),
            MidiGoes::NewTracks => None,
            MidiGoes::Into(track) => {
                self.notice = (self.play).import_midi_into(&file, track, origin, &name, effects);
                return;
            }
        };
        let Some(asked) = asked else {
            self.notice = self.play.import_midi(&file, origin, false, &name, effects);
            return;
        };
        self.midi.last_ask = self.midi.last_ask.wrapping_add(1);
        self.midi.held = Some(HeldMidi {
            view: MidiAskView {
                id: self.midi.last_ask,
                file: name,
                bpm: asked.bpm,
                num: asked.num,
                den: asked.den,
                changes: asked.changes,
                song_bpm: asked.song_bpm,
                song_num: asked.song_num,
                song_den: asked.song_den,
            },
            file,
            origin,
            serial: self.play.serial(),
        });
    }

    pub(super) fn answer_midi_import(
        &mut self,
        ask: u32,
        take_timeline: bool,
        effects: &mut Vec<Effect>,
    ) {
        let Some(held) = self.midi.held.take_if(|h| h.view.id == ask) else {
            return;
        };
        if held.serial != self.play.serial() {
            return;
        }
        let name = held.view.file;
        self.notice =
            (self.play).import_midi(&held.file, held.origin, take_timeline, &name, effects);
    }

    /// 「やめる」, Esc: returns whether there was a question to put away.
    pub(super) fn cancel_midi_import(&mut self) -> bool {
        self.midi.held.take().is_some()
    }

    /// A song that is let go of takes the question with it.
    pub(super) fn midi_follow(&mut self) {
        let serial = self.play.serial();
        if self.midi.held.as_ref().is_some_and(|h| h.serial != serial) {
            self.midi.held = None;
        }
    }
}
