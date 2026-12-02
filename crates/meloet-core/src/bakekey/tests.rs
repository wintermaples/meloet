use meloet_model::effects::EffectKind;
use meloet_model::mixer::{self, Gain, StripId};
use meloet_model::{Doc, NewTake, TICKS_PER_QUARTER, Tempo, TrackId, edit, timeline};

use super::bake_key;

const T1: TrackId = TrackId(1);

fn song() -> Doc {
    let take = NewTake {
        origin: 0,
        length: 4 * TICKS_PER_QUARTER,
        notes: Vec::new(),
        controls: Vec::new(),
    };
    let doc = Doc::new_default();
    edit::add_recording(&doc, T1, vec![take], 0).unwrap().0.doc
}

#[test]
fn the_key_is_of_the_sound_and_of_nothing_else() {
    let doc = song();
    let key = bake_key(&doc, T1).unwrap();
    assert_eq!(bake_key(&doc, T1), Some(key), "the same every time");
    assert_eq!(bake_key(&doc, TrackId(9)), None);

    // What stays live on a frozen track, and what is not the track's, is not in the key.
    let strip = StripId::Track(T1);
    let mut same = mixer::set_gain(&doc, strip, Gain::from_db(-6.0))
        .unwrap()
        .doc;
    same = edit::rename_track(&same, T1, "ベース").unwrap().doc;
    same.name = "別の曲".to_owned();
    same = mixer::add_effect(&same, StripId::Master, 1, EffectKind::Reverb)
        .unwrap()
        .doc;
    same.next_id += 100;
    assert_eq!(bake_key(&same, T1), Some(key));

    // The slots and the tempo are.
    let slot = mixer::add_effect(&doc, strip, 0, EffectKind::Reverb)
        .unwrap()
        .doc;
    assert_ne!(bake_key(&slot, T1), Some(key));
    let tempo = Tempo::from_centi(14_000).unwrap();
    let faster = timeline::set_tempo(&doc, tempo).unwrap().doc;
    assert_ne!(bake_key(&faster, T1), Some(key));
}
