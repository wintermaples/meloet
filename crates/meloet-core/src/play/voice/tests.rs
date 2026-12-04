use std::sync::Arc;

use meloet_model::song::{Clip, ClipTake, ClipTakes, Track};
use meloet_model::{
    AudioId, AudioShape, AudioSource, AudioTake, BlobFix, ClipId, TakeId, TrackColor, TrackId,
    TrackKind,
};
use meloet_protocol::{
    ArrangeCommand, AudioCommand, Band, Command, PitchFix, PitchMethod, SelectMode, SongCommand,
    StatusMessage, StepName, StretchChange, TracksCommand, TransportCommand, VoicePitch,
    VoiceState, VoiceView, WorkspaceCommand,
};
use meloet_stretch::PitchTrack;

use super::super::tests::{cmd, ready};
use crate::state::{Effect, Input, Model};
use crate::voice::{Voice, VoiceAsk, VoiceDone, VoiceKey};

const Q: u64 = meloet_model::TICKS_PER_QUARTER;
const BAR: u64 = 4 * Q;
const CLIP: u32 = 31;
const TAKE: u32 = 33;
const KEY: VoiceKey = VoiceKey {
    uid: [3; 16],
    first_frame: 0,
    frames: 400_000,
};
/// The blobs of [`voice`], by where they start.
const FIRST: u64 = 9_360;
const SECOND: u64 = 47_760;

/// The new song (C major) with a vocal track (id 3) whose one clip (id 31) is bars 1 to 4
/// and shows the take 33 of a file of 48 kHz.
fn song() -> Model {
    let mut m = ready();
    let mut song = m.play().song().clone();
    let keys = Track::clone(&song.doc.tracks[0]);
    let source = Arc::new(AudioSource {
        id: AudioId(30),
        uid: KEY.uid,
        file: "歌.wav".into(),
        frames: 4_800_000,
        sample_rate: 48_000,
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
            name: "歌".into(),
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
                shape: AudioShape::RECORDED,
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

/// 0.2 s of silence, 0.8 s at 59.7 (a C sung 30 cents under), 0.8 s at 62.4.
fn voice() -> Voice {
    let mut notes = vec![f32::NAN; 20];
    notes.extend(vec![59.7f32; 80]);
    notes.extend(vec![62.4f32; 80]);
    notes.extend(vec![f32::NAN; 20]);
    let track = PitchTrack {
        first: 0,
        hop: 480,
        notes,
    };
    Voice::new(48_000, 48_000, track)
}

fn asks(effects: &[Effect]) -> Vec<VoiceAsk> {
    (effects.iter())
        .filter_map(|e| match e {
            Effect::ListenVoice(ask) => Some(*ask),
            _ => None,
        })
        .collect()
}

/// The song with the clip shown in the piano roll and its voice found.
fn shown() -> Model {
    shown_with(voice())
}

fn shown_with(voice: Voice) -> Model {
    let mut m = song();
    cmd(
        &mut m,
        Command::Arrange(ArrangeCommand::SelectClip { clip: Some(CLIP) }),
    );
    let done = VoiceDone::Found(voice);
    m.handle(Input::VoiceListened { key: KEY, done });
    m
}

fn view(m: &Model) -> Option<VoiceView> {
    m.view().piano_roll.voice
}

fn take(m: &Model) -> u32 {
    view(m).unwrap().take
}

/// The shown take's fixes as (from, cents, flatten).
fn fixes(m: &Model) -> Vec<(u64, i16, u8)> {
    let (_, clip) = m.play().song().doc.clip(ClipId(CLIP)).unwrap();
    let fixes = &clip.active_audio().unwrap().take.fixes;
    fixes.iter().map(|f| (f.from, f.cents, f.flatten)).collect()
}

fn steps(m: &Model) -> u32 {
    m.view().song.undo_count
}

fn fix(m: &mut Model, take: u32, blobs: &[u64], change: PitchFix) -> Vec<Effect> {
    cmd(
        m,
        Command::Audio(AudioCommand::FixPitch {
            clip: CLIP,
            take,
            blobs: blobs.to_vec(),
            change,
        }),
    )
}

#[test]
fn the_voice_of_the_shown_vocal_clip_is_asked_for_once_and_then_is_there() {
    let mut m = song();
    // A keys clip, or no clip, in the piano roll: no voice.
    assert_eq!(view(&m), None);

    let effects = cmd(
        &mut m,
        Command::Arrange(ArrangeCommand::SelectClip { clip: Some(CLIP) }),
    );
    assert_eq!(
        asks(&effects),
        [VoiceAsk {
            key: KEY,
            source_rate: 48_000,
            sample_rate: 48_000
        }]
    );
    let listening = VoiceView {
        clip: CLIP,
        take: TAKE,
        state: VoiceState::Listening,
        method: PitchMethod::Psola,
        psola: true,
        lead: None,
    };
    assert_eq!(view(&m), Some(listening));
    assert_eq!(m.voice_pitch(TAKE), None);
    // Not asked for again while it is looked for.
    assert!(asks(&m.handle(Input::Tick)).is_empty());
    // A fix before the voice is there does nothing.
    fix(&mut m, TAKE, &[FIRST], PitchFix::Move { cents: 100 });
    assert_eq!(steps(&m), 0);

    let done = VoiceDone::Found(voice());
    let effects = m.handle(Input::VoiceListened { key: KEY, done });
    assert!(asks(&effects).is_empty());
    assert_eq!(view(&m).unwrap().state, VoiceState::Ready);
    let got = VoicePitch::decode(&m.voice_pitch(TAKE).unwrap()).unwrap();
    assert_eq!((got.take, got.first, got.hop), (TAKE, 0.0, 480.0));
    assert_eq!(got.notes.len(), 200);
    let blobs: Vec<(u64, u64)> = got.blobs.iter().map(|b| (b.from, b.to)).collect();
    assert_eq!(blobs, [(FIRST, SECOND), (SECOND, 86_160)]);
    assert_eq!(m.voice_pitch(999), None);

    // Shown again later, it is still here.
    cmd(
        &mut m,
        Command::Arrange(ArrangeCommand::SelectClip { clip: None }),
    );
    let effects = cmd(
        &mut m,
        Command::Arrange(ArrangeCommand::SelectClip { clip: Some(CLIP) }),
    );
    assert!(asks(&effects).is_empty());
    assert_eq!(view(&m).unwrap().state, VoiceState::Ready);
}

#[test]
fn audio_that_does_not_read_is_not_asked_for_again_until_the_files_change() {
    let mut m = song();
    cmd(
        &mut m,
        Command::Arrange(ArrangeCommand::SelectClip { clip: Some(CLIP) }),
    );
    let done = VoiceDone::Unreadable;
    let effects = m.handle(Input::VoiceListened { key: KEY, done });
    assert!(asks(&effects).is_empty());
    assert_eq!(view(&m).unwrap().state, VoiceState::Unreadable);
    assert!(asks(&m.handle(Input::Tick)).is_empty());

    // Given up for another one: asked for again when it is wanted.
    let mut m = song();
    cmd(
        &mut m,
        Command::Arrange(ArrangeCommand::SelectClip { clip: Some(CLIP) }),
    );
    let done = VoiceDone::GivenUp;
    let effects = m.handle(Input::VoiceListened { key: KEY, done });
    assert_eq!(asks(&effects).len(), 1);
    assert_eq!(view(&m).unwrap().state, VoiceState::Listening);
}

#[test]
fn moving_a_blob_is_one_step_with_a_new_take_and_undo_brings_the_old_one_back() {
    let mut m = shown();
    let effects = fix(&mut m, TAKE, &[SECOND], PitchFix::Move { cents: -100 });
    assert_eq!(steps(&m), 1);
    let n = steps(&m);
    assert_eq!(m.history_rows(n, n)[0].name, StepName::FixPitch);
    let new = take(&m);
    assert_ne!(new, TAKE);
    assert_eq!(fixes(&m), [(SECOND, -100, 0)]);
    // The same audio: its voice is here already, and the engine gets the clip again.
    assert!(asks(&effects).is_empty());
    assert_eq!(view(&m).unwrap().state, VoiceState::Ready);
    assert!(
        (effects.iter()).any(|e| matches!(e, Effect::Engine(crate::feed::EngineOp::Clips { .. })))
    );
    let got = VoicePitch::decode(&m.voice_pitch(new).unwrap()).unwrap();
    assert_eq!((got.blobs[0].cents, got.blobs[1].cents), (0, -100));
    assert_eq!(got.blobs[1].note, 62.4);
    // The take that was there is not in the song now.
    assert_eq!(m.voice_pitch(TAKE), None);

    // An intent made for the old take does nothing.
    fix(&mut m, TAKE, &[FIRST], PitchFix::Move { cents: 100 });
    assert_eq!((steps(&m), take(&m)), (1, new));
    // Neither does a blob that is not there, nor a clip that is not.
    fix(&mut m, new, &[12_345], PitchFix::Move { cents: 100 });
    cmd(
        &mut m,
        Command::Audio(AudioCommand::FixPitch {
            clip: 999,
            take: new,
            blobs: vec![FIRST],
            change: PitchFix::Move { cents: 100 },
        }),
    );
    assert_eq!(steps(&m), 1);

    // Moves add up and stop at an octave; back at 0 the fix is gone.
    fix(&mut m, new, &[FIRST, SECOND], PitchFix::Move { cents: 100 });
    assert_eq!(fixes(&m), [(FIRST, 100, 0)]);
    let now = take(&m);
    fix(&mut m, now, &[FIRST], PitchFix::Move { cents: 5_000 });
    assert_eq!(fixes(&m), [(FIRST, BlobFix::CENTS_MAX, 0)]);
    let now = take(&m);
    fix(&mut m, now, &[FIRST], PitchFix::Move { cents: 1 });
    assert_eq!((steps(&m), take(&m)), (3, now), "nothing changes");

    cmd(&mut m, Command::Song(SongCommand::Undo));
    cmd(&mut m, Command::Song(SongCommand::Undo));
    assert_eq!((take(&m), fixes(&m)), (new, vec![(SECOND, -100, 0)]));
    cmd(&mut m, Command::Song(SongCommand::Undo));
    assert_eq!((take(&m), fixes(&m)), (TAKE, Vec::new()));
    assert!(m.voice_pitch(TAKE).is_some());
    cmd(&mut m, Command::Song(SongCommand::Redo));
    assert_eq!(take(&m), new);
}

#[test]
fn flattening_and_bringing_to_the_scale() {
    let mut m = shown();
    fix(
        &mut m,
        TAKE,
        &[FIRST, SECOND],
        PitchFix::Flatten { percent: 60 },
    );
    assert_eq!(fixes(&m), [(FIRST, 0, 60), (SECOND, 0, 60)]);
    assert_eq!(steps(&m), 1);
    let now = take(&m);
    fix(&mut m, now, &[FIRST], PitchFix::Flatten { percent: 200 });
    assert_eq!(fixes(&m), [(FIRST, 0, 100), (SECOND, 0, 60)]);
    let now = take(&m);
    fix(
        &mut m,
        now,
        &[FIRST, SECOND],
        PitchFix::Flatten { percent: 0 },
    );
    assert_eq!(fixes(&m), []);

    // C major: 59.7 goes up 30 cents to C, 62.4 down 40 to D.
    let now = take(&m);
    fix(&mut m, now, &[FIRST, SECOND], PitchFix::ToScale);
    assert_eq!(fixes(&m), [(FIRST, 30, 0), (SECOND, -40, 0)]);
    // On the notes already: nothing to do.
    let (now, before) = (take(&m), steps(&m));
    fix(&mut m, now, &[FIRST, SECOND], PitchFix::ToScale);
    assert_eq!((take(&m), steps(&m)), (now, before));
    // Moved a semitone up by hand, the C is a C♯: the scale takes it back to C (the lower
    // of the two notes as near).
    fix(&mut m, now, &[FIRST], PitchFix::Move { cents: 100 });
    let now = take(&m);
    fix(&mut m, now, &[FIRST], PitchFix::ToScale);
    assert_eq!(fixes(&m), [(FIRST, 30, 0), (SECOND, -40, 0)]);

    // The clip two semitones up: the voice sounds at 61.7 and 64.4, nearest to D and E.
    let mut m = shown();
    let change = StretchChange::Semitones { semitones: 2.0 };
    cmd(
        &mut m,
        Command::Audio(AudioCommand::SetClipStretch { clip: CLIP, change }),
    );
    fix(&mut m, TAKE, &[FIRST, SECOND], PitchFix::ToScale);
    assert_eq!(fixes(&m), [(FIRST, 30, 0), (SECOND, -40, 0)]);
    let mut m = shown();
    let change = StretchChange::Semitones { semitones: 1.0 };
    cmd(
        &mut m,
        Command::Audio(AudioCommand::SetClipStretch { clip: CLIP, change }),
    );
    // 60.7 is nearest to D♭'s neighbours C (−70) and D (+130): C. 63.4 to E (+60).
    fix(&mut m, TAKE, &[FIRST, SECOND], PitchFix::ToScale);
    assert_eq!(fixes(&m), [(FIRST, -70, 0), (SECOND, 60, 0)]);
}

#[test]
fn a_drag_puts_each_blob_on_a_key_then_moves_it_by_rows() {
    let mut m = shown();
    // 59.7 is 30 cents under C, 62.4 is 40 over D: a row up, C♯ and D♯.
    fix(
        &mut m,
        TAKE,
        &[FIRST, SECOND],
        PitchFix::ToKey { semitones: 1 },
    );
    assert_eq!(fixes(&m), [(FIRST, 130, 0), (SECOND, 60, 0)]);
    assert_eq!(steps(&m), 1);
    assert_eq!(m.history_rows(1, 1)[0].name, StepName::FixPitch);
    let now = take(&m);
    fix(&mut m, now, &[FIRST], PitchFix::ToKey { semitones: -2 });
    assert_eq!(fixes(&m), [(FIRST, -70, 0), (SECOND, 60, 0)]);
    // On keys already and no row: nothing changes.
    let (now, before) = (take(&m), steps(&m));
    fix(
        &mut m,
        now,
        &[FIRST, SECOND],
        PitchFix::ToKey { semitones: 0 },
    );
    assert_eq!((take(&m), steps(&m)), (now, before));

    // Moved off the key by cents, the blob is put on the nearest key first. 59.7 + 0.8 is a
    // hair over halfway (counted as the screen counts it): C♯.
    fix(&mut m, now, &[FIRST], PitchFix::Move { cents: 150 });
    let now = take(&m);
    fix(&mut m, now, &[FIRST], PitchFix::ToKey { semitones: 0 });
    assert_eq!(fixes(&m), [(FIRST, 130, 0), (SECOND, 60, 0)]);
    // An octave at most either way.
    let now = take(&m);
    fix(&mut m, now, &[FIRST], PitchFix::ToKey { semitones: 20 });
    assert_eq!(fixes(&m)[0], (FIRST, BlobFix::CENTS_MAX, 0));
    let now = take(&m);
    let change = PitchFix::ToKey {
        semitones: i32::MIN,
    };
    fix(&mut m, now, &[FIRST, SECOND], change);
    let most = BlobFix::CENTS_MAX;
    assert_eq!(fixes(&m), [(FIRST, -most, 0), (SECOND, -most, 0)]);
    cmd(&mut m, Command::Song(SongCommand::Undo));
    assert_eq!(fixes(&m)[0], (FIRST, most, 0));

    // The clip a semitone and 30 cents up: 59.7 sounds at 61.0 (C♯), 62.4 at 63.7 (nearest
    // to E). A row down: C and D♯.
    let mut m = shown();
    let change = StretchChange::Semitones { semitones: 1.0 };
    cmd(
        &mut m,
        Command::Audio(AudioCommand::SetClipStretch { clip: CLIP, change }),
    );
    let change = StretchChange::Cents { cents: 30.0 };
    cmd(
        &mut m,
        Command::Audio(AudioCommand::SetClipStretch { clip: CLIP, change }),
    );
    fix(
        &mut m,
        TAKE,
        &[FIRST, SECOND],
        PitchFix::ToKey { semitones: -1 },
    );
    assert_eq!(fixes(&m), [(FIRST, -100, 0), (SECOND, -70, 0)]);
}

#[test]
fn a_blob_halfway_between_two_keys_goes_to_the_lower_one() {
    let mut notes = vec![f32::NAN; 20];
    notes.extend(vec![59.5f32; 80]);
    notes.extend(vec![62.4f32; 80]);
    notes.extend(vec![f32::NAN; 20]);
    let track = PitchTrack {
        first: 0,
        hop: 480,
        notes,
    };
    let mut m = shown_with(Voice::new(48_000, 48_000, track));
    fix(&mut m, TAKE, &[FIRST], PitchFix::ToKey { semitones: 0 });
    assert_eq!(fixes(&m), [(FIRST, -50, 0)]);
    cmd(&mut m, Command::Song(SongCommand::Undo));
    fix(&mut m, TAKE, &[FIRST], PitchFix::ToKey { semitones: 2 });
    assert_eq!(fixes(&m), [(FIRST, 150, 0)]);
}

#[test]
fn nothing_is_fixed_while_recording() {
    let mut m = shown();
    cmd(&mut m, Command::Transport(TransportCommand::Record));
    assert!(m.play().busy());
    fix(&mut m, TAKE, &[FIRST], PitchFix::Move { cents: 100 });
    assert_eq!(fixes(&m), []);
}

fn method(m: &mut Model, method: PitchMethod) -> Vec<Effect> {
    cmd(
        m,
        Command::Audio(AudioCommand::SetPitchMethod { clip: CLIP, method }),
    )
}

/// What the clip's shape says of 「作り方」.
fn shape_method(m: &Model) -> meloet_model::PitchMethod {
    let (_, clip) = m.play().song().doc.clip(ClipId(CLIP)).unwrap();
    clip.takes.shape().unwrap().method
}

#[test]
fn the_method_is_one_step_and_undo_brings_it_back() {
    let mut m = shown();
    let v = view(&m).unwrap();
    assert_eq!((v.method, v.psola), (PitchMethod::Psola, true));
    // The method it has: nothing.
    method(&mut m, PitchMethod::Psola);
    assert_eq!(steps(&m), 0);

    method(&mut m, PitchMethod::Stretch);
    assert_eq!(steps(&m), 1);
    assert_eq!(m.history_rows(1, 1)[0].name, StepName::SetPitchMethod);
    assert_eq!(shape_method(&m), meloet_model::PitchMethod::Stretch);
    let v = view(&m).unwrap();
    assert_eq!(
        (v.method, v.psola, v.take),
        (PitchMethod::Stretch, true, TAKE)
    );
    method(&mut m, PitchMethod::Stretch);
    assert_eq!(steps(&m), 1);

    cmd(&mut m, Command::Song(SongCommand::Undo));
    assert_eq!(shape_method(&m), meloet_model::PitchMethod::Psola);
    assert_eq!(view(&m).unwrap().method, PitchMethod::Psola);
    cmd(&mut m, Command::Song(SongCommand::Redo));
    assert_eq!(view(&m).unwrap().method, PitchMethod::Stretch);

    // A fixed clip whose engine changes is sent to the engine again (its sound is made
    // again); the take stays.
    let mut m = shown();
    fix(&mut m, TAKE, &[SECOND], PitchFix::Move { cents: -100 });
    let fixed = take(&m);
    let effects = method(&mut m, PitchMethod::Stretch);
    assert_eq!((steps(&m), take(&m)), (2, fixed));
    assert!(
        (effects.iter()).any(|e| matches!(e, Effect::Engine(crate::feed::EngineOp::Clips { .. })))
    );
}

#[test]
fn the_method_is_not_changed_while_recording_nor_for_a_clip_that_is_not_there() {
    let mut m = shown();
    cmd(
        &mut m,
        Command::Audio(AudioCommand::SetPitchMethod {
            clip: 999,
            method: PitchMethod::Stretch,
        }),
    );
    assert_eq!(steps(&m), 0);
    cmd(&mut m, Command::Transport(TransportCommand::Record));
    assert!(m.play().busy());
    method(&mut m, PitchMethod::Stretch);
    assert_eq!(shape_method(&m), meloet_model::PitchMethod::Psola);
}

#[test]
fn psola_cannot_be_used_for_a_clip_stretched_in_time_nor_moved_without_its_character() {
    let mut m = shown();
    let stretch = |m: &mut Model, change: StretchChange| {
        cmd(
            m,
            Command::Audio(AudioCommand::SetClipStretch { clip: CLIP, change }),
        );
    };
    // Moved as a whole with 「声の感じを保つ」 on: the voice's engine still.
    stretch(&mut m, StretchChange::Semitones { semitones: 2.0 });
    assert!(view(&m).unwrap().psola);
    stretch(&mut m, StretchChange::KeepFormant { on: false });
    assert!(!view(&m).unwrap().psola);
    stretch(&mut m, StretchChange::Semitones { semitones: 0.0 });
    assert!(view(&m).unwrap().psola);
    // The audio was played at 100 a minute and the clip follows the song's 120.
    stretch(&mut m, StretchChange::SourceBpm { bpm: 100.0 });
    let v = view(&m).unwrap();
    assert_eq!((v.method, v.psola), (PitchMethod::Psola, false));
    // At the file's own speed again.
    stretch(&mut m, StretchChange::Follow { on: false });
    assert!(view(&m).unwrap().psola);
}

/// The song of [`song`] with two clips more on the vocal track over the same take: 34 at
/// bars 5 to 8 and 35 at bars 9 to 12.
fn three_clips() -> Model {
    let mut m = song();
    let mut song = m.play().song().clone();
    let at = (song.doc.tracks.iter()).position(|t| t.id == TrackId(3));
    let track = Arc::make_mut(&mut song.doc.tracks[at.unwrap()]);
    let first = Clip::clone(&track.clips[0]);
    for (id, bar) in [(34, 4), (35, 8)] {
        track.clips.push(Arc::new(Clip {
            id: ClipId(id),
            start: bar * BAR,
            end: (bar + 4) * BAR,
            ..first.clone()
        }));
    }
    m.play_mut().replace_song(song, false, &mut Vec::new());
    m
}

fn toggle_roll(m: &mut Model) -> Vec<Effect> {
    cmd(
        m,
        Command::Workspace(WorkspaceCommand::ToggleBand {
            band: Band::PianoRoll,
        }),
    )
}

fn roll_open(m: &Model) -> bool {
    let lower = m.view().workspace.layout.lower;
    lower.iter().any(|b| b.band == Band::PianoRoll)
}

fn roll_clip(m: &Model) -> Option<u32> {
    m.view().arrange.piano_roll_clip
}

#[test]
fn e_on_a_vocal_track_shows_its_chosen_clip_else_the_one_under_the_play_line_else_its_first() {
    let mut m = three_clips();
    cmd(
        &mut m,
        Command::Tracks(TracksCommand::SelectTrack {
            track: 3,
            from_arm: false,
        }),
    );
    cmd(
        &mut m,
        Command::Transport(TransportCommand::Locate { tick: 5 * BAR }),
    );
    let effects = toggle_roll(&mut m);
    assert!(roll_open(&m));
    assert_ne!(
        m.view().status.message,
        Some(StatusMessage::VocalHasNoPianoRoll)
    );
    assert_eq!(roll_clip(&m), Some(34));
    assert_eq!(view(&m).map(|v| (v.clip, v.take)), Some((34, TAKE)));
    assert_eq!(asks(&effects).len(), 1, "its voice is looked for");
    // The arrange's choice is not changed.
    assert!(m.view().arrange.selected_clips.is_empty());
    toggle_roll(&mut m);
    assert!(!roll_open(&m));

    // Past the last clip: the first one.
    cmd(
        &mut m,
        Command::Transport(TransportCommand::Locate { tick: 20 * BAR }),
    );
    toggle_roll(&mut m);
    assert_eq!(roll_clip(&m), Some(CLIP));
    toggle_roll(&mut m);

    // A chosen clip comes first: the one clicked, else the first of those in a box.
    cmd(
        &mut m,
        Command::Arrange(ArrangeCommand::SelectClip { clip: Some(35) }),
    );
    cmd(
        &mut m,
        Command::Transport(TransportCommand::Locate { tick: 5 * BAR }),
    );
    toggle_roll(&mut m);
    assert_eq!(roll_clip(&m), Some(35));
    toggle_roll(&mut m);
    cmd(
        &mut m,
        Command::Arrange(ArrangeCommand::SelectClips {
            clips: vec![35, 34],
            mode: SelectMode::Replace,
        }),
    );
    assert_eq!(m.view().arrange.selected_clip, None);
    cmd(
        &mut m,
        Command::Transport(TransportCommand::Locate { tick: 0 }),
    );
    toggle_roll(&mut m);
    assert_eq!(roll_clip(&m), Some(34));
    assert_eq!(m.view().arrange.selected_clips, [34, 35]);
}

#[test]
fn a_vocal_clip_chosen_while_the_piano_roll_is_open_is_shown_there() {
    let mut m = three_clips();
    let keys = m.play().song().doc.tracks[0].id.0;
    cmd(
        &mut m,
        Command::Tracks(TracksCommand::SelectTrack {
            track: keys,
            from_arm: false,
        }),
    );
    toggle_roll(&mut m);
    assert!(roll_open(&m));
    assert_eq!(view(&m), None);

    let effects = cmd(
        &mut m,
        Command::Arrange(ArrangeCommand::SelectClip { clip: Some(35) }),
    );
    assert!(roll_open(&m));
    assert_eq!(roll_clip(&m), Some(35));
    assert_eq!(asks(&effects).len(), 1);
    assert_eq!(
        view(&m),
        Some(VoiceView {
            clip: 35,
            take: TAKE,
            state: VoiceState::Listening,
            method: PitchMethod::Psola,
            psola: true,
            lead: None,
        })
    );
    // E closes it as on a keys track.
    toggle_roll(&mut m);
    assert!(!roll_open(&m));
    assert_eq!(roll_clip(&m), Some(35));
}

#[test]
fn the_ai_link_is_told_which_blob_of_a_pitch_fix_the_voice_does_not_have() {
    use crate::ai::{AiAnswer, AiAsk, AiRefusal};

    let mut m = shown();
    let take = take(&m);
    let mut ask = |blobs: &[u64], cents: i32| {
        m.handle(Input::Ai(AiAsk::Screen(Command::Audio(
            AudioCommand::FixPitch {
                clip: CLIP,
                take,
                blobs: blobs.to_vec(),
                change: PitchFix::Move { cents },
            },
        ))));
        m.take_ai_answer().expect("an answer")
    };
    assert_eq!(
        ask(&[12_345], 100),
        AiAnswer::Refused(AiRefusal::Cannot(
            "clip 31 has no blob from 12345; call get_voice".into()
        ))
    );
    // Its blobs, moved by nothing: the song is so already.
    assert_eq!(ask(&[FIRST], 0), AiAnswer::Refused(AiRefusal::Unchanged));
    // One it has and one it does not: nothing is done.
    assert_eq!(
        ask(&[FIRST, 12_345], 100),
        AiAnswer::Refused(AiRefusal::Cannot(
            "clip 31 has no blob from 12345; call get_voice".into()
        ))
    );
    assert_eq!(steps(&m), 0);
}
