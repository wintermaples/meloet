use meloet_model::audio::clips::{ImportPlan, ImportedAudio, import_audio};
use meloet_model::edit::{NewTake, add_recording, add_track};
use meloet_model::notes::song_notes;
use meloet_model::{ClipId, FileClock, InstrumentRef, Language, NewAudio, Note, TempoMap, TrackId};
use meloet_protocol::{
    ArrangeCommand, Command, GrooveChoice, GrooveRefused, NotesCommand, SongCommand, StatusMessage,
    StepName, StepWhat, TracksCommand, TransportCommand, TransportState,
};

use super::super::tests::{cmd, ready};
use crate::onsets::{OnsetAsk, Onsets, OnsetsDone};
use crate::state::{Effect, Input, Model};

const Q: u64 = meloet_model::TICKS_PER_QUARTER;
const S: u64 = Q / 4;
const BAR: u64 = 4 * Q;
const RATE: u32 = 48_000;

struct Made {
    m: Model,
    drums: TrackId,
    drum_clip: ClipId,
    bass: TrackId,
    bass_clip: ClipId,
    guitar: TrackId,
    loop_clip: ClipId,
}

fn note(start: u64, velocity: u8) -> Note {
    Note {
        start,
        length: 100,
        key: 60,
        velocity,
        from: None,
        made: meloet_model::Made::Person,
    }
}

/// The new song with drums on its first track (two bars: a note 70 after the head, one 40
/// before the second beat), a bass track (a note 10 after the head, one 30 after the third
/// beat) and a vocal track with a file of four seconds at the head. The piano roll shows
/// the bass.
fn song() -> Made {
    let mut m = ready();
    let mut song = m.play().song().clone();
    let drums = song.doc.tracks[0].id;
    let take = |notes| NewTake {
        origin: 0,
        length: 2 * BAR,
        notes,
        controls: Vec::new(),
    };
    let drum_notes = vec![note(70, 110), note(Q - 40, 60)];
    let (e, added) = add_recording(&song.doc, drums, vec![take(drum_notes)], 0).unwrap();
    let drum_clip = added.clip;
    let (e, bass) = add_track(&e.doc, None, InstrumentRef::SINE, Language::Ja).unwrap();
    let bass_notes = vec![note(10, 90), note(2 * Q + 30, 90)];
    let (e, added) = add_recording(&e.doc, bass, vec![take(bass_notes)], 0).unwrap();
    let bass_clip = added.clip;
    let file = ImportedAudio {
        audio: NewAudio {
            uid: [5; 16],
            file: "ギター.wav".to_owned(),
            frames: 4 * u64::from(RATE),
            sample_rate: RATE,
            channels: 1,
            bits: Some(16),
        },
        sha256: [3; 32],
        name: "ギター".to_owned(),
    };
    let (e, made) =
        import_audio(&e.doc, vec![file], ImportPlan::Separate, 0, Language::Ja).unwrap();
    let loop_clip = made[0].clip;
    let guitar = e.doc.clip(loop_clip).unwrap().0.id;
    song.doc = e.doc;
    m.play_mut().replace_song(song, false, &mut Vec::new());
    m.play_mut().piano_roll = Some(bass_clip);
    Made {
        m,
        drums,
        drum_clip,
        bass,
        bass_clip,
        guitar,
        loop_clip,
    }
}

/// What the status line says, when it is not the summary of what is selected.
fn status(m: &Model) -> Option<StatusMessage> {
    (m.view().status.message).filter(|s| !matches!(s, StatusMessage::Summary { .. }))
}

fn steps(m: &Model) -> u32 {
    m.view().song.undo_count
}

fn starts(m: &Model, clip: ClipId) -> Vec<u64> {
    let (_, c) = m.play().song().doc.clip(clip).unwrap();
    song_notes(c).iter().map(|n| n.start).collect()
}

fn shown_take(m: &Model) -> u32 {
    m.view().piano_roll.take.unwrap()
}

fn asks(effects: &[Effect]) -> Vec<OnsetAsk> {
    (effects.iter())
        .filter_map(|e| match e {
            Effect::ListenOnsets(ask) => Some(*ask),
            _ => None,
        })
        .collect()
}

/// The frame of the guitar's file that sounds at `tick`.
fn frame_of(m: &Model, clip: ClipId, tick: u64) -> u64 {
    let doc = &m.play().song().doc;
    let (_, c) = doc.clip(clip).unwrap();
    let map = TempoMap::new(&doc.timeline);
    (FileClock::of_clip(c).unwrap())
        .frame_at(&map, tick as f64)
        .round() as u64
}

fn found(frames: Vec<u64>) -> OnsetsDone {
    OnsetsDone::Found(Onsets {
        strengths: vec![1.0; frames.len()],
        frames,
        tempo: None,
    })
}

fn choose(m: &mut Model, choice: GrooveChoice) {
    cmd(
        m,
        Command::Notes(NotesCommand::SetGroove {
            choice,
            velocity: false,
        }),
    );
}

#[test]
fn the_panel_lists_the_grooves_and_takes_only_a_choice_that_names_one() {
    let Made { mut m, .. } = song();
    let g = m.view().piano_roll.grooves;
    assert_eq!(g.choice, GrooveChoice::Grid);
    assert_eq!(
        g.builtin,
        [
            "swing16Light",
            "swing16",
            "swing16Heavy",
            "swing8",
            "laidBack",
            "pushed"
        ]
    );
    assert!(g.stored.is_empty() && g.parent.is_none() && !g.velocity);

    let swing = GrooveChoice::Builtin {
        id: "swing16".into(),
    };
    cmd(
        &mut m,
        Command::Notes(NotesCommand::SetGroove {
            choice: swing.clone(),
            velocity: true,
        }),
    );
    let g = m.view().piano_roll.grooves;
    assert_eq!((g.choice.clone(), g.velocity), (swing.clone(), true));
    assert_eq!(steps(&m), 0, "a setting, not a step");
    // Nothing of these names anything: the choice stays.
    for choice in [
        GrooveChoice::Builtin { id: "x".into() },
        GrooveChoice::Stored { id: 9 },
        GrooveChoice::Parent,
    ] {
        choose(&mut m, choice);
        assert_eq!(m.view().piano_roll.grooves.choice, swing);
    }

    // Quantize with it: the bass goes to the swung sixteenths, one step.
    let take = shown_take(&m);
    cmd(
        &mut m,
        Command::Notes(NotesCommand::SetQuantize {
            division: 16,
            triplet: false,
            strength: 100,
            swing: 0,
            align: meloet_protocol::QuantizeAlign::Start,
        }),
    );
    assert_eq!(
        m.view().piano_roll.grooves.choice,
        swing,
        "the grid keeps the 型"
    );
    cmd(
        &mut m,
        Command::Notes(NotesCommand::Quantize {
            take,
            notes: vec![],
        }),
    );
    assert_eq!(steps(&m), 1);
    assert!(matches!(
        status(&m),
        Some(StatusMessage::Quantized { count: 2, .. })
    ));
    cmd(&mut m, Command::Song(SongCommand::Undo));
    choose(&mut m, GrooveChoice::Grid);
    assert_eq!(m.view().piano_roll.grooves.choice, GrooveChoice::Grid);
}

#[test]
fn a_groove_taken_out_of_a_keys_clip_is_one_step_and_the_chosen_one() {
    let Made {
        mut m,
        drum_clip,
        bass_clip,
        ..
    } = song();
    cmd(
        &mut m,
        Command::Notes(NotesCommand::ExtractGroove { clip: drum_clip.0 }),
    );
    assert_eq!(steps(&m), 1);
    let g = m.view().piano_roll.grooves;
    let name = m.play().song().doc.clip(drum_clip).unwrap().1.name.clone();
    assert_eq!(g.stored.len(), 1);
    assert_eq!(g.stored[0].name, name);
    let id = g.stored[0].id;
    assert_eq!(g.choice, GrooveChoice::Stored { id });
    assert_eq!(
        status(&m),
        Some(StatusMessage::GrooveTaken { name: name.clone() })
    );
    let row = m.history_rows(1, 1).pop().unwrap();
    assert_eq!(row.name, StepName::ExtractGroove);
    assert_eq!(row.what, StepWhat::Name { name: name.clone() });

    // The bass follows the drums' places.
    let take = shown_take(&m);
    cmd(
        &mut m,
        Command::Notes(NotesCommand::Quantize {
            take,
            notes: vec![],
        }),
    );
    assert_eq!(starts(&m, bass_clip), [70, 2 * Q]);
    assert_eq!(steps(&m), 2);

    // Again from the same clip: another groove, with a number.
    cmd(
        &mut m,
        Command::Notes(NotesCommand::ExtractGroove { clip: drum_clip.0 }),
    );
    let g = m.view().piano_roll.grooves;
    assert_eq!(g.stored[1].name, format!("{name} 2"));
    assert_eq!(g.choice, GrooveChoice::Stored { id: g.stored[1].id });
    // Undone: it is gone, and the 型 that named it is the grid.
    cmd(&mut m, Command::Song(SongCommand::Undo));
    let g = m.view().piano_roll.grooves;
    assert_eq!(g.stored.len(), 1);
    assert_eq!(g.choice, GrooveChoice::Grid);

    // Deleting is a step; an id that names none does nothing.
    cmd(
        &mut m,
        Command::Notes(NotesCommand::DeleteGroove { id: 9_999 }),
    );
    assert_eq!(steps(&m), 2);
    cmd(&mut m, Command::Notes(NotesCommand::DeleteGroove { id }));
    assert_eq!(steps(&m), 3);
    assert!(m.view().piano_roll.grooves.stored.is_empty());
    let row = m.history_rows(3, 3).pop().unwrap();
    assert_eq!(row.name, StepName::DeleteGroove);
    assert_eq!(row.what, StepWhat::Name { name });
    cmd(&mut m, Command::Song(SongCommand::Undo));
    assert_eq!(m.view().piano_roll.grooves.stored.len(), 1);
}

#[test]
fn a_clip_with_nothing_in_it_and_a_clip_that_is_none() {
    let Made { mut m, bass, .. } = song();
    cmd(
        &mut m,
        Command::Notes(NotesCommand::ExtractGroove { clip: 9_999 }),
    );
    assert_eq!(status(&m), None);
    cmd(
        &mut m,
        Command::Arrange(ArrangeCommand::CreateClip {
            track: bass.0,
            tick: 4 * BAR,
        }),
    );
    let empty = m.view().song.tracks[1].clips.last().unwrap().id;
    let before = steps(&m);
    cmd(
        &mut m,
        Command::Notes(NotesCommand::ExtractGroove { clip: empty }),
    );
    assert_eq!(steps(&m), before);
    assert_eq!(
        status(&m),
        Some(StatusMessage::GrooveNotTaken {
            why: GrooveRefused::NoHits
        })
    );
}

#[test]
fn the_parent_is_a_step_and_the_bass_follows_it() {
    let Made {
        mut m,
        drums,
        bass,
        bass_clip,
        ..
    } = song();
    cmd(
        &mut m,
        Command::Notes(NotesCommand::SetGrooveParent {
            track: Some(drums.0),
        }),
    );
    assert_eq!(steps(&m), 1);
    assert_eq!(m.view().piano_roll.grooves.parent, Some(drums.0));
    let row = m.history_rows(1, 1).pop().unwrap();
    assert_eq!(row.name, StepName::SetGrooveParent { on: true });
    assert!(matches!(row.what, StepWhat::Track { .. }));
    // The same again, and a track that is none: nothing.
    cmd(
        &mut m,
        Command::Notes(NotesCommand::SetGrooveParent {
            track: Some(drums.0),
        }),
    );
    cmd(
        &mut m,
        Command::Notes(NotesCommand::SetGrooveParent { track: Some(9_999) }),
    );
    assert_eq!(steps(&m), 1);

    choose(&mut m, GrooveChoice::Parent);
    assert_eq!(m.view().piano_roll.grooves.choice, GrooveChoice::Parent);
    let take = shown_take(&m);
    let effects = cmd(
        &mut m,
        Command::Notes(NotesCommand::Quantize {
            take,
            notes: vec![],
        }),
    );
    assert!(
        asks(&effects).is_empty(),
        "a keys parent needs no listening"
    );
    // The first note to the drum beside it, the second (no drum near) to the grid.
    assert_eq!(starts(&m, bass_clip), [70, 2 * Q]);
    assert!(matches!(
        status(&m),
        Some(StatusMessage::Quantized { count: 2, .. })
    ));

    // Another track takes the mark; the mark taken off names the track that lost it.
    cmd(
        &mut m,
        Command::Notes(NotesCommand::SetGrooveParent {
            track: Some(bass.0),
        }),
    );
    assert_eq!(m.view().piano_roll.grooves.parent, Some(bass.0));
    cmd(
        &mut m,
        Command::Notes(NotesCommand::SetGrooveParent { track: None }),
    );
    let g = m.view().piano_roll.grooves;
    assert_eq!((g.parent, g.choice), (None, GrooveChoice::Grid));
    let row = m.history_rows(4, 4).pop().unwrap();
    assert_eq!(row.name, StepName::SetGrooveParent { on: false });
    // Undo brings the mark back, not the choice (a setting).
    cmd(&mut m, Command::Song(SongCommand::Undo));
    assert_eq!(m.view().piano_roll.grooves.parent, Some(bass.0));

    // The parent deleted: no parent.
    cmd(
        &mut m,
        Command::Tracks(TracksCommand::DeleteTrack { track: bass.0 }),
    );
    assert_eq!(m.view().piano_roll.grooves.parent, None);
}

#[test]
fn a_groove_of_audio_waits_for_the_onsets() {
    let Made {
        mut m, loop_clip, ..
    } = song();
    let effects = cmd(
        &mut m,
        Command::Notes(NotesCommand::ExtractGroove { clip: loop_clip.0 }),
    );
    let asked = asks(&effects);
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].key.uid, [5; 16]);
    assert_eq!((steps(&m), status(&m)), (0, None));
    // Nothing is asked twice while it is listened to.
    assert!(
        asks(&cmd(
            &mut m,
            Command::Transport(TransportCommand::ToggleMetronome)
        ))
        .is_empty()
    );

    let frames = vec![
        frame_of(&m, loop_clip, 25),
        frame_of(&m, loop_clip, S + 100),
    ];
    let key = asked[0].key;
    m.handle(Input::OnsetsListened {
        key,
        done: found(frames),
    });
    assert_eq!(steps(&m), 1);
    let doc = &m.play().song().doc;
    let kept = &doc.grooves.stored[0];
    assert_eq!(kept.name, "ギター");
    let shifts: Vec<i32> = kept.groove.slots()[..3].iter().map(|s| s.shift).collect();
    assert_eq!(shifts, [25, 100, 0]);
    assert!(kept.groove.slots().iter().all(|s| s.velocity.is_none()));
    assert!(matches!(
        status(&m),
        Some(StatusMessage::GrooveTaken { .. })
    ));

    // Once more: the onsets are here, so it is done at once.
    let effects = cmd(
        &mut m,
        Command::Notes(NotesCommand::ExtractGroove { clip: loop_clip.0 }),
    );
    assert!(asks(&effects).is_empty());
    assert_eq!(steps(&m), 2);
}

#[test]
fn audio_with_no_sound_or_that_does_not_read() {
    let Made {
        mut m, loop_clip, ..
    } = song();
    let key = asks(&cmd(
        &mut m,
        Command::Notes(NotesCommand::ExtractGroove { clip: loop_clip.0 }),
    ))[0]
        .key;
    m.handle(Input::OnsetsListened {
        key,
        done: OnsetsDone::Unreadable,
    });
    let refused = |why| Some(StatusMessage::GrooveNotTaken { why });
    assert_eq!(status(&m), refused(GrooveRefused::Unreadable));
    assert_eq!(steps(&m), 0);
    // Not asked for again, and said again.
    let effects = cmd(
        &mut m,
        Command::Notes(NotesCommand::ExtractGroove { clip: loop_clip.0 }),
    );
    assert!(asks(&effects).is_empty());
    assert_eq!(status(&m), refused(GrooveRefused::Unreadable));

    let Made {
        mut m, loop_clip, ..
    } = song();
    let key = asks(&cmd(
        &mut m,
        Command::Notes(NotesCommand::ExtractGroove { clip: loop_clip.0 }),
    ))[0]
        .key;
    m.handle(Input::OnsetsListened {
        key,
        done: found(Vec::new()),
    });
    assert_eq!(status(&m), refused(GrooveRefused::NoHits));
    assert_eq!(steps(&m), 0);
}

#[test]
fn a_job_given_up_is_asked_for_again_and_one_whose_take_is_gone_is_dropped() {
    let Made {
        mut m, loop_clip, ..
    } = song();
    let key = asks(&cmd(
        &mut m,
        Command::Notes(NotesCommand::ExtractGroove { clip: loop_clip.0 }),
    ))[0]
        .key;
    // The listening was given up (something else was asked for): asked again.
    let effects = m.handle(Input::OnsetsListened {
        key,
        done: OnsetsDone::GivenUp,
    });
    assert_eq!(asks(&effects).len(), 1);
    // The clip is deleted meanwhile: the answer does nothing.
    cmd(
        &mut m,
        Command::Arrange(ArrangeCommand::SelectClip {
            clip: Some(loop_clip.0),
        }),
    );
    cmd(&mut m, Command::Arrange(ArrangeCommand::DeleteSelected));
    let before = steps(&m);
    m.handle(Input::OnsetsListened {
        key,
        done: found(vec![100]),
    });
    assert_eq!(steps(&m), before);
    assert!(m.play().song().doc.grooves.stored.is_empty());
    // Undo brings the clip back, not the job.
    cmd(&mut m, Command::Song(SongCommand::Undo));
    assert!(m.play().song().doc.grooves.stored.is_empty());
    assert_eq!(steps(&m), before - 1);
}

#[test]
fn notes_follow_a_parent_of_audio_once_it_is_heard() {
    let Made {
        mut m,
        guitar,
        loop_clip,
        bass_clip,
        ..
    } = song();
    cmd(
        &mut m,
        Command::Notes(NotesCommand::SetGrooveParent {
            track: Some(guitar.0),
        }),
    );
    choose(&mut m, GrooveChoice::Parent);
    let take = shown_take(&m);
    let effects = cmd(
        &mut m,
        Command::Notes(NotesCommand::Quantize {
            take,
            notes: vec![0],
        }),
    );
    let asked = asks(&effects);
    assert_eq!(asked.len(), 1);
    assert_eq!(
        (steps(&m), starts(&m, bass_clip)),
        (1, vec![10, 2 * Q + 30])
    );
    // The guitar sounds 55 after the head and 200 before the third beat.
    let frames = vec![
        frame_of(&m, loop_clip, 55),
        frame_of(&m, loop_clip, 2 * Q - 200),
    ];
    m.handle(Input::OnsetsListened {
        key: asked[0].key,
        done: found(frames),
    });
    assert_eq!(steps(&m), 2);
    // Only the picked note; it is selected, as after any quantize of picked notes.
    assert_eq!(starts(&m, bass_clip), [55, 2 * Q + 30]);
    assert!(matches!(
        status(&m),
        Some(StatusMessage::Quantized { count: 1, .. })
    ));

    // Again, all notes: heard already, so at once. The second note is 230 after the
    // guitar's second sound: within half a sixteenth, so it goes there.
    let take = shown_take(&m);
    let effects = cmd(
        &mut m,
        Command::Notes(NotesCommand::Quantize {
            take,
            notes: vec![],
        }),
    );
    assert!(asks(&effects).is_empty());
    assert_eq!(starts(&m, bass_clip), [55, 2 * Q - 200]);
    assert_eq!(steps(&m), 3);
}

#[test]
fn a_quantize_that_waits_is_for_the_take_it_named() {
    let Made {
        mut m,
        guitar,
        loop_clip,
        bass_clip,
        ..
    } = song();
    cmd(
        &mut m,
        Command::Notes(NotesCommand::SetGrooveParent {
            track: Some(guitar.0),
        }),
    );
    choose(&mut m, GrooveChoice::Parent);
    let take = shown_take(&m);
    let key = asks(&cmd(
        &mut m,
        Command::Notes(NotesCommand::Quantize {
            take,
            notes: vec![],
        }),
    ))[0]
        .key;
    // The take is edited before the answer: the old id does nothing.
    cmd(
        &mut m,
        Command::Notes(NotesCommand::ChangeVelocity {
            take,
            notes: vec![0],
            delta: 3,
        }),
    );
    assert_ne!(shown_take(&m), take);
    let before = steps(&m);
    m.handle(Input::OnsetsListened {
        key,
        done: found(vec![frame_of(&m, loop_clip, 55)]),
    });
    assert_eq!(
        (steps(&m), starts(&m, bass_clip)),
        (before, vec![10, 2 * Q + 30])
    );
    assert_eq!(status(&m), None);
}

#[test]
fn nothing_while_recording() {
    let Made {
        mut m,
        drums,
        drum_clip,
        ..
    } = song();
    cmd(
        &mut m,
        Command::Transport(TransportCommand::SetCountIn { bars: 0 }),
    );
    cmd(&mut m, Command::Transport(TransportCommand::Record));
    assert_eq!(m.view().transport.state, TransportState::Recording);
    cmd(
        &mut m,
        Command::Notes(NotesCommand::ExtractGroove { clip: drum_clip.0 }),
    );
    cmd(
        &mut m,
        Command::Notes(NotesCommand::SetGrooveParent {
            track: Some(drums.0),
        }),
    );
    let g = m.view().piano_roll.grooves;
    assert!(g.stored.is_empty() && g.parent.is_none());
}
