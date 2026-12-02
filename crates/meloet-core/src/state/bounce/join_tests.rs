//! 「クリップをつなげる」 of vocal clips (the owner's decision) as the rules run it: the job,
//! 「つなげています…」, the one step once the file is taken in, what keeps the song as it is.

use std::path::PathBuf;

use meloet_model::{Doc, ImportedAudio, NewAudio};
use meloet_protocol::{
    ArrangeCommand, AudioCommand, ClipField, Command, ExportFailure, SongCommand, StatusMessage,
    StepName, TimelineCommand, TrackView, TracksCommand, TransportCommand, WorkspaceCommand,
};

use super::*;
use crate::audiofiles::keeper::{AudioNews, Brought, SourceState};
use crate::play::tests::{ready, report, started};
use crate::play::{Heard, RecordReport};
use crate::state::Input;

const BAR: u64 = 7_680;

fn cmd(m: &mut Model, command: impl Into<Command>) -> Vec<Effect> {
    m.handle(Input::Command(command.into()))
}

/// A model with a stream open at 48 kHz, at 120 a minute, and a vocal track with three files
/// of a bar each brought in one after the other from the head, the third moved a bar later:
/// bars 1, 2 and 4. Returns the track and the clips.
fn model() -> (Model, u32, [u32; 3]) {
    let mut m = ready();
    cmd(
        &mut m,
        Command::Transport(TransportCommand::SetCountIn { bars: 0 }),
    );
    cmd(
        &mut m,
        Command::Timeline(TimelineCommand::SetTempo { bpm: 120.0 }),
    );
    cmd(
        &mut m,
        Command::Audio(AudioCommand::ImportAudio { track: None }),
    );
    let names = ["あ.wav", "い.wav", "う.wav"];
    let paths = names.iter().map(|n| PathBuf::from("/in").join(n)).collect();
    let effects = m.handle(Input::AudioPicked(paths));
    let ticket = (effects.iter())
        .find_map(|e| match e {
            Effect::BringAudio { ticket, .. } => Some(*ticket),
            _ => None,
        })
        .expect("the files are brought in");
    let files = (names.iter().enumerate())
        .map(|(i, name)| {
            Brought::In(ImportedAudio {
                audio: NewAudio {
                    uid: [i as u8 + 1; 16],
                    file: (*name).to_owned(),
                    frames: 2 * 48_000,
                    sample_rate: 48_000,
                    channels: 1,
                    bits: Some(24),
                },
                sha256: [i as u8 + 1; 32],
                name: (*name).to_owned(),
            })
        })
        .collect();
    m.handle(Input::Audio(AudioNews::Brought { ticket, files }));
    let track = vocal(&m);
    let clips: Vec<u32> = track.clips.iter().map(|c| c.id).collect();
    let [a, b, c] = clips[..] else {
        panic!("three clips: {clips:?}")
    };
    let moved = Command::Arrange(ArrangeCommand::MoveClips {
        clips: vec![c],
        ticks: BAR as i64,
        tracks: 0,
        copy: false,
    });
    cmd(&mut m, moved);
    let spans: Vec<(u64, u64)> = vocal(&m).clips.iter().map(|c| (c.start, c.end)).collect();
    assert_eq!(spans, [(0, BAR), (BAR, 2 * BAR), (3 * BAR, 4 * BAR)]);
    (m, track.id, [a, b, c])
}

fn vocal(m: &Model) -> TrackView {
    (m.view().song.tracks.into_iter())
        .find(|t| t.clips.iter().any(|c| c.audio.is_some()))
        .expect("a vocal track with clips")
}

fn doc(m: &Model) -> Doc {
    m.play().song().doc.clone()
}

/// Ids are never given twice: `next_id` stays where it went.
fn same(a: &Doc, b: &Doc) {
    assert_eq!(
        Doc {
            next_id: 0,
            ..a.clone()
        },
        Doc {
            next_id: 0,
            ..b.clone()
        }
    );
}

fn steps(m: &Model) -> u32 {
    m.view().history.current
}

fn newest(m: &Model) -> StepName {
    m.history_rows(steps(m), steps(m))[0].name.clone()
}

fn status(m: &Model) -> Option<StatusMessage> {
    m.view().status.message
}

fn joining(m: &Model) -> bool {
    m.view().audio_work.joining
}

fn asked(effects: &[Effect]) -> Option<&BounceAsk> {
    effects.iter().find_map(|e| match e {
        Effect::Bounce(ask) => Some(ask),
        _ => None,
    })
}

fn join(m: &mut Model, clips: &[u32]) -> BounceAsk {
    let effects = cmd(
        m,
        Command::Arrange(ArrangeCommand::JoinClips {
            clips: clips.to_vec(),
        }),
    );
    asked(&effects).expect("a job is asked for").clone()
}

fn temp(job: u64) -> PathBuf {
    PathBuf::from(format!("/state/work/音/.bounce-1-{job}.wav"))
}

fn finished(job: u64) -> Input {
    Input::Export(ExportNews::Finished {
        job,
        files: vec![temp(job)],
        wave: Vec::new(),
    })
}

/// The name the thread that reads audio files in is asked to give the file.
fn wanted(effects: &[Effect]) -> Option<String> {
    effects.iter().find_map(|e| match e {
        Effect::TakeBounced { wanted, .. } => Some(wanted.clone()),
        _ => None,
    })
}

fn audio(file: &str, bars: u64) -> NewAudio {
    NewAudio {
        uid: [9; 16],
        file: file.to_owned(),
        frames: bars * 96_000,
        sample_rate: 48_000,
        channels: 2,
        bits: Some(24),
    }
}

fn taken(job: u64, audio: Option<NewAudio>) -> Input {
    Input::Audio(AudioNews::Adopted { ticket: job, audio })
}

fn dropped(effects: &[Effect]) -> Vec<String> {
    (effects.iter())
        .flat_map(|e| match e {
            Effect::DropVocalFiles(names) => names.clone(),
            _ => Vec::new(),
        })
        .collect()
}

/// Something of the work of a join or a bounce.
fn works(effects: &[Effect]) -> bool {
    effects.iter().any(|e| {
        matches!(
            e,
            Effect::Bounce(_) | Effect::TakeBounced { .. } | Effect::DropVocalFiles(_)
        )
    })
}

/// The job writes its file, which is taken in under `file`. Returns what the last input
/// asked.
fn written(m: &mut Model, job: u64, file: &str, bars: u64) -> Vec<Effect> {
    let effects = m.handle(finished(job));
    assert!(wanted(&effects).is_some(), "the file is to be taken in");
    m.handle(taken(job, Some(audio(file, bars))))
}

#[test]
fn vocal_clips_are_one_once_the_file_is_written_and_undo_and_redo_go_back_and_forth() {
    let (mut m, track, [a, b, c]) = model();
    // The file is 32-bit floats, whatever 「録音の形」 is.
    let format = RecordFormat::Bits16;
    cmd(
        &mut m,
        Command::Workspace(WorkspaceCommand::SettingsSetRecordFormat { format }),
    );
    assert_eq!(m.view().audio.record_format, format);
    let before = steps(&m);
    let was = doc(&m);
    let picked = m.view().arrange.selected_clips;
    let ask = join(&mut m, &[c, b]);
    let job = &ask.job;
    // From the start of the first to the end of the last, the clips alone, without a tail.
    assert_eq!((job.span.start(), job.span.end()), (BAR, 4 * BAR));
    assert_eq!(job.tail, ExportTail::Off);
    let [t] = &job.doc.tracks[..] else {
        panic!("one track")
    };
    assert_eq!(t.id.0, track);
    let ids: Vec<u32> = t.clips.iter().map(|c| c.id.0).collect();
    assert_eq!(ids, [b, c]);
    assert!(t.channel.inserts.iter().all(Option::is_none));
    assert!(!job.per_track && !job.realtime && job.measure.is_none());
    assert_eq!(job.sample_rate, 48_000);
    assert_eq!(ask.bits, RecordFormat::Bits32);
    assert!((BOUNCE_JOBS..AI_JOBS).contains(&job.id));
    let job = job.id;
    assert!(joining(&m), "「つなげています…」");
    assert_eq!(m.view().audio_work.bounce, None);
    assert_eq!(steps(&m), before, "no step before the file is there");

    let effects = m.handle(finished(job));
    let file = wanted(&effects).unwrap();
    assert_eq!(file, format!("歌 {}.wav", was.next_id));
    assert!(wanted(&m.handle(Input::Tick)).is_none(), "asked once");
    let effects = m.handle(taken(job, Some(audio(&file, 3))));
    assert!(dropped(&effects).is_empty());
    assert_eq!(steps(&m), before + 1);
    assert_eq!(newest(&m), StepName::JoinClips);
    assert!(!joining(&m));
    assert_eq!(status(&m), None);
    let shown = vocal(&m);
    let spans: Vec<(u32, u64, u64)> = shown.clips.iter().map(|c| (c.id, c.start, c.end)).collect();
    assert_eq!(spans, [(a, 0, BAR), (b, BAR, 4 * BAR)]);
    let joined = &shown.clips[1];
    assert_eq!(
        joined.name,
        was.clip(meloet_model::ClipId(b)).unwrap().1.name
    );
    assert_eq!(joined.takes, 1);
    let sound = joined.audio.as_ref().unwrap();
    assert_eq!(
        (sound.file.as_str(), sound.frames),
        (file.as_str(), 3 * 96_000)
    );
    assert_eq!((sound.fade_in, sound.fade_out, sound.gain_db), (0, 0, 0.0));
    assert!(sound.stretch.follow);
    assert_eq!((sound.stretch.semitones, sound.stretch.cents), (0, 0));
    assert!(sound.stretch.tune.is_none());
    assert_eq!(m.view().arrange.selected_clips, [b]);
    // The answer again does nothing.
    m.handle(taken(job, Some(audio("歌 99.wav", 3))));
    assert_eq!(steps(&m), before + 1);

    let after = doc(&m);
    for _ in 0..2 {
        let effects = cmd(&mut m, Command::Song(SongCommand::Undo));
        assert!(!works(&effects), "the file is not written again");
        same(&doc(&m), &was);
        assert_eq!(m.view().arrange.selected_clips, picked);
        let effects = cmd(&mut m, Command::Song(SongCommand::Redo));
        assert!(!works(&effects));
        same(&doc(&m), &after);
        assert_eq!(m.view().arrange.selected_clips, [b]);
    }
}

#[test]
fn nothing_is_joined_with_one_clip_a_clip_between_keys_among_them_or_while_recording() {
    let (mut m, _, [a, b, c]) = model();
    cmd(
        &mut m,
        Command::Arrange(ArrangeCommand::CreateClip { track: 1, tick: 0 }),
    );
    let keys = m.view().song.tracks[0].clips[0].id;
    let before = steps(&m);
    for clips in [
        vec![a],
        vec![a, a],
        vec![a, c],
        vec![keys, a],
        vec![a, 9_999],
    ] {
        let effects = cmd(
            &mut m,
            Command::Arrange(ArrangeCommand::JoinClips { clips }),
        );
        assert!(asked(&effects).is_none());
        assert!(!joining(&m));
        assert_eq!(status(&m), None);
    }
    assert_eq!(steps(&m), before);

    cmd(&mut m, Command::Transport(TransportCommand::Record));
    started(&mut m);
    let effects = cmd(
        &mut m,
        Command::Arrange(ArrangeCommand::JoinClips { clips: vec![a, b] }),
    );
    assert!(asked(&effects).is_none() && !joining(&m));
    let heard = Heard {
        tick: 1_000.0,
        state: meloet_protocol::TransportState::Recording,
        lap: 0,
    };
    m.set_now(100, Some(heard));
    cmd(&mut m, Command::Transport(TransportCommand::Record));
    report(
        &mut m,
        RecordReport::Stopped {
            t_us: 100,
            tick: 1_000.0,
            lap: 0,
        },
    );
    assert!(!m.play.busy());
    assert!(
        asked(&cmd(
            &mut m,
            Command::Arrange(ArrangeCommand::JoinClips { clips: vec![a, b] })
        ))
        .is_some()
    );
}

#[test]
fn one_render_of_a_second_engine_at_a_time() {
    let (mut m, _, [a, b, c]) = model();
    cmd(
        &mut m,
        Command::Arrange(ArrangeCommand::CreateClip { track: 1, tick: 0 }),
    );
    let keys = m.view().song.tracks[0].clips[0].id;
    let effects = cmd(
        &mut m,
        Command::Audio(AudioCommand::BounceToAudio { clips: vec![keys] }),
    );
    assert!(asked(&effects).is_some());
    let effects = cmd(
        &mut m,
        Command::Arrange(ArrangeCommand::JoinClips { clips: vec![a, b] }),
    );
    assert!(asked(&effects).is_none());
    assert_eq!(status(&m), Some(StatusMessage::BounceBusy));
    assert!(!joining(&m));
    cmd(&mut m, Command::Audio(AudioCommand::CancelBounce));

    join(&mut m, &[b, c]);
    let effects = cmd(
        &mut m,
        Command::Arrange(ArrangeCommand::JoinClips { clips: vec![a, b] }),
    );
    assert!(asked(&effects).is_none());
    assert_eq!(status(&m), Some(StatusMessage::BounceBusy));
    let effects = cmd(
        &mut m,
        Command::Audio(AudioCommand::BounceToAudio { clips: vec![keys] }),
    );
    assert!(asked(&effects).is_none());
    // 「やめる」 is of 「音にしています…」 only.
    cmd(&mut m, Command::Audio(AudioCommand::CancelBounce));
    assert!(joining(&m));
}

#[test]
fn a_file_that_is_not_found_or_cannot_be_written_leaves_the_clips_as_they_are() {
    let (mut m, _, [a, b, c]) = model();
    let before = steps(&m);
    let was = doc(&m);
    // The second's file is not found: said at once, nothing is rendered.
    let serial = m.song_serial();
    m.handle(Input::Audio(AudioNews::States {
        serial,
        states: vec![([2; 16], SourceState::Missing)],
    }));
    let effects = cmd(
        &mut m,
        Command::Arrange(ArrangeCommand::JoinClips { clips: vec![a, b] }),
    );
    assert!(asked(&effects).is_none());
    assert_eq!(status(&m), Some(StatusMessage::ClipWorkFailed { count: 2 }));
    m.handle(Input::Audio(AudioNews::States {
        serial,
        states: vec![([2; 16], SourceState::Ready)],
    }));

    for reason in [
        ExportFailure::CannotWrite,
        ExportFailure::Plugin {
            name: "Surge XT".into(),
        },
    ] {
        let job = join(&mut m, &[a, b]).job.id;
        m.handle(Input::Export(ExportNews::Failed { job, reason }));
        assert_eq!(status(&m), Some(StatusMessage::ClipWorkFailed { count: 2 }));
        assert!(!joining(&m));
    }
    // The file cannot be taken in.
    let job = join(&mut m, &[b, c]).job.id;
    m.handle(finished(job));
    m.handle(taken(job, None));
    assert_eq!(status(&m), Some(StatusMessage::ClipWorkFailed { count: 2 }));
    assert!(!joining(&m));
    // Nothing was written into the work place.
    let job = join(&mut m, &[b, c]).job.id;
    m.handle(Input::Export(ExportNews::Finished {
        job,
        files: Vec::new(),
        wave: Vec::new(),
    }));
    assert_eq!(status(&m), Some(StatusMessage::ClipWorkFailed { count: 2 }));
    assert!(!joining(&m));
    assert_eq!(steps(&m), before);
    same(&doc(&m), &was);
}

#[test]
fn clips_that_changed_meanwhile_keep_the_song_as_it_is_and_the_file_goes() {
    let (mut m, _, [a, b, c]) = model();
    let job = join(&mut m, &[b, c]).job.id;
    let quieter = Command::Audio(AudioCommand::SetClipField {
        clip: c,
        field: ClipField::GainDb,
        value: -3.0,
    });
    cmd(&mut m, quieter);
    let before = steps(&m);
    let was = doc(&m);
    let effects = written(&mut m, job, "歌 20.wav", 3);
    assert_eq!(dropped(&effects), ["歌 20.wav"]);
    assert_eq!(steps(&m), before);
    same(&doc(&m), &was);
    assert!(!joining(&m));
    assert_eq!(status(&m), None);

    // A clip that is gone.
    let job = join(&mut m, &[a, b]).job.id;
    cmd(
        &mut m,
        Command::Arrange(ArrangeCommand::SelectClips {
            clips: vec![a],
            mode: meloet_protocol::SelectMode::Replace,
        }),
    );
    cmd(&mut m, Command::Arrange(ArrangeCommand::DeleteSelected));
    let effects = written(&mut m, job, "歌 21.wav", 2);
    assert_eq!(dropped(&effects), ["歌 21.wav"]);
    assert_eq!(newest(&m), StepName::DeleteClips);

    // The song's tempo is another.
    cmd(&mut m, Command::Song(SongCommand::Undo));
    let job = join(&mut m, &[a, b]).job.id;
    cmd(
        &mut m,
        Command::Timeline(TimelineCommand::SetTempo { bpm: 100.0 }),
    );
    let effects = written(&mut m, job, "歌 22.wav", 2);
    assert_eq!(dropped(&effects), ["歌 22.wav"]);
    assert_eq!(newest(&m), StepName::SetTempo);

    // What does not touch the clips does not matter.
    cmd(&mut m, Command::Song(SongCommand::Undo));
    let job = join(&mut m, &[a, b]).job.id;
    cmd(
        &mut m,
        Command::Tracks(TracksCommand::RenameTrack {
            track: 1,
            name: "ベース".into(),
        }),
    );
    let effects = written(&mut m, job, "歌 23.wav", 2);
    assert!(dropped(&effects).is_empty());
    assert_eq!(newest(&m), StepName::JoinClips);
}

/// The AI link does not wait for a file to be written: it joins keys clips only, and vocal
/// clips are refused as before, with nothing started.
#[test]
fn the_ai_link_joins_no_vocal_clips() {
    use crate::ai::{AiAnswer, AiAsk, AiRefusal};

    let (mut m, _, [a, b, _]) = model();
    let before = steps(&m);
    let effects = m.handle(Input::Ai(AiAsk::Screen(Command::Arrange(
        ArrangeCommand::JoinClips { clips: vec![a, b] },
    ))));
    assert!(asked(&effects).is_none());
    assert!(!joining(&m));
    let answer = m.take_ai_answer().expect("an answer");
    let AiAnswer::Refused(AiRefusal::Cannot(why)) = answer else {
        panic!("{answer:?}")
    };
    assert!(why.contains("kind of the clip"), "{why}");
    assert_eq!(steps(&m), before);
}
