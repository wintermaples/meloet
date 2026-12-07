//! What arrives while a batch is open: which inputs wait and which pass, and what a waiting
//! one meets once the batch is made one step or taken back.

use std::sync::Arc;

use meloet_model::song::{Clip, ClipTake, ClipTakes, Track};
use meloet_model::{
    AudioId, AudioShape, AudioSource, AudioTake, ClipId, Doc, TakeId, TrackColor, TrackId,
    TrackKind,
};
use meloet_protocol::{
    AudioCommand, Command, EvenLevelAsk, LevelInto, MixerCommand, NotesCommand, SamplerLayout,
    ShelfCommand, SongCommand, StepName,
};
use meloet_smf::smf::{Smf, SmfNote, SmfTrack};

use super::super::{Hold, hold_of};
use super::{counts, doc, done, gain, refused, rename, rows, screen, serve};
use crate::ai::{AiAnalysis, AiAsk, AiLoudness, AiRefusal, AiSection};
use crate::exporting::{ExportAsk, ExportNews};
use crate::level::{LevelDone, LevelKey, Word};
use crate::onsets::{OnsetKey, Onsets, OnsetsDone};
use crate::play::RecordReport;
use crate::play::tests::{cmd, ready};
use crate::samplerstore::{PieceFacts, PieceKey};
use crate::state::{Effect, Input, Model, PluginSaid, StateAsk};

const BAR: u64 = 4 * meloet_model::TICKS_PER_QUARTER;
const CLIP: u32 = 31;
const RATE: u32 = 48_000;
const UID: [u8; 16] = [3; 16];
const FRAMES: u64 = 400_000;

/// The new song with a vocal track (id 3) whose one clip (id 31) is bars 1 to 4 and sounds
/// the first 400 000 frames of a file of 48 kHz.
fn song() -> Model {
    let mut m = ready();
    let mut song = m.play().song().clone();
    let keys = Track::clone(&song.doc.tracks[0]);
    let source = Arc::new(AudioSource {
        id: AudioId(30),
        uid: UID,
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
            level: meloet_model::ClipLevel::NONE,
        })],
        ..keys
    }));
    song.doc.audio = Arc::new(vec![source]);
    song.doc.next_id = 40;
    m.play_mut().replace_song(song, false, &mut Vec::new());
    m
}

fn piece() -> PieceKey {
    PieceKey {
        uid: UID,
        file: "歌.wav".into(),
        first_frame: 0,
        frames: FRAMES,
    }
}

fn facts() -> PieceFacts {
    PieceFacts {
        sample_rate: RATE,
        frames: FRAMES,
        onsets: Arc::new([]),
        tempo: None,
    }
}

fn even(m: &mut Model, into: LevelInto) -> Vec<Effect> {
    let ask = EvenLevelAsk {
        strength: 100,
        most_db: 12.0,
        target_db: None,
        into,
    };
    cmd(
        m,
        Command::Audio(AudioCommand::EvenLevel { clip: CLIP, ask }),
    )
}

/// The words of the clip were listened to: three, of different loudness.
fn level_listened() -> Input {
    let word = |from: u64, db: f32| Word {
        from,
        to: from + 24_000,
        db,
    };
    Input::LevelListened {
        key: LevelKey {
            uid: UID,
            first_frame: 0,
            frames: FRAMES,
        },
        done: LevelDone::Found(vec![
            word(48_000, -20.0),
            word(96_000, -26.0),
            word(144_000, -14.0),
        ]),
    }
}

/// 「サンプラーにする」 of the clip waits for its piece: the piece, read.
fn piece_wanted(m: &mut Model) -> Input {
    let layout = SamplerLayout::Keys;
    let make = ShelfCommand::MakeSampler { clip: CLIP, layout };
    let effects = cmd(m, Command::Shelf(make));
    assert!(effects.iter().any(|e| matches!(e, Effect::LoadPiece(_))));
    Input::PieceLoaded(piece(), facts())
}

/// 「大きさをそろえる」 into the clip waits for its words: the words.
fn words_wanted(m: &mut Model) -> Input {
    let effects = even(m, LevelInto::Clip);
    assert!(effects.iter().any(|e| matches!(e, Effect::ListenLevel(_))));
    level_listened()
}

/// The job that measures the accompaniment of 「大きさをそろえる」 into the track's volume.
fn level_job(m: &mut Model) -> crate::exporting::ExportJob {
    even(m, LevelInto::TrackVolume);
    let effects = m.handle(level_listened());
    let job = effects.iter().find_map(|e| match e {
        Effect::Export(ExportAsk::Render(job)) => Some(job.clone()),
        _ => None,
    });
    *job.expect("the accompaniment is rendered")
}

/// That job waits for what it measures: the measurement.
fn measurement_wanted(m: &mut Model) -> Input {
    let job = level_job(m);
    let cuts = &job.measure.as_ref().unwrap().cuts;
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
    Input::Export(ExportNews::Measured {
        job: job.id,
        passes: Vec::new(),
        analysis: Some(Box::new(AiAnalysis {
            bands: Vec::new(),
            window_s: 0.0,
            levels: Vec::new(),
            overlaps: Vec::new(),
            sections,
        })),
        captured: None,
        clash: None,
    })
}

/// How far that job is.
fn job_counted(m: &mut Model) -> Input {
    let job = level_job(m);
    Input::Export(ExportNews::Counted {
        job: job.id,
        percent: 40,
        peak_db: None,
        over: 0,
        length_s: 9,
        remaining_s: None,
        lufs: None,
        true_peak_db: None,
        done: false,
    })
}

/// 「型を取る」 of the clip waits for its onsets: the onsets.
fn onsets_wanted(m: &mut Model) -> Input {
    let extract = NotesCommand::ExtractGroove { clip: CLIP };
    let effects = cmd(m, Command::Notes(extract));
    let key = effects.iter().find_map(|e| match e {
        Effect::ListenOnsets(ask) => Some(ask.key),
        _ => None,
    });
    let frames = vec![600, 9_000];
    Input::OnsetsListened {
        key: key.expect("the onsets are asked for"),
        done: OnsetsDone::Found(Onsets {
            strengths: vec![1.0; frames.len()],
            frames,
            tempo: None,
        }),
    }
}

/// A MIDI file whose tempo and meter are the song's was read: it goes in with no question.
fn midi_read(m: &mut Model) -> Input {
    let bpm = m.play().song().doc.timeline.tempo.centi() / 100;
    Input::MidiRead {
        name: "song.mid".into(),
        origin: 0,
        goes: crate::state::MidiGoes::Asking,
        file: Some(Box::new(Smf {
            format: 1,
            division: 480,
            tracks: vec![
                SmfTrack {
                    tempos: vec![(0, 60_000_000 / bpm)],
                    ..SmfTrack::default()
                },
                SmfTrack {
                    name: Some("Lead".into()),
                    notes: vec![SmfNote {
                        start: 0,
                        end: 480,
                        channel: 0,
                        key: 72,
                        velocity: 90,
                    }],
                    ..SmfTrack::default()
                },
            ],
        })),
        too_many: false,
        serial: m.play().serial(),
    }
}

fn said(said: PluginSaid) -> Input {
    Input::PluginSaid { ticket: 99, said }
}

fn undo(m: &mut Model) {
    cmd(m, Command::Song(SongCommand::Undo));
}

/// One kind of input that can arrive while a batch is open.
struct Arrives {
    what: &'static str,
    /// Makes the song wait for the input, before the batch begins, and gives the input.
    input: fn(&mut Model) -> Input,
    /// Whether it waits for the batch.
    waits: bool,
    /// Whether it makes a step when it is handled.
    step: bool,
}

fn arrivals() -> Vec<Arrives> {
    let waits = |what, input, step| Arrives {
        what,
        input,
        waits: true,
        step,
    };
    let passes = |what, input| Arrives {
        what,
        input,
        waits: false,
        step: false,
    };
    vec![
        waits(
            "an intent of the screen",
            |_| Input::Command(Command::Mixer(MixerCommand::ToggleMute { track: 3 })),
            true,
        ),
        waits("a MIDI file read", midi_read, true),
        waits("the words of a clip listened to", words_wanted, true),
        waits(
            "the accompaniment of the words measured",
            measurement_wanted,
            true,
        ),
        waits("a piece read for a sound to make", piece_wanted, true),
        waits("the onsets of a clip listened to", onsets_wanted, true),
        waits(
            "a plugin said its state by itself",
            |_| {
                said(PluginSaid::State {
                    ask: StateAsk::Base,
                    state: None,
                })
            },
            false,
        ),
        passes("a plugin answered a read of its state", |_| {
            said(PluginSaid::State {
                ask: StateAsk::Read,
                state: None,
            })
        }),
        passes("a recording stopped, long over", |_| {
            Input::Record(RecordReport::Stopped {
                t_us: 0,
                tick: 0.0,
                lap: 0,
            })
        }),
        passes("a plugin loaded", |_| Input::PluginLoaded { ticket: 99 }),
        passes("a piece that does not read", |m| {
            let Input::PieceLoaded(key, _) = piece_wanted(m) else {
                unreachable!()
            };
            Input::PieceUnreadable(key)
        }),
        passes("how far the measuring is", job_counted),
        passes("the screen came up", |_| Input::ScreenUp),
        passes("time", |_| Input::Tick),
    ]
}

/// The batch 1 with two steps in it, opened over what `arrives` waits for. Returns the
/// input and the song before the batch.
fn open_over(m: &mut Model, arrives: &Arrives) -> (Input, Doc) {
    let input = (arrives.input)(m);
    assert_eq!(counts(m), (0, 0), "{}", arrives.what);
    let before = doc(m);
    let t = before.tracks[0].id.0;
    done(m, AiAsk::Begin { batch: 1 });
    done(m, screen(1, gain(t, -3.0)));
    done(m, screen(1, rename(t, "a")));
    (input, before)
}

/// The input arrives: nothing but the batch has made a step, and the batch goes on.
fn arrive(m: &mut Model, arrives: &Arrives, input: Input) {
    let what = arrives.what;
    m.handle(input);
    assert_eq!(counts(m), (2, 0), "{what}: a step inside the open batch");
    assert_eq!(m.held_counts(), (u64::from(arrives.waits), 0), "{what}");
    assert_eq!(m.take_held(), None, "{what}: nothing is served meanwhile");
    let t = doc(m).tracks[0].id.0;
    done(m, screen(1, rename(t, "b")));
    assert_eq!(counts(m), (3, 0), "{what}");
}

/// What waited is served: once, as a step of its own where it makes one, and its undo
/// brings back the song `closed`.
fn served(m: &mut Model, arrives: &Arrives, closed: &Doc) {
    let what = arrives.what;
    let (steps, _) = counts(m);
    assert_eq!(serve(m).0, usize::from(arrives.waits), "{what}");
    assert_eq!(m.held_counts().1, u64::from(arrives.waits), "{what}");
    assert_eq!(serve(m).0, 0, "{what}: served once");
    let now = (steps + u32::from(arrives.step), 0);
    assert_eq!(counts(m), now, "{what}: {:?}", rows(m));
    if arrives.step {
        assert_ne!(&doc(m), closed, "{what}");
        undo(m);
    }
    assert_eq!(&doc(m), closed, "{what}");
}

#[test]
fn what_arrives_while_a_batch_is_open_meets_the_batch_made_one_step() {
    for arrives in arrivals() {
        let what = arrives.what;
        let m = &mut song();
        let (input, before) = open_over(m, &arrives);
        arrive(m, &arrives, input);
        let closed = done(m, AiAsk::Commit { batch: 1 });
        assert!(closed.step.is_some(), "{what}: not made one");
        assert_eq!(counts(m), (1, 0), "{what}");
        assert_eq!(rows(m), [format!("{:?}", StepName::Batch { count: 3 })]);
        let made = doc(m);
        served(m, &arrives, &made);
        // The batch is one step still.
        undo(m);
        assert_eq!(doc(m), before, "{what}");
        assert_eq!(counts(m).0, 0, "{what}");
    }
}

#[test]
fn what_arrives_while_a_batch_is_open_meets_the_song_before_a_batch_taken_back() {
    for arrives in arrivals() {
        let what = arrives.what;
        let m = &mut song();
        let (input, before) = open_over(m, &arrives);
        arrive(m, &arrives, input);
        done(m, AiAsk::Rollback { batch: 1 });
        assert_eq!(counts(m), (0, 0), "{what}");
        assert_eq!(doc(m), before, "{what}");
        served(m, &arrives, &before);
        assert_eq!(counts(m).0, 0, "{what}");
    }
}

#[test]
fn every_input_that_can_end_in_a_step_waits() {
    let m = &mut song();
    let waits = [
        Input::Command(Command::Mixer(MixerCommand::ToggleMute { track: 3 })),
        Input::KeyboardFader { value: 1 },
        Input::KeyboardKnob {
            channel: 0,
            cc: 21,
            value: 1,
        },
        Input::KnobLearned { channel: 0, cc: 21 },
        Input::OpenGiven("/nowhere/a.meloet".into()),
        midi_read(m),
        level_listened(),
        Input::PieceLoaded(piece(), facts()),
        Input::OnsetsListened {
            key: OnsetKey {
                uid: UID,
                first_frame: 0,
                frames: FRAMES,
            },
            done: OnsetsDone::GivenUp,
        },
        measurement_wanted(&mut song()),
    ];
    for input in &waits {
        assert_eq!(hold_of(input), Hold::Wait, "{input:?}");
    }
    // They wait for a batch; a step that waits for the states of plugins lets them through.
    let for_a_batch = [
        said(PluginSaid::WindowClosed),
        said(PluginSaid::State {
            ask: StateAsk::Base,
            state: None,
        }),
        said(PluginSaid::State {
            ask: StateAsk::Copy(1),
            state: None,
        }),
        Input::Command(Command::Transport(
            meloet_protocol::TransportCommand::PlayStop,
        )),
        Input::KeyboardButton(meloet_midi::Button::Stop),
    ];
    for input in &for_a_batch {
        assert_eq!(hold_of(input), Hold::Batch, "{input:?}");
    }
    let key = Input::StepKey {
        key: 60,
        velocity: 90,
        down: true,
    };
    assert_eq!(hold_of(&key), Hold::States);
    // An ask of the AI link that can end in a step, or begins a batch, waits for the states
    // too; one that reads does not.
    for ask in [crate::ai::AiAsk::Undo, crate::ai::AiAsk::Begin { batch: 1 }] {
        assert_eq!(hold_of(&Input::Ai(ask.clone())), Hold::States, "{ask:?}");
    }
    let read = Input::Ai(crate::ai::AiAsk::Proposals);
    assert_eq!(hold_of(&read), Hold::Pass);
    for input in [Input::CloseRequested, Input::PcEnding] {
        assert_eq!(hold_of(&input), Hold::End, "{input:?}");
    }
    // News that comes many times, and news of a measuring that is not the leveling's.
    let passes = [
        job_counted(&mut song()),
        Input::Export(ExportNews::Measured {
            job: 1,
            passes: Vec::new(),
            analysis: None,
            captured: None,
            clash: None,
        }),
        Input::PieceUnreadable(piece()),
        Input::Tick,
    ];
    for input in &passes {
        assert_eq!(hold_of(input), Hold::Pass, "{input:?}");
    }
}

#[test]
fn the_recovery_file_waits_for_the_batch_and_holds_it_whole_or_not_at_all() {
    let name = |effects: &[Effect]| {
        effects.iter().find_map(|e| match e {
            Effect::WriteRecovery { song, .. } => Some(song.doc.tracks[0].name.clone()),
            _ => None,
        })
    };
    for made_one in [true, false] {
        let m = &mut song();
        let t = doc(m).tracks[0].id.0;
        m.set_now(1_000_000, None);
        cmd(m, rename(t, "mine"));
        m.set_now(2_900_000, None);
        done(m, AiAsk::Begin { batch: 1 });
        done(m, screen(1, rename(t, "half")));
        // The time the person's change is written at comes inside the batch.
        m.set_now(3_500_000, None);
        assert_eq!(name(&m.handle(Input::Tick)), None);
        done(m, screen(1, rename(t, "whole")));
        let (close, written) = match made_one {
            true => (AiAsk::Commit { batch: 1 }, "whole"),
            false => (AiAsk::Rollback { batch: 1 }, "mine"),
        };
        done(m, close);
        m.set_now(9_000_000, None);
        let effects = m.handle(Input::Tick);
        assert_eq!(name(&effects).as_deref(), Some(written));
        assert_eq!(refused(m, AiAsk::Commit { batch: 1 }), AiRefusal::BatchLost);
    }
}

#[test]
fn a_groove_whose_onsets_are_in_already_is_taken_after_the_batch() {
    let m = &mut song();
    let onsets = onsets_wanted(m);
    let t = doc(m).tracks[0].id.0;
    done(m, AiAsk::Begin { batch: 1 });
    done(m, screen(1, gain(t, -3.0)));
    // The onsets, in a way that does not wait.
    m.handle(Input::Held(Box::new(onsets)));
    assert_eq!(counts(m), (1, 0), "a step inside the open batch");
    done(m, screen(1, rename(t, "a")));
    let closed = done(m, AiAsk::Commit { batch: 1 });
    assert!(closed.step.is_some());
    assert_eq!(
        rows(m).len(),
        2,
        "the batch, then the groove: {:?}",
        rows(m)
    );
    assert_eq!(doc(m).grooves.stored.len(), 1);
    undo(m);
    undo(m);
    assert_eq!(counts(m).0, 0);
}
