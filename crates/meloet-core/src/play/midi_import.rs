//! A MIDI file brought in from the screen, as one step (docs/architecture.md
//! 27-5, 20-17). The edits themselves are [`meloet_smf::import::import_edit`] and
//! [`meloet_smf::import::import_into`].

use meloet_model::{EditError, TempoMap, TrackId};
use meloet_protocol::StatusMessage;
use meloet_smf::import::{self, ImportRefused, Imported};
use meloet_smf::smf::Smf;

use super::{ClipPick, MAX_TRACKS, Play};
use crate::state::Effect;

/// The file's start and the song's where the file goes, when they differ (the question of
/// `WorkspaceView::midi_ask`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MidiTimelines {
    pub bpm: f64,
    pub num: u8,
    pub den: u8,
    pub changes: u32,
    pub song_bpm: f64,
    pub song_num: u8,
    pub song_den: u8,
}

impl Play {
    /// `Some` when taking the file's tempos and meters at `origin` would change the song's.
    pub fn midi_timelines(&self, file: &Smf, origin: u64) -> Option<MidiTimelines> {
        let timeline = &self.doc().timeline;
        let theirs = import::file_timeline(file);
        if import::timeline_taken(timeline, &theirs, origin, file.division) == **timeline {
            return None;
        }
        let map = TempoMap::new(timeline);
        let meter = theirs.first_meter();
        let song_meter = map.meter_at(origin).meter;
        Some(MidiTimelines {
            bpm: theirs.first_tempo().bpm(),
            num: meter.num(),
            den: meter.den(),
            changes: theirs.changes(),
            song_bpm: (map.tempo_at(origin as f64) * 100.0).round() / 100.0,
            song_num: song_meter.num(),
            song_den: song_meter.den(),
        })
    }

    /// The file into the song at `origin` as one step, the clips made selected; the notice
    /// says what went in or why nothing did. `None` while counting in or recording.
    pub fn import_midi(
        &mut self,
        file: &Smf,
        origin: u64,
        take_timeline: bool,
        name: &str,
        effects: &mut Vec<Effect>,
    ) -> Option<StatusMessage> {
        if self.busy() {
            return None;
        }
        let made = import::import_edit(
            self.doc(),
            file,
            origin,
            take_timeline,
            self.names,
            MAX_TRACKS,
        );
        self.apply_import(made, name, effects)
    }

    /// Every note of the file into the keys track `track` as one clip from `origin`, as one
    /// step, the clip selected; on new keys tracks as [`Play::import_midi`] (keeping the
    /// song's tempo and meter) when the track is a vocal track or a clip of it is in the way.
    /// `None` while counting in or recording, or when the track is gone.
    pub fn import_midi_into(
        &mut self,
        file: &Smf,
        track: TrackId,
        origin: u64,
        name: &str,
        effects: &mut Vec<Effect>,
    ) -> Option<StatusMessage> {
        if self.busy() {
            return None;
        }
        self.doc().track(track)?;
        match import::import_into(self.doc(), file, track, origin) {
            Err(ImportRefused::Edit(EditError::Overlap | EditError::NotKeys)) => {
                self.import_midi(file, origin, false, name, effects)
            }
            made => self.apply_import(made, name, effects),
        }
    }

    /// The edit made of a file, applied and its clips selected; the notice says what went in
    /// or why nothing did.
    fn apply_import(
        &mut self,
        made: Result<Imported, ImportRefused>,
        name: &str,
        effects: &mut Vec<Effect>,
    ) -> Option<StatusMessage> {
        let file = name.to_owned();
        let made = match made {
            Ok(made) => made,
            Err(ImportRefused::TooManyTracks) => return Some(StatusMessage::TooManyTracks),
            Err(ImportRefused::TooManyNotes) => {
                return Some(StatusMessage::MidiTooManyNotes {
                    file,
                    max: import::MAX_IMPORT_NOTES as u32,
                });
            }
            Err(ImportRefused::NoNotes) => return Some(StatusMessage::MidiNoNotes { file }),
            Err(ImportRefused::Edit(_)) => return Some(StatusMessage::MidiUnreadable { file }),
        };
        // Into a track that was there: one track.
        let tracks = made.tracks.len().max(1) as u32;
        let notes = made.notes as u32;
        let mut clips = made.clips.clone();
        clips.sort_unstable();
        let pick = ClipPick {
            clicked: (clips.len() == 1).then(|| clips[0]),
            clips,
            shown: None,
        };
        if !self.apply_selecting(made.edit, None, Some(pick), effects) {
            return None;
        }
        Some(StatusMessage::MidiImported {
            file,
            tracks,
            notes,
        })
    }
}
