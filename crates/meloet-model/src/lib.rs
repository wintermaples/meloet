//! Song, tracks and instrument references. Pure data: no I/O, no threads.

pub mod arp;
pub mod arrange;
pub mod audio;
pub mod automation;
pub mod chords;
pub mod chunked;
pub mod controls;
pub mod drums;
pub mod edit;
pub mod effects;
pub mod folders;
pub mod freeze;
pub mod groove;
pub mod history;
#[cfg(test)]
mod id_book;
pub mod instrument;
pub mod keys_in;
pub mod knobs;
pub mod lyrics;
pub mod made;
pub mod mix_snapshots;
pub mod mixer;
pub mod monitor;
pub mod mute_sets;
pub mod names;
pub mod notes;
pub mod outside;
pub mod playback;
pub mod presets;
pub mod proposal;
pub mod quantize;
pub mod record;
pub mod roll;
pub mod sampler;
pub mod sections;
pub mod song;
pub mod templates;
pub mod tempo_map;
pub mod ties;
pub mod time;
pub mod timeline;
pub mod voice;
// round 14 R9
pub mod retake;

pub use arp::{ARP_GATE_PERCENT, ARP_KEYS_MAX, ARP_OCTAVES_MAX, Arp, ArpRate, ArpShape};
pub use arrange::{ClipEdge, ClipEdited, ClipsSplit};
pub use audio::bounce::{BOUNCED_SUFFIX, BOUNCED_SUFFIX_EN, Bounced, bounce_track};
pub use audio::clips::{
    FadeEnd, ImportPlan, ImportedAudio, ImportedClip, fit_fades, import_audio, remove_audio,
    set_clip_fade, set_clip_gain, set_clips_shape,
};
// round 14 X3
pub use audio::clips::import_audio_with;
pub use audio::comp::{clear_comp, comp_is_valid, set_comp};
pub use audio::fade::{clip_fade_gain, fade_gain};
pub use audio::fix::fix_pitch;
pub use audio::follow::{FileClock, tempo_piece};
pub use audio::harmony::{
    Harmony, HarmonyKind, SungBlob, harmony_track_name, make_harmony, sung_key, third_fixes,
    third_of,
};
pub use audio::join::{AudioJoin, audio_join, join_audio};
pub use audio::level::{
    ClipLevel, LEVEL_POINTS_MOST, LevelPoint, add_level_point, clear_level, delete_level_point,
    even_level, level_db_at, level_is_valid, move_level_point,
};
pub use audio::record::{
    NewAudio, NewAudioTake, VocalRecording, add_punch_vocal_recordings, add_vocal_recordings,
};
pub use audio::reverse::{
    ClipsReversed, NORMALIZE_TO_DB, PlayedFrames, Reversed, normalize_clips, normalize_gain,
    played_frames, reverse_clips,
};
pub use audio::stretch::{
    TempoGuess, guess_source_tempo, guess_source_tempo_with, pick_guess, pick_onset_guess,
    set_clip_cents, set_clip_follow, set_clip_keep_formant, set_clip_pitch_method,
    set_clip_semitones, set_clip_tune_scale, set_clip_tune_strength, set_source_tempo,
    source_tempo_guesses,
};
pub use audio::timing::{
    BlobPart, BlobSpan, HeadsTo, blobs_shifted, heads_placed, match_heads, move_blobs, place_heads,
    warp_shifted,
};
pub use audio::warp::{
    WARP_MARKERS_MOST, WARP_SPEED_MOST, WarpMap, WarpMove, WarpTarget, clear_warp,
    move_warp_marker, set_warp, snap_warp, warp_is_valid, warp_moved, warp_snapped, warp_tidied,
};
pub use audio::{
    AudioId, AudioShape, AudioSource, AudioTake, BlobFix, ClipGain, CompPiece, PitchMethod,
    SourceTempo, TUNE_STRENGTH_MAX, TrackKind, Tune, VocalInput, WarpMarker, fixes_are_valid,
    vocal_track_name,
};
pub use automation::{AutoPoint, AutoTarget, Curve, CurveKind, Lane, LaneHome, LaneId, Shape};
pub use chords::{
    Chord, ChordId, ChordLane, ChordMark, ChordQuality, ChordSpan, KeyChange, KeyChangeId, SongKey,
    chord_at, chord_spans, chords_in, key_at,
};
pub use chunked::ChunkedVec;
pub use edit::{Edit, EditError, MAX_TICK, NewTake, OutputChange, RecordingAdded};
pub use folders::{Folder, FolderId, MAX_FOLDERS};
pub use freeze::{BakeKey, Baked, FreezeNo};
pub use groove::{
    BuiltinGroove, Groove, GrooveBook, GrooveChoice, GrooveError, GrooveId, GrooveSlot,
    StoredGroove,
};
pub use history::{History, StepKind, StepRow};
pub use instrument::{
    BuiltinInstrument, GmFamily, InstrumentGroup, InstrumentRef, Kept, OutputSetting,
    PluginOutputs, PluginRef, SF2_DRUM_BANK, Sf2Ref, SfzRef,
};
pub use keys_in::{KeysArmError, KeysArmed, KeysIn, MAX_ARMED_KEYS};
pub use knobs::{SOUND_KNOB_DEFAULTS, SoundKnob, SoundKnobs, knob_usable};
pub use lyrics::{LAST_LINE_BARS, LYRIC_CHARS_MAX, Lyric, LyricId};
pub use made::{Author, Made, MadeBook, Thing};
pub use mixer::{
    Bus, Channel, Gain, INSERT_SLOTS, Insert, InsertId, Inserts, MAX_RETURNS, NO_SENDS, OutTo, Pan,
    PluginChange, PluginPlace, Return, Returns, Sends, SendsPre, StripId,
};
pub use monitor::{MONITOR_BRIGHTNESS_MAX_DB, MONITOR_REVERB_MAX, MonitorFx};
pub use mute_sets::MuteSet;
pub use names::{Language, first_song_name};
pub use notes::{NoteField, NotesEdited, WriteAt};
pub use outside::{OUTSIDE_EARLY_MAX_MS, OutsideRef, add_outside_return, set_outside};
pub use roll::{Grid, MusicalScale, QuantizeAlign, QuantizeSettings, RollSettings, ScaleMode};
pub use sampler::{KeysForm, SamplerForm, SamplerId, SamplerRef, SliceBy, SlicesForm};
pub use song::{
    Clip, ClipId, ClipTake, ClipTakes, ControlPoint, ControlValue, Doc, Marker, MarkerId, Note,
    OriginIndex, Session, Song, Take, TakeId, TakeOrigin, Track,
};
pub use tempo_map::{Beat, MeterAt, MeterChange, TempoMap, TempoPoint, Timeline, TimelineError};
pub use ties::{KnobTarget, KnobTie};
pub use time::{Meter, TICKS_PER_QUARTER, Tempo, TickRange};
pub use voice::{VoiceChoice, VoicePreset};
// round 14 R9
pub use retake::{
    GuideNote, LateEntry, LineMarks, LineSpan, PitchOff, Sung, SungPoint, auto_guide, guide_notes,
    line_marks, line_spans, melody_height, pick_melody,
};
// round 14 N1
pub use audio::comp::table::{
    CellScore, TableRow, best_take, comp_with, sung_there, table_rows, take_over,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TrackId(pub u32);

/// One of the five track colors (`color.track.1` to `color.track.5`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TrackColor(u8);

impl TrackColor {
    pub const COUNT: u8 = 5;

    pub fn new(n: u8) -> Option<Self> {
        (1..=Self::COUNT).contains(&n).then_some(Self(n))
    }

    /// Color for the track at `index` (0-based): the 6th track gets color 1 again.
    pub fn for_index(index: usize) -> Self {
        Self((index % usize::from(Self::COUNT)) as u8 + 1)
    }

    pub fn get(self) -> u8 {
        self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_song() {
        let song = Song::new_default();
        let doc = &song.doc;
        assert_eq!(doc.name, "はじめての曲");
        assert_eq!(doc.timeline.tempo.centi(), 9600);
        assert_eq!(doc.timeline.tempo.bpm(), 96.0);
        assert_eq!(doc.timeline.meter, Meter::new(4, 4).unwrap());
        assert!(doc.timeline.tempo_points.is_empty());
        assert!(doc.timeline.meter_changes.is_empty());
        assert!(doc.markers.is_empty());
        assert_eq!(doc.tracks.len(), 1);
        let t = &doc.tracks[0];
        assert_eq!(t.id, TrackId(1));
        assert_eq!(t.name, "ピアノ");
        assert_eq!(t.color.get(), 1);
        assert_eq!(t.instrument, InstrumentRef::GRAND_PIANO);
        assert_eq!(t.channel, Channel::default());
        assert_eq!(t.sends[..2], [Gain::from_db(-15.0), Gain::SILENT]);
        assert!(t.clips.is_empty());
        assert_eq!(song.session.play_target, Some(TrackId(1)));
        assert_eq!(song.keys_target(), Some(TrackId(1)));
        assert_eq!(t.kind, TrackKind::Keys);
        assert!(doc.audio.is_empty());
        assert_eq!(doc.loop_range, None);
        assert!(!song.session.loop_on);
    }

    /// Round 12 D4: the names of a new song, a new track and a new vocal track follow the
    /// language they are made in; the rest of the song is the same.
    #[test]
    fn names_of_new_things_per_language() {
        let en = Song::new_in(Language::En);
        assert_eq!(en.doc.name, "My first song");
        assert_eq!(en.doc.tracks[0].name, "Piano");
        let mut ja = Song::new_default();
        ja.doc.name = en.doc.name.clone();
        std::sync::Arc::make_mut(&mut ja.doc.tracks[0]).name = "Piano".to_owned();
        assert_eq!(ja, en);
        let bass = InstrumentRef::Builtin(BuiltinInstrument::FingerBass);
        for (language, names) in [
            (Language::Ja, ["ベース", "ベース 2", "歌", "歌 2"]),
            (Language::En, ["Bass", "Bass 2", "Vocal", "Vocal 2"]),
        ] {
            let mut doc = Doc::new_in(language);
            for _ in 0..2 {
                doc = edit::add_track(&doc, None, bass.clone(), language)
                    .unwrap()
                    .0
                    .doc;
            }
            for _ in 0..2 {
                doc = edit::add_vocal_track(&doc, None, language).unwrap().0.doc;
            }
            let made: Vec<&str> = doc.tracks[1..].iter().map(|t| t.name.as_str()).collect();
            assert_eq!(made, names);
        }
    }

    #[test]
    fn color_wraps_on_sixth_track() {
        let colors: Vec<u8> = (0..11).map(|i| TrackColor::for_index(i).get()).collect();
        assert_eq!(colors, [1, 2, 3, 4, 5, 1, 2, 3, 4, 5, 1]);
    }

    #[test]
    fn color_range() {
        assert_eq!(TrackColor::new(0), None);
        assert_eq!(TrackColor::new(1).map(TrackColor::get), Some(1));
        assert_eq!(TrackColor::new(5).map(TrackColor::get), Some(5));
        assert_eq!(TrackColor::new(6), None);
    }
}
