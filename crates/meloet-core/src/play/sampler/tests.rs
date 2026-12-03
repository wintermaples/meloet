use std::sync::Arc;

use meloet_model::song::{Clip, ClipTake, ClipTakes, Track};
use meloet_model::{
    AudioId, AudioShape, AudioSource, AudioTake, ClipId, InstrumentGroup, InstrumentRef, TakeId,
    TrackColor, TrackId, TrackKind,
};
use meloet_protocol::{
    Command, SamplerFormView, SamplerKeysView, SamplerLayout, SelectedParams, ShelfCommand,
    ShelfMode, SongCommand, SoundRef, SoundView, StatusMessage, StepName,
};

use super::super::tests::{cmd, ready};
use crate::feed::EngineOp;
use crate::samplerstore::{PieceFacts, PieceKey};
use crate::state::{Effect, Input, Model};

const Q: u64 = meloet_model::TICKS_PER_QUARTER;
const BAR: u64 = 4 * Q;
const CLIP: u32 = 31;
const RATE: u32 = 48_000;
const VOCAL: TrackId = TrackId(3);

fn key() -> PieceKey {
    PieceKey {
        uid: [3; 16],
        file: "ループ.wav".into(),
        first_frame: 0,
        frames: 400_000,
    }
}

/// The new song with a vocal track (id 3) whose one clip (id 31, 「ループ」) is bars 1 to 4 and
/// sounds the first 400 000 frames of a file of 48 kHz (bars 1 to 4 at 96 are 480 000).
fn song() -> Model {
    let mut m = ready();
    let mut song = m.play().song().clone();
    let keys = Track::clone(&song.doc.tracks[0]);
    let source = Arc::new(AudioSource {
        id: AudioId(30),
        uid: [3; 16],
        file: "ループ.wav".into(),
        frames: 4_800_000,
        sample_rate: RATE,
        channels: 2,
        bits: Some(24),
        sha256: None,
    });
    song.doc.tracks.push(Arc::new(Track {
        id: VOCAL,
        name: "ギター".into(),
        color: TrackColor::for_index(2),
        kind: TrackKind::Vocal {
            input: meloet_model::VocalInput::Mono1,
        },
        clips: vec![Arc::new(Clip {
            level: meloet_model::ClipLevel::NONE,
            id: ClipId(CLIP),
            name: "ループ".into(),
            start: 0,
            end: 4 * BAR,
            takes: ClipTakes::Vocal {
                takes: vec![ClipTake {
                    take: Arc::new(AudioTake {
                        id: TakeId(33),
                        source: source.clone(),
                        first_frame: 0,
                        frames: 400_000,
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
    }));
    song.doc.audio = Arc::new(vec![source]);
    song.doc.next_id = 40;
    m.play_mut().replace_song(song, false, &mut Vec::new());
    m
}

fn facts(onsets: &[(u64, f32)], tempo: Option<f64>) -> PieceFacts {
    PieceFacts {
        sample_rate: RATE,
        frames: 400_000,
        onsets: onsets.into(),
        tempo,
    }
}

fn loads(effects: &[Effect]) -> Vec<PieceKey> {
    (effects.iter())
        .filter_map(|e| match e {
            Effect::LoadPiece(key) => Some(key.clone()),
            _ => None,
        })
        .collect()
}

fn steps(m: &Model) -> u32 {
    m.play().undo_count()
}

/// The sound of the track below the vocal track, and its id.
fn made(m: &Model) -> (TrackId, Arc<meloet_model::SamplerRef>) {
    let doc = &m.play().song().doc;
    let at = doc.tracks.iter().position(|t| t.id == VOCAL).unwrap();
    let t = &doc.tracks[at + 1];
    match &t.instrument {
        InstrumentRef::Sampler(s) => (t.id, s.clone()),
        other => panic!("{other:?}"),
    }
}

/// `MakeSampler` of the clip, its piece read with these onsets.
fn make(layout: SamplerLayout, facts: PieceFacts) -> (Model, Vec<Effect>) {
    let mut m = song();
    let effects = cmd(
        &mut m,
        Command::Shelf(ShelfCommand::MakeSampler { clip: CLIP, layout }),
    );
    assert_eq!(loads(&effects), [key()], "the piece is asked for");
    assert_eq!(steps(&m), 0, "nothing is made before it is read");
    let effects = m.handle(Input::PieceLoaded(key(), facts));
    (m, effects)
}

#[test]
fn a_clip_becomes_a_sound_on_a_new_track_in_one_step() {
    let (m, effects) = make(SamplerLayout::Keys, facts(&[], None));
    assert_eq!(steps(&m), 1);
    let row = &m.history_rows(1, 1)[0];
    assert_eq!(row.name, StepName::MakeSampler);
    let (track, sound) = made(&m);
    let t = m.play().song().doc.track(track).unwrap();
    assert_eq!(t.name, "ループ");
    assert_eq!(t.kind, TrackKind::Keys);
    assert_eq!((sound.first_frame, sound.frames), (0, 400_000));
    assert_eq!(sound.audio.id, AudioId(30));
    assert_eq!(sound.group(), InstrumentGroup::Synth);
    assert_eq!(m.play().song().session.play_target, Some(track));
    // Its seat gets it as it can sound now.
    assert!(effects.iter().any(|e| matches!(e,
        Effect::Engine(EngineOp::Instrument { instrument: InstrumentRef::Sampler(s), .. })
            if s.id == sound.id)));
    let view = m.view();
    let tv = view.song.tracks.iter().find(|t| t.id == track.0).unwrap();
    let SoundView::Sampler(sv) = &tv.sound else {
        panic!("{:?}", tv.sound)
    };
    assert_eq!(sv.name, "ループ");
    assert!(matches!(sv.form, SamplerFormView::Keys(_)));
    assert_eq!(tv.drum_keys, None);
    // The panel shows the sound.
    assert!(matches!(&view.params.selected,
        Some(SelectedParams::Sound(s)) if s.track == track.0));
    assert_eq!(view.shelf.samplers.len(), 1);
}

#[test]
fn slices_at_the_onsets_are_drum_rows() {
    let onsets = [(1_000, 1.0), (48_000, 0.5), (96_000, 0.8)];
    let (m, _) = make(SamplerLayout::Onsets, facts(&onsets, None));
    let (track, sound) = made(&m);
    assert_eq!(sound.group(), InstrumentGroup::Drums);
    let view = m.view();
    let tv = view.song.tracks.iter().find(|t| t.id == track.0).unwrap();
    assert_eq!(tv.drum_keys, Some(vec![38, 37, 36]));
    let SoundView::Sampler(sv) = &tv.sound else {
        panic!()
    };
    assert_eq!(
        sv.form,
        SamplerFormView::Slices {
            by: SamplerLayout::Onsets,
            cuts: vec![0, 48_000, 96_000]
        }
    );
}

#[test]
fn beats_follow_the_tempo_and_without_one_the_onsets() {
    let onsets = [(10_000, 1.0), (40_000, 0.5)];
    // 50 a minute is nearer the song's 96 doubled: a beat of 0.6 s.
    let (m, _) = make(SamplerLayout::Beats, facts(&onsets, Some(50.0)));
    let (_, sound) = made(&m);
    let meloet_model::SamplerForm::Slices(s) = &sound.form else {
        panic!()
    };
    assert_eq!(s.by, meloet_model::SliceBy::Beats);
    assert_eq!(s.cuts[..3], [10_000, 38_800, 67_600]);
    assert_ne!(m.view().status.message, Some(StatusMessage::SamplerNoBeat));
    let (m, _) = make(SamplerLayout::Beats, facts(&onsets, None));
    let (_, sound) = made(&m);
    let meloet_model::SamplerForm::Slices(s) = &sound.form else {
        panic!()
    };
    assert_eq!(
        (s.by, &s.cuts[..]),
        (meloet_model::SliceBy::Onsets, &[10_000, 40_000][..])
    );
    assert_eq!(m.view().status.message, Some(StatusMessage::SamplerNoBeat));
}

#[test]
fn audio_that_does_not_read_makes_no_sound() {
    let mut m = song();
    cmd(
        &mut m,
        Command::Shelf(ShelfCommand::MakeSampler {
            clip: CLIP,
            layout: SamplerLayout::Keys,
        }),
    );
    m.handle(Input::PieceUnreadable(key()));
    assert_eq!(steps(&m), 0);
    assert_eq!(
        m.view().status.message,
        Some(StatusMessage::SamplerUnreadable {
            name: "ループ".into()
        })
    );
    // A keys clip, or one that is not there, is no sound.
    let effects = cmd(
        &mut m,
        Command::Shelf(ShelfCommand::MakeSampler {
            clip: 9_999,
            layout: SamplerLayout::Keys,
        }),
    );
    assert!(loads(&effects).is_empty());
}

#[test]
fn the_layout_and_the_values_change_every_track_of_the_sound() {
    let onsets = [(0, 1.0), (100_000, 0.5)];
    let (mut m, _) = make(SamplerLayout::Keys, facts(&onsets, None));
    let (track, sound) = made(&m);
    cmd(
        &mut m,
        Command::Shelf(ShelfCommand::SetSamplerLayout {
            track: track.0,
            layout: SamplerLayout::Onsets,
        }),
    );
    assert_eq!(steps(&m), 2);
    assert_eq!(m.history_rows(2, 2)[0].name, StepName::SetSampler);
    let (_, sliced) = made(&m);
    assert_eq!(sliced.id, sound.id);
    assert!(matches!(sliced.form, meloet_model::SamplerForm::Slices(_)));
    // Values of the keys form do nothing to slices.
    let keys = SamplerKeysView {
        start: 1_000,
        end: 9_000_000,
        looped: Some([5_000, 5_010]),
        root: 48,
        attack_ms: 5,
        decay_ms: 100,
        sustain: 60,
        release_ms: 500,
    };
    cmd(
        &mut m,
        Command::Shelf(ShelfCommand::SetSamplerKeys {
            track: track.0,
            keys,
        }),
    );
    assert_eq!(steps(&m), 2);
    cmd(
        &mut m,
        Command::Shelf(ShelfCommand::SetSamplerLayout {
            track: track.0,
            layout: SamplerLayout::Keys,
        }),
    );
    cmd(
        &mut m,
        Command::Shelf(ShelfCommand::SetSamplerKeys {
            track: track.0,
            keys,
        }),
    );
    assert_eq!(steps(&m), 4);
    let (_, now) = made(&m);
    let meloet_model::SamplerForm::Keys(k) = now.form else {
        panic!()
    };
    // Brought into the piece.
    assert_eq!(
        (k.start, k.end, k.root, k.sustain),
        (1_000, 400_000, 48, 60)
    );
    assert_eq!(k.looped, Some((5_000, 5_064)));
    cmd(&mut m, Command::Song(SongCommand::Undo));
    let (_, back) = made(&m);
    assert!(matches!(back.form, meloet_model::SamplerForm::Keys(k) if k.root == 60));
}

#[test]
fn the_shelf_lists_and_auditions_the_songs_sounds() {
    let (mut m, _) = make(SamplerLayout::Keys, facts(&[], None));
    let (track, sound) = made(&m);
    let first = m.play().song().doc.tracks[0].id;
    cmd(
        &mut m,
        Command::Shelf(ShelfCommand::OpenShelf {
            mode: ShelfMode::Replace { track: first.0 },
        }),
    );
    let id = sound.id.0;
    cmd(
        &mut m,
        Command::Shelf(ShelfCommand::ShelfSelectSound {
            sound: Some(SoundRef::Sampler { id }),
        }),
    );
    let view = m.view();
    assert_eq!(view.shelf.samplers.len(), 1);
    assert_eq!(view.shelf.samplers[0].id, id);
    assert_eq!(view.shelf.selected_sound, Some(SoundRef::Sampler { id }));
    cmd(&mut m, Command::Shelf(ShelfCommand::ShelfConfirm));
    let doc = &m.play().song().doc;
    assert_eq!(
        doc.track(first).unwrap().instrument,
        doc.track(track).unwrap().instrument
    );
    // One sound, on two tracks.
    assert_eq!(m.view().shelf.samplers.len(), 1);
}

#[test]
fn a_piece_nothing_wants_is_let_go() {
    let (mut m, _) = make(SamplerLayout::Keys, facts(&[], None));
    let effects = cmd(&mut m, Command::Song(SongCommand::Undo));
    assert!(
        effects
            .iter()
            .any(|e| matches!(e, Effect::DropPiece(k) if *k == key())),
        "{effects:?}"
    );
    let effects = cmd(&mut m, Command::Song(SongCommand::Redo));
    assert_eq!(loads(&effects), [key()]);
}

#[test]
fn a_second_sound_of_a_piece_in_memory_is_made_at_once() {
    let (mut m, _) = make(SamplerLayout::Keys, facts(&[(0, 1.0), (50_000, 0.5)], None));
    let effects = cmd(
        &mut m,
        Command::Shelf(ShelfCommand::MakeSampler {
            clip: CLIP,
            layout: SamplerLayout::Onsets,
        }),
    );
    assert!(loads(&effects).is_empty(), "nothing is read again");
    assert_eq!(steps(&m), 2);
    let (track, sound) = made(&m);
    assert!(matches!(sound.form, meloet_model::SamplerForm::Slices(_)));
    assert_eq!(m.play().song().doc.track(track).unwrap().name, "ループ 2");
    assert!(matches!(&m.view().params.selected,
        Some(SelectedParams::Sound(s)) if s.track == track.0));
}

#[test]
fn a_sound_whose_piece_is_read_during_a_recording_is_made_when_the_recording_ends() {
    use super::super::tests::{event, off, on, report, started};
    use crate::play::{Heard, RecordReport};
    use meloet_protocol::{TransportCommand, TransportState};

    let mut m = song();
    let layout = SamplerLayout::Keys;
    let effects = cmd(
        &mut m,
        Command::Shelf(ShelfCommand::MakeSampler { clip: CLIP, layout }),
    );
    assert_eq!(loads(&effects), [key()]);
    cmd(
        &mut m,
        Command::Transport(TransportCommand::SetCountIn { bars: 0 }),
    );
    cmd(&mut m, Command::Transport(TransportCommand::Record));
    started(&mut m);
    event(&mut m, on(60), 10, 0.0, 0);
    m.handle(Input::PieceLoaded(key(), facts(&[], None)));
    assert_eq!(steps(&m), 0, "no step while recording");
    event(&mut m, off(60), 20, 900.0, 0);
    let (tick, state) = (1_000.0, TransportState::Recording);
    m.set_now(
        100,
        Some(Heard {
            tick,
            state,
            lap: 0,
        }),
    );
    cmd(&mut m, Command::Transport(TransportCommand::Record));
    let (t_us, lap) = (100, 0);
    report(&mut m, RecordReport::Stopped { t_us, tick, lap });
    assert_eq!(steps(&m), 2, "the recording, then the sound");
    let names: Vec<StepName> = (m.history_rows(1, 2).into_iter().map(|r| r.name)).collect();
    assert_eq!(names, [StepName::Record, StepName::MakeSampler]);
    let (track, _) = made(&m);
    assert_eq!(m.play().song().session.play_target, Some(track));
    assert!(loads(&m.handle(Input::Tick)).is_empty());
    assert_eq!(steps(&m), 2, "once");
}

#[test]
fn a_sound_asked_for_in_the_song_before_is_not_made() {
    let mut m = song();
    let layout = SamplerLayout::Keys;
    cmd(
        &mut m,
        Command::Shelf(ShelfCommand::MakeSampler { clip: CLIP, layout }),
    );
    let other = super::super::tests::song_of(1);
    super::super::tests::open_song(&mut m, other);
    m.handle(Input::PieceLoaded(key(), facts(&[], None)));
    m.handle(Input::Tick);
    assert_eq!(m.play().song().doc.tracks.len(), 1);
    assert_eq!(steps(&m), 0);
}

#[test]
fn a_file_brought_in_becomes_a_sound_and_goes_into_the_audio_table() {
    use crate::audiofiles::keeper::{AudioNews, Brought};
    use meloet_model::{ImportedAudio, NewAudio};
    let mut m = song();
    let effects = cmd(
        &mut m,
        Command::Shelf(ShelfCommand::MakeSamplerFromFile {
            layout: SamplerLayout::Onsets,
        }),
    );
    assert!(
        effects
            .iter()
            .any(|e| matches!(e, Effect::PickAudio { many: false }))
    );
    let effects = m.handle(Input::AudioPicked(vec!["/in/キック.wav".into()]));
    let ticket = (effects.iter())
        .find_map(|e| match e {
            Effect::BringAudio { ticket, .. } => Some(*ticket),
            _ => None,
        })
        .expect("the file is brought in");
    // Two minutes: the sound is its first one.
    let frames = 120 * u64::from(RATE);
    let effects = m.handle(Input::Audio(AudioNews::Brought {
        ticket,
        files: vec![Brought::In(ImportedAudio {
            audio: NewAudio {
                uid: [8; 16],
                file: "キック.wav".into(),
                frames,
                sample_rate: RATE,
                channels: 1,
                bits: Some(16),
            },
            sha256: [8; 32],
            name: "キック".into(),
        })],
    }));
    let piece = PieceKey {
        uid: [8; 16],
        file: "キック.wav".into(),
        first_frame: 0,
        frames: 60 * u64::from(RATE),
    };
    assert_eq!(loads(&effects), std::slice::from_ref(&piece));
    assert_eq!(steps(&m), 0);
    assert_eq!(m.play().song().doc.audio.len(), 1, "not yet in the table");
    let facts = PieceFacts {
        sample_rate: RATE,
        frames: piece.frames,
        onsets: Arc::from([(0, 1.0), (24_000, 0.7)]),
        tempo: None,
    };
    m.handle(Input::PieceLoaded(piece, facts));
    assert_eq!(steps(&m), 1);
    let doc = &m.play().song().doc;
    assert_eq!(doc.audio.len(), 2);
    let last = doc.tracks.last().unwrap();
    assert_eq!(last.name, "キック");
    let InstrumentRef::Sampler(s) = &last.instrument else {
        panic!()
    };
    assert_eq!(s.audio.file, "キック.wav");
    assert_eq!(s.frames, 60 * u64::from(RATE));
    assert!(
        meloet_songfile::used_audio(doc)
            .iter()
            .any(|a| a.id == s.audio.id)
    );
    cmd(&mut m, Command::Song(SongCommand::Undo));
    assert_eq!(
        m.play().song().doc.audio.len(),
        1,
        "the step took the file out again"
    );
}
