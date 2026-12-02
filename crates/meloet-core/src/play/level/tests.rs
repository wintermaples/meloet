use std::sync::Arc;

use meloet_model::song::{Clip, ClipTake, ClipTakes, Track};
use meloet_model::{
    AudioId, AudioShape, AudioSource, AudioTake, AutoTarget, ClipId, FileClock, Gain, LaneHome,
    TakeId, TempoMap, TrackColor, TrackId, TrackKind,
};
use meloet_protocol::{
    ArrangeCommand, AudioCommand, Command, EvenLevelAsk, LevelInto, LevelPointView, LevelingView,
    SelectedParams, SongCommand, StatusMessage, StepName, StepWhat,
};

use super::super::tests::{cmd, ready, status};
use crate::ai::{AiAnalysis, AiLoudness, AiSection};
use crate::exporting::{ExportAsk, ExportJob, ExportNews};
use crate::level::{LevelDone, LevelFileAsk, LevelKey, Word};
use crate::state::{Effect, Input, Model};

const Q: u64 = meloet_model::TICKS_PER_QUARTER;
const BAR: u64 = 4 * Q;
const CLIP: u32 = 31;
const RATE: u32 = 48_000;
const KEY: LevelKey = LevelKey {
    uid: [3; 16],
    first_frame: 0,
    frames: 400_000,
};

/// The new song with a vocal track (id 3) whose one clip (id 31) is bars 1 to 4 and plays a
/// file of 48 kHz at its own speed.
fn song() -> Model {
    let mut m = ready();
    let mut song = m.play().song().clone();
    let keys = Track::clone(&song.doc.tracks[0]);
    let source = Arc::new(AudioSource {
        id: AudioId(30),
        uid: KEY.uid,
        file: "歌.wav".into(),
        frames: 4_800_000,
        sample_rate: RATE,
        channels: 1,
        bits: Some(24),
        sha256: None,
    });
    song.doc.tracks.push(Arc::new(Track {
        id: TrackId(3),
        name: "歌".into(),
        color: TrackColor::for_index(2),
        kind: TrackKind::Vocal {
            input: meloet_model::VocalInput::Mono1,
        },
        clips: vec![Arc::new(Clip {
            id: ClipId(CLIP),
            name: "サビ".into(),
            start: 0,
            end: 4 * BAR,
            takes: ClipTakes::Vocal {
                takes: vec![ClipTake {
                    take: Arc::new(AudioTake {
                        id: TakeId(33),
                        source: source.clone(),
                        first_frame: KEY.first_frame,
                        frames: KEY.frames,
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
            level: meloet_model::ClipLevel::NONE,
        })],
        ..keys
    }));
    song.doc.audio = Arc::new(vec![source]);
    song.doc.next_id = 40;
    m.play_mut().replace_song(song, false, &mut Vec::new());
    cmd(
        &mut m,
        Command::Arrange(ArrangeCommand::SelectClip { clip: Some(CLIP) }),
    );
    m
}

fn steps(m: &Model) -> u32 {
    m.view().song.undo_count
}

fn last_row(m: &Model) -> meloet_protocol::HistoryRow {
    let n = steps(m);
    m.history_rows(n, n).remove(0)
}

fn line(m: &Model) -> Vec<LevelPointView> {
    let view = m.view();
    let clip = (view.song.tracks.iter())
        .flat_map(|t| t.clips.iter())
        .find(|c| c.id == CLIP)
        .unwrap();
    clip.audio.as_ref().unwrap().level.clone()
}

fn pt(tick: u64, db: f32) -> LevelPointView {
    LevelPointView { tick, db }
}

fn leveling(m: &Model) -> Option<LevelingView> {
    match m.view().params.selected {
        Some(SelectedParams::Clip(c)) => c.leveling,
        _ => None,
    }
}

/// The tick the frame of the file sounds at.
fn tick_of(m: &Model, frame: u64) -> u64 {
    let doc = &m.play().song().doc;
    let (_, clip) = doc.clip(ClipId(CLIP)).unwrap();
    let map = TempoMap::new(&doc.timeline);
    let tick = FileClock::of_clip(clip)
        .unwrap()
        .tick_at(&map, frame as f64);
    tick.round() as u64
}

fn asks(effects: &[Effect]) -> Vec<LevelFileAsk> {
    (effects.iter())
        .filter_map(|e| match e {
            Effect::ListenLevel(ask) => Some(*ask),
            _ => None,
        })
        .collect()
}

fn jobs(effects: &[Effect]) -> Vec<ExportJob> {
    (effects.iter())
        .filter_map(|e| match e {
            Effect::Export(ExportAsk::Render(job)) => Some(ExportJob::clone(job)),
            _ => None,
        })
        .collect()
}

/// Three words of half a second at −20, −26 and −14 dB.
fn words() -> Vec<Word> {
    let w = |from: u64, db: f32| Word {
        from,
        to: from + 24_000,
        db,
    };
    vec![w(48_000, -20.0), w(96_000, -26.0), w(144_000, -14.0)]
}

fn ask(into: LevelInto) -> EvenLevelAsk {
    EvenLevelAsk {
        strength: 100,
        most_db: 12.0,
        target_db: None,
        into,
    }
}

#[test]
fn points_are_put_moved_and_taken_away_one_step_each() {
    let mut m = song();
    cmd(
        &mut m,
        Command::Audio(AudioCommand::AddLevelPoint {
            clip: CLIP,
            tick: Q,
            db: 3.0,
        }),
    );
    assert_eq!(line(&m), [pt(0, 0.0), pt(Q, 3.0), pt(4 * BAR, 0.0)]);
    assert_eq!(steps(&m), 1);
    let row = last_row(&m);
    assert_eq!(row.name, StepName::AddLevelPoint);
    assert_eq!(
        row.what,
        StepWhat::Name {
            name: "サビ".into()
        }
    );

    cmd(
        &mut m,
        Command::Audio(AudioCommand::MoveLevelPoint {
            clip: CLIP,
            from: Q,
            tick: 2 * Q,
            db: -4.5,
        }),
    );
    assert_eq!(line(&m)[1], pt(2 * Q, -4.5));
    assert_eq!(last_row(&m).name, StepName::MoveLevelPoint);
    // A point the line does not have: nothing.
    cmd(
        &mut m,
        Command::Audio(AudioCommand::MoveLevelPoint {
            clip: CLIP,
            from: Q,
            tick: 3 * Q,
            db: 0.0,
        }),
    );
    assert_eq!(steps(&m), 2);

    cmd(
        &mut m,
        Command::Audio(AudioCommand::DeleteLevelPoint {
            clip: CLIP,
            tick: 0,
        }),
    );
    assert_eq!(line(&m), [pt(2 * Q, -4.5), pt(4 * BAR, 0.0)]);
    assert_eq!(last_row(&m).name, StepName::DeleteLevelPoint);
    cmd(
        &mut m,
        Command::Audio(AudioCommand::ClearLevel { clip: CLIP }),
    );
    assert!(line(&m).is_empty());
    assert_eq!(last_row(&m).name, StepName::ClearLevel);
    assert_eq!(steps(&m), 4);
    cmd(&mut m, Command::Song(SongCommand::Undo));
    assert_eq!(line(&m), [pt(2 * Q, -4.5), pt(4 * BAR, 0.0)]);
}

#[test]
fn the_words_are_measured_once_and_the_line_is_one_step() {
    let mut m = song();
    let effects = cmd(
        &mut m,
        Command::Audio(AudioCommand::EvenLevel {
            clip: CLIP,
            ask: ask(LevelInto::Clip),
        }),
    );
    assert_eq!(
        asks(&effects),
        [LevelFileAsk {
            key: KEY,
            source_rate: RATE,
            sample_rate: RATE,
        }]
    );
    assert_eq!(leveling(&m), Some(LevelingView::Listening));
    // Asked again meanwhile: nothing more.
    let again = cmd(
        &mut m,
        Command::Audio(AudioCommand::EvenLevel {
            clip: CLIP,
            ask: ask(LevelInto::Clip),
        }),
    );
    assert!(asks(&again).is_empty());
    assert_eq!(steps(&m), 0);

    m.handle(Input::LevelListened {
        key: KEY,
        done: LevelDone::Found(words()),
    });
    assert_eq!(leveling(&m), None);
    assert_eq!(steps(&m), 1);
    assert_eq!(last_row(&m).name, StepName::EvenLevel);
    let at = |frame: u64| tick_of(&m, frame);
    assert_eq!(
        line(&m),
        [
            pt(at(48_000), 0.0),
            pt(at(72_000), 0.0),
            pt(at(96_000), 6.0),
            pt(at(120_000), 6.0),
            pt(at(144_000), -6.0),
            pt(at(168_000), -6.0),
        ]
    );
    assert_eq!(
        status(&m),
        Some(StatusMessage::LevelEvened {
            clip: "サビ".into(),
            words: 3,
        })
    );
    // Half as strong: the words are kept, nothing is asked for again.
    let effects = cmd(
        &mut m,
        Command::Audio(AudioCommand::EvenLevel {
            clip: CLIP,
            ask: EvenLevelAsk {
                strength: 50,
                ..ask(LevelInto::Clip)
            },
        }),
    );
    assert!(asks(&effects).is_empty());
    assert_eq!(steps(&m), 2);
    assert_eq!(line(&m)[2], pt(tick_of(&m, 96_000), 3.0));
}

#[test]
fn a_clip_that_changed_meanwhile_is_left_alone_and_silence_says_so() {
    let mut m = song();
    cmd(
        &mut m,
        Command::Audio(AudioCommand::EvenLevel {
            clip: CLIP,
            ask: ask(LevelInto::Clip),
        }),
    );
    cmd(
        &mut m,
        Command::Audio(AudioCommand::SetClipField {
            clip: CLIP,
            field: meloet_protocol::ClipField::Length,
            value: (2 * BAR) as f64,
        }),
    );
    let before = steps(&m);
    m.handle(Input::LevelListened {
        key: KEY,
        done: LevelDone::Found(words()),
    });
    assert_eq!(steps(&m), before);
    assert_eq!(leveling(&m), None);

    let mut m = song();
    cmd(
        &mut m,
        Command::Audio(AudioCommand::EvenLevel {
            clip: CLIP,
            ask: ask(LevelInto::Clip),
        }),
    );
    m.handle(Input::LevelListened {
        key: KEY,
        done: LevelDone::Found(Vec::new()),
    });
    assert_eq!(
        status(&m),
        Some(StatusMessage::LevelNoWords {
            clip: "サビ".into()
        })
    );
    let mut m = song();
    cmd(
        &mut m,
        Command::Audio(AudioCommand::EvenLevel {
            clip: CLIP,
            ask: ask(LevelInto::Clip),
        }),
    );
    m.handle(Input::LevelListened {
        key: KEY,
        done: LevelDone::Unreadable,
    });
    assert_eq!(
        status(&m),
        Some(StatusMessage::LevelFailed {
            clip: "サビ".into()
        })
    );
    assert_eq!(steps(&m), 0);
}

#[test]
fn into_the_lane_the_accompaniment_is_rendered_and_measured_first() {
    let mut m = song();
    cmd(
        &mut m,
        Command::Audio(AudioCommand::EvenLevel {
            clip: CLIP,
            ask: ask(LevelInto::TrackVolume),
        }),
    );
    let effects = m.handle(Input::LevelListened {
        key: KEY,
        done: LevelDone::Found(words()),
    });
    let jobs = jobs(&effects);
    assert_eq!(jobs.len(), 1);
    let job = &jobs[0];
    assert!(job.id >= crate::state::LEVEL_JOBS);
    // The song without the clip's track's clips, around the clip.
    let vocal = job.doc.track(TrackId(3)).unwrap();
    assert!(vocal.clips.is_empty());
    assert_eq!(job.span.start(), 0);
    assert!(job.span.end() > 4 * BAR);
    let cuts = job.measure.as_ref().unwrap().cuts.clone();
    assert!(cuts.len() > 30 && cuts.windows(2).all(|w| w[0] < w[1]));
    assert_eq!(
        leveling(&m),
        Some(LevelingView::Accompaniment { percent: 0 })
    );
    m.handle(Input::Export(ExportNews::Counted {
        job: job.id,
        percent: 40,
        peak_db: None,
        over: 0,
        length_s: 9,
        remaining_s: None,
        lufs: None,
        true_peak_db: None,
        done: false,
    }));
    assert_eq!(
        leveling(&m),
        Some(LevelingView::Accompaniment { percent: 40 })
    );

    // The same accompaniment all along: each word goes as far as into the clip.
    let edges: Vec<u64> = (std::iter::once(job.span.start()))
        .chain(cuts.iter().copied())
        .chain(std::iter::once(job.span.end()))
        .collect();
    let sections = (edges.windows(2))
        .map(|e| AiSection {
            start: e[0],
            end: e[1],
            passes: vec![AiLoudness {
                rms: 0.1,
                ..AiLoudness::default()
            }],
        })
        .collect();
    let analysis = AiAnalysis {
        bands: Vec::new(),
        window_s: 0.0,
        levels: Vec::new(),
        overlaps: Vec::new(),
        sections,
    };
    m.handle(Input::Export(ExportNews::Measured {
        job: job.id,
        passes: Vec::new(),
        analysis: Some(Box::new(analysis)),
        captured: None,
        clash: None,
    }));
    assert_eq!(leveling(&m), None);
    assert_eq!(steps(&m), 1);
    let row = last_row(&m);
    assert_eq!(row.name, StepName::EvenLevel);
    assert!(matches!(row.what, StepWhat::Track { .. }));
    // The clip has no line; the track's volume lane raises the second word and lowers the
    // third.
    assert!(line(&m).is_empty());
    let doc = &m.play().song().doc;
    let lane = doc
        .lane_of(LaneHome::Track(TrackId(3)), AutoTarget::Volume)
        .unwrap();
    let middle = |frame: u64| tick_of(&m, frame + 12_000);
    let at = |frame: u64| Gain::from_position(lane.value_at(middle(frame)).unwrap()).db();
    assert_eq!(at(48_000), Some(0.0));
    assert_eq!(at(96_000), Some(6.0));
    assert_eq!(at(144_000), Some(-6.0));
    // Outside the clip the fader's value stays.
    assert_eq!(
        Gain::from_position(lane.value_at(5 * BAR).unwrap()).db(),
        Some(0.0)
    );
}

#[test]
fn the_engine_gets_the_line_in_song_frames() {
    let mut m = song();
    cmd(
        &mut m,
        Command::Audio(AudioCommand::AddLevelPoint {
            clip: CLIP,
            tick: Q,
            db: -6.0,
        }),
    );
    let doc = &m.play().song().doc;
    let map = TempoMap::new(&doc.timeline);
    let clips = doc.track(TrackId(3)).unwrap().clips.clone();
    let (table, _) = crate::pcm::clip_tables(&map, RATE, &clips);
    let frame = |tick: u64| meloet_engine::song_frame(&map, tick as f64, f64::from(RATE));
    assert_eq!(
        table.line(0),
        [
            meloet_engine::LevelFrame { frame: 0, db: 0.0 },
            meloet_engine::LevelFrame {
                frame: frame(Q),
                db: -6.0
            },
            meloet_engine::LevelFrame {
                frame: frame(4 * BAR),
                db: 0.0
            },
        ]
    );
    let half = 10f64.powf(-6.0 / 20.0) as f32;
    // The point lies between two frames of the grid: a little off, never more.
    assert!((table.gain_at(frame(Q)) - half).abs() < 1e-3);
}
