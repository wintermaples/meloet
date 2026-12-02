use std::path::PathBuf;
use std::sync::Arc;

use meloet_model::effects::EffectKind as ModelEffect;
use meloet_model::{Insert, InsertId, InstrumentRef, Song, Track, TrackColor, TrackId};
use meloet_protocol::{
    Command, EffectsCommand, InsertRef, KeyChoice, MixerCommand, SelectedParams, SongCommand,
    StepName, StripRef, TracksCommand, TransportCommand,
};

use crate::feed::EngineOp;
use crate::play::tests::{cmd, ready, started};
use crate::state::{Effect, Input, Model};

/// Tracks 1, 2 and 3 (seats 0, 1, 2), each with a compressor in slot 0 and a gate in slot 1,
/// and a reverb in slot 2 of track 1; opened as if read from a file.
fn keyed_song(m: &mut Model) {
    let mut song = Song::new_default();
    song.doc.tracks.clear();
    for id in [1, 2, 3] {
        let mut channel = meloet_model::Channel::default();
        channel.inserts[0] = Some(Insert::new(InsertId(0), ModelEffect::Compressor));
        channel.inserts[1] = Some(Insert::new(InsertId(0), ModelEffect::Gate));
        if id == 1 {
            channel.inserts[2] = Some(Insert::new(InsertId(0), ModelEffect::Reverb));
        }
        song.doc.tracks.push(Arc::new(Track {
            output: None,
            sends_pre: Default::default(),
            kind: meloet_model::TrackKind::Keys,
            id: TrackId(id),
            name: format!("トラック {id}"),
            color: TrackColor::for_index(id as usize - 1),
            instrument: InstrumentRef::SINE,
            channel,
            sends: meloet_model::NO_SENDS,
            muted: false,
            clips: Vec::new(),
            automation: Vec::new(),
            arp: Default::default(),
            knobs: Default::default(),
            voice: None,
        }));
    }
    meloet_songfile::test_help::renumber_inserts(&mut song.doc);
    cmd(m, Command::Song(SongCommand::OpenSong));
    let path = PathBuf::from("/nowhere/曲/曲.meloet");
    m.handle(Input::SongFilePicked(Some(path.clone())));
    m.handle(Input::SongRead {
        path,
        song: Box::new(song),
        from_previous: false,
    });
}

fn at(track: u32, slot: u8) -> InsertRef {
    InsertRef {
        strip: StripRef::Track { id: track },
        slot,
    }
}

fn set_key(insert: InsertRef, source: Option<u32>) -> Command {
    Command::Effects(EffectsCommand::SetKey { insert, source })
}

fn ops(effects: &[Effect]) -> Vec<EngineOp> {
    (effects.iter())
        .filter_map(|e| match e {
            Effect::Engine(op) => Some(op.clone()),
            _ => None,
        })
        .collect()
}

fn keys_told(effects: &[Effect]) -> Vec<(usize, usize, Option<usize>)> {
    (ops(effects).into_iter())
        .filter_map(|op| match op {
            EngineOp::Key { seat, slot, source } => Some((seat, slot, source)),
            _ => None,
        })
        .collect()
}

fn key_only(effects: &[Effect]) -> Option<Vec<usize>> {
    ops(effects).into_iter().rev().find_map(|op| match op {
        EngineOp::KeyOnly { tracks } => Some(tracks),
        _ => None,
    })
}

fn key_of(m: &Model, track: u32, slot: usize) -> Option<u32> {
    let song = m.view().song;
    let t = song.tracks.iter().find(|t| t.id == track).unwrap();
    t.slots[slot].as_ref().unwrap().key
}

fn choices(m: &Model) -> Option<Vec<KeyChoice>> {
    match m.view().params.selected {
        Some(SelectedParams::Builtin(sel)) => sel.key_choices,
        _ => None,
    }
}

#[test]
fn choosing_what_to_hear_is_one_step_and_the_engine_hears_it_on_the_seats() {
    let m = &mut ready();
    keyed_song(m);
    let before = m.view().song.undo_count;
    let effects = cmd(m, set_key(at(2, 0), Some(1)));
    assert_eq!(key_of(m, 2, 0), Some(1));
    assert_eq!(m.view().song.undo_count, before + 1);
    assert_eq!(keys_told(&effects), [(1, 0, Some(0))]);
    let rows = m.play().history_rows(1, before + 1);
    assert_eq!(rows.last().map(|r| r.name.clone()), Some(StepName::SetKey));

    // The same again is no step.
    assert!(keys_told(&cmd(m, set_key(at(2, 0), Some(1)))).is_empty());
    assert_eq!(m.view().song.undo_count, before + 1);

    let effects = cmd(m, Command::Song(SongCommand::Undo));
    assert_eq!(key_of(m, 2, 0), None);
    assert_eq!(keys_told(&effects), [(1, 0, None)]);
    let effects = cmd(m, Command::Song(SongCommand::Redo));
    assert_eq!(keys_told(&effects), [(1, 0, Some(0))]);
}

#[test]
fn the_list_has_every_other_track_and_those_that_would_make_a_loop_are_not_usable() {
    let m = &mut ready();
    keyed_song(m);
    cmd(
        m,
        Command::Effects(EffectsCommand::SelectInsert {
            insert: Some(at(1, 0)),
        }),
    );
    let usable = |track, usable| KeyChoice { track, usable };
    assert_eq!(choices(m), Some(vec![usable(2, true), usable(3, true)]));
    // 3 hears 2, which hears 1: track 1 may hear neither.
    cmd(m, set_key(at(2, 1), Some(1)));
    cmd(m, set_key(at(3, 0), Some(2)));
    assert_eq!(choices(m), Some(vec![usable(2, false), usable(3, false)]));
    let before = m.view().song.undo_count;
    cmd(m, set_key(at(1, 0), Some(3)));
    cmd(m, set_key(at(1, 0), Some(1)));
    cmd(m, set_key(at(1, 0), Some(99)));
    assert_eq!(m.view().song.undo_count, before, "refused");
    assert_eq!(key_of(m, 1, 0), None);
    // Not for a reverb, a return or the master.
    cmd(
        m,
        Command::Effects(EffectsCommand::SelectInsert {
            insert: Some(at(1, 2)),
        }),
    );
    assert_eq!(choices(m), None);
    cmd(m, set_key(at(1, 2), Some(2)));
    assert_eq!(m.view().song.undo_count, before);
}

#[test]
fn deleting_the_track_heard_brings_the_own_sound_back_in_the_same_step() {
    let m = &mut ready();
    keyed_song(m);
    cmd(m, set_key(at(2, 0), Some(1)));
    cmd(m, set_key(at(3, 1), Some(1)));
    let before = m.view().song.undo_count;
    let effects = cmd(m, Command::Tracks(TracksCommand::DeleteTrack { track: 1 }));
    assert_eq!(m.view().song.undo_count, before + 1);
    assert_eq!((key_of(m, 2, 0), key_of(m, 3, 1)), (None, None));
    let told = keys_told(&effects);
    assert!(
        told.contains(&(1, 0, None)) && told.contains(&(2, 1, None)),
        "{told:?}"
    );
    cmd(m, Command::Song(SongCommand::Undo));
    assert_eq!((key_of(m, 2, 0), key_of(m, 3, 1)), (Some(1), Some(1)));
}

#[test]
fn a_track_solo_silences_is_heard_by_the_keys_and_a_muted_one_is_not() {
    let m = &mut ready();
    keyed_song(m);
    cmd(m, set_key(at(2, 0), Some(1)));
    // Solo on 2: 1 is only for the keys, 3 is silent.
    let effects = cmd(m, Command::Mixer(MixerCommand::ToggleSolo { track: 2 }));
    assert_eq!(key_only(&effects), Some(vec![0]));
    let silent = ops(&effects).into_iter().rev().find_map(|op| match op {
        EngineOp::SilentTracks { tracks } => Some(tracks),
        _ => None,
    });
    assert_eq!(silent, Some(vec![2]));
    // A chain: 1 hears 3, so 3 is heard by the keys too.
    let effects = cmd(m, set_key(at(1, 1), Some(3)));
    assert_eq!(key_only(&effects), Some(vec![0, 2]));
    // A muted track feeds no key.
    let effects = cmd(m, Command::Mixer(MixerCommand::ToggleMute { track: 1 }));
    assert_eq!(key_only(&effects), Some(vec![]));
    cmd(m, Command::Mixer(MixerCommand::ToggleMute { track: 1 }));
    // No solo: nothing is only for the keys.
    let effects = cmd(m, Command::Mixer(MixerCommand::ToggleSolo { track: 2 }));
    assert_eq!(key_only(&effects), Some(vec![]));
}

#[test]
fn nothing_changes_while_recording() {
    let m = &mut ready();
    keyed_song(m);
    cmd(
        m,
        Command::Transport(TransportCommand::SetCountIn { bars: 0 }),
    );
    cmd(m, Command::Transport(TransportCommand::Record));
    started(m);
    let before = m.view().song.undo_count;
    cmd(m, set_key(at(2, 0), Some(1)));
    assert_eq!(m.view().song.undo_count, before);
    assert_eq!(key_of(m, 2, 0), None);
}
