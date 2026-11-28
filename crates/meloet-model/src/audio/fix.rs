//! 「音程を直す」 of a vocal clip (round 13, V5): the fixes of its shown take.
//!
//! A take never changes, so a change of the fixes gives the clip a take with a new id in the
//! same place, over the same audio and the same range of it, as `set_source_tempo` does.
//! Another clip that shows the old take keeps it.

use std::sync::Arc;

use super::{AudioTake, BlobFix, fixes_are_valid};
use crate::edit::{Edit, EditError, Ids, clip_index, with_track};
use crate::history::StepKind;
use crate::song::{Clip, ClipId, ClipTake, ClipTakes, Doc, TakeId, Track};

/// The shown take of `clip` gets `fixes`. `take`: the take the fixes were made for; when the
/// clip shows another one by now, nothing happens (`NoSuchTake`). Returns the new take's id.
/// `Unchanged` for the fixes it has; `BadTake` for fixes that cannot be.
pub fn fix_pitch(
    doc: &Doc,
    clip: ClipId,
    take: TakeId,
    fixes: Vec<BlobFix>,
) -> Result<(Edit, TakeId), EditError> {
    let (ti, ci) = clip_index(doc, clip)?;
    let track = &doc.tracks[ti];
    let c = &track.clips[ci];
    let ClipTakes::Vocal { takes, shape } = &c.takes else {
        return Err(EditError::WrongKind);
    };
    let shown = &takes[c.active];
    if shown.take.id != take {
        return Err(EditError::NoSuchTake(c.active));
    }
    if !fixes_are_valid(&fixes) {
        return Err(EditError::BadTake(c.active));
    }
    if shown.take.fixes == fixes {
        return Err(EditError::Unchanged);
    }
    let mut ids = Ids(doc.next_id);
    let id = TakeId(ids.next()?);
    let mut takes = takes.clone();
    takes[c.active] = ClipTake {
        take: Arc::new(AudioTake {
            id,
            fixes,
            ..AudioTake::clone(&shown.take)
        }),
        offset: shown.offset,
    };
    let mut clips = track.clips.clone();
    clips[ci] = Arc::new(Clip {
        takes: ClipTakes::Vocal {
            takes,
            shape: *shape,
        },
        ..Clip::clone(c)
    });
    let mut new = with_track(
        doc,
        ti,
        Track {
            clips,
            ..Track::clone(track)
        },
    );
    new.next_id = ids.0;
    let step = StepKind::FixPitch { clip };
    Ok((Edit { doc: new, step }, id))
}

#[cfg(test)]
mod tests;
