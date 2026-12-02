//! The key of a track's baked sound (「フリーズ」, docs/architecture.md 27-11).

use meloet_model::freeze::sound_doc;
use meloet_model::{BakeKey, Doc, Song, TrackId};
use sha2::{Digest, Sha256};

/// What goes into a key before the song: another number when meloet renders the same song
/// to another sound.
const KEY_RULES: &[u8] = b"meloet baked sound 1";

/// The key of the baked sound of `track` as the song is now: of the track's sound alone
/// ([`sound_doc`]), written as a song file is. `None` for a track the song does not have.
pub fn bake_key(doc: &Doc, track: TrackId) -> Option<BakeKey> {
    let song = Song {
        doc: sound_doc(doc, track)?,
        session: Song::new_default().session,
    };
    let mut hash = Sha256::new();
    hash.update(KEY_RULES);
    hash.update(meloet_songfile::encode(&song));
    let mut key = [0u8; 16];
    key.copy_from_slice(&hash.finalize()[..16]);
    Some(BakeKey(key))
}

#[cfg(test)]
mod tests;
