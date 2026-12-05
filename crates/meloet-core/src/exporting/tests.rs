//! The dialog 「書き出し」 and the run, through the whole of the rules.

use std::path::PathBuf;

use meloet_protocol::{
    Command, EXPORT_WAVE_BARS, ExportChange, ExportCheck, ExportCommand, ExportFailure,
    ExportFormat, ExportLoudness, ExportRange, ExportRunView, ExportSolo, ExportTail, ExportView,
    MixerCommand, NotesCommand, RecordFormat, StatusMessage, TickSpan, TrackRef, TracksCommand,
    TransportCommand,
};

use super::{ExportAsk, ExportDirs, ExportJob, ExportNews, ExportTarget};
use crate::plugins::shown_here;
use crate::settings::Settings;
use crate::state::{Effect, Input, Model};

const BAR: u64 = 4 * 1920;

fn cmd(m: &mut Model, command: impl Into<Command>) -> Vec<ExportAsk> {
    asks(m.handle(Input::Command(command.into())))
}

fn news(m: &mut Model, news: ExportNews) -> Vec<ExportAsk> {
    asks(m.handle(Input::Export(news)))
}

fn asks(effects: Vec<Effect>) -> Vec<ExportAsk> {
    (effects.into_iter())
        .filter_map(|e| match e {
            Effect::Export(ask) => Some(ask),
            _ => None,
        })
        .collect()
}

fn set(m: &mut Model, change: ExportChange) -> Vec<ExportAsk> {
    cmd(m, Command::Export(ExportCommand::SetExport { change }))
}

/// A song with one clip of four bars on its first track, and nowhere to save it yet.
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
    assert_eq!(m.view().song.tracks[0].clips.len(), 1);
    m
}

fn export(m: &Model) -> ExportView {
    m.view().export
}

fn the_job(asks: &[ExportAsk]) -> &ExportJob {
    match asks {
        [ExportAsk::Render(job)] => job,
        other => panic!("not one job: {other:?}"),
    }
}

fn counted(job: u64, percent: u8, peak_db: Option<f32>, done: bool) -> ExportNews {
    ExportNews::Counted {
        job,
        percent,
        peak_db,
        // One place for a peak over 0 dB; the counting itself is tried in `job/tests.rs`.
        over: u32::from(peak_db.is_some_and(|db| db > 0.0)),
        length_s: 10,
        remaining_s: (!done).then_some(4),
        lufs: None,
        true_peak_db: None,
        done,
    }
}

#[test]
fn opening_the_dialog_starts_the_check_and_closing_it_throws_the_job_away() {
    let mut m = song();
    assert_eq!(export(&m), ExportView::default());
    let asked = cmd(&mut m, Command::Export(ExportCommand::OpenExport));
    let job = the_job(&asked);
    assert_eq!((job.span.start(), job.span.end()), (0, 4 * BAR));
    assert!(!job.per_track && !job.realtime);
    assert_eq!(job.tail, ExportTail::UntilSilent);
    assert_eq!(job.sample_rate, 48_000);
    assert_eq!(job.doc.tracks[0].clips.len(), 1);
    let id = job.id;

    let dialog = export(&m).dialog.unwrap();
    assert_eq!(dialog.range, ExportRange::Song);
    assert_eq!(dialog.loop_range, None);
    assert_eq!(dialog.tracks, 1);
    assert_eq!(
        dialog.span,
        TickSpan {
            start: 0,
            end: 4 * BAR
        }
    );
    assert_eq!(dialog.formats, ExportFormat::ALL);
    let name = m.view().song.name;
    assert_eq!(dialog.place, shown_here(&format!("~/音楽/{name}.wav")));
    assert_eq!(dialog.check, ExportCheck::Waiting);
    assert!(dialog.stopped_plugins.is_empty());
    assert_eq!(
        (dialog.sample_rate, dialog.bits),
        (48_000, RecordFormat::Bits24)
    );
    assert!(dialog.sample_rate_choices.contains(&44_100));
    assert_eq!(dialog.bits_choices, RecordFormat::ALL);
    assert!(!dialog.advanced_open && !dialog.realtime && !dialog.realtime_forced);
    assert!(!dialog.can_export);
    assert_eq!(
        m.view().status.message,
        Some(StatusMessage::ExportDialogOpen)
    );
    // The song did not change.
    assert_eq!(m.view().song.undo_count, 1);

    // A second open does nothing.
    assert!(cmd(&mut m, Command::Export(ExportCommand::OpenExport)).is_empty());

    assert!(news(&mut m, counted(id, 38, Some(-3.5), false)).is_empty());
    let dialog = export(&m).dialog.unwrap();
    assert_eq!(
        dialog.check,
        ExportCheck::Counting {
            percent: 38,
            peak_db: Some(-3.5),
            clips: false,
            over: 0,
            lufs: None,
            true_peak_db: None,
        }
    );
    assert!(dialog.can_export);

    assert_eq!(
        cmd(&mut m, Command::Export(ExportCommand::CloseExport)),
        [ExportAsk::Drop { job: id }]
    );
    assert_eq!(export(&m), ExportView::default());
    // News of a job that is gone changes nothing.
    news(&mut m, counted(id, 100, Some(-0.5), true));
    assert_eq!(export(&m), ExportView::default());
    assert_eq!(m.view().song.undo_count, 1);
}

#[test]
fn only_what_changes_the_audio_starts_the_check_anew() {
    let mut m = song();
    let first = the_job(&cmd(&mut m, Command::Export(ExportCommand::OpenExport))).id;
    news(&mut m, counted(first, 100, Some(0.5), true));
    let check = |m: &Model| export(m).dialog.unwrap().check;
    assert_eq!(
        check(&m),
        ExportCheck::Done {
            peak_db: Some(0.5),
            clips: true,
            over: 1,
            lufs: None,
            true_peak_db: None,
        }
    );

    // The last step of the export: the job stays, and floats do not clip.
    assert!(
        set(
            &mut m,
            ExportChange::Bits {
                bits: RecordFormat::Bits32
            }
        )
        .is_empty()
    );
    assert_eq!(
        check(&m),
        ExportCheck::Done {
            peak_db: Some(0.5),
            clips: false,
            over: 1,
            lufs: None,
            true_peak_db: None,
        }
    );
    // A flac file holds no floats: back to 24 bits, and the name follows the format.
    assert!(
        set(
            &mut m,
            ExportChange::Format {
                format: ExportFormat::Flac
            }
        )
        .is_empty()
    );
    let dialog = export(&m).dialog.unwrap();
    assert_eq!(dialog.bits, RecordFormat::Bits24);
    assert_eq!(
        dialog.bits_choices,
        [RecordFormat::Bits16, RecordFormat::Bits24]
    );
    assert!(dialog.place.ends_with(".flac"));
    assert!(matches!(
        dialog.check,
        ExportCheck::Done { clips: true, .. }
    ));
    assert!(
        set(
            &mut m,
            ExportChange::Bits {
                bits: RecordFormat::Bits32
            }
        )
        .is_empty()
    );
    assert_eq!(export(&m).dialog.unwrap().bits, RecordFormat::Bits24);
    assert!(set(&mut m, ExportChange::SampleRate { hz: 44_100 }).is_empty());
    assert!(set(&mut m, ExportChange::SampleRate { hz: 12_345 }).is_empty());
    assert_eq!(export(&m).dialog.unwrap().sample_rate, 44_100);
    assert!(set(&mut m, ExportChange::AdvancedOpen { open: true }).is_empty());
    assert!(export(&m).dialog.unwrap().advanced_open);

    // The tail, the speed and the range make other audio: a new job each time.
    let asked = set(
        &mut m,
        ExportChange::Tail {
            tail: ExportTail::Off,
        },
    );
    let [ExportAsk::Drop { job }, ExportAsk::Render(second)] = &asked[..] else {
        panic!("{asked:?}");
    };
    assert_eq!(*job, first);
    assert_eq!(second.tail, ExportTail::Off);
    assert_eq!(check(&m), ExportCheck::Waiting);
    let asked = set(&mut m, ExportChange::Realtime { on: true });
    let [ExportAsk::Drop { .. }, ExportAsk::Render(third)] = &asked[..] else {
        panic!("{asked:?}");
    };
    assert!(third.realtime);
    let asked = set(
        &mut m,
        ExportChange::Range {
            range: ExportRange::Tracks,
        },
    );
    let [ExportAsk::Drop { .. }, ExportAsk::Render(fourth)] = &asked[..] else {
        panic!("{asked:?}");
    };
    assert!(fourth.per_track);
    let dialog = export(&m).dialog.unwrap();
    assert_eq!(dialog.range, ExportRange::Tracks);
    assert_eq!(dialog.place, shown_here("~/音楽/"));

    // There is no loop: the choice does nothing.
    assert!(
        set(
            &mut m,
            ExportChange::Range {
                range: ExportRange::Loop
            }
        )
        .is_empty()
    );
    assert_eq!(export(&m).dialog.unwrap().range, ExportRange::Tracks);

    // What was chosen is there again the next time.
    cmd(&mut m, Command::Export(ExportCommand::CloseExport));
    cmd(&mut m, Command::Export(ExportCommand::OpenExport));
    let dialog = export(&m).dialog.unwrap();
    assert_eq!(dialog.range, ExportRange::Tracks);
    assert_eq!(dialog.format, ExportFormat::Flac);
    assert_eq!(dialog.sample_rate, 44_100);
    assert_eq!(dialog.tail, ExportTail::Off);
    assert!(dialog.realtime && dialog.advanced_open);
}

#[test]
fn the_loop_is_a_range_once_the_song_has_one() {
    let mut m = song();
    m.handle(Input::Command(Command::Transport(
        TransportCommand::SetLoop {
            from_bar: 2,
            to_bar: 3,
        },
    )));
    let looped = m.view().song.loop_range.unwrap();
    cmd(&mut m, Command::Export(ExportCommand::OpenExport));
    assert_eq!(export(&m).dialog.unwrap().loop_range, Some(looped));
    let asked = set(
        &mut m,
        ExportChange::Range {
            range: ExportRange::Loop,
        },
    );
    let [ExportAsk::Drop { .. }, ExportAsk::Render(job)] = &asked[..] else {
        panic!("{asked:?}");
    };
    assert_eq!(
        (job.span.start(), job.span.end()),
        (looped.start, looped.end)
    );
    assert_eq!(export(&m).dialog.unwrap().span, looped);
}

#[test]
fn the_place_is_chosen_in_the_pcs_window() {
    let mut m = song();
    cmd(&mut m, Command::Export(ExportCommand::OpenExport));
    let name = m.view().song.name;
    let asked = cmd(&mut m, Command::Export(ExportCommand::ChooseExportPlace));
    assert_eq!(
        asked,
        [ExportAsk::PickPlace {
            folder: Some(PathBuf::from("/home/me/音楽")),
            name: format!("{name}.wav"),
            folder_only: false,
        }]
    );
    // The window is up: a second press asks for no second one.
    assert!(cmd(&mut m, Command::Export(ExportCommand::ChooseExportPlace)).is_empty());
    // Put away: nothing changes, and it can be asked for again.
    news(&mut m, ExportNews::PlacePicked(None));
    assert_eq!(
        export(&m).dialog.unwrap().place,
        shown_here(&format!("~/音楽/{name}.wav"))
    );
    assert_eq!(
        cmd(&mut m, Command::Export(ExportCommand::ChooseExportPlace)).len(),
        1
    );
    let picked = PathBuf::from("/home/me/デスクトップ/できた.wav");
    assert!(news(&mut m, ExportNews::PlacePicked(Some(picked))).is_empty());
    assert_eq!(
        export(&m).dialog.unwrap().place,
        shown_here("~/デスクトップ/できた.wav")
    );
    // The ending is the format's, whatever was typed.
    set(
        &mut m,
        ExportChange::Format {
            format: ExportFormat::Flac,
        },
    );
    assert_eq!(
        export(&m).dialog.unwrap().place,
        shown_here("~/デスクトップ/できた.flac")
    );
}

#[test]
fn a_name_typed_keeps_its_dots_and_only_the_formats_ending_is_taken_off() {
    let mut m = song();
    cmd(&mut m, Command::Export(ExportCommand::OpenExport));
    let mut pick = |typed: &str| {
        assert_eq!(
            cmd(&mut m, Command::Export(ExportCommand::ChooseExportPlace)).len(),
            1
        );
        let picked = PathBuf::from("/home/me/デスクトップ").join(typed);
        assert!(news(&mut m, ExportNews::PlacePicked(Some(picked))).is_empty());
        export(&m).dialog.unwrap().place
    };
    assert_eq!(
        pick("デモ v1.2"),
        shown_here("~/デスクトップ/デモ v1.2.wav")
    );
    assert_eq!(
        pick("Mix 2026.11.25.WAV"),
        shown_here("~/デスクトップ/Mix 2026.11.25.wav")
    );
    assert_eq!(
        pick("できた.flac"),
        shown_here("~/デスクトップ/できた.flac.wav")
    );
}

#[test]
fn the_window_comes_again_to_ask_about_the_file_really_written() {
    let dir = crate::settings::temp_dir("export-ask-again");
    std::fs::write(dir.join("デモ v1.2.wav"), b"").unwrap();
    let mut m = song();
    cmd(&mut m, Command::Export(ExportCommand::OpenExport));
    let first = export(&m).dialog.unwrap().place;
    let again = ExportAsk::PickPlace {
        folder: Some(dir.clone()),
        name: "デモ v1.2.wav".into(),
        folder_only: false,
    };
    // The window asked about 「デモ v1.2」 and 「デモ v1.2.WAV」, which are not there.
    for typed in ["デモ v1.2", "デモ v1.2.WAV"] {
        cmd(&mut m, Command::Export(ExportCommand::ChooseExportPlace));
        let asked = news(&mut m, ExportNews::PlacePicked(Some(dir.join(typed))));
        assert_eq!(asked, std::slice::from_ref(&again), "{typed}");
        assert_eq!(export(&m).dialog.unwrap().place, first, "not taken yet");
        assert!(
            cmd(&mut m, Command::Export(ExportCommand::ChooseExportPlace)).is_empty(),
            "shown"
        );
        assert!(news(&mut m, ExportNews::PlacePicked(None)).is_empty());
        assert_eq!(export(&m).dialog.unwrap().place, first, "put away");
    }
    cmd(&mut m, Command::Export(ExportCommand::ChooseExportPlace));
    news(&mut m, ExportNews::PlacePicked(Some(dir.join("デモ v1.2"))));
    let file = dir.join("デモ v1.2.wav");
    assert!(news(&mut m, ExportNews::PlacePicked(Some(file.clone()))).is_empty());
    assert_eq!(
        export(&m).dialog.unwrap().place,
        file.to_string_lossy(),
        "asked about it"
    );
}

#[test]
fn an_export_runs_in_the_status_line_and_ends() {
    let mut m = song();
    let job = the_job(&cmd(&mut m, Command::Export(ExportCommand::OpenExport))).id;
    // Nothing is known of the job yet.
    assert!(cmd(&mut m, Command::Export(ExportCommand::StartExport)).is_empty());
    assert!(export(&m).dialog.is_some());

    news(&mut m, counted(job, 40, Some(-6.0), false));
    let name = m.view().song.name;
    let path = PathBuf::from(format!("/home/me/音楽/{name}.wav"));
    assert_eq!(
        cmd(&mut m, Command::Export(ExportCommand::StartExport)),
        [ExportAsk::Finish {
            job,
            target: ExportTarget {
                path: path.clone(),
                format: ExportFormat::Wav,
                sample_rate: 48_000,
                bits: RecordFormat::Bits24,
                loudness: ExportLoudness::AsIs,
                mp3_kbps: meloet_protocol::EXPORT_MP3_DEFAULT_KBPS,
                info: meloet_export::info::SongInfo {
                    title: name.clone(),
                    ..Default::default()
                },
            },
        }]
    );
    let running = |percent: u8, remaining_s: Option<u32>, forced: bool| ExportView {
        dialog: None,
        run: Some(ExportRunView::Running {
            percent,
            file: format!("{name}.wav"),
            remaining_s,
            realtime: forced,
            realtime_forced: forced,
            length_s: 10,
        }),
    };
    assert_eq!(export(&m), running(40, Some(4), false));
    assert_ne!(
        m.view().status.message,
        Some(StatusMessage::ExportDialogOpen)
    );
    // While it runs the dialog does not open, and the keys and the song go on.
    assert!(cmd(&mut m, Command::Export(ExportCommand::OpenExport)).is_empty());
    assert_eq!(export(&m), running(40, Some(4), false));

    news(&mut m, ExportNews::MustBeRealtime { job });
    news(&mut m, counted(job, 100, Some(-6.0), true));
    assert_eq!(export(&m), running(99, None, true));

    news(
        &mut m,
        ExportNews::Finished {
            job,
            files: vec![path.clone()],
            wave: vec![7; EXPORT_WAVE_BARS],
        },
    );
    let done = ExportView {
        dialog: None,
        run: Some(ExportRunView::Done {
            mp3_kbps: None,
            file: format!("{name}.wav"),
            files: 1,
            place: shown_here(&format!("~/音楽/{name}.wav")),
            length_s: 10,
            sample_rate: 48_000,
            bits: RecordFormat::Bits24,
            wave: vec![7; EXPORT_WAVE_BARS],
            lufs: None,
            true_peak_db: None,
            midi_tracks: None,
        }),
    };
    assert_eq!(export(&m), done);

    // 「フォルダをひらく」 shows the file and leaves the line and the dialog 「書き出しました」.
    let effects = m.handle(Input::Command(Command::Export(ExportCommand::ShowExported)));
    assert_eq!(effects, [Effect::ShowFile(path.clone())]);
    assert_eq!(export(&m), done);
    // 「PC のプレーヤーで聞く」 opens the file and leaves them too.
    let effects = m.handle(Input::Command(Command::Export(ExportCommand::PlayExported)));
    assert_eq!(effects, [Effect::OpenFile(path.clone())]);
    assert_eq!(export(&m), done);
    // The next thing the person does puts the line away.
    m.handle(Input::Command(Command::Transport(
        TransportCommand::ToggleMetronome,
    )));
    assert_eq!(export(&m), ExportView::default());
    assert!(
        m.handle(Input::Command(Command::Export(ExportCommand::ShowExported)))
            .is_empty()
    );
    assert!(
        m.handle(Input::Command(Command::Export(ExportCommand::PlayExported)))
            .is_empty()
    );
}

#[test]
fn the_dialog_of_a_finished_export_closes_with_close_export() {
    let mut m = song();
    let job = the_job(&cmd(&mut m, Command::Export(ExportCommand::OpenExport))).id;
    news(&mut m, counted(job, 100, Some(-6.0), true));
    cmd(&mut m, Command::Export(ExportCommand::StartExport));
    news(
        &mut m,
        ExportNews::Finished {
            job,
            files: vec![PathBuf::from("/home/me/音楽/a.wav")],
            wave: vec![0; EXPORT_WAVE_BARS],
        },
    );
    assert!(matches!(export(&m).run, Some(ExportRunView::Done { .. })));
    // 「閉じる」 and Esc: the export dialog is not open, so nothing else happens.
    assert!(cmd(&mut m, Command::Export(ExportCommand::CloseExport)).is_empty());
    assert_eq!(export(&m), ExportView::default());
}

#[test]
fn a_chosen_real_time_export_is_not_said_to_be_a_plugins() {
    let mut m = song();
    cmd(&mut m, Command::Export(ExportCommand::OpenExport));
    let asked = set(&mut m, ExportChange::Realtime { on: true });
    let [ExportAsk::Drop { .. }, ExportAsk::Render(job)] = &asked[..] else {
        panic!("{asked:?}");
    };
    let job = job.id;
    news(&mut m, counted(job, 100, Some(-6.0), true));
    cmd(&mut m, Command::Export(ExportCommand::StartExport));
    let said = |m: &Model| match export(m).run {
        Some(ExportRunView::Running {
            realtime,
            realtime_forced,
            ..
        }) => (realtime, realtime_forced),
        other => panic!("{other:?}"),
    };
    assert_eq!(said(&m), (true, false));
    news(&mut m, ExportNews::MustBeRealtime { job });
    assert_eq!(said(&m), (true, true));
}

#[test]
fn an_export_is_cancelled_or_fails() {
    let mut m = song();
    let job = the_job(&cmd(&mut m, Command::Export(ExportCommand::OpenExport))).id;
    news(&mut m, counted(job, 100, None, true));
    assert_eq!(
        export(&m).dialog.unwrap().check,
        ExportCheck::Done {
            peak_db: None,
            clips: false,
            over: 0,
            lufs: None,
            true_peak_db: None,
        }
    );
    cmd(&mut m, Command::Export(ExportCommand::StartExport));
    assert_eq!(
        cmd(&mut m, Command::Export(ExportCommand::CancelExport)),
        [ExportAsk::Drop { job }]
    );
    assert_eq!(export(&m).run, Some(ExportRunView::Cancelled));
    // What the worker still says of the job is not heard.
    news(
        &mut m,
        ExportNews::Finished {
            job,
            files: vec![PathBuf::from("/home/me/音楽/a.wav")],
            wave: vec![0; EXPORT_WAVE_BARS],
        },
    );
    assert_eq!(export(&m).run, Some(ExportRunView::Cancelled));
    assert!(cmd(&mut m, Command::Export(ExportCommand::CancelExport)).is_empty());

    // The check fails: the dialog says so and cannot export.
    let job = the_job(&cmd(&mut m, Command::Export(ExportCommand::OpenExport))).id;
    assert_eq!(export(&m).run, None);
    let plugin = ExportFailure::Plugin {
        name: "Surge XT".into(),
    };
    news(
        &mut m,
        ExportNews::Failed {
            job,
            reason: plugin.clone(),
        },
    );
    let dialog = export(&m).dialog.unwrap();
    assert_eq!(dialog.check, ExportCheck::Failed { reason: plugin });
    assert!(!dialog.can_export);
    assert!(cmd(&mut m, Command::Export(ExportCommand::StartExport)).is_empty());
    assert!(export(&m).dialog.is_some());

    // The run fails.
    cmd(&mut m, Command::Export(ExportCommand::CloseExport));
    let job = the_job(&cmd(&mut m, Command::Export(ExportCommand::OpenExport))).id;
    news(&mut m, counted(job, 10, Some(-12.0), false));
    cmd(&mut m, Command::Export(ExportCommand::StartExport));
    news(
        &mut m,
        ExportNews::Failed {
            job,
            reason: ExportFailure::CannotWrite,
        },
    );
    assert_eq!(
        export(&m).run,
        Some(ExportRunView::Failed {
            reason: ExportFailure::CannotWrite
        })
    );
}

#[test]
fn an_empty_song_has_nothing_to_export() {
    let mut m = Model::new(Settings::default());
    assert!(cmd(&mut m, Command::Export(ExportCommand::OpenExport)).is_empty());
    let dialog = export(&m).dialog.unwrap();
    assert_eq!(dialog.span, TickSpan { start: 0, end: 0 });
    assert_eq!(dialog.check, ExportCheck::Waiting);
    assert!(!dialog.can_export);
    assert!(cmd(&mut m, Command::Export(ExportCommand::StartExport)).is_empty());
    assert!(cmd(&mut m, Command::Export(ExportCommand::CloseExport)).is_empty());
    assert_eq!(export(&m), ExportView::default());
}

/// The keyboard's fader passes the level of the selected track, goes down and rests: one
/// step. Returns what the export was asked meanwhile.
fn fader_step(m: &mut Model, from_us: u64) -> Vec<ExportAsk> {
    let steps = m.play().undo_count();
    let mut asked = Vec::new();
    for (t, value) in [(0u64, 100u8), (10, 103), (20, 40)] {
        m.set_now(from_us + t, None);
        asked.extend(asks(m.handle(Input::KeyboardFader { value })));
    }
    m.set_now(from_us + 20 + 500_000, None);
    asked.extend(asks(m.handle(Input::Tick)));
    assert_eq!(m.play().undo_count(), steps + 1, "the fader made a step");
    asked
}

#[test]
fn a_step_while_the_dialog_is_open_starts_the_check_anew_and_is_in_the_file() {
    let mut m = song();
    let opened = cmd(&mut m, Command::Export(ExportCommand::OpenExport));
    let first = the_job(&opened).clone();
    news(&mut m, counted(first.id, 100, Some(-6.0), true));

    let asked = fader_step(&mut m, 0);
    assert!(export(&m).dialog.is_some(), "the dialog is still open");
    let [ExportAsk::Drop { job: dropped }, ExportAsk::Render(second)] = &asked[..] else {
        panic!("the job of the song before goes, one of the song now comes: {asked:?}");
    };
    assert_eq!(*dropped, first.id);
    assert_ne!(second.id, first.id);
    assert_eq!(*second.doc, m.play().song().doc);
    assert_eq!(export(&m).dialog.unwrap().check, ExportCheck::Waiting);

    // Not before the new job is known of.
    assert!(cmd(&mut m, Command::Export(ExportCommand::StartExport)).is_empty());
    news(&mut m, counted(second.id, 100, Some(-9.0), true));
    let started = cmd(&mut m, Command::Export(ExportCommand::StartExport));
    assert!(
        matches!(&started[..], [ExportAsk::Finish { job, .. }] if *job == second.id),
        "{started:?}"
    );
}

#[test]
fn the_level_of_the_fader_not_yet_a_step_is_in_what_the_dialog_checks_and_writes() {
    // Opening: the level is a step first, and the first job is of the song with it.
    let mut m = song();
    for (t, value) in [(0u64, 100u8), (10, 103), (20, 40)] {
        m.set_now(t, None);
        m.handle(Input::KeyboardFader { value });
    }
    let opened = cmd(&mut m, Command::Export(ExportCommand::OpenExport));
    assert_eq!(m.play().undo_count(), 2);
    assert_eq!(*the_job(&opened).doc, m.play().song().doc);

    // 「書き出す」 while a level waits: nothing is written from the job of the song before.
    let job = the_job(&opened).id;
    news(&mut m, counted(job, 100, Some(-6.0), true));
    for (t, value) in [(1_000_000u64, 60u8), (1_000_010, 30)] {
        m.set_now(t, None);
        assert!(asks(m.handle(Input::KeyboardFader { value })).is_empty());
    }
    let started = cmd(&mut m, Command::Export(ExportCommand::StartExport));
    assert_eq!(m.play().undo_count(), 3);
    let [ExportAsk::Drop { job: dropped }, ExportAsk::Render(second)] = &started[..] else {
        panic!("checked anew: {started:?}");
    };
    assert_eq!(*dropped, job);
    assert_eq!(*second.doc, m.play().song().doc);
    assert!(export(&m).dialog.is_some());
}

#[test]
fn a_step_while_an_export_runs_asks_nothing_new() {
    let mut m = song();
    let job = the_job(&cmd(&mut m, Command::Export(ExportCommand::OpenExport))).id;
    news(&mut m, counted(job, 100, Some(-6.0), true));
    let started = cmd(&mut m, Command::Export(ExportCommand::StartExport));
    assert!(matches!(&started[..], [ExportAsk::Finish { .. }]));
    assert!(fader_step(&mut m, 0).is_empty());
    assert!(matches!(
        export(&m).run,
        Some(ExportRunView::Running { .. })
    ));
}

#[test]
fn the_check_names_the_soloed_tracks_and_the_job_stays() {
    let mut m = song();
    cmd(&mut m, Command::Tracks(TracksCommand::AddVocalTrack));
    cmd(&mut m, Command::Tracks(TracksCommand::AddVocalTrack));
    let tracks = m.view().song.tracks.clone();
    assert_eq!(tracks.len(), 3);
    cmd(&mut m, Command::Export(ExportCommand::OpenExport));
    assert_eq!(export(&m).dialog.unwrap().solo, None);

    // Soloing is not in what is written: no new job.
    assert!(
        cmd(
            &mut m,
            Command::Mixer(MixerCommand::ToggleSolo {
                track: tracks[2].id
            })
        )
        .is_empty()
    );
    let solo = |m: &Model| export(m).dialog.unwrap().solo;
    assert_eq!(
        solo(&m),
        Some(ExportSolo {
            first: TrackRef {
                number: 3,
                name: tracks[2].name.clone()
            },
            others: 0
        })
    );
    assert!(
        cmd(
            &mut m,
            Command::Mixer(MixerCommand::ToggleSolo {
                track: tracks[1].id
            })
        )
        .is_empty()
    );
    assert_eq!(
        solo(&m),
        Some(ExportSolo {
            first: TrackRef {
                number: 2,
                name: tracks[1].name.clone()
            },
            others: 1
        })
    );
    cmd(
        &mut m,
        Command::Mixer(MixerCommand::ToggleSolo {
            track: tracks[1].id,
        }),
    );
    cmd(
        &mut m,
        Command::Mixer(MixerCommand::ToggleSolo {
            track: tracks[2].id,
        }),
    );
    assert_eq!(solo(&m), None);
}

/// The last word of a job, with its loudness and true peak.
fn measured(
    job: u64,
    peak_db: Option<f32>,
    lufs: Option<f32>,
    true_peak_db: Option<f32>,
) -> ExportNews {
    ExportNews::Counted {
        job,
        percent: 100,
        peak_db,
        over: u32::from(peak_db.is_some_and(|db| db > 0.0)),
        length_s: 10,
        remaining_s: None,
        lufs,
        true_peak_db,
        done: true,
    }
}

fn loudness(m: &mut Model, loudness: ExportLoudness) -> Vec<ExportAsk> {
    set(m, ExportChange::Loudness { loudness })
}

fn near(a: Option<f32>, b: f32) -> bool {
    a.is_some_and(|a| (a - b).abs() < 1e-3)
}

#[test]
fn matching_is_chosen_while_the_check_counts_and_the_dialog_says_what_it_does() {
    let mut m = song();
    let job = the_job(&cmd(&mut m, Command::Export(ExportCommand::OpenExport))).id;
    let dialog = export(&m).dialog.unwrap();
    assert_eq!(dialog.loudness, ExportLoudness::AsIs);
    // Until the job is done it is not known that the song cannot be matched.
    assert!(dialog.can_match);
    assert_eq!(dialog.loudness_result, None);
    // The gain belongs to the last step: no new job.
    assert!(loudness(&mut m, ExportLoudness::Match).is_empty());
    assert_eq!(export(&m).dialog.unwrap().loudness, ExportLoudness::Match);

    let so_far = ExportNews::Counted {
        job,
        percent: 40,
        peak_db: Some(-9.0),
        over: 0,
        length_s: 10,
        remaining_s: Some(4),
        lufs: Some(-20.0),
        true_peak_db: Some(-8.5),
        done: false,
    };
    news(&mut m, so_far);
    let dialog = export(&m).dialog.unwrap();
    assert_eq!(
        dialog.check,
        ExportCheck::Counting {
            percent: 40,
            peak_db: Some(-9.0),
            clips: false,
            over: 0,
            lufs: Some(-20.0),
            true_peak_db: Some(-8.5),
        }
    );
    assert_eq!(dialog.loudness_result, None);

    news(&mut m, measured(job, Some(-6.5), Some(-18.6), Some(-6.0)));
    let dialog = export(&m).dialog.unwrap();
    assert!(matches!(
        dialog.check,
        ExportCheck::Done {
            lufs: Some(-18.6),
            true_peak_db: Some(-6.0),
            ..
        }
    ));
    let result = dialog.loudness_result.unwrap();
    assert!(
        near(Some(result.gain_db), 4.6) && !result.limited,
        "{result:?}"
    );
    assert!(near(Some(result.lufs), -14.0));

    let asked = cmd(&mut m, Command::Export(ExportCommand::StartExport));
    let [ExportAsk::Finish { target, .. }] = &asked[..] else {
        panic!("{asked:?}");
    };
    assert_eq!(target.loudness, ExportLoudness::Match);
    let path = target.path.clone();
    news(
        &mut m,
        ExportNews::Finished {
            job,
            files: vec![path],
            wave: vec![255; EXPORT_WAVE_BARS],
        },
    );
    // The file as written: the loudness and the true peak after the gain.
    match export(&m).run {
        Some(ExportRunView::Done {
            lufs, true_peak_db, ..
        }) => assert!(near(lufs, -14.0) && near(true_peak_db, -1.4)),
        other => panic!("{other:?}"),
    }

    // The choice is there again the next time.
    cmd(&mut m, Command::Export(ExportCommand::OpenExport));
    assert_eq!(export(&m).dialog.unwrap().loudness, ExportLoudness::Match);
}

#[test]
fn a_song_near_silence_and_one_file_for_each_track_are_not_matched() {
    let mut m = song();
    let job = the_job(&cmd(&mut m, Command::Export(ExportCommand::OpenExport))).id;
    loudness(&mut m, ExportLoudness::Match);
    news(&mut m, measured(job, Some(-80.0), None, Some(-79.0)));
    let dialog = export(&m).dialog.unwrap();
    assert!(!dialog.can_match);
    assert_eq!(dialog.loudness, ExportLoudness::AsIs);
    assert_eq!(dialog.loudness_result, None);
    // It cannot be chosen; 「そのまま」 can.
    loudness(&mut m, ExportLoudness::AsIs);
    loudness(&mut m, ExportLoudness::Match);
    assert_eq!(export(&m).dialog.unwrap().loudness, ExportLoudness::AsIs);
    let asked = cmd(&mut m, Command::Export(ExportCommand::StartExport));
    let [ExportAsk::Finish { target, .. }] = &asked[..] else {
        panic!("{asked:?}");
    };
    assert_eq!(target.loudness, ExportLoudness::AsIs);

    // 「トラックごと」 is for mixing later: never matched, whatever was chosen before.
    let mut m = song();
    cmd(&mut m, Command::Export(ExportCommand::OpenExport));
    loudness(&mut m, ExportLoudness::Match);
    let asked = set(
        &mut m,
        ExportChange::Range {
            range: ExportRange::Tracks,
        },
    );
    let [ExportAsk::Drop { .. }, ExportAsk::Render(job)] = &asked[..] else {
        panic!("{asked:?}");
    };
    let job = job.id;
    news(&mut m, measured(job, Some(-6.0), None, None));
    let dialog = export(&m).dialog.unwrap();
    assert!(!dialog.can_match);
    assert_eq!(dialog.loudness, ExportLoudness::AsIs);
    assert_eq!(dialog.loudness_result, None);
    let asked = cmd(&mut m, Command::Export(ExportCommand::StartExport));
    let [ExportAsk::Finish { target, .. }] = &asked[..] else {
        panic!("{asked:?}");
    };
    assert_eq!(target.loudness, ExportLoudness::AsIs);
    news(
        &mut m,
        ExportNews::Finished {
            job,
            files: vec![PathBuf::from("/home/me/音楽/1.wav")],
            wave: Vec::new(),
        },
    );
    assert!(matches!(
        export(&m).run,
        Some(ExportRunView::Done {
            lufs: None,
            true_peak_db: None,
            ..
        })
    ));
    // The files of 「トラックごと」 are not played: the button is off.
    assert!(cmd(&mut m, Command::Export(ExportCommand::PlayExported)).is_empty());
    assert!(
        m.handle(Input::Command(Command::Export(ExportCommand::PlayExported)))
            .is_empty()
    );
    assert!(export(&m).run.is_some());

    // Back to the whole song: what was chosen is there again.
    cmd(&mut m, Command::Export(ExportCommand::OpenExport));
    set(
        &mut m,
        ExportChange::Range {
            range: ExportRange::Song,
        },
    );
    let dialog = export(&m).dialog.unwrap();
    assert!(dialog.can_match);
    assert_eq!(dialog.loudness, ExportLoudness::Match);
}

#[test]
fn a_matched_file_does_not_clip_and_its_gain_can_be_down() {
    let mut m = song();
    let job = the_job(&cmd(&mut m, Command::Export(ExportCommand::OpenExport))).id;
    news(&mut m, measured(job, Some(0.5), Some(-9.0), Some(0.8)));
    let clips = |m: &Model| match export(m).dialog.unwrap().check {
        ExportCheck::Done { clips, over, .. } => (clips, over),
        other => panic!("{other:?}"),
    };
    assert_eq!(clips(&m), (true, 1));
    loudness(&mut m, ExportLoudness::Match);
    // The true peak ends at −1 dBTP or lower: nothing goes over 0 dB in the file.
    assert_eq!(clips(&m), (false, 1));
    let result = export(&m).dialog.unwrap().loudness_result.unwrap();
    assert!(
        near(Some(result.gain_db), -5.0) && !result.limited,
        "{result:?}"
    );
    loudness(&mut m, ExportLoudness::AsIs);
    assert_eq!(clips(&m), (true, 1));
}

#[test]
fn an_mp3_clips_whatever_bits_were_kept_for_wav() {
    let mut m = song();
    let job = the_job(&cmd(&mut m, Command::Export(ExportCommand::OpenExport))).id;
    news(&mut m, counted(job, 100, Some(0.5), true));
    let clips = |m: &Model| match export(m).dialog.unwrap().check {
        ExportCheck::Done { clips, .. } => clips,
        other => panic!("{other:?}"),
    };
    let format = |m: &mut Model, format| set(m, ExportChange::Format { format });
    set(
        &mut m,
        ExportChange::Bits {
            bits: RecordFormat::Bits32,
        },
    );
    assert!(!clips(&m), "floats");
    assert!(format(&mut m, ExportFormat::Mp3).is_empty());
    assert_eq!(export(&m).dialog.unwrap().bits, RecordFormat::Bits32);
    assert!(clips(&m), "an mp3 is written within full scale");
    format(&mut m, ExportFormat::Wav);
    assert!(!clips(&m));
}

/// Names a song file made elsewhere can hold, and the one plain name each becomes.
const NAMES_FROM_A_FILE: [(&str, &str); 7] = [
    ("a/../b", "a_.._b"),
    ("/etc/x", "_etc_x"),
    ("..", "_"),
    ("", "_"),
    ("....", "_"),
    ("a\0b\nc", "a_b_c"),
    ("はじめての曲", "はじめての曲"),
];

/// The paths 「書き出す」 writes for a song named `name`, its first track named `track`:
/// the whole song as wav, or MIDI in `range`.
fn exported(name: &str, track: &str, midi: Option<ExportRange>) -> Vec<PathBuf> {
    let mut m = song();
    let id = m.view().song.tracks[0].id;
    cmd(
        &mut m,
        Command::Tracks(TracksCommand::RenameTrack {
            track: id,
            name: track.to_owned(),
        }),
    );
    m.play_mut().saved_as(name.to_owned());
    let job = the_job(&cmd(&mut m, Command::Export(ExportCommand::OpenExport))).id;
    news(&mut m, counted(job, 100, Some(-6.0), true));
    if let Some(range) = midi {
        let format = ExportFormat::Midi;
        set(&mut m, ExportChange::Format { format });
        set(&mut m, ExportChange::Range { range });
    }
    match &cmd(&mut m, Command::Export(ExportCommand::StartExport))[..] {
        [ExportAsk::Finish { target, .. }] => vec![target.path.clone()],
        [ExportAsk::WriteMidi { files, .. }] => files.iter().map(|f| f.path.clone()).collect(),
        other => panic!("{name:?}: {other:?}"),
    }
}

#[test]
fn a_songs_name_from_a_file_is_one_plain_file_name_in_the_folder() {
    let folder = PathBuf::from("/home/me/音楽");
    for (name, plain) in NAMES_FROM_A_FILE {
        assert_eq!(
            exported(name, "Piano", None),
            [folder.join(format!("{plain}.wav"))],
            "{name:?}"
        );
        assert_eq!(
            exported(name, "Piano", Some(ExportRange::Song)),
            [folder.join(format!("{plain}.mid"))],
            "{name:?}"
        );
    }
}

#[test]
fn a_tracks_name_from_a_file_is_one_plain_file_name_in_the_folder() {
    let folder = PathBuf::from("/home/me/音楽");
    for (name, plain) in NAMES_FROM_A_FILE {
        // An empty name keeps the track's own; the rule's own answer is still checked.
        if !name.is_empty() {
            assert_eq!(
                exported("曲", name, Some(ExportRange::Tracks)),
                [folder.join(format!("{plain}.mid"))],
                "{name:?}"
            );
        }
        let file = super::free_name(name, "wav", &[]);
        assert_eq!(folder.join(file), folder.join(format!("{plain}.wav")));
    }
}

#[test]
fn a_file_name_is_free_only_when_no_name_taken_is_the_same_without_case() {
    let taken = ["Piano.wav".to_owned()];
    assert_eq!(super::free_name("piano", "wav", &taken), "piano 2.wav");
    assert_eq!(super::free_name("PIANO", "wav", &taken), "PIANO 2.wav");
    assert_eq!(super::free_name("Bass", "wav", &taken), "Bass.wav");
}

#[test]
fn what_a_file_name_cannot_hold_is_made_an_underscore() {
    let name = r#"A<B>:C"D|E?F*G"#;
    let want = if cfg!(windows) {
        "A_B__C_D_E_F_G"
    } else {
        name
    };
    assert_eq!(super::free_name(name, "wav", &[]), format!("{want}.wav"));
    assert_eq!(crate::vocalrec::file_name(name, 3), format!("{want} 3.wav"));
    // On every OS.
    let name = "a/b\\c\td";
    assert_eq!(super::free_name(name, "wav", &[]), "a_b_c_d.wav");
    assert_eq!(crate::vocalrec::file_name(name, 3), "a_b_c_d 3.wav");
    // A device name gets `_` after it.
    let device = if cfg!(windows) { "CON_.wav" } else { "CON.wav" };
    assert_eq!(super::free_name("CON", "wav", &[]), device);
}
