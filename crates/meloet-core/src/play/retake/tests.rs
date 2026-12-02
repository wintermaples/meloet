use std::sync::Arc;

use meloet_model::lyrics::add_lyric;
use meloet_model::notes::{WriteAt, write_notes};
use meloet_model::song::{Clip, ClipTake, ClipTakes, Note, Track};
use meloet_model::{
    AudioId, AudioShape, AudioSource, AudioTake, ClipId, TakeId, TrackColor, TrackId, TrackKind,
};
use meloet_protocol::{
    AudioCommand, Command, GuideChoice, RetakeLate, RetakeOff, RetakeState, RetakeView,
    SingGuideView, TimelineCommand, TracksCommand, TransportCommand, WorkspaceCommand,
};
use meloet_stretch::PitchTrack;

use super::super::tests::{cmd, ready};
use crate::feed::EngineOp;
use crate::state::{Effect, Input, Model};
use crate::voice::{Voice, VoiceDone, VoiceKey};

const Q: u64 = meloet_model::TICKS_PER_QUARTER;
const BAR: u64 = 4 * Q;
const PIANO: u32 = 1;
const VOCAL: u32 = 3;
const CLIP: u32 = 31;
const RATE: u32 = 48_000;
const FRAMES: u64 = 400_000;

/// At 96 a quarter note is 0.625 s.
fn frame(seconds: f64) -> u64 {
    (seconds * f64::from(RATE)).round() as u64
}

fn key() -> VoiceKey {
    VoiceKey {
        uid: [3; 16],
        first_frame: 0,
        frames: FRAMES,
    }
}

fn note(start: u64, key: u8) -> Note {
    Note {
        start,
        length: Q,
        key,
        velocity: 100,
        from: None,
        made: meloet_model::Made::Person,
    }
}

/// The new song: the piano plays C4 on beat 1, D4 on beat 3 (after a rest) and E4 on the
/// head of bar 2 (after a rest); two lyric lines, on bars 1 and 2; a vocal track (3) with one
/// clip (31) over bars 1 to 4 that plays a file at its own speed from its first frame.
fn song() -> (Model, [u32; 2]) {
    let mut m = ready();
    let mut song = m.play().song().clone();
    let doc = &song.doc;
    let notes = [note(0, 60), note(2 * Q, 62), note(BAR, 64)];
    let doc = write_notes(doc, WriteAt::Track(TrackId(PIANO)), &notes)
        .unwrap()
        .edit
        .doc;
    let (e, first) = add_lyric(&doc, 0, "きみのこえが").unwrap();
    let (e, second) = add_lyric(&e.doc, BAR, "とどくまで").unwrap();
    song.doc = e.doc;
    let keys = Track::clone(&song.doc.tracks[0]);
    let source = Arc::new(AudioSource {
        id: AudioId(103),
        uid: [3; 16],
        file: "歌.wav".into(),
        frames: FRAMES,
        sample_rate: RATE,
        channels: 1,
        bits: Some(24),
        sha256: None,
    });
    let track = Track {
        id: TrackId(VOCAL),
        name: "歌".into(),
        color: TrackColor::for_index(2),
        kind: TrackKind::Vocal {
            input: meloet_model::VocalInput::Mono1,
        },
        clips: vec![Arc::new(Clip {
            level: meloet_model::ClipLevel::NONE,
            id: ClipId(CLIP),
            name: "サビ".into(),
            start: 0,
            end: 4 * BAR,
            takes: ClipTakes::Vocal {
                takes: vec![ClipTake {
                    take: Arc::new(AudioTake {
                        id: TakeId(33),
                        source: source.clone(),
                        first_frame: 0,
                        frames: FRAMES,
                        sync: None,
                        fixes: Vec::new(),
                        warp: Vec::new(),
                    }),
                    offset: 0,
                }],
                shape: AudioShape {
                    follow: false,
                    ..AudioShape::RECORDED
                },
            },
            active: 0,
            comp: Vec::new(),
        })],
        ..keys
    };
    song.doc.tracks.push(Arc::new(track));
    song.doc.audio = Arc::new(vec![source]);
    song.doc.next_id = 200;
    m.play_mut().replace_song(song, false, &mut Vec::new());
    (m, [first.0, second.0])
}

/// C4 10 cents low on time; D4 40 cents low and 100 ms late; E4 on time, clipped 100 ms in.
fn voice() -> Voice {
    let points = frame(8.3) as usize / 480;
    let mut notes = vec![f32::NAN; points];
    let mut sing = |from: f64, to: f64, note: f32| {
        for n in &mut notes[(from * 100.0) as usize..(to * 100.0) as usize] {
            *n = note;
        }
    };
    sing(0.0, 0.6, 59.9);
    sing(1.35, 1.875, 61.6);
    sing(2.5, 3.1, 64.0);
    let mut voice = Voice::new(
        RATE,
        RATE,
        PitchTrack {
            first: 0,
            hop: 480,
            notes,
        },
    );
    voice.words = vec![
        (0, frame(0.6)),
        (frame(1.35), frame(1.875)),
        (frame(2.5), frame(3.1)),
    ];
    voice.clipped = vec![frame(2.6)];
    voice
}

fn heard(m: &mut Model) -> Vec<Effect> {
    m.handle(Input::VoiceListened {
        key: key(),
        done: VoiceDone::Found(voice()),
    })
}

fn listed(m: &Model) -> RetakeView {
    m.view().workspace.retake.expect("the list is open")
}

fn engine(effects: &[Effect]) -> Vec<EngineOp> {
    (effects.iter())
        .filter_map(|e| match e {
            Effect::Engine(op) => Some(op.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn the_guide_is_automatic_at_first_and_a_chosen_track_must_play_keys() {
    let (mut m, _) = song();
    // As after any input.
    cmd(&mut m, Command::Workspace(WorkspaceCommand::DismissHint));
    let undo = m.view().song.undo_count;
    let file = m.view().song.file;
    assert_eq!(
        m.view().workspace.sing_guide,
        SingGuideView {
            choice: GuideChoice::Auto,
            track: Some(PIANO)
        }
    );
    cmd(
        &mut m,
        Command::Audio(AudioCommand::SetSingGuide {
            guide: GuideChoice::Off,
        }),
    );
    assert_eq!(m.view().workspace.sing_guide.track, None);
    let vocal = GuideChoice::Track { track: VOCAL };
    cmd(
        &mut m,
        Command::Audio(AudioCommand::SetSingGuide { guide: vocal }),
    );
    assert_eq!(m.view().workspace.sing_guide.choice, GuideChoice::Off);
    let piano = GuideChoice::Track { track: PIANO };
    cmd(
        &mut m,
        Command::Audio(AudioCommand::SetSingGuide { guide: piano }),
    );
    assert_eq!(
        m.view().workspace.sing_guide,
        SingGuideView {
            choice: piano,
            track: Some(PIANO)
        }
    );
    assert_eq!(m.view().song.undo_count, undo, "not a step");
    assert_eq!(m.view().song.file, file, "not part of the song");
}

#[test]
fn the_list_asks_for_the_voice_then_lists_the_lines_with_something_found() {
    let (mut m, [first, second]) = song();
    assert_eq!(m.view().workspace.retake, None);
    let effects = cmd(
        &mut m,
        Command::Audio(AudioCommand::OpenRetakeList { track: VOCAL }),
    );
    let asked = effects
        .iter()
        .any(|e| matches!(e, Effect::ListenVoice(a) if a.key == key()));
    assert!(asked, "{effects:?}");
    assert_eq!(
        listed(&m),
        RetakeView {
            track: VOCAL,
            state: RetakeState::Listening,
            sung: 0,
            rows: Vec::new()
        }
    );

    heard(&mut m);
    let list = listed(&m);
    assert_eq!((list.state, list.sung), (RetakeState::Ready, 2));
    assert_eq!(list.rows.len(), 2);
    let (a, b) = (&list.rows[0], &list.rows[1]);
    assert_eq!((a.line, a.start, a.end, a.bar), (first, 0, BAR, 1));
    assert_eq!(a.text, "きみのこえが");
    assert_eq!(
        a.off,
        Some(RetakeOff {
            tick: 2 * Q,
            key: 62,
            cents: -40
        })
    );
    assert_eq!(
        a.late,
        Some(RetakeLate {
            tick: 2 * Q,
            key: 62,
            ms: 100
        })
    );
    assert_eq!((a.off_more, a.late_more, a.clipped), (0, 0, 0));
    // The last line lasts four bars.
    assert_eq!((b.line, b.start, b.end, b.bar), (second, BAR, 5 * BAR, 2));
    assert_eq!((b.off, b.late, b.clipped), (None, None, 1));

    cmd(&mut m, Command::Audio(AudioCommand::CloseRetakeList));
    assert_eq!(m.view().workspace.retake, None);
}

#[test]
fn without_a_guide_only_clipped_places_are_listed() {
    let (mut m, [_, second]) = song();
    cmd(
        &mut m,
        Command::Audio(AudioCommand::SetSingGuide {
            guide: GuideChoice::Off,
        }),
    );
    cmd(
        &mut m,
        Command::Audio(AudioCommand::OpenRetakeList { track: VOCAL }),
    );
    heard(&mut m);
    let list = listed(&m);
    assert_eq!(list.rows.len(), 1);
    assert_eq!((list.rows[0].line, list.rows[0].clipped), (second, 1));
}

#[test]
fn a_song_without_lyrics_or_a_track_that_sings_none_says_so() {
    let (mut m, _) = song();
    cmd(
        &mut m,
        Command::Audio(AudioCommand::OpenRetakeList { track: PIANO }),
    );
    assert_eq!(m.view().workspace.retake, None, "a keys track has no list");
    for id in m
        .play()
        .song()
        .doc
        .lyrics
        .iter()
        .map(|l| l.id.0)
        .collect::<Vec<_>>()
    {
        cmd(
            &mut m,
            Command::Timeline(TimelineCommand::DeleteTimeline {
                target: meloet_protocol::TimelineRef::Lyric { id },
            }),
        );
    }
    cmd(
        &mut m,
        Command::Audio(AudioCommand::OpenRetakeList { track: VOCAL }),
    );
    assert_eq!(listed(&m).state, RetakeState::NoLyrics);
    cmd(
        &mut m,
        Command::Timeline(TimelineCommand::AddLyric {
            tick: 20 * BAR,
            text: "あとで".into(),
        }),
    );
    assert_eq!(listed(&m).state, RetakeState::NothingSung);
}

#[test]
fn a_line_pressed_takes_the_punch_range_and_plays_from_the_bar_before() {
    let (mut m, [first, second]) = song();
    cmd(
        &mut m,
        Command::Audio(AudioCommand::OpenRetakeList { track: VOCAL }),
    );
    heard(&mut m);
    let undo = m.view().song.undo_count;
    let effects = cmd(
        &mut m,
        Command::Audio(AudioCommand::RetakeLine {
            line: second,
            record: false,
        }),
    );
    let session = &m.play().song().session;
    assert!(session.punch_on);
    assert_eq!(
        session.punch_range.map(|r| (r.start(), r.end())),
        Some((BAR, 5 * BAR))
    );
    assert_eq!(m.view().song.play_target, Some(VOCAL));
    assert!(
        engine(&effects).contains(&EngineOp::Play { from: 0 }),
        "{effects:?}"
    );
    assert_eq!(m.view().song.undo_count, undo, "not a step");

    // While it plays, 「ここを録り直す」 stops it and records from the bar before.
    let effects = cmd(
        &mut m,
        Command::Audio(AudioCommand::RetakeLine {
            line: first,
            record: true,
        }),
    );
    let ops = engine(&effects);
    assert!(
        ops.iter().any(|o| matches!(o, EngineOp::Stop { .. })),
        "{ops:?}"
    );
    assert!(
        ops.contains(&EngineOp::RecordRange { start: 0, end: BAR }),
        "{ops:?}"
    );
    assert!(
        ops.iter()
            .any(|o| matches!(o, EngineOp::Record { from: 0, .. })),
        "{ops:?}"
    );
    // Nothing while recording.
    let effects = cmd(
        &mut m,
        Command::Audio(AudioCommand::RetakeLine {
            line: second,
            record: false,
        }),
    );
    assert!(engine(&effects).is_empty());
    let range = m.play().song().session.punch_range;
    assert_eq!(range.map(|r| (r.start(), r.end())), Some((0, BAR)));
}

#[test]
fn a_line_not_on_the_list_does_nothing() {
    let (mut m, [first, _]) = song();
    cmd(
        &mut m,
        Command::Audio(AudioCommand::OpenRetakeList { track: VOCAL }),
    );
    // Still listening: no rows.
    let effects = cmd(
        &mut m,
        Command::Audio(AudioCommand::RetakeLine {
            line: first,
            record: false,
        }),
    );
    assert!(engine(&effects).is_empty());
    assert_eq!(m.play().song().session.punch_range, None);
}

#[test]
fn the_pitch_is_listened_to_for_the_guide_line_while_the_roll_is_open_and_the_song_moves() {
    let (mut m, _) = song();
    cmd(
        &mut m,
        Command::Tracks(TracksCommand::SelectTrack {
            track: VOCAL,
            from_arm: false,
        }),
    );
    let listened = |m: &Model| m.analysis_wants().tuner.map(|(t, _)| t.0);
    cmd(&mut m, Command::Transport(TransportCommand::PlayStop));
    assert_eq!(listened(&m), None, "the piano roll is closed");
    cmd(&mut m, Command::Transport(TransportCommand::PlayStop));
    let band = meloet_protocol::Band::PianoRoll;
    cmd(
        &mut m,
        Command::Workspace(WorkspaceCommand::ToggleBand { band }),
    );
    assert_eq!(listened(&m), None, "stopped");
    cmd(&mut m, Command::Transport(TransportCommand::PlayStop));
    assert_eq!(listened(&m), Some(VOCAL));
    cmd(&mut m, Command::Transport(TransportCommand::PlayStop));
    assert_eq!(listened(&m), None);
    assert!(!m.view().workspace.tuner, "the tuner itself stays off");
}

#[test]
fn another_song_closes_the_list_and_puts_the_guide_back_to_auto() {
    let (mut m, _) = song();
    cmd(
        &mut m,
        Command::Audio(AudioCommand::SetSingGuide {
            guide: GuideChoice::Off,
        }),
    );
    cmd(
        &mut m,
        Command::Audio(AudioCommand::OpenRetakeList { track: VOCAL }),
    );
    assert!(m.view().workspace.retake.is_some());
    let same = m.play().song().clone();
    m.play_mut().replace_song(same, false, &mut Vec::new());
    cmd(&mut m, Command::Workspace(WorkspaceCommand::DismissHint));
    assert_eq!(m.view().workspace.retake, None);
    assert_eq!(m.view().workspace.sing_guide.choice, GuideChoice::Auto);
}
