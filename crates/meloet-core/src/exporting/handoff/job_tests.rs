//! A hand-off package written by a job of the export: the song of
//! [`crate::export::fixture`] rendered track by track, and the folder read back.

use std::path::{Path, PathBuf};

use meloet_model::{Doc, Language, TempoMap, sections};
use meloet_protocol::{ExportFailure, ExportFormat, ExportLoudness, ExportTail, RecordFormat};

use super::{Ask, Package, package};
use crate::export::fixture::{BAR, Place, RATE, Run, read_wav, song};
use crate::export::job::passes_bytes;
use crate::exporting::{ExportNews, ExportTarget, Finish, FolderOut, without_master};
use crate::midi::smf;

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

fn package_of(doc: &Doc) -> Package {
    package(&Ask {
        doc,
        kits: &[],
        language: Language::Ja,
        through_master: false,
        sample_rate: RATE,
        bits: RecordFormat::Bits32,
        tail: ExportTail::UntilSilent,
    })
}

fn out_of(package: &Package, into_files: bool) -> Box<FolderOut> {
    Box::new(FolderOut {
        rendered_dir: package.audio_dir.clone(),
        rendered_names: package.audio_names.clone(),
        same_length: true,
        files: package.files.clone(),
        into_files,
        pack: None,
    })
}

/// What the job said last: the files it finished, or why it failed.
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

fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = (std::fs::read_dir(dir).unwrap())
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

/// The song rendered track by track without the master, as 「ほかのソフトへ渡す」 asks.
fn rendered(place: &Place, id: u64) -> (Doc, Run) {
    let (doc, _) = song();
    let doc = without_master(&doc);
    place.files_of(&doc);
    let end = sections::last_clip_end(&doc);
    let mut job = place.job(id, &doc, (0, end), ExportTail::UntilSilent);
    job.per_track = true;
    let run = place.start(place.setup(job));
    run.rendered();
    (doc, run)
}

#[test]
fn a_made_song_gives_every_file_and_audio_of_one_length_from_the_head() {
    let place = Place::new("handoff-job");
    let (doc, run) = rendered(&place, 1);
    let package = package_of(&doc);
    let songs = place.root.join("songs");
    let folder = songs.join("はじめての曲（渡す用）");
    run.handle.finish(Finish::Folder(
        target(folder.clone()),
        out_of(&package, false),
    ));
    let mut files = ended(&run).unwrap();
    files.sort();
    let audio = folder.join(&package.audio_dir);
    let mut wanted: Vec<PathBuf> = (package.files.iter())
        .map(|f| folder.join(f.path()))
        .chain(package.audio_names.iter().map(|n| audio.join(n)))
        .collect();
    wanted.sort();
    assert_eq!(files, wanted);
    // Nothing else beside it: the work folder is gone.
    assert_eq!(names(&songs), ["はじめての曲（渡す用）"]);

    // Every track's audio starts at the head and they are all as long as the longest.
    let map = TempoMap::new(&doc.timeline);
    let range = map.frame_of(sections::last_clip_end(&doc) as f64, 0.0, f64::from(RATE));
    let tracks: Vec<Vec<f32>> = (package.audio_names.iter())
        .map(|n| read_wav(&audio.join(n)))
        .collect();
    assert_eq!(tracks.len(), doc.tracks.len());
    let length = tracks[0].len();
    assert!(tracks.iter().all(|t| t.len() == length));
    assert!(
        length as u64 / 2 > range,
        "the tail rings on after the song"
    );
    let loud = |t: &[f32], from: u64, to: u64| {
        t[from as usize * 2..to as usize * 2]
            .iter()
            .any(|s| s.abs() > 1e-3)
    };
    // The drums play from the first beat; the vocals start in bar 2.
    let bar = map.frame_of(BAR as f64, 0.0, f64::from(RATE));
    assert!(loud(&tracks[1], 0, bar / 8));
    assert!(!loud(&tracks[2], 0, bar - 100));
    assert!(loud(&tracks[2], bar, 2 * bar));
    // A track whose sound ended first is filled with silence to the end.
    let silent_end = |t: &[f32]| t[t.len() - 2 * 4_800..].iter().all(|s| *s == 0.0);
    assert!(tracks.iter().any(|t| silent_end(t)));

    // The MIDI of the folder has the song's tempo map.
    let midi = std::fs::read(folder.join("はじめての曲.mid")).unwrap();
    let read = smf::read(&midi).unwrap();
    let tempos = &read.tracks[0].tempos;
    for bar in 0..=6 {
        let tick = bar * BAR;
        let mut seconds = 0.0;
        for (i, &(at, us)) in tempos.iter().enumerate() {
            let next = tempos.get(i + 1).map_or(u64::MAX, |t| t.0).min(tick);
            if next > at {
                seconds += (next - at) as f64 / f64::from(read.division) * f64::from(us) / 1e6;
            }
        }
        let song = map.seconds_at(tick as f64);
        assert!(
            (song - seconds).abs() < 0.002,
            "bar {bar}: {song} and {seconds}"
        );
    }
}

#[test]
fn a_folder_with_files_is_written_into_only_when_asked() {
    let place = Place::new("handoff-there");
    let folder = place.root.join("渡す");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("mine.txt"), "mine").unwrap();

    let (doc, run) = rendered(&place, 1);
    let package = package_of(&doc);
    run.handle.finish(Finish::Folder(
        target(folder.clone()),
        out_of(&package, false),
    ));
    assert_eq!(ended(&run), Err(ExportFailure::CannotWrite));
    assert_eq!(names(&folder), ["mine.txt"]);
    assert_eq!(
        names(&place.root)
            .iter()
            .filter(|n| n.starts_with('.'))
            .count(),
        0
    );

    let (_, run) = rendered(&place, 2);
    run.handle.finish(Finish::Folder(
        target(folder.clone()),
        out_of(&package, true),
    ));
    let files = ended(&run).unwrap();
    assert_eq!(files.len(), package.files.len() + package.audio_names.len());
    assert!(names(&folder).contains(&"mine.txt".to_owned()));
    assert!(names(&folder).contains(&"トラックの一覧.csv".to_owned()));
}

#[test]
fn the_room_for_the_renderings_is_known_before_they_are_made() {
    let place = Place::new("handoff-room");
    let (doc, _) = song();
    let end = sections::last_clip_end(&doc);
    let mut job = place.job(1, &doc, (0, end), ExportTail::UntilSilent);
    let map = TempoMap::new(&doc.timeline);
    let range = map.frame_of(end as f64, 0.0, f64::from(RATE));
    assert_eq!(passes_bytes(&job), range * 8 + 44);
    job.per_track = true;
    assert_eq!(passes_bytes(&job), 3 * (range * 8 + 44));
}
