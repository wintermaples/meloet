//! Templates (docs/architecture.md 27-24): what a track, a strip's effect chain
//! or the whole song keeps when it is kept as a template, and the steps that bring a track or
//! a chain back into a song. The templates themselves are kept by `meloet-core`.
//!
//! No template holds clips, lanes or audio: a sound made of the song's own audio
//! becomes the sine wave, since its file lives in the song's folder.

use std::sync::Arc;

use crate::TrackId;
use crate::edit::{Edit, EditError, Ids, add_track_of};
use crate::history::StepKind;
use crate::mixer::{Bus, Channel, Gain, Insert, InsertId, StripId, with_channel};
use crate::song::{Doc, Track};
use crate::{InstrumentRef, MadeBook, SoundKnobs};

/// The track without what belongs to the places of its song: no clips, no lanes, and the
/// sine wave in place of a sound made of the song's audio.
fn bare(track: &Track) -> Track {
    let mut t = Track::clone(track);
    t.clips = Vec::new();
    t.automation = Vec::new();
    if matches!(t.instrument, InstrumentRef::Sampler(_)) {
        t.instrument = InstrumentRef::SINE;
        t.knobs = SoundKnobs::default();
    }
    t
}

/// An insert as a template keeps it: it listens to its own sound (another track of the song
/// is not there where it comes back), and no voice preset owns it.
fn kept_insert(insert: &Insert) -> Insert {
    let mut kept = insert.clone();
    kept.key = None;
    kept.voice = false;
    kept
}

/// A track as a track template keeps it: also not muted, with its sound going where a new
/// track's goes, and its inserts listening to their own sound. Its voice preset keeps the
/// effects it owns.
pub fn track_template(track: &Track) -> Track {
    let mut t = bare(track);
    t.output = None;
    t.muted = false;
    for insert in t.channel.inserts.iter_mut().flatten() {
        insert.key = None;
    }
    t
}

/// The effects of the strip's inserts, in the order of their slots, as [`kept_insert`].
/// `None` for a strip that is not there.
pub fn chain_of(doc: &Doc, strip: StripId) -> Option<Vec<Insert>> {
    let channel = doc.channel(strip)?;
    Some(channel.inserts.iter().flatten().map(kept_insert).collect())
}

/// The song as a song template keeps it: its tracks as [`bare`], its folders, returns,
/// master, tempo, meter and markers. Its lyrics, loop, chords, mute sets, kept mixes, knob
/// ties, freezes, the master's lanes and the audio table are left out, and so is what the AI
/// link made of them ([`without_lost_marks`]).
pub fn song_template(doc: &Doc) -> Doc {
    without_lost_marks(Doc {
        tracks: doc.tracks.iter().map(|t| Arc::new(bare(t))).collect(),
        lyrics: Arc::default(),
        loop_range: None,
        mute_sets: Arc::default(),
        master_lanes: Vec::new(),
        audio: Arc::default(),
        knob_ties: Arc::default(),
        chords: Arc::default(),
        frozen: Arc::default(),
        mix_snapshots: Arc::default(),
        ..doc.clone()
    })
}

/// `doc` with no record of what the AI link made of things it does not have.
pub fn without_lost_marks(mut doc: Doc) -> Doc {
    if !doc.made.is_empty() {
        doc.made = Arc::new(MadeBook::for_doc(&doc, doc.made.iter()));
    }
    doc
}

/// `channel` with new ids for its inserts, taken from `ids`.
fn with_new_ids(mut channel: Channel, ids: &mut Ids) -> Result<Channel, EditError> {
    for insert in channel.inserts.iter_mut().flatten() {
        insert.id = InsertId(ids.next()?);
    }
    Ok(channel)
}

/// A track as `template` has it ([`track_template`]), at the end of the song. Its id and the
/// ids of its inserts are new; its name is the template's, numbered from 2 when a track has
/// it already (as [`crate::edit::add_track`]). A send to a return the song does not have is
/// off. A voice preset that owns none of the template's effects (a template whose marks were
/// not kept) is left out: the effects come as plain effects.
pub fn add_track_from_template(doc: &Doc, template: &Track) -> Result<(Edit, TrackId), EditError> {
    let template = track_template(template);
    let (mut edit, id) = add_track_of(
        doc,
        None,
        template.kind,
        template.instrument.clone(),
        &template.name,
    )?;
    let new = &mut edit.doc;
    let mut ids = Ids(new.next_id);
    let channel = with_new_ids(template.channel.clone(), &mut ids)?;
    new.next_id = ids.0;
    let mut sends = template.sends;
    let mut sends_pre = template.sends_pre;
    for (at, bus) in Bus::ALL.into_iter().enumerate() {
        if new.returns.get(bus).is_none() {
            sends[at] = Gain::SILENT;
            sends_pre[at] = false;
        }
    }
    let at = (new.tracks.iter().position(|t| t.id == id)).ok_or(EditError::NoSuchTrack(id))?;
    let made = Track::clone(&new.tracks[at]);
    new.tracks[at] = Arc::new(Track {
        color: template.color,
        channel,
        sends,
        sends_pre,
        arp: template.arp,
        knobs: template.knobs,
        voice: template
            .voice
            .filter(|_| template.channel.inserts.iter().flatten().any(|i| i.voice)),
        ..made
    });
    edit.step = StepKind::AddTrackFromTemplate { track: id };
    Ok((edit, id))
}

/// The free slots of the strip, in their order.
pub fn free_slots(doc: &Doc, strip: StripId) -> Option<Vec<usize>> {
    let channel = doc.channel(strip)?;
    let slots = channel.inserts.iter().enumerate();
    Some(
        slots
            .filter(|(_, i)| i.is_none())
            .map(|(at, _)| at)
            .collect(),
    )
}

/// The effects of `chain`, in its order, in the strip's free slots, with new ids. `SlotTaken`
/// when the strip has fewer free slots than the chain has effects; `Unchanged` for an empty
/// chain.
pub fn put_chain(doc: &Doc, strip: StripId, chain: &[Insert]) -> Result<Edit, EditError> {
    if chain.is_empty() {
        return Err(EditError::Unchanged);
    }
    let free = free_slots(doc, strip).ok_or(EditError::NoSuchInsert)?;
    if free.len() < chain.len() {
        return Err(EditError::SlotTaken);
    }
    let mut ids = Ids(doc.next_id);
    let mut put = Vec::with_capacity(chain.len());
    for insert in chain {
        let mut kept = kept_insert(insert);
        kept.id = InsertId(ids.next()?);
        put.push(kept);
    }
    let mut new = with_channel(doc, strip, |c| {
        for (slot, insert) in free.into_iter().zip(put) {
            c.inserts[slot] = Some(insert);
        }
        Ok(())
    })?;
    new.next_id = ids.0;
    Ok(Edit {
        doc: new,
        step: StepKind::PutEffectChain { strip },
    })
}

#[cfg(test)]
mod tests;
