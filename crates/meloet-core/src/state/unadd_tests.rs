//! Removing sounds added later (docs/architecture.md 27-26).

use meloet_protocol::{AddedFileRef, MissingView, ShelfMode, SoundRef, StandIn, UnaddAskView};

use super::added_tests::{TINY, rigged, sf2};
use super::*;
use crate::play::tests::{cmd, started, status};
use meloet_protocol::ShelfCommand;
use meloet_protocol::TransportCommand;
use meloet_protocol::WorkspaceCommand;

fn tiny_ref() -> AddedFileRef {
    AddedFileRef::Sf2 { file: TINY.into() }
}

fn remove(m: &mut Model) -> Vec<Effect> {
    cmd(
        m,
        Command::Shelf(ShelfCommand::RemoveAddedFile { file: tiny_ref() }),
    )
}

fn removes(effects: &[Effect]) -> bool {
    effects.contains(&Effect::RemoveSf2(TINY.into()))
}

/// Puts the preset on a new track, read.
fn track_with(m: &mut Model, sound: SoundRef) -> u32 {
    cmd(
        m,
        Command::Shelf(ShelfCommand::OpenShelf {
            mode: ShelfMode::NewTrack,
        }),
    );
    cmd(
        m,
        Command::Shelf(ShelfCommand::ShelfSelectSound { sound: Some(sound) }),
    );
    let SoundRef::Sf2 { bank, program, .. } = m.view().shelf.loading_sound.unwrap() else {
        panic!("not an SF2 preset");
    };
    m.handle(Input::Sf2Loaded(Sf2Key {
        file: TINY.into(),
        bank,
        program,
    }));
    cmd(m, Command::Shelf(ShelfCommand::ShelfConfirm));
    m.view().song.tracks.last().unwrap().id
}

#[test]
fn a_file_no_track_uses_is_removed_at_once_with_its_stars_and_no_step() {
    let mut m = rigged();
    cmd(
        &mut m,
        Command::Shelf(ShelfCommand::ToggleFavoriteSound { sound: sf2(0, 0) }),
    );
    assert!(m.view().shelf.favorite_sounds.contains(&sf2(0, 0)));
    let undo = m.view().song.undo_count;

    let effects = remove(&mut m);
    assert!(removes(&effects), "{effects:?}");
    let saved = effects.iter().find_map(|e| match e {
        Effect::SaveSettings(s) => Some(s.shelf.favorite_sounds.clone()),
        _ => None,
    });
    assert_eq!(saved, Some(Vec::new()), "the star went with it");
    let view = m.view();
    assert!(view.library.sf2.is_empty());
    assert_eq!(view.shelf.unadd.ask, None);
    assert!(view.shelf.missing.is_empty(), "the song does not use it");
    assert_eq!(view.song.undo_count, undo);
    assert_eq!(
        status(&m),
        Some(StatusMessage::AddedFileRemoved {
            name: TINY.into(),
            tracks: 0
        })
    );
    // Once more: the shelf does not have it.
    assert!(remove(&mut m).is_empty());
}

#[test]
fn a_file_the_song_uses_is_asked_about_first_and_its_tracks_stand_in_after() {
    let mut m = rigged();
    let piano = track_with(&mut m, sf2(0, 0));
    let kit = track_with(&mut m, sf2(128, 0));
    let before = m.view();

    // Asked: nothing is removed yet.
    assert!(remove(&mut m).is_empty());
    let view = m.view();
    assert_eq!(
        view.shelf.unadd.ask,
        Some(UnaddAskView {
            file: tiny_ref(),
            tracks: vec![piano, kit],
        })
    );
    assert_eq!(view.library.sf2.len(), 1);
    // 「やめる」 and Esc put it away.
    cmd(&mut m, Command::Shelf(ShelfCommand::CancelRemoveAddedFile));
    assert_eq!(m.view().shelf.unadd.ask, None);
    remove(&mut m);
    cmd(&mut m, Command::Workspace(WorkspaceCommand::Back));
    assert_eq!(m.view().shelf.unadd.ask, None);
    // 「外す」 for another file, or with no dialog up: nothing.
    let other = AddedFileRef::Sf2 {
        file: "Other.sf2".into(),
    };
    assert!(
        cmd(
            &mut m,
            Command::Shelf(ShelfCommand::ConfirmRemoveAddedFile { file: other })
        )
        .is_empty()
    );
    let file = tiny_ref();
    assert!(
        cmd(
            &mut m,
            Command::Shelf(ShelfCommand::ConfirmRemoveAddedFile { file })
        )
        .is_empty()
    );

    remove(&mut m);
    let file = tiny_ref();
    let effects = cmd(
        &mut m,
        Command::Shelf(ShelfCommand::ConfirmRemoveAddedFile { file }),
    );
    // The store forgets the file before the seats get their instruments made anew.
    let gone = effects
        .iter()
        .position(|e| *e == Effect::RemoveSf2(TINY.into()));
    let made = effects.iter().position(|e| {
        matches!(
            e,
            Effect::Engine(EngineOp::Instrument {
                instrument: InstrumentRef::Sf2(_),
                ..
            })
        )
    });
    assert!(
        gone.is_some() && made.is_some() && gone < made,
        "{effects:?}"
    );
    let view = m.view();
    assert!(view.library.sf2.is_empty());
    assert_eq!(view.shelf.unadd.ask, None);
    assert_eq!(
        status(&m),
        Some(StatusMessage::AddedFileRemoved {
            name: TINY.into(),
            tracks: 2
        })
    );
    // The song is as it was: its tracks sound as the sine wave as with a song from a PC
    // without the file, and the shelf has the notice with 「SF2 を足す…」.
    assert_eq!(view.song.undo_count, before.song.undo_count);
    let names =
        |v: &AppState| -> Vec<String> { v.song.tracks.iter().map(|t| t.name.clone()).collect() };
    assert_eq!(names(&view), names(&before));
    let stand_ins: Vec<Option<StandIn>> = view.song.tracks.iter().map(|t| t.stand_in).collect();
    assert_eq!(stand_ins[1..], [Some(StandIn::Sf2Missing); 2]);
    assert_eq!(
        view.shelf.missing,
        [MissingView::Sf2 {
            file: TINY.into(),
            tracks: 2
        }]
    );
}

#[test]
fn nothing_is_removed_while_it_is_read_added_or_recorded() {
    let mut m = rigged();
    let files = |m: &Model| m.view().shelf.unadd.not_now;
    assert!(files(&m).is_empty());

    // A preset of it is being read.
    cmd(
        &mut m,
        Command::Shelf(ShelfCommand::OpenShelf {
            mode: ShelfMode::NewTrack,
        }),
    );
    cmd(
        &mut m,
        Command::Shelf(ShelfCommand::ShelfSelectSound {
            sound: Some(sf2(0, 24)),
        }),
    );
    assert_eq!(files(&m), [tiny_ref()]);
    assert!(remove(&mut m).is_empty());
    m.handle(Input::Sf2Loaded(Sf2Key {
        file: TINY.into(),
        bank: 0,
        program: 24,
    }));
    assert!(files(&m).is_empty());
    cmd(&mut m, Command::Shelf(ShelfCommand::ShelfCancel));

    // A file is being added.
    m.handle(Input::Sf2Picked(Some("/home/a/New.sf2".into())));
    assert_eq!(files(&m), [tiny_ref()]);
    assert!(remove(&mut m).is_empty());
    m.handle(Input::Sf2NotAdded {
        file: "New.sf2".into(),
    });
    assert!(files(&m).is_empty());

    // Recording.
    cmd(
        &mut m,
        Command::Transport(TransportCommand::SetCountIn { bars: 0 }),
    );
    cmd(&mut m, Command::Transport(TransportCommand::Record));
    started(&mut m);
    assert_eq!(files(&m), [tiny_ref()]);
    assert!(remove(&mut m).is_empty());
    assert_eq!(m.view().library.sf2.len(), 1);
}

#[test]
fn the_sound_tried_from_the_file_ends_when_it_is_removed() {
    let mut m = rigged();
    cmd(
        &mut m,
        Command::Shelf(ShelfCommand::OpenShelf {
            mode: ShelfMode::NewTrack,
        }),
    );
    cmd(
        &mut m,
        Command::Shelf(ShelfCommand::ShelfSelectSound {
            sound: Some(sf2(8, 24)),
        }),
    );
    m.handle(Input::Sf2Loaded(Sf2Key {
        file: TINY.into(),
        bank: 8,
        program: 24,
    }));
    assert_eq!(m.view().shelf.selected_sound, Some(sf2(8, 24)));
    let effects = remove(&mut m);
    assert!(removes(&effects));
    let dropped = Effect::DropSf2(Sf2Key {
        file: TINY.into(),
        bank: 8,
        program: 24,
    });
    assert!(effects.contains(&dropped), "{effects:?}");
    assert_eq!(m.view().shelf.selected_sound, None);
}

// ---- SFZ ----

const KEYS: &str = "Upright.sfz";

fn keys_ref() -> AddedFileRef {
    AddedFileRef::Sfz { file: KEYS.into() }
}

fn sfz_sound() -> SoundRef {
    SoundRef::Sfz { file: KEYS.into() }
}

fn keys_info() -> meloet_soundfiles::sfzstore::SfzInfo {
    meloet_soundfiles::sfzstore::SfzInfo {
        file: KEYS.into(),
        sha256: "cd34".into(),
        name: "Upright".into(),
        kit: false,
        keys: vec![21, 108],
        regions: 12,
        left_out: 0,
        skipped: Vec::new(),
        bytes: 5_000,
    }
}

#[test]
fn an_sfz_file_the_song_uses_is_asked_about_and_removed_with_its_star() {
    let mut m = rigged().with_sfz(vec![keys_info()]);
    cmd(
        &mut m,
        Command::Shelf(ShelfCommand::ToggleFavoriteSound { sound: sfz_sound() }),
    );
    cmd(
        &mut m,
        Command::Shelf(ShelfCommand::OpenShelf {
            mode: ShelfMode::NewTrack,
        }),
    );
    cmd(
        &mut m,
        Command::Shelf(ShelfCommand::ShelfSelectSound {
            sound: Some(sfz_sound()),
        }),
    );
    // Being read: not now.
    assert_eq!(m.view().shelf.unadd.not_now, [keys_ref()]);
    assert!(
        cmd(
            &mut m,
            Command::Shelf(ShelfCommand::RemoveAddedFile { file: keys_ref() })
        )
        .is_empty()
    );
    m.handle(Input::Sf2Loaded(Sf2Key::sfz(KEYS)));
    cmd(&mut m, Command::Shelf(ShelfCommand::ShelfConfirm));
    let track = m.view().song.tracks.last().unwrap().id;
    let undo = m.view().song.undo_count;

    assert!(
        cmd(
            &mut m,
            Command::Shelf(ShelfCommand::RemoveAddedFile { file: keys_ref() })
        )
        .is_empty()
    );
    assert_eq!(
        m.view().shelf.unadd.ask,
        Some(UnaddAskView {
            file: keys_ref(),
            tracks: vec![track],
        })
    );
    let effects = cmd(
        &mut m,
        Command::Shelf(ShelfCommand::ConfirmRemoveAddedFile { file: keys_ref() }),
    );
    let gone = (effects.iter()).position(|e| *e == Effect::RemoveSf2(KEYS.into()));
    let made = effects.iter().position(|e| {
        matches!(
            e,
            Effect::Engine(EngineOp::Instrument {
                instrument: InstrumentRef::Sfz(_),
                ..
            })
        )
    });
    assert!(
        gone.is_some() && made.is_some() && gone < made,
        "{effects:?}"
    );
    assert!(effects.contains(&Effect::DropSf2(Sf2Key::sfz(KEYS))));
    let saved = effects.iter().find_map(|e| match e {
        Effect::SaveSettings(s) => Some(s.shelf.favorite_sounds.clone()),
        _ => None,
    });
    assert_eq!(saved, Some(Vec::new()), "the star went with it");
    let view = m.view();
    assert!(view.library.sfz.is_empty());
    assert_eq!(view.library.opened_sfz, None);
    assert_eq!(view.song.undo_count, undo);
    assert_eq!(
        view.song.tracks.last().unwrap().stand_in,
        Some(StandIn::SfzMissing)
    );
    assert_eq!(
        view.shelf.missing,
        [MissingView::Sfz {
            file: KEYS.into(),
            tracks: 1
        }]
    );
    assert_eq!(
        status(&m),
        Some(StatusMessage::AddedFileRemoved {
            name: KEYS.into(),
            tracks: 1
        })
    );
    assert!(
        cmd(
            &mut m,
            Command::Shelf(ShelfCommand::RemoveAddedFile { file: keys_ref() })
        )
        .is_empty()
    );
}

#[test]
fn an_sfz_file_being_added_holds_removing_back_until_it_is_answered() {
    let mut m = rigged().with_sfz(vec![keys_info()]);
    let files = |m: &Model| m.view().shelf.unadd.not_now;
    let all = vec![tiny_ref(), keys_ref()];
    assert!(files(&m).is_empty());

    // From its own window, from the SF2 window, and dropped.
    m.handle(Input::SfzPicked(Some("/home/a/Kit.sfz".into())));
    m.handle(Input::Sf2Picked(Some("/home/a/Upright.sfz".into())));
    m.handle(Input::FilesDropped(vec!["/home/a/Pad.sfz".into()]));
    assert_eq!(files(&m), all);
    assert!(
        cmd(
            &mut m,
            Command::Shelf(ShelfCommand::RemoveAddedFile { file: keys_ref() })
        )
        .is_empty()
    );
    m.handle(Input::SfzAdded(Box::new(keys_info())));
    m.handle(Input::SfzNotAdded {
        file: "Kit.sfz".into(),
        problem: meloet_protocol::SfzProblem::NoSamples,
    });
    assert_eq!(files(&m), all, "one is not answered yet");
    m.handle(Input::SfzNotAdded {
        file: "Pad.sfz".into(),
        problem: meloet_protocol::SfzProblem::NotSfz,
    });
    assert!(files(&m).is_empty());

    // Nothing uses it: removed at once.
    let effects = cmd(
        &mut m,
        Command::Shelf(ShelfCommand::RemoveAddedFile { file: keys_ref() }),
    );
    assert!(
        effects.contains(&Effect::RemoveSf2(KEYS.into())),
        "{effects:?}"
    );
    assert!(m.view().library.sfz.is_empty());
    assert_eq!(m.view().library.sf2.len(), 1, "the SF2 file stays");
}
