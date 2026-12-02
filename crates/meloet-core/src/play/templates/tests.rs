//! Through the rules: keeping is no step, adding a track or a chain is one, a new
//! song from a template is a new song.

use std::path::PathBuf;

use meloet_model::effects::EffectKind;
use meloet_model::{Gain, Song, StripId, TrackId, mixer};
use meloet_protocol::{
    Command, SongAnswer, SongCommand, StatusMessage, StepName, StepWhat, StripRef, TemplateFrom,
    TemplateKind, TracksCommand,
};

use crate::play::tests::{cmd, ready, status};
use crate::state::{Effect, Input, Model};
use crate::templates::Templates;

const T1: TrackId = TrackId(1);

fn opened(m: &mut Model, song: Song) {
    cmd(m, Command::Song(SongCommand::OpenSong));
    let path = PathBuf::from("/nowhere/曲/曲.meloet");
    m.handle(Input::SongFilePicked(Some(path.clone())));
    m.handle(Input::SongRead {
        path,
        song: Box::new(song),
        from_previous: false,
    });
}

/// The first track's fader at −6 dB, a reverb in slot 0 and a delay in slot 2, at tempo 120.
fn set_up() -> Song {
    let mut song = crate::play::tests::new_song_without_pack();
    let strip = StripId::Track(T1);
    let doc = &mut song.doc;
    *doc = mixer::set_gain(doc, strip, Gain::from_db(-6.0))
        .unwrap()
        .doc;
    *doc = mixer::add_effect(doc, strip, 0, EffectKind::Reverb)
        .unwrap()
        .doc;
    *doc = mixer::add_effect(doc, strip, 2, EffectKind::Delay)
        .unwrap()
        .doc;
    let mut timeline = meloet_model::Timeline::clone(&doc.timeline);
    timeline.tempo = meloet_model::Tempo::from_centi(12_000).unwrap();
    doc.timeline = std::sync::Arc::new(timeline);
    song
}

fn saved(effects: &[Effect]) -> Option<Templates> {
    effects.iter().find_map(|e| match e {
        Effect::SaveTemplates(t) => Some((**t).clone()),
        _ => None,
    })
}

fn keep(m: &mut Model, from: TemplateFrom, name: &str) -> Vec<Effect> {
    let name = name.to_owned();
    cmd(
        m,
        Command::Tracks(TracksCommand::KeepTemplate { from, name }),
    )
}

fn id_of(m: &Model, kind: TemplateKind) -> u32 {
    let list = m.view().library.templates.list;
    list.iter().find(|t| t.kind == kind).unwrap().id
}

#[test]
fn keeping_is_no_step_and_is_written() {
    let m = &mut ready();
    opened(m, set_up());
    let effects = keep(m, TemplateFrom::Track { track: 1 }, "  いつもの  ");
    let kept = saved(&effects).expect("written");
    assert_eq!(kept.list()[0].name, "いつもの");
    let name = "いつもの".to_owned();
    assert_eq!(status(m), Some(StatusMessage::TemplateKept { name }));
    assert_eq!(m.view().song.undo_count, 0);
    let view = m.view().library.templates.list;
    assert_eq!(view.len(), 1);
    assert_eq!(view[0].kind, TemplateKind::Track);
    // No name, or a strip with no effect: nothing.
    assert!(saved(&keep(m, TemplateFrom::Song, " ")).is_none());
    let none = TemplateFrom::Chain {
        strip: StripRef::Track { id: 77 },
    };
    assert!(saved(&keep(m, none, "x")).is_none());
    let effects = cmd(
        m,
        Command::Tracks(TracksCommand::DeleteTemplate { id: view[0].id }),
    );
    assert_eq!(saved(&effects).map(|t| t.list().len()), Some(0));
    assert!(m.view().library.templates.list.is_empty());
}

#[test]
fn a_track_from_a_template_is_one_step_at_the_end_and_selected() {
    let m = &mut ready();
    opened(m, set_up());
    keep(m, TemplateFrom::Track { track: 1 }, "いつもの");
    let id = id_of(m, TemplateKind::Track);
    cmd(
        m,
        Command::Tracks(TracksCommand::AddTrackFromTemplate { id }),
    );
    let view = m.view();
    assert_eq!(view.song.tracks.len(), 2);
    let made = view.song.tracks[1].clone();
    assert_eq!(view.song.play_target, Some(made.id));
    assert_eq!(made.gain_db, Some(-6.0));
    assert!(made.slots[0].is_some() && made.slots[2].is_some());
    assert_eq!(view.song.undo_count, 1);
    let row = &m.history_rows(1, 1)[0];
    assert_eq!(row.name, StepName::AddTrackFromTemplate);
    assert!(matches!(&row.what, StepWhat::Track { track } if track.name == made.name));
    cmd(m, Command::Song(SongCommand::Undo));
    assert_eq!(m.view().song.tracks.len(), 1);
    // Nothing for an id that is not a track template.
    cmd(
        m,
        Command::Tracks(TracksCommand::AddTrackFromTemplate { id: 99 }),
    );
    assert_eq!(m.view().song.undo_count, 0);
}

#[test]
fn a_chain_goes_into_the_free_slots_or_says_it_does_not_fit() {
    let m = &mut ready();
    opened(m, set_up());
    let from = TemplateFrom::Chain {
        strip: StripRef::Track { id: 1 },
    };
    keep(m, from, "並び");
    let id = id_of(m, TemplateKind::Chain);
    assert_eq!(m.view().library.templates.list[0].effects, 2);
    // The master: a limiter in slot 0, three free.
    cmd(
        m,
        Command::Tracks(TracksCommand::PutEffectChain {
            id,
            strip: StripRef::Master,
        }),
    );
    let view = m.view();
    let master = &view.song.master.slots;
    assert_eq!(master.iter().flatten().count(), 3);
    assert_eq!(view.song.undo_count, 1);
    let row = &m.history_rows(1, 1)[0];
    assert_eq!(row.name, StepName::PutEffectChain);
    // Again: one free slot left.
    cmd(
        m,
        Command::Tracks(TracksCommand::PutEffectChain {
            id,
            strip: StripRef::Master,
        }),
    );
    assert_eq!(
        status(m),
        Some(StatusMessage::ChainDoesNotFit { effects: 2 })
    );
    assert_eq!(m.view().song.undo_count, 1);
}

#[test]
fn a_new_song_from_a_template_has_its_mixer_and_tempo_and_no_clips() {
    let m = &mut ready();
    opened(m, set_up());
    keep(m, TemplateFrom::Song, "バンド");
    let id = id_of(m, TemplateKind::Song);
    cmd(m, Command::Tracks(TracksCommand::AddVocalTrack));
    // Something unsaved: asked first.
    cmd(m, Command::Song(SongCommand::NewSongFromTemplate { id }));
    let dialog = m.view().workspace.song_dialog.expect("asked");
    cmd(
        m,
        Command::Song(SongCommand::AnswerSongDialog {
            dialog: dialog.id,
            answer: SongAnswer::DontSave,
        }),
    );
    let view = m.view();
    assert_eq!(view.song.tracks.len(), 1);
    assert_eq!(view.song.tracks[0].gain_db, Some(-6.0));
    assert_eq!(view.song.undo_count, 0);
    assert_eq!(
        view.song.name,
        crate::play::tests::new_song_without_pack().doc.name
    );
    assert_eq!(m.song_path(), None);
    let tempo = m.play().song().doc.timeline.tempo;
    assert_eq!(tempo, meloet_model::Tempo::from_centi(12_000).unwrap());
    // Nothing for an id that is not a song template.
    let before = m.play().song().clone();
    cmd(
        m,
        Command::Song(SongCommand::NewSongFromTemplate { id: 99 }),
    );
    assert_eq!(*m.play().song(), before);
}
