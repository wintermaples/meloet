//! What a clash map renders: the bars, the tracks, and the tracks their effects listen to.

use meloet_model::effects::EffectKind as ModelEffect;
use meloet_model::{
    Doc, InstrumentRef, Language, Meter, Note, Song, StripId, TICKS_PER_QUARTER, TrackId, edit,
    mixer, timeline,
};

use crate::play::Play;
use crate::play::tests::ready;

const Q: u64 = TICKS_PER_QUARTER;
const BAR: u64 = 4 * Q;
const RATE: u32 = 48_000;

fn played(doc: &Doc, track: TrackId, start: u64, end: u64) -> Doc {
    let take = edit::NewTake {
        origin: start,
        length: end - start,
        notes: vec![Note {
            start: 0,
            length: end - start,
            key: 60,
            velocity: 100,
            from: None,
            made: meloet_model::Made::Person,
        }],
        controls: Vec::new(),
    };
    edit::add_recording(doc, track, vec![take], 0)
        .unwrap()
        .0
        .doc
}

fn new_track(doc: &mut Doc) -> TrackId {
    let (e, id) = edit::add_track(doc, None, InstrumentRef::SINE, Language::Ja).unwrap();
    *doc = e.doc;
    id
}

fn with(doc: Doc, look: impl FnOnce(&Play)) {
    let mut m = ready();
    let mut song = Song::new_default();
    song.doc = doc;
    m.play_mut().replace_song(song, false, &mut Vec::new());
    look(m.play());
}

#[test]
fn the_slices_are_the_bars_of_the_clips_whatever_the_meter() {
    let mut doc = Song::new_default().doc;
    let a = doc.tracks[0].id;
    // 4/4 for two bars, then 3/4.
    doc = timeline::add_meter_change(&doc, 2, Meter::new(3, 4).unwrap())
        .unwrap()
        .doc;
    // From the middle of bar 1 to the middle of the fourth bar (3/4 from the third).
    doc = played(&doc, a, BAR / 2, 2 * BAR + 3 * Q + Q);
    let b = new_track(&mut doc);
    doc = played(&doc, b, 0, 8 * BAR);
    with(doc, |play| {
        let plan = play.clash_plan(a, RATE).unwrap();
        let three = 3 * Q;
        assert_eq!(
            plan.edges,
            [0, BAR, 2 * BAR, 2 * BAR + three, 2 * BAR + 2 * three]
        );
        assert_eq!(
            (plan.span.start(), plan.span.end()),
            (0, 2 * BAR + 2 * three)
        );
        assert_eq!(plan.cuts.len(), 3);
        assert!(plan.cuts.windows(2).all(|w| w[0] < w[1]));
        assert_eq!(plan.partners, [b]);
    });
}

#[test]
fn a_track_an_effect_listens_to_is_rendered_too_but_not_compared() {
    let mut doc = Song::new_default().doc;
    let a = doc.tracks[0].id;
    doc = played(&doc, a, 0, 2 * BAR);
    let b = new_track(&mut doc);
    doc = played(&doc, b, 0, 2 * BAR);
    let kick = new_track(&mut doc);
    doc = played(&doc, kick, 4 * BAR, 6 * BAR);
    let other = new_track(&mut doc);
    doc = played(&doc, other, 4 * BAR, 6 * BAR);
    doc = mixer::add_effect(&doc, StripId::Track(b), 0, ModelEffect::Compressor)
        .unwrap()
        .doc;
    doc = mixer::set_key(&doc, b, 0, Some(kick)).unwrap().doc;
    with(doc, |play| {
        let plan = play.clash_plan(a, RATE).unwrap();
        assert_eq!(plan.partners, [b]);
        let ids: Vec<TrackId> = plan.doc.tracks.iter().map(|t| t.id).collect();
        assert_eq!(ids, [a, b, kick]);
        assert!(plan.doc.track(other).is_none());
    });
}

#[test]
fn a_long_song_has_two_bars_and_more_to_a_slice() {
    let mut doc = Song::new_default().doc;
    let a = doc.tracks[0].id;
    doc = played(&doc, a, 0, 1_500 * BAR);
    let b = new_track(&mut doc);
    doc = played(&doc, b, 0, 10 * BAR);
    with(doc, |play| {
        let plan = play.clash_plan(a, RATE).unwrap();
        assert_eq!(plan.edges.len(), 751);
        assert_eq!(plan.edges[1], 2 * BAR);
        assert_eq!(*plan.edges.last().unwrap(), 1_500 * BAR);
    });
}

#[test]
fn no_clip_or_nobody_with_it_means_nothing_to_render() {
    let mut doc = Song::new_default().doc;
    let a = doc.tracks[0].id;
    let b = new_track(&mut doc);
    doc = played(&doc, b, 0, 2 * BAR);
    with(doc.clone(), |play| {
        let plan = play.clash_plan(a, RATE).unwrap();
        assert!(plan.partners.is_empty() && plan.edges.is_empty());
        assert!(play.clash_plan(TrackId(99), RATE).is_none());
    });
    // In a muted folder the other track is not heard.
    doc = played(&doc, a, 0, 2 * BAR);
    let grouped = meloet_model::folders::group_tracks(&doc, &[b], Language::Ja)
        .unwrap()
        .0
        .doc;
    let folder = grouped.folders[0].id;
    let muted = meloet_model::folders::toggle_folder_mute(&grouped, folder)
        .unwrap()
        .doc;
    with(grouped, |play| {
        assert_eq!(play.clash_plan(a, RATE).unwrap().partners, [b]);
    });
    with(muted, |play| {
        assert!(play.clash_plan(a, RATE).unwrap().partners.is_empty());
    });
}

/// The level the map measures and the level the dynamic EQ's bell hears agree: a key 4 dB over
/// the threshold (10 dB under is the rule, so the threshold is moved up by 6) brings the band
/// down by 4 dB.
#[test]
fn the_duck_threshold_is_the_level_the_bell_hears() {
    use meloet_engine::EffectContext;
    use meloet_model::effects::dynamic_eq as d;

    use crate::ai::AiBandLayout;
    use crate::export::analysis::clash::{ClashAsk, clash};
    use crate::export::analysis::{Listener, bands};

    let rate = 48_000.0f32;
    let hz = 251.19f32;
    let frames = 3 * 48_000;
    let sine = |amp: f32| -> Vec<f32> {
        (0..frames)
            .map(|i| {
                (f64::from(amp)
                    * (std::f64::consts::TAU * f64::from(hz) * i as f64 / f64::from(rate)).sin())
                    as f32
            })
            .collect()
    };
    let key = sine(0.1);
    let input = sine(0.2);
    // What the map says of the chosen track (the key) in that octave.
    let octaves = bands(AiBandLayout::Octave, RATE);
    let windows: Vec<Vec<f64>> = [&key, &input]
        .iter()
        .map(|mono| {
            let mut listener = Listener::new(RATE, Some((&octaves, true)), &[]);
            let stereo: Vec<f32> = mono.iter().flat_map(|&s| [s, s]).collect();
            listener.feed(&stereo);
            listener.finish().windows
        })
        .collect();
    let windows: Vec<&[f64]> = windows.iter().map(Vec::as_slice).collect();
    let found = clash(
        &windows,
        &ClashAsk {
            chosen: 0,
            cuts: Vec::new(),
        },
        RATE,
    );
    let band = found.partners[0].bands[1];
    let threshold = super::duck_threshold(band.level_db) + 6.0;

    let mut fx = meloet_sound::effects::create(ModelEffect::DynamicEq);
    fx.prepare(rate, 1024);
    fx.set_param(d::of(0, d::FREQUENCY), band.hz as f32);
    fx.set_param(d::of(0, d::THRESHOLD), threshold as f32);
    fx.set_param(d::of(0, d::GAIN), -6.0);
    let ctx = EffectContext { tempo_bpm: 120.0 };
    let (mut l, mut r) = (input.clone(), input.clone());
    for (n, (l, r)) in l.chunks_mut(1024).zip(r.chunks_mut(1024)).enumerate() {
        let k = &key[n * 1024..n * 1024 + l.len()];
        fx.process_keyed(l, r, k, k, &ctx);
    }
    let level =
        |x: &[f32]| (x.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>() / x.len() as f64).sqrt();
    let last = frames - 48_000;
    let gain = 20.0 * (level(&l[last..]) / level(&input[last..])).log10();
    assert!((gain + 4.0).abs() < 0.5, "{gain} dB");
}
