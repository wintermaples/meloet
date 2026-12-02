//! 「いいとこ取り」 of a vocal clip in the song file (still version 7): vocal clip `"comp":
//! [[0, 2], [3840, 0]]`, `[ticks from the clip's start, the take's place in "takes"]`. Left
//! out when the clip has none; a comp not understood reads as none.

use meloet_model::CompPiece;
use meloet_model::song::Clip;

pub(super) fn comp_file(clip: &Clip) -> Vec<(u64, usize)> {
    clip.comp.iter().map(|p| (p.from, p.take)).collect()
}

/// The comp of a vocal clip `length` long with `takes` takes. Empty when it is not one: the
/// pieces in the order of `from`, the first at 0, each inside the clip, naming a take there
/// is, and no two in a row of one take.
pub(super) fn comp_of(
    file: Vec<(u64, usize)>,
    vocal: bool,
    length: u64,
    takes: usize,
) -> Vec<CompPiece> {
    let pieces: Vec<CompPiece> = (file.into_iter())
        .map(|(from, take)| CompPiece { from, take })
        .collect();
    let first = pieces.first().is_none_or(|p| p.from == 0);
    let inside = pieces.iter().all(|p| p.from < length && p.take < takes);
    let ordered = (pieces.windows(2)).all(|w| w[0].from < w[1].from && w[0].take != w[1].take);
    if (vocal || pieces.is_empty()) && first && inside && ordered {
        pieces
    } else {
        Vec::new()
    }
}
