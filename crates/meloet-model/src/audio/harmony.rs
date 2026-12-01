//! 「ハモリを作る」 (round 14, R2; docs/architecture.md 27-20): from a vocal clip, a second
//! voice on a new vocal track right below, a third above, a third below or an octave away.
//!
//! The file is not copied and no take changes: the new clip holds one take with a new id
//! over the same audio and the same range of it as the clip's shown take, with the same warp
//! markers, so it sounds at the same moments. Its pitch is a fix per blob (round 13, V5),
//! so every note of it can be fixed by hand afterwards.
//!
//! The rules of a third, for each blob of the voice as the piano roll shows it:
//!
//! - **The sung key** is the key nearest to the blob's pitch as it sounds (with the clip's
//!   semitones and cents and the blob's own fix). A blob between two keys (more than
//!   [`BETWEEN_CENTS`] from the nearest) takes the other one when only that one is a note of
//!   the chord or of the scale there.
//! - **Where**: the chord is the one of the chord lane (round 14, E7) that sounds for the
//!   most of the blob (of two as long, the earlier; none when most of it has no chord): a
//!   sung note that comes in early belongs to the chord it is held over. The scale is the
//!   lane's key where that chord starts under the blob, else the one given (the piano
//!   roll's scale).
//! - **The scale's third** of a key: for a note of the scale, the note two steps of the scale
//!   away when that is 3 or 4 semitones; else the note of the scale 3 semitones away, else 4,
//!   else 5; with none of them (no scale has such a hole), 4 semitones above or 3 below.
//! - **With a chord**: the scale's third when it is a note of the chord; else the note of the
//!   chord 3 or 4 semitones away (of two, the one in the scale, else the nearer), else 5;
//!   with no note of the chord there, the scale's third. Never a second: the two voices
//!   stay a third or a fourth apart.
//! - The blob lands on that key exactly: its fix is the distance from where it was sung.
//!   「揺れを平らに」 stays as the clip's take has it.
//! - **A short blob** (under [`SHORT_MS`]) that touches a longer one moves by as much as
//!   that one (of two, the one nearer in pitch, else the earlier): the way into a note or
//!   out of it keeps its shape beside the note. One that stands alone gets its own third.
//! - A blob with no pitch found in it keeps the fix it has.
//!
//! An octave is the clip's own semitones moved by 12, with every fix kept, so what lies
//! between the blobs moves too; when the clip's semitones cannot take that, each blob is
//! moved by 1200 cents as far as a fix goes.
//!
//! 「声の感じを保つ」 is on for the new clip. For a third 「音程を寄せる」 is off: the fixes
//! already say where each note is.

use std::sync::Arc;

use super::follow::FileClock;
use super::warp::WarpMap;
use super::{AudioShape, AudioTake, BlobFix, TrackKind, fixes_are_valid};
use crate::TrackId;
use crate::chords::{Chord, SongKey, chords_in, key_at};
use crate::edit::{Edit, EditError, Ids, add_track_of, clip_index, with_track};
use crate::history::StepKind;
use crate::instrument::InstrumentRef;
use crate::names::Language;
use crate::song::{Clip, ClipId, ClipTake, ClipTakes, Doc, TakeId, Track};
use crate::tempo_map::TempoMap;

/// A blob shorter than this moves with the longer blob it touches.
pub const SHORT_MS: u64 = 120;
/// Two blobs no further apart than this touch (a blob reaches over 30 ms without a pitch).
const TOUCH_MS: u64 = 30;
/// Further than this from the nearest key, a pitch is between two keys.
pub const BETWEEN_CENTS: f64 = 30.0;

/// Which voice 「ハモリを作る」 makes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HarmonyKind {
    ThirdAbove,
    ThirdBelow,
    OctaveAbove,
    OctaveBelow,
}

/// One blob of the voice as the piano roll shows it, in frames of the take's file at the
/// file's own rate: the blobs found, with the take's fixes laid over them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SungBlob {
    pub from: u64,
    pub to: u64,
    /// The mean pitch as it was sung, a MIDI note number with its fraction; NaN when no pitch
    /// is found in it.
    pub note: f32,
    /// The fix the take has for it; 0 and 0 for none.
    pub cents: i16,
    pub flatten: u8,
}

/// What [`make_harmony`] made.
#[derive(Debug, Clone, PartialEq)]
pub struct Harmony {
    pub edit: Edit,
    pub track: TrackId,
    pub clip: ClipId,
    pub take: TakeId,
}

/// The name a harmony's track gets ("ハモリ", then "ハモリ 2"). Part of the song.
pub fn harmony_track_name(language: Language) -> &'static str {
    language.pick("ハモリ", "Harmony")
}

fn pc(key: i32) -> u8 {
    key.rem_euclid(12) as u8
}

/// The scale's third of `key`, above or below.
fn scale_third(key: i32, above: bool, scale: SongKey) -> i32 {
    let dir = if above { 1 } else { -1 };
    let has = |d: i32| scale.contains(pc(key + dir * d));
    if scale.contains(pc(key)) {
        let two = (1..=12).filter(|&d| has(d)).nth(1);
        if let Some(d @ 3..=4) = two {
            return key + dir * d;
        }
    }
    match (3..=5).find(|&d| has(d)) {
        Some(d) => key + dir * d,
        None => key + if above { 4 } else { -3 },
    }
}

/// The key of the harmony for the sung key `key`: a third above or below, by the chord and
/// the scale there (the rules at the top).
pub fn third_of(key: i32, above: bool, chord: Option<Chord>, scale: SongKey) -> i32 {
    let third = scale_third(key, above, scale);
    let Some(chord) = chord else {
        return third;
    };
    if chord.has(pc(third)) {
        return third;
    }
    let dir = if above { 1 } else { -1 };
    let tone = |d: i32| chord.has(pc(key + dir * d));
    let d = match (tone(3), tone(4)) {
        (true, true) if scale.contains(pc(key + dir * 4)) && !scale.contains(pc(key + dir * 3)) => {
            Some(4)
        }
        (true, _) => Some(3),
        (false, true) => Some(4),
        (false, false) => tone(5).then_some(5),
    };
    d.map_or(third, |d| key + dir * d)
}

/// The key a pitch of `heard` (a note number with its fraction) is sung on; `fits`: whether a
/// key is a note of the chord or of the scale there.
pub fn sung_key(heard: f64, fits: impl Fn(i32) -> bool) -> i32 {
    // The lower key of two as near, as `cents_to_key` of the piano roll.
    let nearest = (heard - 0.5).ceil();
    let off = (heard - nearest) * 100.0;
    let near = nearest as i32;
    let other = near + if off > 0.0 { 1 } else { -1 };
    match off.abs() > BETWEEN_CENTS && !fits(near) && fits(other) {
        true => other,
        false => near,
    }
}

/// The chord and the scale for what sounds over the ticks `from..to`.
fn place_of(
    doc: &Doc,
    map: &TempoMap,
    from: u64,
    to: u64,
    scale: SongKey,
) -> (Option<Chord>, SongKey) {
    let to = to.max(from + 1);
    // Each chord with how long it sounds there and where it starts there, in order.
    let mut held: Vec<(Chord, u64, u64)> = Vec::new();
    for s in chords_in(doc, map, from, to) {
        let (a, b) = (s.tick.max(from), s.end.min(to));
        if b <= a {
            continue;
        }
        match held.iter_mut().find(|h| h.0 == s.chord) {
            Some(h) => h.1 += b - a,
            None => held.push((s.chord, b - a, a)),
        }
    }
    let with_chord: u64 = held.iter().map(|h| h.1).sum();
    let none = (to - from).saturating_sub(with_chord);
    let mut best: Option<(Chord, u64, u64)> = None;
    for h in held {
        if best.is_none_or(|b| h.1 > b.1) {
            best = Some(h);
        }
    }
    match best {
        Some((chord, long, at)) if long >= none => (Some(chord), key_at(doc, at).unwrap_or(scale)),
        _ => (None, key_at(doc, from).unwrap_or(scale)),
    }
}

fn clamped(cents: f64) -> i16 {
    let most = f64::from(BlobFix::CENTS_MAX);
    cents.round().clamp(-most, most) as i16
}

/// The fixes of a third above or below `blobs` (in order, none over another). `places`: the
/// chord and the scale of each blob. `transpose`: the clip's semitones and cents, in
/// semitones. `rate`: frames of the file in a second.
pub fn third_fixes(
    blobs: &[SungBlob],
    places: &[(Option<Chord>, SongKey)],
    above: bool,
    transpose: f64,
    rate: u32,
) -> Vec<BlobFix> {
    let heard = |b: &SungBlob| f64::from(b.note) + transpose + f64::from(b.cents) / 100.0;
    let frames = |ms: u64| ms * u64::from(rate) / 1000;
    let short = |b: &SungBlob| b.to.saturating_sub(b.from) < frames(SHORT_MS);
    // How far each blob with a pitch moves from where it sounds, in cents.
    let own: Vec<Option<f64>> = (blobs.iter().zip(places))
        .map(|(b, &(chord, scale))| {
            if b.note.is_nan() {
                return None;
            }
            let h = heard(b);
            let fits = |k: i32| chord.is_some_and(|c| c.has(pc(k))) || scale.contains(pc(k));
            let target = third_of(sung_key(h, fits), above, chord, scale);
            Some((f64::from(target) - h) * 100.0)
        })
        .collect();
    let moves = |i: usize| -> Option<f64> {
        let b = &blobs[i];
        let mine = own.get(i).copied().flatten()?;
        if !short(b) {
            return Some(mine);
        }
        // The longer blobs with a pitch that touch this one, before and after.
        let leans = |j: Option<usize>, gap: fn(&SungBlob, &SungBlob) -> u64| {
            let n = blobs.get(j?)?;
            (!short(n) && gap(b, n) <= frames(TOUCH_MS))
                .then(|| own.get(j?).copied().flatten().map(|m| (heard(n), m)))
                .flatten()
        };
        let before = leans(i.checked_sub(1), |b, n| b.from.saturating_sub(n.to));
        let after = leans(Some(i + 1), |b, n| n.from.saturating_sub(b.to));
        let h = heard(b);
        Some(match (before, after) {
            (Some(p), Some(n)) if (n.0 - h).abs() < (p.0 - h).abs() => n.1,
            (Some(p), _) => p.1,
            (None, Some(n)) => n.1,
            (None, None) => mine,
        })
    };
    (blobs.iter().enumerate())
        .map(|(i, b)| BlobFix {
            from: b.from,
            to: b.to,
            cents: moves(i).map_or(b.cents, |m| clamped(f64::from(b.cents) + m)),
            flatten: b.flatten,
        })
        .filter(|f| f.cents != 0 || f.flatten != 0)
        .collect()
}

/// 「ハモリを作る」: a vocal track right below the track of `clip`, with one clip in the same
/// place whose take is the clip's shown take `take` with a new id and the pitch of `kind`.
/// `blobs`: the voice of that take as the piano roll shows it. `scale`: the scale where the
/// chord lane has no key. One step.
///
/// `NoSuchTake` when the clip shows another take by now; `WrongKind` for a keys clip and for a
/// clip of 「いいとこ取り」 (several takes sound in it, and `blobs` are those of one).
pub fn make_harmony(
    doc: &Doc,
    clip: ClipId,
    take: TakeId,
    blobs: &[SungBlob],
    kind: HarmonyKind,
    scale: SongKey,
    language: Language,
) -> Result<Harmony, EditError> {
    let (ti, ci) = clip_index(doc, clip)?;
    let from_track = &doc.tracks[ti];
    let c = &from_track.clips[ci];
    let ClipTakes::Vocal { takes, shape } = &c.takes else {
        return Err(EditError::WrongKind);
    };
    if !c.comp.is_empty() {
        return Err(EditError::WrongKind);
    }
    let shown = &takes[c.active];
    if shown.take.id != take {
        return Err(EditError::NoSuchTake(c.active));
    }
    let in_order =
        blobs.iter().all(|b| b.from < b.to) && blobs.windows(2).all(|w| w[0].to <= w[1].from);
    if !in_order {
        return Err(EditError::BadTake(c.active));
    }

    let (shape, fixes) = match kind {
        HarmonyKind::ThirdAbove | HarmonyKind::ThirdBelow => {
            let map = TempoMap::new(&doc.timeline);
            let clock = FileClock::of_clip(c).ok_or(EditError::WrongKind)?;
            let warp = WarpMap::new(&shown.take.warp, 1.0);
            let tick = |frame: u64| {
                clock
                    .tick_at(&map, warp.at_of(frame as f64))
                    .round()
                    .max(0.0)
            };
            let places: Vec<(Option<Chord>, SongKey)> = (blobs.iter())
                .map(|b| place_of(doc, &map, tick(b.from) as u64, tick(b.to) as u64, scale))
                .collect();
            let transpose = f64::from(shape.semitones) + f64::from(shape.cents) / 100.0;
            let above = kind == HarmonyKind::ThirdAbove;
            let rate = shown.take.source.sample_rate;
            let shape = AudioShape {
                keep_formant: true,
                tune: None,
                ..*shape
            };
            (shape, third_fixes(blobs, &places, above, transpose, rate))
        }
        HarmonyKind::OctaveAbove | HarmonyKind::OctaveBelow => {
            let up: i8 = if kind == HarmonyKind::OctaveAbove {
                12
            } else {
                -12
            };
            let moved = shape.semitones + up;
            if moved.abs() <= AudioShape::SEMITONES_MAX {
                let shape = AudioShape {
                    semitones: moved,
                    keep_formant: true,
                    ..*shape
                };
                (shape, shown.take.fixes.clone())
            } else {
                let fixes = (blobs.iter())
                    .map(|b| BlobFix {
                        from: b.from,
                        to: b.to,
                        cents: clamped(f64::from(b.cents) + f64::from(up) * 100.0),
                        flatten: b.flatten,
                    })
                    .filter(|f| f.cents != 0 || f.flatten != 0)
                    .collect();
                let shape = AudioShape {
                    keep_formant: true,
                    ..*shape
                };
                (shape, fixes)
            }
        }
    };
    if !fixes_are_valid(&fixes) {
        return Err(EditError::BadTake(c.active));
    }

    let kind_of_track = TrackKind::Vocal {
        input: from_track.kind.input().unwrap_or_default(),
    };
    let name = harmony_track_name(language);
    let (added, track) = add_track_of(
        doc,
        Some(from_track.id),
        kind_of_track,
        InstrumentRef::SINE,
        name,
    )?;
    let mut new = added.doc;
    let mut ids = Ids(new.next_id);
    let clip_id = ClipId(ids.next()?);
    let take_id = TakeId(ids.next()?);
    let made = Clip {
        id: clip_id,
        takes: ClipTakes::Vocal {
            takes: vec![ClipTake {
                take: Arc::new(AudioTake {
                    id: take_id,
                    fixes,
                    ..AudioTake::clone(&shown.take)
                }),
                offset: shown.offset,
            }],
            shape,
        },
        active: 0,
        comp: Vec::new(),
        ..Clip::clone(c)
    };
    let at = (new.tracks.iter())
        .position(|t| t.id == track)
        .ok_or(EditError::NoSuchTrack(track))?;
    let with_clip = Track {
        clips: vec![Arc::new(made)],
        ..Track::clone(&new.tracks[at])
    };
    new = with_track(&new, at, with_clip);
    new.next_id = ids.0;
    Ok(Harmony {
        edit: Edit {
            doc: new,
            step: StepKind::MakeHarmony { track },
        },
        track,
        clip: clip_id,
        take: take_id,
    })
}

#[cfg(test)]
mod tests;
