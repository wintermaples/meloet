use std::sync::Arc;

use meloet_model::lyrics::add_lyric;
use meloet_model::notes::{WriteAt, write_notes};
use meloet_model::song::{Clip, ClipTake, ClipTakes, Note, Track};
use meloet_model::{
    AudioId, AudioShape, AudioSource, AudioTake, ClipId, TakeId, TrackColor, TrackId, TrackKind,
};
use meloet_protocol::{
    AiCommand, ArrangeCommand, AudioCommand, Command, CompPiece, GuideChoice, RetakeLate,
    RetakeOff, SongCommand, TakeCell, TakeColumn, TakeHeard, TakeTableState, TakeTableView,
    TickSpan, TransportCommand, TransportState, WorkspaceCommand,
};
use meloet_stretch::PitchTrack;

use super::super::tests::{cmd, ready};
use super::HEARD_TAIL;
use crate::feed::EngineOp;
use crate::play::Heard;
use crate::state::{Effect, Input, Model};
use crate::voice::{Voice, VoiceDone, VoiceKey};

const Q: u64 = meloet_model::TICKS_PER_QUARTER;
const BAR: u64 = 4 * Q;
const PIANO: u32 = 1;
const VOCAL: u32 = 3;
const CLIP: u32 = 31;
const TAKES: [u32; 3] = [33, 34, 35];
const RATE: u32 = 48_000;
const FRAMES: u64 = 400_000;
/// The second line starts on the head of bar 2; the words before it end at 1.875 s (tick
/// 5760), so its cut is 30 ms (92.16 ticks) before its own first word.
const CUT: u64 = BAR - 93;

/// At 96 a quarter note is 0.625 s.
fn frame(seconds: f64) -> u64 {
    (seconds * f64::from(RATE)).round() as u64
}

fn key(take: usize) -> VoiceKey {
    VoiceKey {
        uid: [3 + take as u8; 16],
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

/// The song of the tests of 「歌い直しリスト」, with three takes on the vocal clip: the piano
/// plays C4 on beat 1, D4 on beat 3 and E4 on the head of bar 2; two lyric lines, on bars 1
/// and 2 (none with `lyrics` off); a vocal track (3) with one clip (31) over bars 1 to 4 whose
/// takes each play a file of their own from its first frame. Take 1 is shown.
fn song(lyrics: bool) -> Model {
    let mut m = ready();
    let mut song = m.play().song().clone();
    let notes = [note(0, 60), note(2 * Q, 62), note(BAR, 64)];
    let mut doc = write_notes(&song.doc, WriteAt::Track(TrackId(PIANO)), &notes)
        .unwrap()
        .edit
        .doc;
    if lyrics {
        let (e, _) = add_lyric(&doc, 0, "きみのこえが").unwrap();
        let (e, _) = add_lyric(&e.doc, BAR, "とどくまで").unwrap();
        doc = e.doc;
    }
    song.doc = doc;
    let keys = Track::clone(&song.doc.tracks[0]);
    let sources: Vec<Arc<AudioSource>> = (0..3)
        .map(|i| {
            Arc::new(AudioSource {
                id: AudioId(103 + i),
                uid: [3 + i as u8; 16],
                file: format!("歌 {i}.wav"),
                frames: FRAMES,
                sample_rate: RATE,
                channels: 1,
                bits: Some(24),
                sha256: None,
            })
        })
        .collect();
    let takes = (sources.iter().zip(TAKES))
        .map(|(source, id)| ClipTake {
            take: Arc::new(AudioTake {
                id: TakeId(id),
                source: source.clone(),
                first_frame: 0,
                frames: FRAMES,
                sync: None,
                fixes: Vec::new(),
                warp: Vec::new(),
            }),
            offset: 0,
        })
        .collect();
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
                takes,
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
    song.doc.audio = Arc::new(sources);
    song.doc.next_id = 200;
    m.play_mut().replace_song(song, false, &mut Vec::new());
    m
}

/// A voice that sings `sung` (`(from, to, note)` in seconds), each a word.
fn voice_of(sung: &[(f64, f64, f32)], clipped: &[f64]) -> Voice {
    let mut notes = vec![f32::NAN; frame(8.3) as usize / 480];
    for &(from, to, note) in sung {
        for n in &mut notes[(from * 100.0) as usize..(to * 100.0) as usize] {
            *n = note;
        }
    }
    let mut voice = Voice::new(
        RATE,
        RATE,
        PitchTrack {
            first: 0,
            hop: 480,
            notes,
        },
    );
    voice.words = (sung.iter())
        .map(|&(from, to, _)| (frame(from), frame(to)))
        .collect();
    voice.clipped = clipped.iter().map(|&s| frame(s)).collect();
    voice
}

/// Take 1: C4 10 cents low on time, D4 40 cents low and 100 ms late, E4 on time and clipped.
/// Take 2: C4 and D4 on their notes and on time, E4 20 cents high. Take 3: only the second
/// line, E4 5 cents high.
fn voice(take: usize) -> Voice {
    match take {
        0 => voice_of(
            &[(0.0, 0.6, 59.9), (1.35, 1.875, 61.6), (2.5, 3.1, 64.0)],
            &[2.6],
        ),
        1 => voice_of(
            &[(0.0, 0.6, 60.0), (1.25, 1.875, 62.0), (2.5, 3.1, 64.2)],
            &[],
        ),
        _ => voice_of(&[(2.5, 3.1, 64.05)], &[]),
    }
}

fn heard(m: &mut Model, take: usize) -> Vec<Effect> {
    m.handle(Input::VoiceListened {
        key: key(take),
        done: VoiceDone::Found(voice(take)),
    })
}

fn asked(effects: &[Effect]) -> Vec<VoiceKey> {
    (effects.iter())
        .filter_map(|e| match e {
            Effect::ListenVoice(ask) => Some(ask.key),
            _ => None,
        })
        .collect()
}

/// The table open with every voice found.
fn open(lyrics: bool) -> Model {
    let mut m = song(lyrics);
    cmd(
        &mut m,
        Command::Arrange(ArrangeCommand::OpenTakeTable { clip: CLIP }),
    );
    for take in 0..3 {
        heard(&mut m, take);
    }
    m
}

fn table(m: &Model) -> TakeTableView {
    m.view().workspace.take_table.expect("the table is open")
}

fn engine(effects: &[Effect]) -> Vec<EngineOp> {
    (effects.iter())
        .filter_map(|e| match e {
            Effect::Engine(op) => Some(op.clone()),
            _ => None,
        })
        .collect()
}

/// The comps of the vocal clips the engine was told, as `(from, take index)`.
fn told_comps(effects: &[Effect]) -> Vec<Vec<(u64, usize)>> {
    (engine(effects).iter())
        .filter_map(|op| match op {
            EngineOp::Clips { clips, .. } => {
                Some(clips[0].comp.iter().map(|p| (p.from, p.take)).collect())
            }
            _ => None,
        })
        .collect()
}

fn hear(m: &mut Model, from: u64, take: u32) -> Vec<Effect> {
    let clip = CLIP;
    cmd(
        m,
        Command::Arrange(ArrangeCommand::HearTakeLine { clip, from, take }),
    )
}

fn choose(m: &mut Model, pieces: &[(u64, u32)]) -> Vec<Effect> {
    cmd(
        m,
        Command::Audio(AudioCommand::SetComp {
            clip: CLIP,
            span: TickSpan {
                start: 0,
                end: 4 * BAR,
            },
            pieces: (pieces.iter())
                .map(|&(from, take)| CompPiece { from, take })
                .collect(),
        }),
    )
}

/// A tick of the core thread `us` after the song's time 0, with the play line at `tick`.
fn tick_at(m: &mut Model, us: u64, tick: u64) -> Vec<Effect> {
    m.set_now(
        us,
        Some(Heard {
            tick: tick as f64,
            state: TransportState::Playing,
            lap: 0,
        }),
    );
    m.handle(Input::Tick)
}

const PLAIN: TakeCell = TakeCell {
    sung: true,
    off: None,
    off_more: 0,
    late: None,
    late_more: 0,
    clipped: 0,
    measured: true,
    best: false,
};

const NOT_SUNG: TakeCell = TakeCell {
    sung: false,
    measured: false,
    ..PLAIN
};

#[test]
fn the_table_asks_for_the_voices_one_at_a_time_and_is_no_step() {
    let mut m = song(true);
    cmd(&mut m, Command::Workspace(WorkspaceCommand::DismissHint));
    let undo = m.view().song.undo_count;
    let file = m.view().song.file;
    assert_eq!(m.view().workspace.take_table, None);
    // Not for a clip that is not there.
    cmd(
        &mut m,
        Command::Arrange(ArrangeCommand::OpenTakeTable { clip: 999 }),
    );
    assert_eq!(m.view().workspace.take_table, None);

    let effects = cmd(
        &mut m,
        Command::Arrange(ArrangeCommand::OpenTakeTable { clip: CLIP }),
    );
    assert_eq!(asked(&effects), [key(0)]);
    let t = table(&m);
    assert_eq!(
        (t.clip, t.track, t.state),
        (CLIP, VOCAL, TakeTableState::Listening)
    );
    assert_eq!(
        t.takes,
        [1, 2, 3].map(|n| TakeColumn {
            take_id: TAKES[n - 1],
            number: n as u32
        })
    );
    assert!(t.rows.is_empty());
    assert_eq!(asked(&heard(&mut m, 0)), [key(1)]);
    assert_eq!(table(&m).state, TakeTableState::Listening);
    assert_eq!(asked(&heard(&mut m, 1)), [key(2)]);
    assert_eq!(asked(&heard(&mut m, 2)), []);
    assert_eq!(table(&m).state, TakeTableState::Ready);
    assert_eq!(m.view().song.undo_count, undo, "not a step");
    assert_eq!(m.view().song.file, file, "not part of the song");

    cmd(&mut m, Command::Arrange(ArrangeCommand::CloseTakeTable));
    assert_eq!(m.view().workspace.take_table, None);
    // Open again: the voices are asked for anew only when the piano roll's book let go of
    // them, and the table comes as it was.
    cmd(
        &mut m,
        Command::Arrange(ArrangeCommand::OpenTakeTable { clip: CLIP }),
    );
    assert_eq!(table(&m).state, TakeTableState::Ready);
}

#[test]
fn a_take_that_does_not_read_has_empty_cells() {
    let mut m = song(true);
    cmd(
        &mut m,
        Command::Arrange(ArrangeCommand::OpenTakeTable { clip: CLIP }),
    );
    heard(&mut m, 0);
    let effects = m.handle(Input::VoiceListened {
        key: key(1),
        done: VoiceDone::Unreadable,
    });
    assert_eq!(asked(&effects), [key(2)]);
    heard(&mut m, 2);
    let t = table(&m);
    assert_eq!(t.state, TakeTableState::Ready);
    assert_eq!(t.rows[0].cells[1], NOT_SUNG);
    assert_eq!(t.rows[1].cells[1], NOT_SUNG);
    assert!(t.rows[1].cells[2].sung);
}

#[test]
fn the_rows_are_the_lyric_lines_cut_at_the_breath_and_the_cells_have_the_marks() {
    let m = open(true);
    let t = table(&m);
    assert!(t.lines && t.guide && !t.frozen);
    assert_eq!(t.heard, None);
    assert_eq!(t.rows.len(), 2);
    let (a, b) = (&t.rows[0], &t.rows[1]);
    assert_eq!(
        (a.text.as_str(), a.bar, a.from, a.to),
        ("きみのこえが", 1, 0, CUT)
    );
    assert_eq!(
        (b.text.as_str(), b.bar, b.from, b.to),
        ("とどくまで", 2, CUT, 4 * BAR)
    );
    assert!(a.line.is_some() && b.line.is_some() && a.line != b.line);
    // The shown take sounds all along.
    assert_eq!((a.chosen, b.chosen), (Some(TAKES[0]), Some(TAKES[0])));
    assert_eq!(
        a.cells,
        [
            TakeCell {
                off: Some(RetakeOff {
                    tick: 2 * Q,
                    key: 62,
                    cents: -40
                }),
                late: Some(RetakeLate {
                    tick: 2 * Q,
                    key: 62,
                    ms: 100
                }),
                ..PLAIN
            },
            TakeCell {
                best: true,
                ..PLAIN
            },
            // Take 3 does not sing the first line.
            NOT_SUNG,
        ]
    );
    assert_eq!(
        b.cells,
        [
            TakeCell {
                clipped: 1,
                ..PLAIN
            },
            PLAIN,
            // No marks on two takes: the one nearer its note.
            TakeCell {
                best: true,
                ..PLAIN
            },
        ]
    );
}

#[test]
fn without_a_guide_only_clipped_places_are_marked() {
    let mut m = open(true);
    cmd(
        &mut m,
        Command::Audio(AudioCommand::SetSingGuide {
            guide: GuideChoice::Off,
        }),
    );
    let t = table(&m);
    assert!(!t.guide);
    let plain = TakeCell {
        measured: false,
        ..PLAIN
    };
    // No marks on either take that sings the first line: the one that plays stays.
    assert_eq!(
        t.rows[0].cells,
        [
            TakeCell {
                best: true,
                ..plain
            },
            plain,
            NOT_SUNG
        ]
    );
    // The takes without a clipped place: the newest.
    assert_eq!(
        t.rows[1].cells,
        [
            TakeCell {
                clipped: 1,
                ..plain
            },
            plain,
            TakeCell {
                best: true,
                ..plain
            }
        ]
    );
}

#[test]
fn without_lyric_lines_the_rows_are_phrases() {
    let m = open(false);
    let t = table(&m);
    assert_eq!(t.state, TakeTableState::Ready);
    assert!(!t.lines);
    // The takes sing to 0.6 s, from 1.25 s (650 ms of silence) to 1.875 s, and from 2.5 s
    // (625 ms): three phrases, cut in the middle of each silence.
    let cut = |a: f64, b: f64| ((a + b) / 2.0 * Q as f64 / 0.625).round() as u64;
    let cuts = [cut(0.6, 1.25), cut(1.875, 2.5)];
    assert_eq!(
        t.rows.iter().map(|r| (r.from, r.to)).collect::<Vec<_>>(),
        [(0, cuts[0]), (cuts[0], cuts[1]), (cuts[1], 4 * BAR)]
    );
    assert!(t.rows.iter().all(|r| r.line.is_none() && r.text.is_empty()));
    assert_eq!(t.rows.iter().map(|r| r.bar).collect::<Vec<_>>(), [1, 1, 2]);
    // The marks are the same measures: take 1 sings D4 low and late in the second phrase.
    assert!(t.rows[1].cells[0].off.is_some() && t.rows[1].cells[0].late.is_some());
    assert!(t.rows[1].cells[1].best);
}

#[test]
fn a_cell_chosen_is_one_step_and_the_rows_stay_where_they_are() {
    let mut m = open(true);
    let before = table(&m);
    let undo = m.view().song.undo_count;
    // Enter on the second row in take 3: the pieces the clip plays with the row laid over.
    choose(&mut m, &[(0, TAKES[0]), (CUT, TAKES[2])]);
    assert_eq!(m.view().song.undo_count, undo + 1);
    let t = table(&m);
    assert_eq!(
        (t.rows[0].chosen, t.rows[1].chosen),
        (Some(TAKES[0]), Some(TAKES[2]))
    );
    let places =
        |t: &TakeTableView| -> Vec<(u64, u64)> { t.rows.iter().map(|r| (r.from, r.to)).collect() };
    assert_eq!(places(&t), places(&before));
    assert_eq!(t.rows[0].cells, before.rows[0].cells);
    // A seam put somewhere else by hand: more than one take sounds in the first row.
    choose(&mut m, &[(0, TAKES[0]), (Q, TAKES[1]), (CUT, TAKES[2])]);
    assert_eq!(table(&m).rows[0].chosen, None);
    cmd(&mut m, Command::Song(SongCommand::Undo));
    cmd(&mut m, Command::Song(SongCommand::Undo));
    assert_eq!(table(&m), before);
}

#[test]
fn a_cell_is_heard_with_the_engine_told_other_clips_and_the_song_untouched() {
    let mut m = open(true);
    let undo = m.view().song.undo_count;
    let file = m.view().song.file;
    let doc = m.play().song().doc.clone();
    m.set_now(1_000_000, None);
    let effects = hear(&mut m, CUT, TAKES[1]);
    // The clip plays the second row in take 2; from the head of the bar before the row's.
    assert_eq!(told_comps(&effects), [vec![(0, 0), (CUT, 1)]]);
    let ops = engine(&effects);
    assert_eq!(ops.last(), Some(&EngineOp::Play { from: 0 }), "{ops:?}");
    assert!(
        !ops.iter().any(|o| matches!(o, EngineOp::Loop { .. })),
        "no loop to turn off: {ops:?}"
    );
    assert_eq!(
        table(&m).heard,
        Some(TakeHeard {
            from: CUT,
            take: TAKES[1]
        })
    );
    assert_eq!(m.view().transport.state, TransportState::Playing);
    assert_eq!(m.view().song.undo_count, undo, "not a step");
    assert_eq!(m.view().song.file, file);
    assert_eq!(m.play().song().doc, doc, "the song is not touched");

    // The play line of before the start is not taken for the row's end.
    let effects = tick_at(&mut m, 1_050_000, 9 * BAR);
    assert!(engine(&effects).is_empty(), "{effects:?}");
    let effects = tick_at(&mut m, 1_300_000, 2 * BAR);
    assert!(engine(&effects).is_empty(), "{effects:?}");
    assert!(table(&m).heard.is_some());
    // A quarter note past the row: the song stops, the engine has the song's clips again,
    // and the play line is back where it played from.
    let effects = tick_at(&mut m, 9_000_000, 4 * BAR + HEARD_TAIL);
    let ops = engine(&effects);
    assert!(matches!(ops[0], EngineOp::Stop { .. }), "{ops:?}");
    assert_eq!(told_comps(&effects), [vec![]]);
    assert_eq!(ops.last(), Some(&EngineOp::Locate { tick: 0 }), "{ops:?}");
    assert_eq!(table(&m).heard, None);
    assert_eq!(m.view().transport.state, TransportState::Stopped);
    assert_eq!(m.view().transport.position, 0);
    assert_eq!(m.view().song.undo_count, undo);
}

#[test]
fn the_cell_that_plays_already_is_heard_as_the_song_is() {
    let mut m = open(true);
    let effects = hear(&mut m, 0, TAKES[0]);
    assert_eq!(told_comps(&effects), Vec::<Vec<(u64, usize)>>::new());
    assert!(engine(&effects).contains(&EngineOp::Play { from: 0 }));
    assert!(table(&m).heard.is_some());
    // Another cell while it plays: stopped, told, played again.
    let effects = hear(&mut m, 0, TAKES[1]);
    let ops = engine(&effects);
    assert!(matches!(ops[0], EngineOp::Stop { .. }), "{ops:?}");
    assert_eq!(told_comps(&effects), [vec![(0, 1), (CUT, 0)]]);
    // Back to the one that plays: the engine gets the song's clips.
    let effects = hear(&mut m, 0, TAKES[0]);
    assert_eq!(told_comps(&effects), [vec![]]);
    // Stopped by hand: nothing more to tell.
    let effects = cmd(&mut m, Command::Transport(TransportCommand::PlayStop));
    assert_eq!(told_comps(&effects), Vec::<Vec<(u64, usize)>>::new());
    assert_eq!(table(&m).heard, None);
}

#[test]
fn the_loop_is_off_while_a_cell_is_heard() {
    let mut m = open(true);
    cmd(&mut m, Command::Transport(TransportCommand::ToggleLoop));
    assert!(m.play().song().session.loop_on);
    let effects = hear(&mut m, CUT, TAKES[1]);
    let off = EngineOp::Loop {
        start: 0,
        end: 0,
        on: false,
    };
    assert!(engine(&effects).contains(&off), "{effects:?}");
    let effects = cmd(&mut m, Command::Transport(TransportCommand::PlayStop));
    let ops = engine(&effects);
    assert!(
        ops.iter()
            .any(|o| matches!(o, EngineOp::Loop { on: true, .. })),
        "{ops:?}"
    );
    assert_eq!(told_comps(&effects), [vec![]]);
    assert!(
        m.play().song().session.loop_on,
        "the song's loop is on still"
    );
}

#[test]
fn what_is_heard_ends_when_the_song_stops_the_table_closes_or_the_line_is_moved() {
    // Space: the song stops where it is and the engine has the song's clips again.
    let mut m = open(true);
    hear(&mut m, CUT, TAKES[1]);
    let effects = cmd(&mut m, Command::Transport(TransportCommand::PlayStop));
    assert_eq!(told_comps(&effects), [vec![]]);
    assert_eq!(table(&m).heard, None);

    // Esc closes the table before a band, and stops what is heard.
    hear(&mut m, CUT, TAKES[1]);
    let band = meloet_protocol::Band::Mixer;
    cmd(
        &mut m,
        Command::Workspace(WorkspaceCommand::ToggleBand { band }),
    );
    let open = |m: &Model| m.view().workspace.layout.lower.len();
    assert_eq!(open(&m), 1);
    let effects = cmd(&mut m, Command::Workspace(WorkspaceCommand::Back));
    let ops = engine(&effects);
    assert!(matches!(ops[0], EngineOp::Stop { .. }), "{ops:?}");
    assert_eq!(told_comps(&effects), [vec![]]);
    assert_eq!(m.view().workspace.take_table, None);
    assert_eq!(open(&m), 1, "the band stays open");
    assert_eq!(m.view().transport.state, TransportState::Stopped);

    // The play line put somewhere by hand: the song plays on from there, as it is.
    cmd(
        &mut m,
        Command::Arrange(ArrangeCommand::OpenTakeTable { clip: CLIP }),
    );
    hear(&mut m, CUT, TAKES[1]);
    let effects = cmd(
        &mut m,
        Command::Transport(TransportCommand::Locate { tick: 3 * BAR }),
    );
    assert_eq!(told_comps(&effects), [vec![]]);
    assert_eq!(table(&m).heard, None);
    assert_eq!(m.view().transport.state, TransportState::Playing);

    // Another song: the table closes.
    let same = m.play().song().clone();
    m.play_mut().replace_song(same, false, &mut Vec::new());
    cmd(&mut m, Command::Workspace(WorkspaceCommand::DismissHint));
    assert_eq!(m.view().workspace.take_table, None);
}

#[test]
fn a_cell_chosen_while_it_is_heard_tells_the_engine_once() {
    let mut m = open(true);
    m.set_now(1_000_000, None);
    hear(&mut m, CUT, TAKES[1]);
    // Enter: the step tells the engine the song's clips, which play what is heard.
    let effects = choose(&mut m, &[(0, TAKES[0]), (CUT, TAKES[1])]);
    assert_eq!(told_comps(&effects), [vec![(0, 0), (CUT, 1)]]);
    assert!(table(&m).heard.is_some(), "it plays on to the row's end");
    assert_eq!(m.view().transport.state, TransportState::Playing);
    tick_at(&mut m, 1_300_000, 2 * BAR);
    let effects = tick_at(&mut m, 9_000_000, 4 * BAR + HEARD_TAIL);
    let ops = engine(&effects);
    assert!(matches!(ops[0], EngineOp::Stop { .. }), "{ops:?}");
    assert_eq!(told_comps(&effects), Vec::<Vec<(u64, usize)>>::new());
    assert_eq!(table(&m).heard, None);
}

#[test]
fn a_cell_that_cannot_be_heard_does_nothing() {
    let mut m = song(true);
    cmd(
        &mut m,
        Command::Arrange(ArrangeCommand::OpenTakeTable { clip: CLIP }),
    );
    // Still listening: no rows.
    assert!(engine(&hear(&mut m, 0, TAKES[0])).is_empty());
    for take in 0..3 {
        heard(&mut m, take);
    }
    // A cell that is not sung, a row and a take the table does not have, another clip.
    assert!(engine(&hear(&mut m, 0, TAKES[2])).is_empty());
    assert!(engine(&hear(&mut m, BAR, TAKES[0])).is_empty());
    assert!(engine(&hear(&mut m, CUT, 999)).is_empty());
    let other = Command::Arrange(ArrangeCommand::HearTakeLine {
        clip: 999,
        from: 0,
        take: TAKES[0],
    });
    assert!(engine(&cmd(&mut m, other)).is_empty());
    assert_eq!(table(&m).heard, None);
    // Nothing while recording.
    cmd(&mut m, Command::Transport(TransportCommand::Record));
    assert!(m.play().busy());
    let before = m.view().transport;
    hear(&mut m, CUT, TAKES[1]);
    assert_eq!(table(&m).heard, None);
    assert_eq!(m.view().transport, before);
}

#[test]
fn a_recording_started_while_a_cell_is_heard_gets_the_songs_clips() {
    let mut m = open(true);
    hear(&mut m, CUT, TAKES[1]);
    let effects = cmd(&mut m, Command::Transport(TransportCommand::Record));
    assert!(m.play().busy());
    assert_eq!(told_comps(&effects), [vec![]]);
    assert_eq!(table(&m).heard, None);
}

/// Keeps in `last` the clips of the vocal track the engine was told last.
fn told_clips(last: &mut Option<String>, effects: &[Effect]) {
    for op in engine(effects) {
        if let EngineOp::Clips { clips, .. } = op {
            *last = Some(format!("{clips:?}"));
        }
    }
}

/// A proposal that shows take 2 of the vocal clip. It waits.
fn propose_take_2(m: &mut Model) -> u32 {
    let mut to = m.play().song().doc.clone();
    let track = (to.tracks.iter_mut())
        .find(|t| t.id == TrackId(VOCAL))
        .unwrap();
    Arc::make_mut(&mut Arc::make_mut(track).clips[0]).active = 1;
    m.play_mut().propose(to).expect("a proposal")
}

fn hear_proposal(m: &mut Model, proposal: u32) -> Vec<Effect> {
    let parts = m.view().workspace.proposals.unwrap().list[0].parts.len() as u32;
    let parts = (0..parts).collect();
    cmd(m, Command::Ai(AiCommand::HearProposal { proposal, parts }))
}

fn proposal_heard(m: &Model) -> bool {
    m.view().workspace.proposals.unwrap().heard.is_some()
}

#[test]
fn a_cell_heard_while_a_proposal_is_heard_ends_the_proposal_and_the_engine_has_the_song_after() {
    // The clips of a cell heard from the song, and the song's when it ends.
    let (cell, songs) = {
        let mut twin = open(true);
        let (mut cell, mut songs) = (None, None);
        told_clips(&mut cell, &hear(&mut twin, CUT, TAKES[1]));
        let stop = Command::Transport(TransportCommand::PlayStop);
        told_clips(&mut songs, &cmd(&mut twin, stop));
        (cell, songs)
    };
    assert!(cell.is_some() && songs.is_some() && cell != songs);

    let mut m = open(true);
    let doc = m.play().song().doc.clone();
    let id = propose_take_2(&mut m);
    let mut last = None;
    told_clips(&mut last, &hear_proposal(&mut m, id));
    assert!(proposal_heard(&m));
    assert!(last.is_some() && last != songs, "the proposal's clips play");

    told_clips(&mut last, &hear(&mut m, CUT, TAKES[1]));
    assert!(table(&m).heard.is_some());
    assert!(!proposal_heard(&m), "the cell is one of the song");
    assert_eq!(last, cell);

    let stop = Command::Transport(TransportCommand::PlayStop);
    told_clips(&mut last, &cmd(&mut m, stop));
    assert_eq!(table(&m).heard, None);
    assert_eq!(last, songs, "the engine has the song's clips");
    assert!(!m.play().hears_proposal() && m.play().listening().is_none());
    assert_eq!(m.play().song().doc, doc);
}

#[test]
fn a_proposal_heard_while_a_cell_is_heard_ends_the_cell_first() {
    // The clips of the proposal heard from the song, and the song's when it ends.
    let (proposed, songs) = {
        let mut twin = open(true);
        let id = propose_take_2(&mut twin);
        let (mut proposed, mut songs) = (None, None);
        told_clips(&mut proposed, &hear_proposal(&mut twin, id));
        let end = Command::Ai(AiCommand::EndHearProposal);
        told_clips(&mut songs, &cmd(&mut twin, end));
        (proposed, songs)
    };
    assert!(proposed.is_some() && songs.is_some() && proposed != songs);

    let mut m = open(true);
    let id = propose_take_2(&mut m);
    let mut last = None;
    told_clips(&mut last, &hear(&mut m, CUT, TAKES[1]));
    assert!(table(&m).heard.is_some());

    told_clips(&mut last, &hear_proposal(&mut m, id));
    assert_eq!(table(&m).heard, None, "the cell ends");
    assert_eq!(m.view().transport.state, TransportState::Stopped);
    assert!(proposal_heard(&m));
    assert_eq!(last, proposed, "the proposal's clips play");

    let end = Command::Ai(AiCommand::EndHearProposal);
    told_clips(&mut last, &cmd(&mut m, end));
    assert_eq!(last, songs, "the engine has the song's clips");
    assert!(!m.play().hears_proposal());
}

#[test]
fn the_table_closes_when_its_clip_has_one_take_left() {
    let mut m = open(true);
    cmd(
        &mut m,
        Command::Arrange(ArrangeCommand::DeleteOtherTakes { clip: CLIP }),
    );
    assert_eq!(m.view().workspace.take_table, None);
    cmd(&mut m, Command::Song(SongCommand::Undo));
    assert_eq!(m.view().workspace.take_table, None, "it stays closed");
}
