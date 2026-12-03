use std::sync::Arc;

use meloet_model::song::{Clip, ClipTake, ClipTakes, Track};
use meloet_model::{
    AudioId, AudioShape, AudioSource, AudioTake, ClipId, FileClock, TakeId, TempoMap, TrackColor,
    TrackId, TrackKind, WarpMap, WarpMarker,
};
use meloet_protocol::{
    ArrangeCommand, AudioCommand, Command, OnsetsState, SelectedParams, SongCommand, StatusMessage,
    StepName, WarpMarkerView, WarpView,
};

use super::super::tests::{cmd, ready};
use crate::made;
use crate::onsets::{OnsetAsk, OnsetKey, Onsets, OnsetsDone};
use crate::pcm::feed_clip;
use crate::state::{Effect, Input, Model};

const Q: u64 = meloet_model::TICKS_PER_QUARTER;
const BAR: u64 = 4 * Q;
const CLIP: u32 = 31;
const TAKE: u32 = 33;
const RATE: u32 = 48_000;
const KEY: OnsetKey = OnsetKey {
    uid: [3; 16],
    first_frame: 0,
    frames: 400_000,
};

/// The new song with a vocal track (id 3) whose one clip (id 31) is bars 1 to 4 and shows
/// the take 33 of a file of 48 kHz brought in (no tempo: it plays at the file's speed).
fn song() -> Model {
    let mut m = ready();
    let mut song = m.play().song().clone();
    let keys = Track::clone(&song.doc.tracks[0]);
    let source = Arc::new(AudioSource {
        id: AudioId(30),
        uid: KEY.uid,
        file: "ループ.wav".into(),
        frames: 4_800_000,
        sample_rate: RATE,
        channels: 1,
        bits: Some(24),
        sha256: None,
    });
    song.doc.tracks.push(Arc::new(Track {
        id: TrackId(3),
        name: "ギター".into(),
        color: TrackColor::for_index(2),
        kind: TrackKind::Vocal {
            input: meloet_model::VocalInput::Mono1,
        },
        clips: vec![Arc::new(Clip {
            id: ClipId(CLIP),
            name: "ループ".into(),
            start: 0,
            end: 4 * BAR,
            takes: ClipTakes::Vocal {
                takes: vec![ClipTake {
                    take: Arc::new(AudioTake {
                        id: TakeId(TAKE),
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
    m
}

/// Where tick `tick` of the song is in the file with no warp.
fn frame_of(m: &Model, tick: u64) -> u64 {
    let doc = &m.play().song().doc;
    let (_, clip) = doc.clip(ClipId(CLIP)).unwrap();
    let map = TempoMap::new(&doc.timeline);
    (FileClock::of_clip(clip).unwrap())
        .frame_at(&map, tick as f64)
        .round() as u64
}

/// The tick of the song the audio of file frame `src` sounds at now.
fn tick_of(m: &Model, src: u64) -> f64 {
    let doc = &m.play().song().doc;
    let (_, clip) = doc.clip(ClipId(CLIP)).unwrap();
    let map = TempoMap::new(&doc.timeline);
    let warp = WarpMap::new(&clip.active_audio().unwrap().take.warp, 1.0);
    (FileClock::of_clip(clip).unwrap()).tick_at(&map, warp.at_of(src as f64))
}

/// Onsets near the first four beats after the head: a little early, a little late, on the
/// beat, late.
fn onsets(m: &Model) -> Onsets {
    let beat = |n: u64| frame_of(m, n * Q);
    Onsets {
        frames: vec![beat(1) - 1_000, beat(2) + 500, beat(3), beat(4) + 1_200],
        strengths: vec![1.0, 0.6, 0.8, 0.5],
        tempo: None,
    }
}

fn asks(effects: &[Effect]) -> Vec<OnsetAsk> {
    (effects.iter())
        .filter_map(|e| match e {
            Effect::ListenOnsets(ask) => Some(*ask),
            _ => None,
        })
        .collect()
}

/// The song with the clip selected, 「ワープ」 on and its onsets found.
fn shown() -> Model {
    let mut m = song();
    cmd(
        &mut m,
        Command::Arrange(ArrangeCommand::SelectClip { clip: Some(CLIP) }),
    );
    cmd(&mut m, Command::Audio(AudioCommand::ShowWarp { on: true }));
    let done = OnsetsDone::Found(onsets(&m));
    m.handle(Input::OnsetsListened { key: KEY, done });
    m
}

fn view(m: &Model) -> Option<WarpView> {
    match m.view().params.selected {
        Some(SelectedParams::Clip(c)) => c.warp,
        _ => None,
    }
}

fn take(m: &Model) -> u32 {
    let (_, clip) = m.play().song().doc.clip(ClipId(CLIP)).unwrap();
    clip.active_audio().unwrap().take.id.0
}

fn markers(m: &Model) -> Vec<(u64, u64)> {
    let (_, clip) = m.play().song().doc.clip(ClipId(CLIP)).unwrap();
    let warp = &clip.active_audio().unwrap().take.warp;
    warp.iter().map(|w| (w.src, w.at)).collect()
}

fn steps(m: &Model) -> u32 {
    m.view().song.undo_count
}

fn drag(m: &mut Model, take: u32, onset: u64, tick: f64) -> Vec<Effect> {
    cmd(
        m,
        Command::Audio(AudioCommand::MoveWarpMarker {
            clip: CLIP,
            take,
            onset,
            tick,
        }),
    )
}

#[test]
fn the_onsets_are_asked_for_only_while_warp_is_on() {
    let mut m = song();
    let effects = cmd(
        &mut m,
        Command::Arrange(ArrangeCommand::SelectClip { clip: Some(CLIP) }),
    );
    assert!(asks(&effects).is_empty());
    assert_eq!(view(&m), None);

    let effects = cmd(&mut m, Command::Audio(AudioCommand::ShowWarp { on: true }));
    assert_eq!(
        asks(&effects),
        [OnsetAsk {
            key: KEY,
            source_rate: RATE,
            sample_rate: RATE
        }]
    );
    let listening = WarpView {
        take: TAKE,
        state: OnsetsState::Listening,
        onsets: Vec::new(),
        tempo_guess_centi: None,
    };
    assert_eq!(view(&m), Some(listening));
    // Not asked for again while they are looked for; a drag before they are here does
    // nothing.
    assert!(asks(&m.handle(Input::Tick)).is_empty());
    drag(&mut m, TAKE, 23_000, 1920.0);
    assert_eq!(steps(&m), 0);

    let found = onsets(&m);
    let done = OnsetsDone::Found(found.clone());
    let effects = m.handle(Input::OnsetsListened { key: KEY, done });
    assert!(asks(&effects).is_empty());
    let ready = view(&m).unwrap();
    assert_eq!(
        (ready.state, &ready.onsets),
        (OnsetsState::Ready, &found.frames)
    );

    // Off: the panel has no onsets; on again: they are still here.
    cmd(&mut m, Command::Audio(AudioCommand::ShowWarp { on: false }));
    assert_eq!(view(&m), None);
    let effects = cmd(&mut m, Command::Audio(AudioCommand::ShowWarp { on: true }));
    assert!(asks(&effects).is_empty());
    assert_eq!(view(&m).unwrap().state, OnsetsState::Ready);
    // No clip selected: nothing to show.
    cmd(
        &mut m,
        Command::Arrange(ArrangeCommand::SelectClip { clip: None }),
    );
    assert_eq!(view(&m), None);
}

#[test]
fn audio_that_does_not_read_is_not_asked_for_again() {
    let mut m = song();
    cmd(
        &mut m,
        Command::Arrange(ArrangeCommand::SelectClip { clip: Some(CLIP) }),
    );
    cmd(&mut m, Command::Audio(AudioCommand::ShowWarp { on: true }));
    let done = OnsetsDone::Unreadable;
    let effects = m.handle(Input::OnsetsListened { key: KEY, done });
    assert!(asks(&effects).is_empty());
    assert_eq!(view(&m).unwrap().state, OnsetsState::Unreadable);
    assert!(asks(&m.handle(Input::Tick)).is_empty());

    // Given up for other ones: asked for again when they are wanted.
    let mut m = song();
    cmd(
        &mut m,
        Command::Arrange(ArrangeCommand::SelectClip { clip: Some(CLIP) }),
    );
    cmd(&mut m, Command::Audio(AudioCommand::ShowWarp { on: true }));
    let done = OnsetsDone::GivenUp;
    let effects = m.handle(Input::OnsetsListened { key: KEY, done });
    assert_eq!(asks(&effects).len(), 1);
}

#[test]
fn a_dragged_onset_goes_to_the_tick_and_its_neighbours_stay() {
    let mut m = shown();
    let found = onsets(&m);
    let (early, late, on, last) = (
        found.frames[0],
        found.frames[1],
        found.frames[2],
        found.frames[3],
    );
    // The late one to its beat.
    let effects = drag(&mut m, TAKE, late, (2 * Q) as f64);
    assert_eq!(steps(&m), 1);
    let n = steps(&m);
    let row = &m.history_rows(n, n)[0];
    assert_eq!(row.name, StepName::WarpAudio);
    let new = take(&m);
    assert_ne!(new, TAKE);
    assert_eq!(
        markers(&m),
        [(early, early), (late, frame_of(&m, 2 * Q)), (on, on)]
    );
    assert!((tick_of(&m, late) - (2 * Q) as f64).abs() < 0.1);
    assert!((tick_of(&m, on) - (3 * Q) as f64).abs() < 0.1);
    // The same audio: its onsets are here already, and the panel names the new take.
    assert!(asks(&effects).is_empty());
    let warp = view(&m).unwrap();
    assert_eq!((warp.take, warp.state), (new, OnsetsState::Ready));
    // The clip of the screen has the markers.
    let shown = m.view().song.tracks.into_iter().flat_map(|t| t.clips);
    let clip = shown.into_iter().find(|c| c.id == CLIP).unwrap();
    assert_eq!(
        clip.audio.unwrap().warp[1],
        WarpMarkerView {
            src: late,
            at: frame_of(&m, 2 * Q)
        }
    );

    // The take the screen knew before is not shown any more: nothing.
    drag(&mut m, TAKE, last, (4 * Q) as f64);
    assert_eq!(steps(&m), 1);
    // A second drag on the new take.
    drag(&mut m, new, last, (4 * Q) as f64);
    assert_eq!(steps(&m), 2);
    // The onset before it was a marker already; the take's end is held too.
    assert_eq!(markers(&m).len(), 5);
    assert!((tick_of(&m, late) - (2 * Q) as f64).abs() < 0.1);
    assert!((tick_of(&m, last) - (4 * Q) as f64).abs() < 0.1);

    // Undo twice: the first take again, no markers.
    cmd(&mut m, Command::Song(SongCommand::Undo));
    assert_eq!(markers(&m).len(), 3);
    cmd(&mut m, Command::Song(SongCommand::Undo));
    assert_eq!((take(&m), markers(&m)), (TAKE, vec![]));
    cmd(&mut m, Command::Song(SongCommand::Redo));
    assert_eq!(take(&m), new);
}

#[test]
fn what_is_no_drag() {
    let mut m = shown();
    let found = onsets(&m);
    // A frame that is no onset, a tick that is no number, a clip that is none.
    drag(&mut m, TAKE, found.frames[1] + 1, (2 * Q) as f64);
    drag(&mut m, TAKE, found.frames[1], f64::NAN);
    drag(&mut m, TAKE, found.frames[1], f64::INFINITY);
    cmd(
        &mut m,
        Command::Audio(AudioCommand::MoveWarpMarker {
            clip: 999,
            take: TAKE,
            onset: found.frames[1],
            tick: 0.0,
        }),
    );
    // To where it sounds already.
    let now = tick_of(&m, found.frames[1]);
    drag(&mut m, TAKE, found.frames[1], now);
    assert_eq!(steps(&m), 0);
    assert_eq!(take(&m), TAKE);
}

#[test]
fn a_drag_stops_at_twice_and_half_the_speed_and_the_ends_of_the_take_are_neighbours() {
    let mut m = shown();
    let found = onsets(&m);
    let (early, late, on) = (found.frames[0], found.frames[1], found.frames[2]);
    // Far past the next onset: it stops where the audio after it is twice as fast.
    drag(&mut m, TAKE, late, (40 * Q) as f64);
    let after = on - late;
    assert_eq!(
        markers(&m),
        [(early, early), (late, on - after.div_ceil(2)), (on, on)]
    );
    // The first onset has none before it: the take's head stays where it is.
    let new = take(&m);
    drag(&mut m, new, early, Q as f64);
    assert_eq!(markers(&m)[..2], [(0, 0), (early, frame_of(&m, Q))]);
    // And the last one none after it: the take's end stays.
    let new = take(&m);
    let last = found.frames[3];
    drag(&mut m, new, last, (4 * Q) as f64);
    let all = markers(&m);
    assert_eq!(
        all[all.len() - 2..],
        [(last, frame_of(&m, 4 * Q)), (KEY.frames, KEY.frames)]
    );
    assert_eq!(steps(&m), 3);
}

#[test]
fn snapping_puts_every_onset_on_the_grid_as_one_step() {
    let mut m = shown();
    let found = onsets(&m);
    cmd(
        &mut m,
        Command::Audio(AudioCommand::SnapOnsets {
            clip: CLIP,
            take: TAKE,
            grid: Q,
        }),
    );
    assert_eq!(steps(&m), 1);
    let row = &m.history_rows(1, 1)[0];
    assert_eq!(row.name, StepName::SnapOnsets);
    for (i, &src) in found.frames.iter().enumerate() {
        let want = ((i + 1) as u64 * Q) as f64;
        assert!((tick_of(&m, src) - want).abs() < 0.1, "{i}");
    }
    // What the clip starts and ends with stays.
    assert!(tick_of(&m, 0).abs() < 0.1);
    let end = frame_of(&m, 4 * BAR);
    assert!((tick_of(&m, end) - (4 * BAR) as f64).abs() < 0.1);
    // Already there: nothing more to do.
    let new = take(&m);
    cmd(
        &mut m,
        Command::Audio(AudioCommand::SnapOnsets {
            clip: CLIP,
            take: new,
            grid: Q,
        }),
    );
    assert_eq!(steps(&m), 1);
    // A grid that is none, an old take.
    for (take, grid) in [(new, 0), (new, 64 * Q), (TAKE, Q / 2)] {
        cmd(
            &mut m,
            Command::Audio(AudioCommand::SnapOnsets {
                clip: CLIP,
                take,
                grid,
            }),
        );
    }
    assert_eq!(steps(&m), 1);

    // 「ワープを消す」 is a step too; with no markers it does nothing.
    cmd(
        &mut m,
        Command::Audio(AudioCommand::ClearWarp {
            clip: CLIP,
            take: new,
        }),
    );
    assert_eq!((steps(&m), markers(&m)), (2, vec![]));
    assert_eq!(m.history_rows(2, 2)[0].name, StepName::ClearWarp);
    let cleared = take(&m);
    cmd(
        &mut m,
        Command::Audio(AudioCommand::ClearWarp {
            clip: CLIP,
            take: cleared,
        }),
    );
    assert_eq!(steps(&m), 2);
}

#[test]
fn the_lines_onsets_go_to_are_counted_from_the_head_of_each_meter_change() {
    use meloet_protocol::TimelineCommand;
    // One bar of 3/8, then 4/4: the quarters after it are at 1.5, 2.5, 3.5 … quarters.
    let mut m = song();
    for command in [
        Command::Timeline(TimelineCommand::SetMeter { num: 3, den: 8 }),
        Command::Timeline(TimelineCommand::AddMeterChange {
            bar: 1,
            num: 4,
            den: 4,
        }),
        Command::Arrange(ArrangeCommand::SelectClip { clip: Some(CLIP) }),
        Command::Audio(AudioCommand::ShowWarp { on: true }),
    ] {
        cmd(&mut m, command);
    }
    // A little after the line at 2.5 quarters, and a little before the one at 4.5.
    let (first, second) = (Q * 5 / 2, Q * 9 / 2);
    let found = Onsets {
        frames: vec![frame_of(&m, first) + 300, frame_of(&m, second) - 300],
        strengths: vec![1.0, 1.0],
        tempo: None,
    };
    let frames = found.frames.clone();
    let done = OnsetsDone::Found(found);
    m.handle(Input::OnsetsListened { key: KEY, done });
    let before = steps(&m);
    cmd(
        &mut m,
        Command::Audio(AudioCommand::SnapOnsets {
            clip: CLIP,
            take: TAKE,
            grid: Q,
        }),
    );
    assert_eq!(steps(&m), before + 1);
    for (src, want) in frames.into_iter().zip([first, second]) {
        let now = tick_of(&m, src);
        assert!((now - want as f64).abs() < 0.1, "{now} is not {want}");
    }
}

#[test]
fn a_coarse_grid_takes_the_stronger_of_two_onsets() {
    let mut m = shown();
    let found = onsets(&m);
    // On a grid of bars the first onset would go to the clip's start, which stays where it
    // is; the three others would all go to bar 2. The strongest of them (the third) does.
    cmd(
        &mut m,
        Command::Audio(AudioCommand::SnapOnsets {
            clip: CLIP,
            take: TAKE,
            grid: BAR,
        }),
    );
    // The take ends before the clip does: its end is what stays.
    let end = KEY.frames;
    assert_eq!(
        markers(&m),
        [(0, 0), (found.frames[2], frame_of(&m, BAR)), (end, end)]
    );
    let list: Vec<WarpMarker> = (markers(&m).iter())
        .map(|&(src, at)| WarpMarker { src, at })
        .collect();
    assert!(meloet_model::warp_is_valid(&list));
}

fn plan_of(m: &Model) -> Option<made::MadePlan> {
    let doc = &m.play().song().doc;
    let map = Arc::new(TempoMap::new(&doc.timeline));
    let (_, clip) = doc.clip(ClipId(CLIP)).unwrap();
    let feed = feed_clip(&map, RATE, clip).unwrap();
    made::plan(&doc.timeline, &map, RATE, clip, &feed)
}

#[test]
fn a_warped_clip_has_audio_made_for_it_and_the_markers_are_in_its_key() {
    let mut m = shown();
    let found = onsets(&m);
    assert!(plan_of(&m).is_none());

    let late = found.frames[1];
    drag(&mut m, TAKE, late, (2 * Q) as f64);
    let plan = plan_of(&m).unwrap();
    assert!(matches!(
        plan.place,
        made::Place::Straight { file_frame: 0 }
    ));
    // The voice's own engine keeps the file's speed: alone it is not for a warped clip, and
    // a clip that is only warped has no pitch for it to make. 「声向き（PSOLA）」 can still be
    // chosen: with a fix it makes the notes and the warp is laid over them.
    assert_eq!(plan.voice_frame(), None);
    assert!(!plan.voice_then_warp());
    let (_, clip) = m.play().song().doc.clip(ClipId(CLIP)).unwrap();
    assert!(made::voice_usable(&m.play().song().doc.timeline, clip));
    // Frame `j` of the clip is the file's frame `j` with no warp: the beat has the onset.
    let beat = frame_of(&m, 2 * Q);
    assert!((plan.file_frame_at(beat) - late as f64).abs() < 1e-6);
    assert_eq!(plan.file_frame_at(0), 0.0);
    assert_eq!(plan.file_frame_at(found.frames[2]), found.frames[2] as f64);
    assert_eq!(plan.file_frame_at(300_000), 300_000.0);
    // Never backwards.
    let mut before = -1.0;
    for j in (0..120_000).step_by(997) {
        let at = plan.file_frame_at(j);
        assert!(at > before);
        before = at;
    }

    // Another place of the marker: another key. Undo: the first key again.
    let new = take(&m);
    drag(&mut m, new, late, (2 * Q) as f64 + 40.0);
    let other = plan_of(&m).unwrap();
    assert_ne!(other.key, plan.key);
    cmd(&mut m, Command::Song(SongCommand::Undo));
    assert_eq!(plan_of(&m).unwrap().key, plan.key);
    cmd(&mut m, Command::Song(SongCommand::Undo));
    assert!(plan_of(&m).is_none());
}

#[test]
fn the_tempo_the_onsets_suggest_is_shown_and_found() {
    let mut m = song();
    cmd(
        &mut m,
        Command::Arrange(ArrangeCommand::SelectClip { clip: Some(CLIP) }),
    );
    cmd(&mut m, Command::Audio(AudioCommand::ShowWarp { on: true }));
    let done = OnsetsDone::Found(Onsets {
        tempo: Some(92.4),
        ..onsets(&m)
    });
    m.handle(Input::OnsetsListened { key: KEY, done });
    assert_eq!(view(&m).unwrap().tempo_guess_centi, Some(9_240));

    // 「さがす」 takes it: the length of the take alone says nothing near it.
    cmd(
        &mut m,
        Command::Audio(AudioCommand::FindSourceTempo { clip: CLIP }),
    );
    let (_, clip) = m.play().song().doc.clip(ClipId(CLIP)).unwrap();
    let sync = clip.active_audio().unwrap().take.sync.clone().unwrap();
    assert_eq!(sync.tempo.centi(), 9_240);
    assert!(matches!(
        m.view().status.message,
        Some(StatusMessage::SourceTempoFound { bpm, bars: 0, .. }) if bpm == 92.4
    ));
}
