//! 「ほかのソフトへ渡す」 in the rules of the export dialog and its run.

use std::path::PathBuf;

use meloet_protocol::{
    Command, ExportChange, ExportCheck, ExportCommand, ExportFailure, ExportFormat, ExportRange,
    ExportReplace, ExportRunView, NotesCommand, TracksCommand,
};

use crate::exporting::{ExportAsk, ExportDirs, ExportJob, ExportNews};
use crate::plugins::shown_here;
use crate::settings::{Settings, temp_dir};
use crate::state::{Effect, Input, Model};

const FOLDER: &str = "/home/me/音楽/はじめての曲（渡す用）";

fn effects(m: &mut Model, input: Input) -> Vec<Effect> {
    m.handle(input)
}

fn asks(effects: Vec<Effect>) -> Vec<ExportAsk> {
    (effects.into_iter())
        .filter_map(|e| match e {
            Effect::Export(ask) => Some(ask),
            _ => None,
        })
        .collect()
}

fn cmd(m: &mut Model, command: impl Into<Command>) -> Vec<ExportAsk> {
    asks(effects(m, Input::Command(command.into())))
}

fn news(m: &mut Model, news: ExportNews) -> Vec<ExportAsk> {
    asks(effects(m, Input::Export(news)))
}

fn set(m: &mut Model, change: ExportChange) -> Vec<ExportAsk> {
    cmd(m, Command::Export(ExportCommand::SetExport { change }))
}

fn done(job: u64) -> ExportNews {
    ExportNews::Counted {
        job,
        percent: 100,
        peak_db: Some(-6.0),
        over: 0,
        length_s: 12,
        remaining_s: Some(0),
        lufs: None,
        true_peak_db: None,
        done: true,
    }
}

/// A song with a clip on its one keys track, and a vocal track.
fn song() -> Model {
    let mut m = Model::new(Settings::default()).with_export_dirs(ExportDirs {
        home: Some(PathBuf::from("/home/me")),
        usual: Some(PathBuf::from("/home/me/音楽")),
    });
    m.handle(Input::Command(Command::Notes(NotesCommand::AddNote {
        take: None,
        start: 0,
        length: 480,
        key: 60,
        velocity: 100,
    })));
    m.handle(Input::Command(Command::Tracks(
        TracksCommand::AddVocalTrack,
    )));
    assert_eq!(m.view().song.tracks.len(), 2);
    m
}

fn the_job(asks: &[ExportAsk]) -> &ExportJob {
    match asks {
        [ExportAsk::Render(job)] => job,
        other => panic!("not one job: {other:?}"),
    }
}

#[test]
fn the_menu_opens_the_dialog_for_a_new_folder_of_every_track() {
    let mut m = song();
    // The format chosen for the other ranges stays theirs.
    cmd(&mut m, Command::Export(ExportCommand::OpenExport));
    set(
        &mut m,
        ExportChange::Format {
            format: ExportFormat::Mp3,
        },
    );
    cmd(&mut m, Command::Export(ExportCommand::CloseExport));
    let undo = m.view().song.undo_count;

    let asked = cmd(&mut m, Command::Export(ExportCommand::OpenHandoff));
    let job = the_job(&asked);
    assert!(job.per_track);
    assert_eq!(job.span.start(), 0);
    assert!(
        job.doc.master.inserts.iter().all(Option::is_none),
        "not through the master"
    );
    let id = job.id;
    let dialog = m.view().export.dialog.unwrap();
    assert_eq!(dialog.range, ExportRange::Handoff);
    assert_eq!(dialog.format, ExportFormat::Wav);
    assert_eq!(dialog.tracks, 2);
    assert_eq!(dialog.place, shown_here("~/音楽/はじめての曲（渡す用）/"));
    assert!(!dialog.can_match);
    assert!(!dialog.can_export);

    // The same renderings as 「トラックごと」: no new job either way.
    assert!(
        set(
            &mut m,
            ExportChange::Range {
                range: ExportRange::Tracks
            }
        )
        .is_empty()
    );
    assert_eq!(m.view().export.dialog.unwrap().format, ExportFormat::Mp3);
    assert!(
        set(
            &mut m,
            ExportChange::Range {
                range: ExportRange::Handoff
            }
        )
        .is_empty()
    );

    news(&mut m, done(id));
    assert!(m.view().export.dialog.unwrap().can_export);
    let asked = cmd(&mut m, Command::Export(ExportCommand::StartExport));
    let [ExportAsk::FinishInFolder { job, target, out }] = &asked[..] else {
        panic!("{asked:?}");
    };
    assert_eq!(*job, id);
    assert_eq!(target.path, PathBuf::from(FOLDER));
    assert_eq!(target.format, ExportFormat::Wav);
    assert_eq!(out.rendered_dir, "トラックの音");
    assert_eq!(out.rendered_names.len(), 2);
    assert!(out.rendered_names[0].starts_with("01 "));
    assert!(out.same_length && !out.into_files);
    let paths: Vec<&str> = out.files.iter().map(|f| f.path()).collect();
    assert!(paths.contains(&"はじめての曲.mid"));
    assert!(paths.contains(&"トラックの一覧.csv"));
    assert!(matches!(
        m.view().export.run,
        Some(ExportRunView::Running { ref file, .. }) if file.is_empty()
    ));

    let written: Vec<PathBuf> = (0..7)
        .map(|n| PathBuf::from(FOLDER).join(n.to_string()))
        .collect();
    news(
        &mut m,
        ExportNews::Finished {
            job: id,
            files: written,
            wave: Vec::new(),
        },
    );
    let run = m.view().export.run.unwrap();
    let ExportRunView::Done {
        file,
        files,
        place,
        wave,
        midi_tracks,
        ..
    } = run
    else {
        panic!("{run:?}");
    };
    assert_eq!(
        (&*file, files, &*place),
        (
            "はじめての曲（渡す用）",
            7,
            &*shown_here("~/音楽/はじめての曲（渡す用）")
        )
    );
    assert!(wave.is_empty() && midi_tracks.is_none());
    let shown = effects(
        &mut m,
        Input::Command(Command::Export(ExportCommand::ShowExported)),
    );
    assert!(shown.contains(&Effect::ShowFile(PathBuf::from(FOLDER))));
    // Nothing of it is a step.
    assert_eq!(m.view().song.undo_count, undo);
}

#[test]
fn the_folder_is_named_in_the_window_and_one_with_files_is_asked_about() {
    let mut m = song();
    let id = the_job(&cmd(&mut m, Command::Export(ExportCommand::OpenHandoff))).id;
    news(&mut m, done(id));
    assert_eq!(
        cmd(&mut m, Command::Export(ExportCommand::ChooseExportPlace)),
        [ExportAsk::PickPlace {
            folder: Some(PathBuf::from("/home/me/音楽")),
            name: "はじめての曲（渡す用）".into(),
            folder_only: false,
        }]
    );
    let root = temp_dir("handoff-rules");
    let folder = root.join("ミックス用");
    news(&mut m, ExportNews::PlacePicked(Some(folder.clone())));
    let place = m.view().export.dialog.unwrap().place;
    assert_eq!(
        place,
        format!("{}{}", folder.display(), std::path::MAIN_SEPARATOR)
    );

    // An empty folder is taken as it is.
    std::fs::create_dir(&folder).unwrap();
    let asked = cmd(&mut m, Command::Export(ExportCommand::StartExport));
    assert!(
        matches!(&asked[..], [ExportAsk::FinishInFolder { .. }]),
        "{asked:?}"
    );
    news(
        &mut m,
        ExportNews::Failed {
            job: id,
            reason: ExportFailure::CannotWrite,
        },
    );

    // One with something in it is asked about first, then written into.
    std::fs::write(folder.join("mine.txt"), "mine").unwrap();
    let id = the_job(&cmd(&mut m, Command::Export(ExportCommand::OpenHandoff))).id;
    news(&mut m, done(id));
    assert!(cmd(&mut m, Command::Export(ExportCommand::StartExport)).is_empty());
    assert_eq!(
        m.view().export.dialog.unwrap().replace,
        Some(ExportReplace {
            count: 1,
            file: "ミックス用".into()
        })
    );
    let asked = cmd(&mut m, Command::Export(ExportCommand::StartExport));
    let [ExportAsk::FinishInFolder { out, .. }] = &asked[..] else {
        panic!("{asked:?}");
    };
    assert!(out.into_files);
}

#[test]
fn a_disk_without_room_fails_the_check() {
    let mut m = song();
    let id = the_job(&cmd(&mut m, Command::Export(ExportCommand::OpenHandoff))).id;
    news(
        &mut m,
        ExportNews::Failed {
            job: id,
            reason: ExportFailure::NoRoom { need_mb: 1200 },
        },
    );
    let dialog = m.view().export.dialog.unwrap();
    assert_eq!(
        dialog.check,
        ExportCheck::Failed {
            reason: ExportFailure::NoRoom { need_mb: 1200 }
        }
    );
    assert!(!dialog.can_export);
}

#[test]
fn a_package_that_came_after_the_cancel_is_taken_away_with_its_folders() {
    let mut m = song();
    let id = the_job(&cmd(&mut m, Command::Export(ExportCommand::OpenHandoff))).id;
    news(&mut m, done(id));
    cmd(&mut m, Command::Export(ExportCommand::StartExport));
    cmd(&mut m, Command::Export(ExportCommand::CancelExport));
    let folder = PathBuf::from(FOLDER);
    let files = vec![
        folder.join("a.csv"),
        folder.join("トラックの音/01 ピアノ.wav"),
    ];
    let asked = news(
        &mut m,
        ExportNews::Finished {
            job: id,
            files: files.clone(),
            wave: Vec::new(),
        },
    );
    // The files, then their folders, deepest first: a folder goes only when it is empty.
    assert_eq!(
        asked,
        [ExportAsk::Remove {
            files: vec![
                files[0].clone(),
                files[1].clone(),
                folder.join("トラックの音"),
                folder.clone(),
            ]
        }]
    );
}
