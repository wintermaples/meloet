//! Keys takes of one clip compared note by note (round 14, R8): which notes two takes share,
//! 「こちらをもらう」 ([`take_from`]) and 「真ん中をとる」 ([`median_take`]).
//!
//! Only notes that start inside the clip count, at their song positions (each take has its
//! own tick 0). Two notes are the same played note when they are on the same key and start
//! within [`MATCH_WINDOW`] of each other; of the ways to pair the notes of a key in order
//! (no pair crosses another), the one taken is the one whose pairs are nearest in all: a pair
//! `d` ticks apart is worth `2 × MATCH_WINDOW − d`, and the pairs worth the most together win.
//! So a pair is always better than two notes alone, and one near pair can be better than two
//! far ones.

use std::collections::BTreeSet;

use super::*;

/// The farthest apart two starts of the same played note can be: a 32nd note.
pub const MATCH_WINDOW: u64 = crate::time::TICKS_PER_QUARTER / 8;
/// From this far apart the starts of a pair count as 「位置がずれた」: a 64th note.
pub const MOVED_TICKS: u64 = crate::time::TICKS_PER_QUARTER / 16;
/// From this far apart the velocities of a pair count as 「強さが違う」.
pub const VELOCITY_STEP: u8 = 16;

/// A note of a take that starts inside its clip, at its song position.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Heard {
    /// In the take's notes.
    pub index: usize,
    pub start: u64,
    pub length: u64,
    pub key: u8,
    pub velocity: u8,
    pub made: crate::Made,
}

/// The notes of `take` (a take of `clip`) that count, in the take's order.
pub fn heard(clip: &Clip, take: &ClipTake) -> Vec<Heard> {
    let zero = i128::from(clip.zero(take));
    let inside = i128::from(clip.start)..i128::from(clip.end);
    (take.take.notes.iter().enumerate())
        .filter_map(|(index, n)| {
            let at = zero + i128::from(n.start);
            inside.contains(&at).then_some(Heard {
                index,
                start: at as u64,
                length: n.length,
                key: n.key,
                velocity: n.velocity,
                made: n.made,
            })
        })
        .collect()
}

/// The pairs (index in `a`, index in `b`) of starts that are the same played note, in order.
/// Both in order of start. Of two ways worth the same, the one met first.
pub fn match_starts(a: &[u64], b: &[u64]) -> Vec<(usize, usize)> {
    const NONE: usize = usize::MAX;
    struct Cand {
        i: usize,
        j: usize,
        /// The worth of the best chain of pairs that ends with this one.
        total: u64,
        prev: usize,
    }
    let m = b.len();
    // The best chain ending at a `b` of index below `k`, as a tree of prefix maxima over
    // `b`'s indexes (place `j + 1` holds index `j`).
    let mut tree = vec![(0u64, NONE); m + 1];
    let best_before = |tree: &[(u64, usize)], j: usize| {
        let mut best = (0, NONE);
        let mut k = j;
        while k > 0 {
            if tree[k].0 > best.0 {
                best = tree[k];
            }
            k -= k.isolate_lowest_one();
        }
        best
    };
    let mut cands: Vec<Cand> = Vec::new();
    let mut lo = 0;
    for (i, &at) in a.iter().enumerate() {
        while lo < m && b[lo] + MATCH_WINDOW < at {
            lo += 1;
        }
        // Every pair of this `a` is worked out before any is put in the tree: a chain holds
        // each note once.
        let first = cands.len();
        for (j, &other) in b.iter().enumerate().skip(lo) {
            if other > at + MATCH_WINDOW {
                break;
            }
            let (before, prev) = best_before(&tree, j);
            cands.push(Cand {
                i,
                j,
                total: before + 2 * MATCH_WINDOW - at.abs_diff(other),
                prev,
            });
        }
        for (c, cand) in cands.iter().enumerate().skip(first) {
            let mut k = cand.j + 1;
            while k <= m {
                if cand.total > tree[k].0 {
                    tree[k] = (cand.total, c);
                }
                k += k.isolate_lowest_one();
            }
        }
    }
    let mut at = best_before(&tree, m).1;
    let mut pairs = Vec::new();
    while at != NONE {
        pairs.push((cands[at].i, cands[at].j));
        at = cands[at].prev;
    }
    pairs.reverse();
    pairs
}

fn by_key(notes: &[Heard]) -> Vec<Vec<usize>> {
    let mut keys = vec![Vec::new(); 128];
    for (at, n) in notes.iter().enumerate() {
        keys[usize::from(n.key & 127)].push(at);
    }
    keys
}

/// The pairs (place in `a`, place in `b`) of the same played notes, in the order of `a`.
/// Both in order of start.
pub fn match_notes(a: &[Heard], b: &[Heard]) -> Vec<(usize, usize)> {
    let (ka, kb) = (by_key(a), by_key(b));
    let mut pairs = Vec::new();
    for (ia, ib) in ka.iter().zip(&kb) {
        if ia.is_empty() || ib.is_empty() {
            continue;
        }
        let sa: Vec<u64> = ia.iter().map(|&i| a[i].start).collect();
        let sb: Vec<u64> = ib.iter().map(|&j| b[j].start).collect();
        pairs.extend(
            match_starts(&sa, &sb)
                .into_iter()
                .map(|(i, j)| (ia[i], ib[j])),
        );
    }
    pairs.sort_unstable();
    pairs
}

/// A note the shown take and the other take both have. The indexes are in each take's notes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TakePair {
    pub mine: usize,
    pub theirs: usize,
    /// The starts are [`MOVED_TICKS`] or more apart.
    pub moved: bool,
    /// The velocities are [`VELOCITY_STEP`] or more apart.
    pub velocity: bool,
}

/// The shown take of a clip against another of its takes. Indexes are in each take's notes,
/// each list in order.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Compared {
    /// In order of `mine`.
    pub pairs: Vec<TakePair>,
    pub only_mine: Vec<usize>,
    pub only_theirs: Vec<usize>,
}

/// The shown take of `clip` against its take number `other` (from 0). `None` for a vocal
/// clip, the shown take itself and a number past the end.
pub fn compare(clip: &Clip, other: usize) -> Option<Compared> {
    let takes = clip.keys();
    if other == clip.active || other >= takes.len() {
        return None;
    }
    let mine = heard(clip, clip.active_take());
    let theirs = heard(clip, &takes[other]);
    let matched = match_notes(&mine, &theirs);
    let mut mine_alone = vec![true; mine.len()];
    let mut theirs_alone = vec![true; theirs.len()];
    let pairs = matched
        .into_iter()
        .map(|(i, j)| {
            mine_alone[i] = false;
            theirs_alone[j] = false;
            let (a, b) = (&mine[i], &theirs[j]);
            TakePair {
                mine: a.index,
                theirs: b.index,
                moved: a.start.abs_diff(b.start) >= MOVED_TICKS,
                velocity: a.velocity.abs_diff(b.velocity) >= VELOCITY_STEP,
            }
        })
        .collect();
    let alone = |notes: &[Heard], flags: &[bool]| {
        (notes.iter().zip(flags))
            .filter_map(|(n, &f)| f.then_some(n.index))
            .collect()
    };
    Some(Compared {
        pairs,
        only_mine: alone(&mine, &mine_alone),
        only_theirs: alone(&theirs, &theirs_alone),
    })
}

/// 「こちらをもらう」: where the picked notes are, the shown take becomes as the take `other`
/// of the clip is. `mine` are indexes in the shown take, `theirs` in the other take:
/// a picked note both takes have gets the other take's start, length and velocity (picked on
/// either side); one only the other take has is added; one only the shown take has is
/// removed. Notes that do not count (they start outside the clip) are left alone. One step,
/// a new take in place of the shown one; the notes that came are selected.
pub fn take_from(
    doc: &Doc,
    clip: ClipId,
    other: TakeId,
    mine: &[usize],
    theirs: &[usize],
) -> Result<NotesEdited, EditError> {
    let (ti, ci) = keys_clip_index(doc, clip)?;
    let c0 = &doc.tracks[ti].clips[ci];
    let takes = c0.keys();
    let oi = (takes.iter().position(|t| t.take.id == other))
        .ok_or(EditError::NoSuchTake(takes.len()))?;
    let Some(compared) = compare(c0, oi) else {
        return Err(EditError::Unchanged);
    };
    if mine.is_empty() && theirs.is_empty() {
        return Err(EditError::Unchanged);
    }
    let (c, l) = lifted(c0);
    let notes = song_notes(&c);
    let there: Vec<Heard> = heard(c0, &takes[oi]);
    let other_len = takes[oi].take.notes.len();
    if let Some(&bad) = mine.iter().find(|&&i| i >= notes.len()) {
        return Err(EditError::NoSuchNote(bad));
    }
    if let Some(&bad) = theirs.iter().find(|&&j| j >= other_len) {
        return Err(EditError::NoSuchNote(bad));
    }
    // By index in the other take.
    let mut theirs_at: Vec<Option<&Heard>> = vec![None; other_len];
    for h in &there {
        theirs_at[h.index] = Some(h);
    }
    let mut partner: Vec<Option<usize>> = vec![None; notes.len()];
    let mut partner_of_theirs: Vec<Option<usize>> = vec![None; other_len];
    for p in &compared.pairs {
        partner[p.mine] = Some(p.theirs);
        partner_of_theirs[p.theirs] = Some(p.mine);
    }
    let only_mine: BTreeSet<usize> = compared.only_mine.iter().copied().collect();
    let only_theirs: BTreeSet<usize> = compared.only_theirs.iter().copied().collect();

    let mut swapped = vec![false; notes.len()];
    let mut removed = vec![false; notes.len()];
    let mut added = BTreeSet::new();
    for &i in mine {
        if partner[i].is_some() {
            swapped[i] = true;
        } else if only_mine.contains(&i) {
            removed[i] = true;
        }
    }
    for &j in theirs {
        if let Some(i) = partner_of_theirs[j] {
            swapped[i] = true;
        } else if only_theirs.contains(&j) {
            added.insert(j);
        }
    }

    let came = |h: &Heard| Note {
        start: h.start + l,
        length: h.length,
        key: h.key,
        velocity: h.velocity,
        from: None,
        made: h.made,
    };
    let mut count = removed.iter().filter(|&&r| r).count() + added.len();
    let mut out: Vec<(Note, bool)> = Vec::with_capacity(notes.len() + added.len());
    for (i, n) in notes.iter().enumerate() {
        if removed[i] {
            continue;
        }
        if !swapped[i] {
            out.push((*n, false));
            continue;
        }
        let h = partner[i].and_then(|j| theirs_at[j]).expect("a pair");
        let new = came(h);
        if (new.start, new.length, new.velocity) == (n.start, n.length, n.velocity) {
            out.push((*n, true));
        } else {
            count += 1;
            out.push((new, true));
        }
    }
    out.extend(
        added
            .iter()
            .map(|&j| (came(theirs_at[j].expect("counted")), true)),
    );
    put_notes(
        doc,
        (ti, ci),
        out,
        StepKind::TakeFromTake { clip, count },
        Reach::NONE,
    )
}

/// The middle of the values: of an even number of them, the mean of the two in the middle
/// (rounded down). Not for no values.
fn median(mut values: Vec<u64>) -> u64 {
    values.sort_unstable();
    let n = values.len();
    if n % 2 == 1 {
        values[n / 2]
    } else {
        (values[n / 2 - 1] + values[n / 2]) / 2
    }
}

/// The notes of 「真ん中をとる」 over the notes of several takes (each in order of start), at
/// song positions, in order of start then key.
///
/// The notes of each key are gathered take by take, in the order given: a note joins the
/// group it is the same played note as (by the median start of the group so far, with
/// [`match_starts`]), or starts a group. A group in more than half of the takes becomes one
/// note with the median start, length and velocity of its notes. A note that would then run
/// into the next note of its key ends there.
pub fn median_notes(takes: &[Vec<Heard>]) -> Vec<Note> {
    let keyed: Vec<Vec<Vec<usize>>> = takes.iter().map(|t| by_key(t)).collect();
    let mut out: Vec<Note> = Vec::new();
    for key in 0..128usize {
        let mut groups: Vec<Vec<Heard>> = Vec::new();
        for (take, keys) in takes.iter().zip(&keyed) {
            let places = &keys[key];
            if places.is_empty() {
                continue;
            }
            let centers: Vec<u64> = (groups.iter())
                .map(|g| median(g.iter().map(|h| h.start).collect()))
                .collect();
            let starts: Vec<u64> = places.iter().map(|&p| take[p].start).collect();
            let mut alone = vec![true; places.len()];
            for (g, s) in match_starts(&centers, &starts) {
                alone[s] = false;
                groups[g].push(take[places[s]]);
            }
            for (&p, _) in places.iter().zip(&alone).filter(|&(_, &a)| a) {
                groups.push(vec![take[p]]);
            }
            // The next take is matched against the groups in order of start.
            groups.sort_by_cached_key(|g| median(g.iter().map(|h| h.start).collect()));
        }
        let mut last: Option<usize> = None;
        for g in groups.iter().filter(|g| 2 * g.len() > takes.len()) {
            let note = Note {
                start: median(g.iter().map(|h| h.start).collect()),
                length: median(g.iter().map(|h| h.length).collect()).max(1),
                key: key as u8,
                velocity: median(g.iter().map(|h| u64::from(h.velocity)).collect()).clamp(1, 127)
                    as u8,
                from: None,
                made: crate::Made::New,
            };
            if let Some(prev) = last.map(|i| &mut out[i]) {
                if prev.start == note.start {
                    continue;
                }
                prev.length = prev.length.min(note.start - prev.start);
            }
            last = Some(out.len());
            out.push(note);
        }
    }
    out.sort_by_key(|n| (n.start, n.key));
    out
}

/// 「真ん中をとる」: a new take at the end of the clip's takes, shown, made of the takes
/// `takes` of the clip (two or more, in the clip's order whatever the order given) with
/// [`median_notes`]. The takes it is made from stay as they are. It has the control points of
/// the take shown before. One step; `Unchanged` when no note is in more than half of the takes.
pub fn median_take(doc: &Doc, clip: ClipId, takes: &[TakeId]) -> Result<Edit, EditError> {
    let (ti, ci) = keys_clip_index(doc, clip)?;
    let track = &doc.tracks[ti];
    let c = &track.clips[ci];
    let all = c.keys();
    let mut picked = BTreeSet::new();
    for id in takes {
        let at = all.iter().position(|t| t.take.id == *id);
        picked.insert(at.ok_or(EditError::NoSuchTake(all.len()))?);
    }
    if picked.len() < 2 {
        return Err(EditError::Unchanged);
    }
    let lists: Vec<Vec<Heard>> = picked.iter().map(|&i| heard(c, &all[i])).collect();
    let notes = median_notes(&lists);
    let (Some(first), Some(end)) = (
        notes.iter().map(|n| n.start).min(),
        notes.iter().map(|n| n.end()).max(),
    ) else {
        return Err(EditError::Unchanged);
    };
    let shown = c.active_take();
    let shown_zero = c.zero(shown);
    // The shown take's control points stay where they are in the song.
    let zero = shown_zero.min(first as i64);
    let shift = (shown_zero - zero) as u64;
    let at = |song: u64| (song as i64 - zero) as u64;
    let mut ids = Ids(doc.next_id);
    let take = Take {
        id: TakeId(ids.next()?),
        length: (shown.take.length + shift).max(at(end)),
        notes: notes
            .iter()
            .map(|n| Note {
                start: at(n.start),
                ..*n
            })
            .collect(),
        controls: match shift {
            0 => shown.take.controls.clone(),
            _ => (shown.take.controls.iter())
                .map(|p| ControlPoint {
                    tick: p.tick + shift,
                    ..*p
                })
                .collect(),
        },
        origin: None,
    };
    let mut new_takes = all.to_vec();
    new_takes.push(ClipTake {
        take: Arc::new(take),
        offset: zero - c.start as i64,
    });
    let mut clips = track.clips.clone();
    clips[ci] = Arc::new(Clip {
        active: new_takes.len() - 1,
        takes: ClipTakes::Keys(new_takes),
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
    Ok(Edit {
        doc: new,
        step: StepKind::MedianTake {
            clip,
            takes: picked.len(),
        },
    })
}

#[cfg(test)]
mod tests;
