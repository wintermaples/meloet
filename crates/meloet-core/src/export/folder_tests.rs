//! Round 13 P1 in the export: the tracks of a folder go through its bus, in the whole song and
//! in each file of 「トラックごと」.

use meloet_model::folders::group_tracks;
use meloet_model::{Bus, Gain, Language, StripId, mixer};
use meloet_protocol::ExportTail;

use crate::export::fixture::{BAR, Place, song};

fn peak(samples: &[f32]) -> f32 {
    samples.iter().fold(0.0f32, |m, s| m.max(s.abs()))
}

#[test]
fn the_tracks_of_a_folder_go_through_its_bus_in_the_song_and_in_their_own_files() {
    let place = Place::new("export-folders");
    let (doc, parts) = song();
    let doc = mixer::remove_effect(&doc, StripId::Master, 0).unwrap().doc;
    // What the lead sends to the returns does not go through the folder.
    let doc = mixer::set_send(&doc, parts.lead, Bus::A, Gain::SILENT).map_or(doc, |e| e.doc);
    let doc = mixer::set_send(&doc, parts.lead, Bus::B, Gain::SILENT).map_or(doc, |e| e.doc);
    let (e, folder) = group_tracks(&doc, &[parts.lead], Language::Ja).unwrap();
    let open = e.doc;
    // The bus down 12 dB: the lead is a quarter as loud, wherever it is heard.
    let down = mixer::set_gain(&open, StripId::Folder(folder), Gain::from_db(-12.0))
        .unwrap()
        .doc;
    place.files_of(&down);
    let span = (0, 2 * BAR);
    let lead_of = |n: u64, doc: &meloet_model::Doc| {
        let mut job = place.job(n, doc, span, ExportTail::Off);
        job.per_track = true;
        let run = place.start(place.setup(job));
        run.rendered();
        run.pass(0)
    };
    let full = lead_of(1, &open);
    let quiet = lead_of(2, &down);
    assert!(peak(&full) > 0.05, "the lead sounds: {}", peak(&full));
    let ratio = peak(&quiet) / peak(&full);
    assert!(
        (ratio - Gain::from_db(-12.0).linear()).abs() < 0.01,
        "{ratio}"
    );

    // The folder muted: the lead is not in the song.
    let muted = meloet_model::folders::toggle_folder_mute(&down, folder)
        .unwrap()
        .doc;
    let song_of = |n: u64, doc: &meloet_model::Doc| {
        let run = place.start(place.setup(place.job(n, doc, span, ExportTail::Off)));
        run.rendered();
        run.pass(0)
    };
    let all = song_of(3, &down);
    let without = song_of(4, &muted);
    let mut off = 0.0f32;
    for ((a, w), q) in all.iter().zip(&without).zip(&quiet) {
        off = off.max((a - w - q).abs());
    }
    assert!(
        off < 1e-4,
        "the song less the folder's track is the song with it muted: {off}"
    );
}
