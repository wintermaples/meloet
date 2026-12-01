//! A track whose sound is an outside device (round 14 X2): its notes, controllers and bend go
//! to a port of the PC's MIDI (an outside synth, a sound module), and nothing sounds inside.

use std::sync::Arc;

use crate::edit::{Edit, EditError, add_track_of};
use crate::history::StepKind;
use crate::instrument::{InstrumentRef, Kept};
use crate::song::{Doc, Track};
use crate::{Language, TrackId, TrackKind, VocalInput};

/// The most the notes can go out early: more than a device would ever lag.
pub const OUTSIDE_EARLY_MAX_MS: u16 = 500;

/// The outside device of a track, as the song keeps it, whether or not the port is there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutsideRef {
    /// The port's id ("client name:port name", made by the sequencer side), so that the
    /// device is found again when it is plugged in again.
    pub port: Arc<str>,
    /// The device's name when it was chosen: shown while the port is not there.
    pub name: Arc<str>,
    /// The MIDI channel, 0..=15 (shown 1..=16).
    pub channel: u8,
    /// How much earlier than the song the notes go out, so that the device's sound comes
    /// with meloet's: 0..=[`OUTSIDE_EARLY_MAX_MS`].
    pub early_ms: u16,
    /// Fields of the song file this meloet does not know.
    pub kept: Kept,
}

impl OutsideRef {
    /// As chosen on the shelf: channel 1, not early.
    pub fn new(port: &str, name: &str) -> OutsideRef {
        OutsideRef {
            port: port.into(),
            name: name.into(),
            channel: 0,
            early_ms: 0,
            kept: Kept::NONE,
        }
    }

    /// The same with the channel and the time early kept in range.
    pub fn with(&self, channel: u8, early_ms: u16) -> OutsideRef {
        OutsideRef {
            channel: channel.min(15),
            early_ms: early_ms.min(OUTSIDE_EARLY_MAX_MS),
            ..self.clone()
        }
    }
}

/// The outside device of `track` sends on `channel` and `early_ms` early: one step. Only for
/// a track whose sound is an outside device.
pub fn set_outside(
    doc: &Doc,
    track: TrackId,
    channel: u8,
    early_ms: u16,
) -> Result<Edit, EditError> {
    let ti =
        (doc.tracks.iter().position(|t| t.id == track)).ok_or(EditError::NoSuchTrack(track))?;
    let t = &doc.tracks[ti];
    let InstrumentRef::Outside(now) = &t.instrument else {
        return Err(EditError::NoSuchTrack(track));
    };
    let made = now.with(channel, early_ms);
    if made == **now {
        return Err(EditError::Unchanged);
    }
    let mut new = doc.clone();
    new.tracks[ti] = Arc::new(Track {
        instrument: InstrumentRef::Outside(Arc::new(made)),
        ..Track::clone(t)
    });
    Ok(Edit {
        doc: new,
        step: StepKind::SetOutside { track },
    })
}

/// 「外の音を録る準備」: a vocal track right below `track`, named after its outside device
/// (「reface DXの音」), to record the device's sound coming back. One step 「トラックを足す」.
pub fn add_outside_return(
    doc: &Doc,
    track: TrackId,
    language: Language,
) -> Result<(Edit, TrackId), EditError> {
    let t = doc.track(track).ok_or(EditError::NoSuchTrack(track))?;
    let InstrumentRef::Outside(o) = &t.instrument else {
        return Err(EditError::NoSuchTrack(track));
    };
    let name = match language {
        Language::Ja => format!("{}の音", o.name),
        Language::En => format!("{} audio", o.name),
    };
    let kind = TrackKind::Vocal {
        input: VocalInput::default(),
    };
    add_track_of(doc, Some(track), kind, InstrumentRef::SINE, &name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Language;
    use crate::edit::add_track;

    fn song() -> (Doc, TrackId) {
        let doc = Doc::new_in(Language::Ja);
        let outside = InstrumentRef::Outside(Arc::new(OutsideRef::new("Synth:In", "Synth")));
        let (edit, track) = add_track(&doc, None, outside, Language::Ja).unwrap();
        (edit.doc, track)
    }

    #[test]
    fn the_channel_and_the_time_early_are_one_step_and_kept_in_range() {
        let (doc, track) = song();
        let edit = set_outside(&doc, track, 9, 12).unwrap();
        assert_eq!(edit.step, StepKind::SetOutside { track });
        let InstrumentRef::Outside(o) = &edit.doc.track(track).unwrap().instrument else {
            panic!("an outside device");
        };
        assert_eq!((o.channel, o.early_ms, &*o.port), (9, 12, "Synth:In"));
        let edit = set_outside(&edit.doc, track, 40, 9000).unwrap();
        let InstrumentRef::Outside(o) = &edit.doc.track(track).unwrap().instrument else {
            panic!("an outside device");
        };
        assert_eq!((o.channel, o.early_ms), (15, OUTSIDE_EARLY_MAX_MS));
        assert!(matches!(
            set_outside(&edit.doc, track, 15, 600),
            Err(EditError::Unchanged)
        ));
    }

    #[test]
    fn the_return_is_a_vocal_track_right_below_named_after_the_device() {
        let (doc, track) = song();
        let (edit, back) = add_outside_return(&doc, track, Language::Ja).unwrap();
        let at = edit.doc.tracks.iter().position(|t| t.id == back).unwrap();
        assert_eq!(edit.doc.tracks[at - 1].id, track);
        let t = &edit.doc.tracks[at];
        assert!(t.kind.is_vocal());
        assert_eq!(t.name, "Synthの音");
        assert!(matches!(edit.step, StepKind::AddTrack { .. }));
        let (edit, _) = add_outside_return(&edit.doc, track, Language::En).unwrap();
        assert!(edit.doc.tracks.iter().any(|t| t.name == "Synth audio"));
        let first = doc.tracks[0].id;
        assert!(add_outside_return(&doc, first, Language::Ja).is_err());
    }

    #[test]
    fn a_keys_target_that_sounds_outside_plays_while_a_vocal_track_records() {
        let (doc, track) = song();
        let (edit, back) = add_outside_return(&doc, track, Language::Ja).unwrap();
        let mut song = crate::Song::new_default();
        song.doc = edit.doc;
        song.session.play_target = Some(track);
        assert_eq!(song.keys_armed().target, Some(track));
        song.session.armed_vocals.insert(back);
        assert_eq!(song.keys_armed().target, None);
        // Its ● set by hand records its keys too.
        song.toggle_keys_arm(track).unwrap();
        assert_eq!(song.keys_armed().target, Some(track));
    }

    #[test]
    fn a_track_of_another_sound_is_not_changed() {
        let doc = Doc::new_in(Language::Ja);
        let track = doc.tracks[0].id;
        assert!(set_outside(&doc, track, 1, 1).is_err());
    }
}
