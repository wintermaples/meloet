//! Round 13 P2 in the export: a compressor that hears another track sounds as it does while
//! playing, in the whole song and in each file of 「トラックごと」 (the track it hears plays on
//! for it, unheard).

use meloet_model::effects::EffectKind;
use meloet_model::{StripId, TempoMap, mixer, presets};
use meloet_protocol::ExportTail;

use crate::export::fixture::{BAR, Place, RATE, song};

fn frames_of(doc: &meloet_model::Doc, start: u64, end: u64) -> usize {
    let map = TempoMap::new(&doc.timeline);
    map.frame_of(end as f64, map.seconds_at(start as f64), f64::from(RATE)) as usize
}

#[test]
fn a_track_brought_down_by_the_drums_is_so_in_its_own_file_and_the_files_add_up_to_the_song() {
    let place = Place::new("export-keys");
    let (doc, parts) = song();
    // Nothing on the master that makes the sum of the tracks another sound than the song.
    let doc = mixer::remove_effect(&doc, StripId::Master, 0).unwrap().doc;
    let lead = StripId::Track(parts.lead);
    let doc = mixer::add_effect(&doc, lead, 1, EffectKind::Compressor)
        .unwrap()
        .doc;
    let kind = EffectKind::Compressor;
    let values = presets::find(kind, "kickDuck").unwrap().values_of(kind);
    let mut keyed = doc.clone();
    for (param, value) in values.into_iter().enumerate() {
        keyed = (mixer::set_param(&keyed, lead, 1, kind, param as u32, value))
            .map_or(keyed.clone(), |e| e.doc);
    }
    let own = keyed.clone();
    let keyed = (mixer::set_key(&keyed, parts.lead, 1, Some(parts.drums)).unwrap()).doc;
    place.files_of(&keyed);
    let span = (0, 2 * BAR);
    let range = frames_of(&keyed, span.0, span.1);

    let mix = place.start(place.setup(place.job(1, &keyed, span, ExportTail::Off)));
    mix.rendered();
    let mix = mix.pass(0);

    let mut job = place.job(2, &keyed, span, ExportTail::Off);
    job.per_track = true;
    let run = place.start(place.setup(job));
    run.rendered();
    let tracks: Vec<Vec<f32>> = (0..3).map(|n| run.pass(n)).collect();
    let mut off = 0.0f32;
    for (i, &m) in mix.iter().enumerate() {
        let sum: f32 = tracks.iter().map(|t| t[i]).sum();
        off = off.max((sum - m).abs());
    }
    assert!(off < 1e-4, "the tracks add up to the song but for {off}");

    // The lead's own file is brought down where the drums hit, as in the song: it is not what
    // the same compressor makes of the lead's own sound.
    let mut job = place.job(3, &own, span, ExportTail::Off);
    job.per_track = true;
    let run = place.start(place.setup(job));
    run.rendered();
    let alone = run.pass(0);
    assert_eq!(alone.len(), 2 * range);
    let differ = (alone.iter().zip(&tracks[0])).fold(0.0f32, |m, (a, b)| m.max((a - b).abs()));
    assert!(differ > 0.01, "the key changed nothing: {differ}");
}
