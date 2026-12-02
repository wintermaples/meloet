//! At [`MAX_TRACKS`] tracks every way of adding a track says 「トラックは 1024 本まで…」 and
//! adds nothing. Duplicate, bounce, patterns and imported audio have their own tests.

use meloet_model::BuiltinInstrument;
use meloet_protocol::{
    Command, InstrumentKind, ShelfCommand, ShelfMode, StatusMessage, TracksCommand,
};

use crate::ai::{AiAnswer, AiAsk, AiInstrument, AiRefusal};
use crate::play::MAX_TRACKS;
use crate::play::tests::{cmd, open_song, ready, song_of, status};
use crate::state::{Input, Model};

/// A model whose song has as many tracks as it can, the last ones vocal tracks.
fn full() -> Model {
    let mut m = ready();
    open_song(&mut m, song_of(MAX_TRACKS - 2));
    cmd(&mut m, Command::Tracks(TracksCommand::AddVocalTrack));
    cmd(&mut m, Command::Tracks(TracksCommand::AddVocalTrack));
    assert_eq!(m.view().song.tracks.len(), MAX_TRACKS);
    m
}

fn tracks_and_steps(m: &Model) -> (usize, u32) {
    let song = m.view().song;
    (song.tracks.len(), song.undo_count)
}

#[test]
fn a_vocal_track_past_the_last_is_said() {
    let m = &mut full();
    let before = tracks_and_steps(m);
    cmd(m, Command::Tracks(TracksCommand::AddVocalTrack));
    assert_eq!(status(m), Some(StatusMessage::TooManyTracks));
    assert_eq!(tracks_and_steps(m), before);
}

#[test]
fn the_shelfs_new_track_past_the_last_is_said() {
    let m = &mut full();
    let before = tracks_and_steps(m);
    cmd(
        m,
        Command::Shelf(ShelfCommand::OpenShelf {
            mode: ShelfMode::NewTrack,
        }),
    );
    cmd(
        m,
        Command::Shelf(ShelfCommand::ShelfSelect {
            instrument: Some(InstrumentKind::Sine),
        }),
    );
    cmd(m, Command::Shelf(ShelfCommand::ShelfConfirm));
    assert_eq!(status(m), Some(StatusMessage::TooManyTracks));
    assert_eq!(tracks_and_steps(m), before);
}

#[test]
fn the_ais_track_past_the_last_is_refused_and_said() {
    let m = &mut full();
    let before = tracks_and_steps(m);
    m.handle(Input::Ai(AiAsk::AddTrack {
        instrument: AiInstrument::Builtin(BuiltinInstrument::Sine),
    }));
    assert!(matches!(
        m.take_ai_answer(),
        Some(AiAnswer::Refused(AiRefusal::TooManyTracks))
    ));
    assert_eq!(status(m), Some(StatusMessage::TooManyTracks));
    assert_eq!(tracks_and_steps(m), before);

    m.handle(Input::Ai(AiAsk::Screen(Command::Tracks(
        TracksCommand::AddVocalTrack,
    ))));
    assert!(matches!(
        m.take_ai_answer(),
        Some(AiAnswer::Refused(AiRefusal::TooManyTracks))
    ));
    assert_eq!(status(m), Some(StatusMessage::TooManyTracks));
    assert_eq!(tracks_and_steps(m), before);
}
