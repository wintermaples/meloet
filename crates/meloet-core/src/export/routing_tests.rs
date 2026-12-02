//! Round 14 M1 in the export: the returns after B, the sends taken before the fader and the
//! buses that go into other buses sound in a file as they do when the song plays, in the
//! whole song and in each file of 「トラックごと」.

use meloet_model::folders::group_tracks;
use meloet_model::{Bus, Doc, Gain, Language, OutTo, StripId, mixer};
use meloet_protocol::ExportTail;

use crate::export::fixture::{BAR, Place, song};

fn peak(samples: &[f32]) -> f32 {
    samples.iter().fold(0.0f32, |m, s| m.max(s.abs()))
}

fn apart(a: &[f32], b: &[f32]) -> f32 {
    assert_eq!(a.len(), b.len());
    (a.iter().zip(b)).fold(0.0f32, |m, (a, b)| m.max((a - b).abs()))
}

#[test]
fn a_send_before_the_fader_to_a_new_return_is_the_track_itself() {
    let place = Place::new("export-sends-pre");
    let (doc, parts) = song();
    let doc = mixer::remove_effect(&doc, StripId::Master, 0).unwrap().doc;
    let doc = mixer::set_send(&doc, parts.drums, Bus::A, Gain::SILENT).map_or(doc, |e| e.doc);
    let doc = mixer::set_send(&doc, parts.drums, Bus::B, Gain::SILENT).map_or(doc, |e| e.doc);
    // Return C, an empty strip: what is sent to it comes back as it is.
    let (e, bus) = mixer::add_return(&doc).unwrap();
    assert_eq!(bus, Bus::C);
    // In the middle: a send before the fader is before the pan too.
    let drums = StripId::Track(parts.drums);
    let plain = mixer::set_pan(&e.doc, drums, meloet_model::Pan::CENTER)
        .unwrap()
        .doc;
    // The drums' fader all the way down, and all of it sent from before the fader.
    let sent = mixer::set_send(&plain, parts.drums, Bus::C, Gain::UNITY)
        .unwrap()
        .doc;
    let sent = mixer::set_send_pre(&sent, parts.drums, Bus::C, true)
        .unwrap()
        .doc;
    let pre = mixer::set_gain(&sent, drums, Gain::SILENT).unwrap().doc;
    // The same send after the fader gives nothing.
    let post = mixer::set_send_pre(&pre, parts.drums, Bus::C, false)
        .unwrap()
        .doc;
    place.files_of(&plain);
    let span = (0, 2 * BAR);
    let song_of = |n: u64, doc: &Doc| {
        let run = place.start(place.setup(place.job(n, doc, span, ExportTail::Off)));
        run.rendered();
        run.pass(0)
    };
    let (with_drums, by_send, without) = (song_of(1, &plain), song_of(2, &pre), song_of(3, &post));
    assert!(apart(&with_drums, &without) > 0.05, "the drums are heard");
    let off = apart(&with_drums, &by_send);
    assert!(off < 1e-4, "through the send before the fader: {off}");
}

#[test]
fn a_bus_into_another_bus_is_heard_in_the_song_and_in_each_tracks_file() {
    let place = Place::new("export-bus-chain");
    let (doc, parts) = song();
    let doc = mixer::remove_effect(&doc, StripId::Master, 0).unwrap().doc;
    let doc = mixer::set_send(&doc, parts.lead, Bus::A, Gain::SILENT).map_or(doc, |e| e.doc);
    let doc = mixer::set_send(&doc, parts.lead, Bus::B, Gain::SILENT).map_or(doc, |e| e.doc);
    let (e, inner) = group_tracks(&doc, &[parts.lead], Language::Ja).unwrap();
    let (e, outer) = group_tracks(&e.doc, &[parts.drums], Language::Ja).unwrap();
    let open = e.doc;
    // The lead's bus into the drums' bus, and that one 12 dB down: both are a quarter as
    // loud.
    let chained = mixer::set_folder_output(&open, inner, OutTo::Folder(outer))
        .unwrap()
        .doc;
    let down = mixer::set_gain(&chained, StripId::Folder(outer), Gain::from_db(-12.0))
        .unwrap()
        .doc;
    // Only the drums' own bus down: the lead, not chained, stays as loud as it was.
    let apart_down = mixer::set_gain(&open, StripId::Folder(outer), Gain::from_db(-12.0))
        .unwrap()
        .doc;
    place.files_of(&down);
    let span = (0, 2 * BAR);
    let lead_of = |n: u64, doc: &Doc| {
        let mut job = place.job(n, doc, span, ExportTail::Off);
        job.per_track = true;
        let run = place.start(place.setup(job));
        run.rendered();
        run.pass(0)
    };
    let full = lead_of(1, &open);
    let quiet = lead_of(2, &down);
    let same = lead_of(3, &apart_down);
    assert!(peak(&full) > 0.05, "the lead sounds: {}", peak(&full));
    let quarter = Gain::from_db(-12.0).linear();
    let ratio = peak(&quiet) / peak(&full);
    assert!((ratio - quarter).abs() < 0.01, "{ratio}");
    assert!(apart(&full, &same) < 1e-4);
    // A track of no folder sent into the chain by hand goes the same way.
    let by_hand = mixer::set_track_output(&apart_down, parts.lead, OutTo::Folder(outer))
        .unwrap()
        .doc;
    let ratio = peak(&lead_of(4, &by_hand)) / peak(&full);
    assert!((ratio - quarter).abs() < 0.01, "{ratio}");
}
