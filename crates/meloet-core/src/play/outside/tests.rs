//! A track whose sound is an outside device, chosen on the shelf, its channel
//! and 「早めに出す」 one step, kept in the song, and 「外の音を録る準備」.

use std::sync::Arc;

use meloet_midi::OutPort;
use meloet_model::{InstrumentRef, OutsideRef, TrackId};
use meloet_protocol::{
    ArrangeCommand, Command, FreezeBlocked, KeysCommand, ShelfCommand, ShelfMode, SongCommand,
    SoundRef, SoundView, StatusMessage, StepName, TracksCommand,
};

use super::super::tests::{cmd, ready};
use crate::feed::EngineOp;
use crate::state::{Effect, Input, Model};

const PORT: &str = "reface DX:reface DX MIDI 1";

fn port() -> OutPort {
    OutPort {
        id: PORT.into(),
        name: "reface DX".into(),
        port_name: "reface DX MIDI 1".into(),
        address: "24:0".into(),
    }
}

fn newest_step(m: &Model) -> StepName {
    let total = m.view().history.total;
    m.history_rows(total, total)[0].name.clone()
}

/// The first track's sound is the outside device, chosen on the shelf.
fn with_outside() -> (Model, u32) {
    let mut m = ready();
    m.handle(Input::MidiOutputs(vec![port()]));
    let track = m.view().song.tracks[0].id;
    cmd(
        &mut m,
        Command::Shelf(ShelfCommand::OpenShelf {
            mode: ShelfMode::Replace { track },
        }),
    );
    let pick = Some(SoundRef::Outside { port: PORT.into() });
    // Tried on the seat while chosen (the keys play the device), kept on Enter.
    let e = cmd(
        &mut m,
        Command::Shelf(ShelfCommand::ShelfSelectSound { sound: pick }),
    );
    let tried = e.iter().any(|e| {
        matches!(e, Effect::Engine(EngineOp::TryInstrument {
            instrument: InstrumentRef::Outside(o), ..
        }) if &*o.port == PORT)
    });
    assert!(tried, "the seat tries the outside device: {e:?}");
    cmd(&mut m, Command::Shelf(ShelfCommand::ShelfConfirm));
    (m, track)
}

fn outside(m: &Model, track: u32) -> meloet_protocol::OutsideView {
    let view = m.view();
    let t = view.song.tracks.iter().find(|t| t.id == track).unwrap();
    match &t.sound {
        SoundView::Outside(o) => o.clone(),
        other => panic!("not an outside device: {other:?}"),
    }
}

#[test]
fn a_port_chosen_on_the_shelf_is_the_track_s_sound() {
    let (m, track) = with_outside();
    let o = outside(&m, track);
    assert_eq!(
        (o.name.as_str(), o.channel, o.early_ms),
        ("reface DX", 0, 0)
    );
    assert!(o.connected);
    assert_eq!(newest_step(&m), StepName::SetInstrument);
    let audio = m.view().audio;
    assert_eq!(audio.midi_outs.len(), 1);
    assert_eq!(audio.midi_outs[0].port_name, "reface DX MIDI 1");
}

#[test]
fn a_port_that_goes_away_keeps_the_choice_and_shows_not_connected() {
    let (mut m, track) = with_outside();
    m.handle(Input::MidiOutputs(vec![]));
    let o = outside(&m, track);
    assert!(!o.connected);
    assert_eq!(o.name, "reface DX", "the name it was chosen with");
    m.handle(Input::MidiOutputs(vec![port()]));
    assert!(outside(&m, track).connected);
}

#[test]
fn the_channel_and_early_are_one_step_and_undo_brings_them_back() {
    let (mut m, track) = with_outside();
    let e = cmd(
        &mut m,
        Command::Keys(KeysCommand::SetOutside {
            track,
            channel: 9,
            early_ms: 12,
        }),
    );
    assert_eq!(newest_step(&m), StepName::SetOutside);
    let o = outside(&m, track);
    assert_eq!((o.channel, o.early_ms), (9, 12));
    // The seat gets an instrument with the new values.
    assert!(
        e.iter()
            .any(|e| matches!(e, Effect::Engine(EngineOp::Instrument {
        instrument: InstrumentRef::Outside(o), ..
    }) if o.channel == 9 && o.early_ms == 12))
    );
    // Nothing changes: no step.
    let steps = m.view().history.total;
    cmd(
        &mut m,
        Command::Keys(KeysCommand::SetOutside {
            track,
            channel: 9,
            early_ms: 12,
        }),
    );
    assert_eq!(m.view().history.total, steps);
    cmd(&mut m, Command::Song(SongCommand::Undo));
    let o = outside(&m, track);
    assert_eq!((o.channel, o.early_ms), (0, 0));
}

#[test]
fn a_port_that_is_not_there_is_no_row() {
    let mut m = ready();
    let track = m.view().song.tracks[0].id;
    cmd(
        &mut m,
        Command::Shelf(ShelfCommand::OpenShelf {
            mode: ShelfMode::Replace { track },
        }),
    );
    let pick = Some(SoundRef::Outside { port: PORT.into() });
    cmd(
        &mut m,
        Command::Shelf(ShelfCommand::ShelfSelectSound { sound: pick }),
    );
    assert_eq!(m.view().shelf.selected_sound, None);
}

#[test]
fn an_outside_track_cannot_be_frozen() {
    let (mut m, track) = with_outside();
    let view = m.view();
    let t = view.song.tracks.iter().find(|t| t.id == track).unwrap();
    // A clip, so that only the device is what stops it.
    let _ = t;
    cmd(
        &mut m,
        Command::Arrange(ArrangeCommand::CreateClip { track, tick: 0 }),
    );
    let view = m.view();
    let t = view.song.tracks.iter().find(|t| t.id == track).unwrap();
    assert_eq!(t.freeze.unwrap().blocked, Some(FreezeBlocked::Outside));
    cmd(
        &mut m,
        Command::Tracks(TracksCommand::SetFrozen { track, on: true }),
    );
    assert_eq!(
        m.view().status.message,
        Some(StatusMessage::FreezeBlocked {
            why: FreezeBlocked::Outside
        })
    );
}

#[test]
fn prepare_makes_an_armed_vocal_track_below_and_the_device_plays_while_it_records() {
    let (mut m, track) = with_outside();
    cmd(
        &mut m,
        Command::Keys(KeysCommand::PrepareOutsideRecording { track }),
    );
    let view = m.view();
    let at = view.song.tracks.iter().position(|t| t.id == track).unwrap();
    let back = &view.song.tracks[at + 1];
    assert_eq!(back.name, "reface DXの音");
    assert!(matches!(
        back.kind,
        meloet_protocol::TrackKindView::Vocal { armed: true, .. }
    ));
    assert_eq!(newest_step(&m), StepName::AddTrack);
    assert!(matches!(
        view.status.message,
        Some(StatusMessage::OutsideRecordingReady { .. })
    ));
    // The keys still play the device; its ● is not lit while the voice records it.
    let selected = m.play().song().session.play_target;
    assert_eq!(selected, Some(TrackId(track)));
    assert_eq!(m.play().song().keys_armed().target, None);
}

#[test]
fn the_clock_s_port_is_a_setting_kept_while_it_is_unplugged() {
    let mut m = ready();
    m.handle(Input::MidiOutputs(vec![port()]));
    let e = cmd(
        &mut m,
        Command::Keys(KeysCommand::SetMidiClock {
            port: Some(PORT.into()),
        }),
    );
    assert!(
        e.iter()
            .any(|e| matches!(e, Effect::MidiClock(Some(p)) if p == PORT))
    );
    let saved = e.iter().find_map(|e| match e {
        Effect::SaveSettings(s) => Some(s.midi_clock.clone()),
        _ => None,
    });
    assert_eq!(saved.flatten().map(|c| c.name), Some("reface DX".into()));
    let clock = m.view().audio.midi_clock.unwrap();
    assert!(clock.connected);
    let e = m.handle(Input::MidiOutputs(vec![]));
    assert!(
        e.iter()
            .any(|e| matches!(e, Effect::MidiOutPorts(p) if p.is_empty()))
    );
    let clock = m.view().audio.midi_clock.unwrap();
    assert!(!clock.connected);
    assert_eq!(clock.name, "reface DX");
    // A port that is not there is not taken.
    cmd(
        &mut m,
        Command::Keys(KeysCommand::SetMidiClock {
            port: Some("nowhere:0".into()),
        }),
    );
    assert_eq!(m.view().audio.midi_clock.unwrap().port, PORT);
    let e = cmd(
        &mut m,
        Command::Keys(KeysCommand::SetMidiClock { port: None }),
    );
    assert!(e.iter().any(|e| matches!(e, Effect::MidiClock(None))));
    assert_eq!(m.view().audio.midi_clock, None);
    // Not a step.
    assert_eq!(m.view().history.total, 0);
}

#[test]
fn a_song_with_an_outside_track_reads_back() {
    let (m, track) = with_outside();
    let mut song = m.play().song().clone();
    let t = song.doc.track(TrackId(track)).unwrap();
    let mut t = meloet_model::Track::clone(t);
    t.instrument = InstrumentRef::Outside(Arc::new(OutsideRef {
        channel: 3,
        early_ms: 40,
        ..OutsideRef::new(PORT, "reface DX")
    }));
    song.doc.tracks[0] = Arc::new(t);
    let bytes = meloet_songfile::encode(&song);
    let read = meloet_songfile::decode(&bytes).unwrap();
    assert_eq!(read.doc.tracks[0].instrument, song.doc.tracks[0].instrument);
}
