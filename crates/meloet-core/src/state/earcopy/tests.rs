//! The rules of 「耳コピ」.

use std::sync::Arc;

use meloet_model::song::{Clip, ClipTake, ClipTakes, Track};
use meloet_model::{
    AudioId, AudioShape, AudioSource, AudioTake, ClipId, TakeId, TrackColor, TrackId, TrackKind,
};
use meloet_protocol::{
    ArrangeCommand, Command, EAR_SPEED_START, EarCopyView, EarFocus, EarNoteView, EarSource,
    EarSourceView, EarState, MixerCommand, NotesCommand, ShelfCommand, TransportCommand,
    TransportState, WorkspaceCommand,
};
use meloet_sound::material::MaterialSound;
use meloet_stretch::{EarNote, Focus};

use super::super::{Effect, Input, Model};
use crate::earcopy::{EarAsk, EarFrom, EarMade, EarNews, EarProblem};
use crate::feed::EngineOp;
use crate::play::tests::{cmd, ready};
use crate::reference::{Prepared, ReferenceNews, factor, match_gain_db};

const Q: u64 = meloet_model::TICKS_PER_QUARTER;
const BAR: u64 = 4 * Q;
const VOCAL: u32 = 3;
const CLIP: u32 = 31;

/// The new song with a vocal track 「歌」 (id 3) whose one clip is bars 1 to 4.
fn song() -> Model {
    let mut m = ready();
    let mut song = m.play().song().clone();
    let keys = Track::clone(&song.doc.tracks[0]);
    let source = Arc::new(AudioSource {
        id: AudioId(30),
        uid: [3; 16],
        file: "歌.wav".into(),
        frames: 4_800_000,
        sample_rate: 48_000,
        channels: 1,
        bits: Some(24),
        sha256: None,
    });
    song.doc.tracks.push(Arc::new(Track {
        id: TrackId(VOCAL),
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
                        id: TakeId(33),
                        source: source.clone(),
                        first_frame: 0,
                        frames: 960_000,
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
    roll(&mut m);
    m
}

/// The piano roll band opens or closes.
fn roll(m: &mut Model) {
    cmd(
        m,
        Command::Workspace(WorkspaceCommand::ToggleBand {
            band: meloet_protocol::Band::PianoRoll,
        }),
    );
}

fn ear(m: &Model) -> EarCopyView {
    m.view().piano_roll.ear.expect("the desk is open")
}

fn asks(effects: &[Effect]) -> Vec<(u64, Option<EarAsk>)> {
    (effects.iter())
        .filter_map(|e| match e {
            Effect::EarCopy { ticket, ask } => Some((*ticket, ask.clone())),
            _ => None,
        })
        .collect()
}

fn ask_of(effects: &[Effect]) -> (u64, EarAsk) {
    let mut asked = asks(effects);
    assert_eq!(asked.len(), 1, "{effects:?}");
    let (ticket, ask) = asked.remove(0);
    (ticket, ask.expect("an ask"))
}

fn played(effects: &[Effect]) -> Option<Arc<MaterialSound>> {
    effects.iter().find_map(|e| match e {
        Effect::PlayEarCopy(sound) => Some(sound.clone()),
        _ => None,
    })
}

fn stopped(effects: &[Effect]) -> bool {
    effects
        .iter()
        .any(|e| matches!(e, Effect::Engine(EngineOp::StopSample)))
}

fn sound(seconds: f64) -> Arc<MaterialSound> {
    let n = (seconds * 48_000.0) as usize;
    Arc::new(MaterialSound::new(vec![0.1; n], vec![0.1; n]))
}

fn found(m: &mut Model, ticket: u64, notes: Vec<EarNote>, sound: Option<Arc<MaterialSound>>) {
    m.handle(Input::EarCopy(EarNews {
        ticket,
        result: Ok(EarMade {
            notes: Some(notes),
            sound,
        }),
    }));
}

/// The song with the desk open on bars 1 to 3.
fn open() -> (Model, u64, EarAsk) {
    let mut m = song();
    cmd(
        &mut m,
        Command::Transport(TransportCommand::SetLoop {
            from_bar: 1,
            to_bar: 3,
        }),
    );
    let effects = cmd(
        &mut m,
        Command::Notes(NotesCommand::SetEarCopy { on: true }),
    );
    let (ticket, ask) = ask_of(&effects);
    (m, ticket, ask)
}

/// Seconds of the song at `tick`.
fn seconds_at(m: &Model, tick: u64) -> f64 {
    meloet_model::TempoMap::new(&m.play().song().doc.timeline).seconds_at(tick as f64)
}

#[test]
fn the_desk_opens_with_no_step_and_says_what_it_lacks() {
    let mut m = ready();
    roll(&mut m);
    assert_eq!(m.view().piano_roll.ear, None);
    let effects = cmd(
        &mut m,
        Command::Notes(NotesCommand::SetEarCopy { on: true }),
    );
    assert!(asks(&effects).is_empty());
    let view = ear(&m);
    assert_eq!(view.state, EarState::NoSource);
    assert_eq!(view.source, None);
    assert!(view.sources.is_empty());
    assert_eq!(
        (view.speed, view.focus, view.playing),
        (EAR_SPEED_START, EarFocus::All, false)
    );

    let mut m = song();
    cmd(
        &mut m,
        Command::Notes(NotesCommand::SetEarCopy { on: true }),
    );
    let view = ear(&m);
    assert_eq!(view.state, EarState::NoRange);
    assert_eq!(view.source, Some(EarSource::Track { id: VOCAL }));
    assert_eq!(
        view.sources,
        vec![EarSourceView {
            source: EarSource::Track { id: VOCAL },
            name: "歌".into(),
        }]
    );
    // Longer than 30 seconds.
    cmd(
        &mut m,
        Command::Transport(TransportCommand::SetLoop {
            from_bar: 1,
            to_bar: 30,
        }),
    );
    assert_eq!(ear(&m).state, EarState::TooLong);
    cmd(
        &mut m,
        Command::Notes(NotesCommand::SetEarCopy { on: false }),
    );
    assert_eq!(m.view().piano_roll.ear, None);
    assert_eq!(m.play().undo_count(), 1, "the loop's step only");
}

#[test]
fn the_part_is_the_loops_range_and_its_notes_are_shown_at_their_ticks() {
    let (mut m, ticket, ask) = open();
    let to = (seconds_at(&m, 2 * BAR) * 48_000.0).round() as u64;
    assert_eq!(
        (ask.rate, ask.from, ask.to, ask.focus),
        (48_000, 0, to, Focus::All)
    );
    assert!(ask.find);
    assert_eq!(ask.speed, None, "not heard yet: nothing to make");
    let EarFrom::Clips(clips) = &ask.from_audio else {
        panic!("{ask:?}");
    };
    assert_eq!(clips.iter().map(|c| c.id.0).collect::<Vec<_>>(), [CLIP]);
    let view = ear(&m);
    assert_eq!(view.state, EarState::Finding);
    assert_eq!((view.from, view.to), (Some(0), Some(2 * BAR)));

    // An answer to another ticket is not this one's.
    found(&mut m, ticket + 5, Vec::new(), None);
    assert_eq!(ear(&m).state, EarState::Finding);
    // One second in to a second and a half; a key a little sharp.
    let one = (seconds_at(&m, Q) * 48_000.0) as i64;
    let notes = vec![EarNote {
        from: one,
        to: one + one / 2,
        note: 45.02,
    }];
    found(&mut m, ticket, notes, None);
    let view = ear(&m);
    assert_eq!(view.state, EarState::Ready);
    assert_eq!(
        view.notes,
        vec![EarNoteView {
            start: Q,
            end: Q + Q / 2,
            cents: 4502,
        }]
    );
    // Nothing changed: nothing asked again.
    assert!(
        asks(&cmd(
            &mut m,
            Command::Notes(NotesCommand::SetEarSpeed { percent: 60 })
        ))
        .is_empty()
    );
    assert_eq!(ear(&m).speed, 60);
    cmd(
        &mut m,
        Command::Notes(NotesCommand::SetEarSpeed { percent: 20 }),
    );
    assert_eq!(ear(&m).speed, 50);
    cmd(
        &mut m,
        Command::Notes(NotesCommand::SetEarSpeed { percent: 200 }),
    );
    assert_eq!(ear(&m).speed, 100);
    assert_eq!(m.play().undo_count(), 1, "the loop's step only");
}

#[test]
fn heard_slower_on_the_sample_seat_and_the_speed_only_makes_the_sound_again() {
    let (mut m, ticket, _) = open();
    found(&mut m, ticket, Vec::new(), None);
    let effects = cmd(
        &mut m,
        Command::Notes(NotesCommand::PlayEarCopy { on: true }),
    );
    let (ticket, ask) = ask_of(&effects);
    assert!(!ask.find, "the notes are there");
    assert_eq!(ask.speed, Some(EAR_SPEED_START));
    assert!(played(&effects).is_none());
    assert!(ear(&m).playing);
    assert_eq!(ear(&m).heard_ms, 0);

    let made = sound(5.0);
    let effects = m.handle(Input::EarCopy(EarNews {
        ticket,
        result: Ok(EarMade {
            notes: None,
            sound: Some(made.clone()),
        }),
    }));
    assert_eq!(played(&effects), Some(made));
    let view = ear(&m);
    assert!(view.playing);
    assert_eq!(view.heard_ms, 5000);
    let serial = view.serial;

    // Another speed: what plays stops until the part is made at it.
    let effects = cmd(
        &mut m,
        Command::Notes(NotesCommand::SetEarSpeed { percent: 50 }),
    );
    assert!(stopped(&effects));
    let (ticket, ask) = ask_of(&effects);
    assert_eq!((ask.find, ask.speed), (false, Some(50)));
    let effects = m.handle(Input::EarCopy(EarNews {
        ticket,
        result: Ok(EarMade {
            notes: None,
            sound: Some(sound(6.0)),
        }),
    }));
    assert!(played(&effects).is_some());
    assert_eq!(ear(&m).serial, serial + 1);

    // Another focus: the notes are looked for again, and the sound made again.
    let effects = cmd(
        &mut m,
        Command::Notes(NotesCommand::SetEarFocus {
            focus: EarFocus::Low,
        }),
    );
    let (_, ask) = ask_of(&effects);
    assert_eq!(
        (ask.find, ask.speed, ask.focus),
        (true, Some(50), Focus::Low)
    );
    assert_eq!(ear(&m).state, EarState::Finding);

    // ■.
    let effects = cmd(
        &mut m,
        Command::Notes(NotesCommand::PlayEarCopy { on: false }),
    );
    assert!(!ear(&m).playing);
    assert!(!stopped(&effects), "nothing was on the seat");
    assert_eq!(m.play().undo_count(), 1);
}

#[test]
fn the_song_starting_a_sample_or_closing_the_desk_stops_what_it_plays() {
    let (mut m, ticket, _) = open();
    found(&mut m, ticket, Vec::new(), None);
    let effects = cmd(
        &mut m,
        Command::Notes(NotesCommand::PlayEarCopy { on: true }),
    );
    let (ticket, _) = ask_of(&effects);
    m.handle(Input::EarCopy(EarNews {
        ticket,
        result: Ok(EarMade {
            notes: None,
            sound: Some(sound(4.0)),
        }),
    }));
    assert!(ear(&m).playing);

    let effects = cmd(&mut m, Command::Transport(TransportCommand::PlayStop));
    assert!(stopped(&effects));
    assert!(!ear(&m).playing);
    assert_ne!(m.view().transport.state, TransportState::Stopped);
    // Not while the song moves.
    cmd(
        &mut m,
        Command::Notes(NotesCommand::PlayEarCopy { on: true }),
    );
    assert!(!ear(&m).playing);
    cmd(&mut m, Command::Transport(TransportCommand::PlayStop));

    // The sound made is kept: heard again at once.
    let effects = cmd(
        &mut m,
        Command::Notes(NotesCommand::PlayEarCopy { on: true }),
    );
    assert!(played(&effects).is_some());
    assert!(asks(&effects).is_empty());

    // A sample of the shelf takes the seat.
    cmd(
        &mut m,
        Command::Shelf(ShelfCommand::OpenShelf {
            mode: meloet_protocol::ShelfMode::NewTrack,
        }),
    );
    cmd(
        &mut m,
        Command::Shelf(ShelfCommand::PlaySample {
            instrument: meloet_protocol::InstrumentKind::SynthLead,
        }),
    );
    assert!(m.play().sample_playing());
    assert!(!ear(&m).playing);
    // ▶ again puts the sample away.
    let effects = cmd(
        &mut m,
        Command::Notes(NotesCommand::PlayEarCopy { on: true }),
    );
    assert!(stopped(&effects) && played(&effects).is_some());
    assert!(!m.play().sample_playing());

    // The piano roll closing: the desk is not shown and stops; it is there again when the
    // piano roll opens.
    assert!(ear(&m).playing);
    let effects = cmd(
        &mut m,
        Command::Notes(NotesCommand::PlayEarCopy { on: true }),
    );
    assert!(played(&effects).is_none(), "it plays already");
    let effects = {
        let mut effects = Vec::new();
        effects.extend(cmd(
            &mut m,
            Command::Workspace(WorkspaceCommand::ToggleBand {
                band: meloet_protocol::Band::PianoRoll,
            }),
        ));
        effects
    };
    assert!(stopped(&effects));
    assert_eq!(m.view().piano_roll.ear, None);
    cmd(
        &mut m,
        Command::Notes(NotesCommand::PlayEarCopy { on: true }),
    );
    roll(&mut m);
    assert!(!ear(&m).playing);
    let effects = cmd(
        &mut m,
        Command::Notes(NotesCommand::PlayEarCopy { on: true }),
    );
    assert!(played(&effects).is_some());

    // Closing the desk.
    let effects = cmd(
        &mut m,
        Command::Notes(NotesCommand::SetEarCopy { on: false }),
    );
    assert!(stopped(&effects));
    assert_eq!(m.view().piano_roll.ear, None);
    // Open again: the notes are still there; nothing plays.
    let effects = cmd(
        &mut m,
        Command::Notes(NotesCommand::SetEarCopy { on: true }),
    );
    assert!(asks(&effects).is_empty());
    assert!(!ear(&m).playing);
    assert_eq!(ear(&m).state, EarState::Ready);
}

#[test]
fn the_audio_changing_under_the_part_finds_again_and_gives_up_the_work_before() {
    let (mut m, ticket, _) = open();
    // Another range while the first is looked for: a new ticket gives the first up.
    let effects = cmd(
        &mut m,
        Command::Transport(TransportCommand::SetLoop {
            from_bar: 2,
            to_bar: 3,
        }),
    );
    let (second, ask) = ask_of(&effects);
    assert!(second > ticket);
    assert_eq!(ask.from, (seconds_at(&m, BAR) * 48_000.0).round() as u64);
    // Closing gives up what is looked for.
    let effects = cmd(
        &mut m,
        Command::Notes(NotesCommand::SetEarCopy { on: false }),
    );
    assert_eq!(asks(&effects).len(), 1);
    assert!(asks(&effects)[0].1.is_none());
    // The track's clip gone: nothing over the part, which is silence to look at.
    cmd(
        &mut m,
        Command::Notes(NotesCommand::SetEarCopy { on: true }),
    );
    cmd(
        &mut m,
        Command::Arrange(ArrangeCommand::SelectClip { clip: Some(CLIP) }),
    );
    let effects = cmd(&mut m, Command::Arrange(ArrangeCommand::DeleteSelected));
    if let [(_, Some(ask))] = &asks(&effects)[..] {
        assert_eq!(ask.from_audio, EarFrom::Clips(Vec::new()));
    } else {
        panic!("{effects:?}");
    }
}

#[test]
fn audio_that_does_not_read_is_said_and_not_asked_for_again() {
    let (mut m, ticket, _) = open();
    let effects = m.handle(Input::EarCopy(EarNews {
        ticket,
        result: Err(EarProblem::Unreadable),
    }));
    assert!(asks(&effects).is_empty());
    assert_eq!(ear(&m).state, EarState::Unreadable);
    let effects = cmd(
        &mut m,
        Command::Notes(NotesCommand::PlayEarCopy { on: true }),
    );
    assert!(asks(&effects).is_empty());
    assert!(!ear(&m).playing);
}

#[test]
fn the_reference_comes_first_and_is_heard_as_loud_as_the_toggle_hears_it() {
    let mut m = song();
    cmd(
        &mut m,
        Command::Transport(TransportCommand::SetLoop {
            from_bar: 1,
            to_bar: 3,
        }),
    );
    cmd(&mut m, Command::Mixer(MixerCommand::ChooseReference));
    let place = std::path::PathBuf::from("/home/someone/音楽/好きな曲.flac");
    let effects = m.handle(Input::ReferencePicked(Some(place)));
    let ticket = effects
        .iter()
        .find_map(|e| match e {
            Effect::PrepareReference { ticket, .. } => Some(*ticket),
            _ => None,
        })
        .unwrap();
    let effects = cmd(
        &mut m,
        Command::Notes(NotesCommand::SetEarCopy { on: true }),
    );
    assert!(asks(&effects).is_empty(), "the reference is not ready");
    assert_eq!(ear(&m).state, EarState::Finding);
    assert_eq!(ear(&m).source, Some(EarSource::Reference));
    let prepared = Prepared {
        uid: [7; 16],
        pcm: "/cache/reference/0707-48000.wav".into(),
        rate: 48_000,
        frames: 480_000,
        lufs: Some(-9.0),
        true_peak: Some(-0.5),
    };
    let effects = m.handle(Input::Reference(ReferenceNews::Ready {
        ticket,
        prepared: prepared.clone(),
    }));
    let (_, ask) = ask_of(&effects);
    assert_eq!(
        ask.from_audio,
        EarFrom::Reference {
            pcm: prepared.pcm.clone()
        }
    );
    let gain = factor(match_gain_db(None, prepared.lufs, prepared.true_peak).unwrap());
    assert!((ask.gain - gain).abs() < 1e-6);
    let view = ear(&m);
    assert_eq!(view.sources[0].name, "好きな曲.flac");
    assert_eq!(view.sources[1].source, EarSource::Track { id: VOCAL });

    // The track chosen instead.
    let effects = cmd(
        &mut m,
        Command::Notes(NotesCommand::SetEarSource {
            source: EarSource::Track { id: VOCAL },
        }),
    );
    let (_, ask) = ask_of(&effects);
    assert!(matches!(ask.from_audio, EarFrom::Clips(_)));
    // A track that is not a vocal track of the song is passed over.
    cmd(
        &mut m,
        Command::Notes(NotesCommand::SetEarSource {
            source: EarSource::Track { id: 999 },
        }),
    );
    assert_eq!(ear(&m).source, Some(EarSource::Track { id: VOCAL }));
}

#[test]
fn the_reference_measured_anew_is_made_again_at_its_new_gain() {
    let mut m = song();
    // A loudness is the song's own once it has played.
    for _ in 0..2 {
        cmd(&mut m, Command::Transport(TransportCommand::PlayStop));
    }
    cmd(
        &mut m,
        Command::Transport(TransportCommand::SetLoop {
            from_bar: 1,
            to_bar: 3,
        }),
    );
    cmd(&mut m, Command::Mixer(MixerCommand::ChooseReference));
    let place = std::path::PathBuf::from("/home/someone/音楽/好きな曲.flac");
    let effects = m.handle(Input::ReferencePicked(Some(place)));
    let ticket = effects
        .iter()
        .find_map(|e| match e {
            Effect::PrepareReference { ticket, .. } => Some(*ticket),
            _ => None,
        })
        .unwrap();
    cmd(
        &mut m,
        Command::Notes(NotesCommand::SetEarCopy { on: true }),
    );
    let effects = m.handle(Input::Reference(ReferenceNews::Ready {
        ticket,
        prepared: Prepared {
            uid: [7; 16],
            pcm: "/cache/reference/0707-48000.wav".into(),
            rate: 48_000,
            frames: 480_000,
            lufs: Some(-9.0),
            true_peak: Some(-0.5),
        },
    }));
    let (ticket, _) = ask_of(&effects);
    found(&mut m, ticket, Vec::new(), None);
    let (ticket, first) = ask_of(&cmd(
        &mut m,
        Command::Notes(NotesCommand::PlayEarCopy { on: true }),
    ));
    let effects = m.handle(Input::EarCopy(EarNews {
        ticket,
        result: Ok(EarMade {
            notes: None,
            sound: Some(sound(4.0)),
        }),
    }));
    assert!(played(&effects).is_some());
    // The song is measured: the gain is another, so the sound is made again; the notes stay.
    let effects = m.handle(Input::SongLoudness(-16.0));
    assert!(stopped(&effects));
    let (_, again) = ask_of(&effects);
    assert!(!again.find);
    assert_eq!(again.speed, first.speed);
    assert!(
        (again.gain - first.gain).abs() > 0.01,
        "{} {}",
        again.gain,
        first.gain
    );
    assert_eq!(ear(&m).state, EarState::Ready);
}

#[test]
fn a_sample_started_while_the_part_is_made_wins() {
    let (mut m, ticket, _) = open();
    found(&mut m, ticket, Vec::new(), None);
    let (ticket, _) = ask_of(&cmd(
        &mut m,
        Command::Notes(NotesCommand::PlayEarCopy { on: true }),
    ));
    cmd(
        &mut m,
        Command::Shelf(ShelfCommand::OpenShelf {
            mode: meloet_protocol::ShelfMode::NewTrack,
        }),
    );
    cmd(
        &mut m,
        Command::Shelf(ShelfCommand::PlaySample {
            instrument: meloet_protocol::InstrumentKind::SynthLead,
        }),
    );
    assert!(!ear(&m).playing);
    let effects = m.handle(Input::EarCopy(EarNews {
        ticket,
        result: Ok(EarMade {
            notes: None,
            sound: Some(sound(4.0)),
        }),
    }));
    assert!(played(&effects).is_none() && !stopped(&effects));
    assert!(m.play().sample_playing());
    // ▶ pressed while the sample plays: the desk wins.
    let effects = cmd(
        &mut m,
        Command::Notes(NotesCommand::PlayEarCopy { on: true }),
    );
    assert!(played(&effects).is_some() && stopped(&effects));
}

#[test]
fn a_clip_whose_audio_is_made_later_is_listened_to_again_when_it_is_there() {
    let (mut m, ticket, _) = open();
    found(&mut m, ticket, Vec::new(), None);
    let job = crate::maker::MakerJob {
        clip: CLIP,
        audio: 30,
        percent: 0,
    };
    let effects = m.handle(Input::AudioMaking(vec![job]));
    assert!(m.play().audio_being_made(CLIP));
    let (_, ask) = ask_of(&effects);
    assert!(ask.find, "read as its file for now");
    // Its percent moving on does not ask again.
    let effects = m.handle(Input::AudioMaking(vec![crate::maker::MakerJob {
        percent: 50,
        ..job
    }]));
    assert!(asks(&effects).is_empty());
    let (_, ask) = ask_of(&m.handle(Input::AudioMaking(Vec::new())));
    assert!(ask.find, "the made audio is there");
}

#[test]
fn a_note_written_from_the_desk_is_one_step() {
    let (mut m, ticket, _) = open();
    found(
        &mut m,
        ticket,
        vec![EarNote {
            from: 0,
            to: 24_000,
            note: 57.0,
        }],
        None,
    );
    let note = ear(&m).notes[0];
    let before = m.play().undo_count();
    cmd(
        &mut m,
        Command::Notes(NotesCommand::AddNote {
            take: None,
            start: note.start,
            length: note.end - note.start,
            key: (f64::from(note.cents) / 100.0).round() as u8,
            velocity: 100,
        }),
    );
    assert_eq!(m.play().undo_count(), before + 1);
    // The desk did not change: the notes found stay.
    assert_eq!(ear(&m).notes, vec![note]);
}
