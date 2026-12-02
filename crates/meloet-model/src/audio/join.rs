//! 「クリップをつなげる」 of vocal clips (round 13, user:2026-11-29): two or more audio clips of
//! one vocal track become one clip that plays a new file. The file holds what each clip
//! sounds like now (its shown take or 「いいとこ取り」, fades, volume, pitch, 「音程を寄せる」,
//! the pitch fixes, the stretch), with silence between them; it is made outside this crate.
//! Here are which clips are joined, and the one step made of the file once it is there.

use std::sync::Arc;

use super::{AudioId, AudioShape, AudioSource, AudioTake, SourceTempo};
use crate::NewAudio;
use crate::TrackId;
use crate::arrange::joined_run;
use crate::edit::{Edit, EditError, Ids, track_index, with_track};
use crate::history::StepKind;
use crate::song::{Clip, ClipId, ClipTake, ClipTakes, Doc, TakeId, Track};
use crate::tempo_map::Timeline;
use crate::time::TickRange;

/// The clips to be joined, as they were when they were chosen. The file is made of these;
/// the step is made only when the song still has them so.
#[derive(Debug, Clone, PartialEq)]
pub struct AudioJoin {
    pub track: TrackId,
    /// Neighbours on the track, in its order; two or more.
    pub clips: Vec<Arc<Clip>>,
    /// The song's tempo: a clip that follows it sounds by it.
    pub timeline: Arc<Timeline>,
}

impl AudioJoin {
    /// From the start of the first clip to the end of the last.
    pub fn span(&self) -> TickRange {
        let (first, last) = (&self.clips[0], &self.clips[self.clips.len() - 1]);
        TickRange::new(first.start, last.end).expect("clips are never empty")
    }

    /// The clip that is kept, with the sound of all of them.
    pub fn first(&self) -> ClipId {
        self.clips[0].id
    }

    /// The files the clips play: of the shown take, or of the takes of the pieces of
    /// 「いいとこ取り」. Each once.
    pub fn sources(&self) -> Vec<Arc<AudioSource>> {
        let mut sources: Vec<Arc<AudioSource>> = Vec::new();
        for clip in &self.clips {
            let takes = clip.takes.vocal().iter().enumerate();
            for (_, shown) in takes.filter(|&(i, _)| clip.sounds(i)) {
                let source = &shown.take.source;
                if !sources.iter().any(|s| s.id == source.id) {
                    sources.push(source.clone());
                }
            }
        }
        sources
    }
}

/// The vocal clips `clips` names, to be joined. As [`crate::arrange::join_clips`] of keys
/// clips: `Unchanged` with fewer than two, clips of different tracks, or a clip not given
/// lying between them; `WrongKind` with a keys clip among them; `NoSuchClip` for a clip that
/// is not there. Clips whose settings differ are joined all the same.
pub fn audio_join(doc: &Doc, clips: &[ClipId]) -> Result<AudioJoin, EditError> {
    let (ti, run) = joined_run(doc, clips, false)?;
    let track = &doc.tracks[ti];
    Ok(AudioJoin {
        track: track.id,
        clips: track.clips[run].to_vec(),
        timeline: doc.timeline.clone(),
    })
}

/// `audio` holds the sound of `join`'s clips from the start of the first to the end of the
/// last, its frame 0 at that start: the clips become one, with the id and the name of the
/// first, which plays the file as it is (`AudioShape::RECORDED`: no fades, 0 dB, pitch 0,
/// nothing pulled), following the song's tempo from its start on as a recording made there
/// does. Its one take has a new id; the clips' takes are not kept (undo brings them back).
/// The file goes into the audio table as a recording does.
///
/// `Unchanged` when the track does not have the clips as they were any more, or the song's
/// tempo is another now (the file would not sound as the clips do); `BadTake(0)` for audio
/// that cannot be.
pub fn join_audio(
    doc: &Doc,
    join: &AudioJoin,
    audio: NewAudio,
) -> Result<(Edit, ClipId), EditError> {
    let good = audio.frames > 0
        && audio.sample_rate > 0
        && (1..=2).contains(&audio.channels)
        && !audio.file.is_empty();
    if !good {
        return Err(EditError::BadTake(0));
    }
    let ti = track_index(doc, join.track)?;
    let track = &doc.tracks[ti];
    let low = (track.clips.iter())
        .position(|c| c.id == join.first())
        .ok_or(EditError::Unchanged)?;
    let high = low + join.clips.len() - 1;
    let same = (track.clips.get(low..=high))
        .is_some_and(|now| now.iter().zip(&join.clips).all(|(a, b)| **a == **b));
    if !same || *doc.timeline != *join.timeline {
        return Err(EditError::Unchanged);
    }
    let first = &join.clips[0];
    let span = join.span();
    let mut ids = Ids(doc.next_id);
    let source = Arc::new(AudioSource {
        id: AudioId(ids.next()?),
        uid: audio.uid,
        file: audio.file,
        frames: audio.frames,
        sample_rate: audio.sample_rate,
        channels: audio.channels,
        bits: audio.bits,
        sha256: None,
    });
    let take = AudioTake {
        id: TakeId(ids.next()?),
        source: source.clone(),
        first_frame: 0,
        frames: source.frames,
        sync: Some(SourceTempo::from_timeline(&doc.timeline, span.start())),
        fixes: Vec::new(),
        warp: Vec::new(),
    };
    let clip = Arc::new(Clip {
        id: first.id,
        name: first.name.clone(),
        start: span.start(),
        end: span.end(),
        takes: ClipTakes::Vocal {
            takes: vec![ClipTake {
                take: Arc::new(take),
                offset: 0,
            }],
            shape: AudioShape::RECORDED,
        },
        active: 0,
        comp: Vec::new(),
        level: crate::ClipLevel::NONE,
    });
    let mut clips = track.clips.clone();
    clips.splice(low..=high, [clip]);
    let mut new = with_track(
        doc,
        ti,
        Track {
            clips,
            ..Track::clone(track)
        },
    );
    let mut table = doc.audio.as_ref().clone();
    table.push(source);
    new.audio = Arc::new(table);
    new.next_id = ids.0;
    let step = StepKind::JoinClips {
        clip: first.id,
        count: join.clips.len(),
    };
    Ok((Edit { doc: new, step }, first.id))
}

#[cfg(test)]
mod tests;
