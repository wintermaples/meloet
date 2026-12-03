//! A pack written by a job of the export (the song of [`crate::export::fixture`] with its
//! lead on a plugin, an SF2 file and an SFZ file), read back, and opened on a PC that has
//! none of them: the lead sounds from the baked sound the pack brought.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use meloet_model::{
    Doc, InstrumentRef, Kept, Language, PluginRef, Sf2Ref, SfzRef, Song, TrackId, edit,
    freeze::baked_audio_id,
};
use meloet_protocol::{
    Command, ExportFailure, ExportFormat, ExportLoudness, ExportTail, FreezeState, RecordFormat,
    SongCommand, StandInWhy, StatusMessage,
};

use super::*;
use crate::export::fixture::{Place, RATE, Run, song};
use crate::exporting::pack::{PackPlan, PackRender, render_doc, render_names};
use crate::exporting::{ExportNews, ExportTarget, Finish};
use crate::feed::EngineOp;
use crate::state::{Effect, Input};

const SURGE: &str = "vst3:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA";

fn target(path: PathBuf) -> ExportTarget {
    ExportTarget {
        path,
        format: ExportFormat::Wav,
        sample_rate: RATE,
        bits: RecordFormat::Bits32,
        loudness: ExportLoudness::AsIs,
        mp3_kbps: meloet_protocol::EXPORT_MP3_DEFAULT_KBPS,
        info: Default::default(),
    }
}

fn ended(run: &Run) -> Result<Vec<PathBuf>, ExportFailure> {
    let seen = run.until("ended", |n| {
        matches!(n, ExportNews::Finished { .. } | ExportNews::Failed { .. })
    });
    match seen.into_iter().last() {
        Some(ExportNews::Finished { files, .. }) => Ok(files),
        Some(ExportNews::Failed { reason, .. }) => Err(reason),
        other => panic!("{other:?}"),
    }
}

fn write(path: &Path, bytes: &[u8]) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
}

/// The places of the files under `dir`, with `/`, in order. Links are not followed.
fn places(dir: &Path) -> Vec<String> {
    let mut found = Vec::new();
    let mut folders = vec![PathBuf::new()];
    while let Some(at) = folders.pop() {
        let Ok(entries) = std::fs::read_dir(dir.join(&at)) else {
            continue;
        };
        for entry in entries.flatten() {
            let place = at.join(entry.file_name());
            match entry.file_type() {
                Ok(t) if t.is_dir() => folders.push(place),
                Ok(t) if t.is_file() => {
                    let parts: Vec<String> = (place.components())
                        .map(|c| c.as_os_str().to_string_lossy().into_owned())
                        .collect();
                    found.push(parts.join("/"));
                }
                _ => {}
            }
        }
    }
    found.sort();
    found
}

/// The fixture's song with its lead on Surge XT (as the song names it; the job renders the
/// fixture's own lead, as no plugin runs in a test), and a track on an SF2 file and one on an
/// SFZ file that this PC has.
fn packed_song() -> (Song, Doc, TrackId) {
    let (doc, parts) = song();
    let surge = PluginRef::new(SURGE, "Surge XT", "Surge Synth Team", "/old/Surge XT.vst3")
        .with_state(Arc::from([1u8, 2, 3]));
    let mut song = Song::new_default();
    let plugged = edit::set_instrument(&doc, parts.lead, InstrumentRef::Plugin(Arc::new(surge)));
    song.doc = plugged.unwrap().doc;
    let sf2 = InstrumentRef::Sf2(Arc::new(Sf2Ref {
        file: "Tiny.sf2".into(),
        sha256: "".into(),
        bank: 0,
        program: 0,
        name: "Piano".into(),
        kept: Kept::NONE,
    }));
    let sfz = InstrumentRef::Sfz(Arc::new(SfzRef {
        file: "Kit.sfz".into(),
        sha256: "".into(),
        name: "Kit".into(),
        kit: true,
        kept: Kept::NONE,
    }));
    for instrument in [sf2, sfz] {
        let (e, _) = edit::add_track(&song.doc, None, instrument, Language::Ja).unwrap();
        song.doc = e.doc;
    }
    (song, doc, parts.lead)
}

#[test]
fn a_made_song_is_packed_with_every_file_and_opens_from_it_on_a_pc_without_its_plugin() {
    let place = Place::new("pack-job");
    let (song, played, lead) = packed_song();
    place.files_of(&song.doc);
    // This PC's copies of the SF2 and the SFZ file.
    let library = place.root.join("sf2");
    write(&library.join("Tiny.sf2"), b"RIFF sf2");
    let kit = library.join("sfz/Kit.sfz");
    write(&kit.join("Kit.sfz"), b"<region> sample=samples/kick.wav");
    write(&kit.join("samples/kick.wav"), b"RIFF kick");
    write(
        &kit.join("meloet-sfz.json"),
        br#"{"sfz": "Kit.sfz", "sha256": "", "bytes": 40}"#,
    );

    let plan = PackPlan::new(&song, vec![lead], Vec::new(), 0);
    let span = plan.span().unwrap();
    let rendered = render_doc(&played, &plan.renders).unwrap();
    let mut job = place.job(
        1,
        &rendered,
        (span.start(), span.end()),
        ExportTail::UntilSilent,
    );
    job.per_track = true;
    let run = place.start(place.setup(job));
    run.rendered();

    let names = render_names(&plan.song, &plan.renders, Language::Ja);
    let ask = PackAsk {
        song: plan.song.clone(),
        renders: vec![PackRender {
            track: lead,
            file: names[0].clone(),
        }],
        start: span.start(),
        language: Language::Ja,
        into_files: false,
    };
    let store = place.store.clone();
    let audio = |name: &str| store.find(name);
    let sf2 = |file: &str| Some(library.join(file)).filter(|p| p.is_file());
    let sfz = |file: &str| Some(library.join("sfz").join(file)).filter(|p| p.is_dir());
    let find = Finding {
        audio: &audio,
        sf2: &sf2,
        sfz: &sfz,
    };
    let folder = place.root.join("songs/はじめての曲（箱詰め）");
    let out = folder_out(ask, &find);
    run.handle
        .finish(Finish::Folder(target(folder.clone()), Box::new(out)));
    let files = ended(&run).unwrap();

    // Every file the song needs is in the folder, and nothing else is beside it.
    let song_file = meloet_songfile::file_name_for(&song.doc.name);
    let mut wanted: Vec<String> = (song.doc.audio.iter())
        .map(|a| format!("音/{}", a.file))
        .chain([
            format!("音/{}", names[0]),
            "SF2/Tiny.sf2".to_owned(),
            "SFZ/Kit.sfz/Kit.sfz".to_owned(),
            "SFZ/Kit.sfz/meloet-sfz.json".to_owned(),
            "SFZ/Kit.sfz/samples/kick.wav".to_owned(),
            "はじめに読んでください.txt".to_owned(),
            song_file.clone(),
        ])
        .collect();
    wanted.sort();
    assert_eq!(places(&folder), wanted);
    assert_eq!(files.len(), wanted.len());
    let songs: Vec<String> = places(&place.root.join("songs"));
    assert!(
        songs
            .iter()
            .all(|p| p.starts_with("はじめての曲（箱詰め）/")),
        "{songs:?}"
    );
    assert_eq!(
        std::fs::read(folder.join("SFZ/Kit.sfz/samples/kick.wav")).unwrap(),
        b"RIFF kick"
    );

    // The song file names the baked sound, as it is in the folder, as one of a pack.
    let read = meloet_songfile::read(&folder.join(&song_file)).unwrap();
    // As the song is (lanes get new ids when a song is read).
    let instruments = |doc: &Doc| -> Vec<InstrumentRef> {
        doc.tracks.iter().map(|t| t.instrument.clone()).collect()
    };
    assert_eq!(instruments(&read.doc), instruments(&song.doc));
    let [baked] = &read.session.baked[..] else {
        panic!("{:?}", read.session.baked);
    };
    assert!(baked.insured);
    assert_eq!((baked.track, baked.start), (lead, span.start()));
    assert_eq!(baked.source.id, baked_audio_id(lead));
    assert_eq!(Some(baked.key), bake_key(&read.doc, lead));
    let wav = crate::audiofiles::wav::WavPcm::open(&folder.join("音").join(&names[0])).unwrap();
    use crate::pcm::PcmFile;
    assert_eq!(
        (wav.frames(), wav.sample_rate(), wav.channels(), wav.bits()),
        (baked.source.frames, RATE, 2, 32)
    );
    assert!(wav.frames() > 0);

    // Opened on a PC with none of the three: the lead sounds from its baked sound, not the
    // sine wave; the SF2 and the SFZ file are added from the folder.
    let mut m = crate::play::tests::ready();
    let path = folder.join(&song_file);
    m.handle(Input::Command(Command::Song(SongCommand::OpenSong)));
    m.handle(Input::SongFilePicked(Some(path.clone())));
    let effects = m.handle(Input::SongRead {
        path,
        song: Box::new(read.clone()),
        from_previous: false,
    });
    let adds: Vec<&Effect> = (effects.iter())
        .filter(|e| matches!(e, Effect::AddSf2(_) | Effect::AddSfz(_)))
        .collect();
    assert_eq!(adds.len(), 2, "{adds:?}");
    assert!(
        adds.iter()
            .any(|e| matches!(e, Effect::AddSf2(p) if *p == folder.join("SF2/Tiny.sf2")))
    );
    assert!(
        adds.iter()
            .any(|e| matches!(e, Effect::AddSfz(p) if *p == folder.join("SFZ/Kit.sfz/Kit.sfz")))
    );
    // Only the lead has a baked sound: the engine sounds one seat from one.
    let ops: Vec<&EngineOp> = (effects.iter())
        .filter_map(|e| match e {
            Effect::Engine(op) => Some(op),
            _ => None,
        })
        .collect();
    let on: Vec<usize> = (ops.iter())
        .filter_map(|op| match op {
            EngineOp::Frozen { seat, on: true } => Some(*seat),
            _ => None,
        })
        .collect();
    let clips: Vec<usize> = (ops.iter())
        .filter_map(|op| match op {
            EngineOp::Clips { seat, clips } if clips.len() == 1 => Some(*seat),
            _ => None,
        })
        .collect();
    assert_eq!(on.len(), 1, "{ops:?}");
    assert_eq!(on, clips);
    let view = m.view();
    let track = view.song.tracks.iter().find(|t| t.id == lead.0).unwrap();
    let freeze = track.freeze.unwrap();
    assert_eq!(freeze.state, FreezeState::StandIn);
    assert_eq!(freeze.stand_in, Some(StandInWhy::PluginMissing));
    assert_eq!(track.stand_in, None, "not the sine wave");
    assert_eq!(
        view.status.message,
        Some(StatusMessage::StoodIn {
            count: 1,
            why: StandInWhy::PluginMissing
        })
    );
    // Nothing of it is a step, and a save keeps the sound the pack brought.
    assert_eq!(view.song.undo_count, 0);
    let saved = meloet_songfile::decode(&meloet_songfile::encode(m.play().song())).unwrap();
    assert_eq!(saved.session.baked, read.session.baked);
}
