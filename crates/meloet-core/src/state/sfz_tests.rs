//! SFZ files through the rules: added from the window or by dropping them, on
//! the shelf, on tracks, read, not read, and missing from a song.

use std::path::PathBuf;

use meloet_model::InstrumentRef;
use meloet_protocol::{
    Band, MissingRef, MissingView, SfzProblem, SfzView, ShelfMode, SoundName, SoundRef, SoundView,
    StandIn,
};
use meloet_soundfiles::sfzstore::SfzInfo;

use super::added_tests::rigged;
use super::*;
use crate::play::AUDITION_SEAT;
use crate::play::tests::{cmd, status};
use meloet_protocol::ShelfCommand;
use meloet_protocol::TracksCommand;

const KIT: &str = "Room Kit.sfz";
const KEYS: &str = "Upright.sfz";

fn info(file: &str, kit: bool) -> SfzInfo {
    SfzInfo {
        file: file.into(),
        sha256: "cd34".into(),
        name: file.trim_end_matches(".sfz").into(),
        kit,
        keys: if kit { vec![36, 38, 42] } else { vec![21, 108] },
        regions: 12,
        left_out: 1,
        skipped: vec![("<effect>".into(), 1), ("cutoff".into(), 3)],
        bytes: 5_000,
    }
}

fn sfz(file: &str) -> SoundRef {
    SoundRef::Sfz { file: file.into() }
}

fn ops(effects: &[Effect]) -> Vec<EngineOp> {
    (effects.iter())
        .filter_map(|e| match e {
            Effect::Engine(op) => Some(op.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn an_sfz_file_is_added_from_the_window_and_listed() {
    let mut m = rigged();
    assert_eq!(
        cmd(&mut m, Command::Shelf(ShelfCommand::AddSfz)),
        [Effect::PickSfz]
    );
    assert!(m.handle(Input::SfzPicked(None)).is_empty());
    let path = PathBuf::from("/home/me/Upright/Upright.sfz");
    assert_eq!(
        m.handle(Input::SfzPicked(Some(path.clone()))),
        [Effect::AddSfz(path)]
    );
    // The SF2 window offers SFZ files too.
    let picked = PathBuf::from("/home/me/Kit/Room Kit.sfz");
    assert_eq!(
        m.handle(Input::Sf2Picked(Some(picked.clone()))),
        [Effect::AddSfz(picked)]
    );
    m.handle(Input::SfzAdded(Box::new(info(KEYS, false))));
    let view = m.view();
    assert_eq!(
        view.status.message,
        Some(StatusMessage::SfzAdded {
            file: KEYS.into(),
            regions: 12,
            skipped: 2
        })
    );
    assert!(view.workspace.layout.right_open.contains(&Band::Shelf));
    assert_eq!(view.shelf.mode, ShelfMode::NewTrack);
    assert_eq!(view.library.opened_sfz.as_deref(), Some(KEYS));
    assert_eq!(
        view.library.sfz,
        [SfzView {
            file: KEYS.into(),
            name: "Upright".into(),
            kit: false,
            regions: 12,
            left_out: 1,
            skipped: vec!["<effect>".into(), "cutoff".into()],
            skipped_kinds: 2,
            bytes: 5_000,
        }]
    );
    let problem = SfzProblem::DiskFull {
        needed_bytes: 1_000,
    };
    m.handle(Input::SfzNotAdded {
        file: "Big.sfz".into(),
        problem,
    });
    assert_eq!(
        status(&m),
        Some(StatusMessage::SfzNotAdded {
            file: "Big.sfz".into(),
            problem
        })
    );
}

#[test]
fn a_dropped_sfz_file_goes_to_the_shelf() {
    let mut m = rigged();
    let held = vec![
        PathBuf::from("/home/me/Kit/Room Kit.SFZ"),
        PathBuf::from("/home/me/メモ.txt"),
    ];
    m.handle(Input::FilesOver(held.clone()));
    let drop = m.view().workspace.file_drop.unwrap();
    assert_eq!(
        (drop.addable, drop.files, drop.sf2, drop.sfz),
        (true, 2, 0, 1)
    );
    assert_eq!(status(&m), Some(StatusMessage::SfzDragging));
    let effects = m.handle(Input::FilesDropped(held));
    assert_eq!(
        effects,
        [Effect::AddSfz(PathBuf::from("/home/me/Kit/Room Kit.SFZ"))]
    );
}

#[test]
fn an_sfz_file_on_a_track_is_read_and_a_kit_has_its_rows() {
    let mut m = rigged().with_sfz(vec![info(KIT, true), info(KEYS, false)]);
    cmd(
        &mut m,
        Command::Shelf(ShelfCommand::OpenShelf {
            mode: ShelfMode::NewTrack,
        }),
    );
    let key = Sf2Key::sfz(KIT);
    let effects = cmd(
        &mut m,
        Command::Shelf(ShelfCommand::ShelfSelectSound {
            sound: Some(sfz(KIT)),
        }),
    );
    assert!(
        effects.contains(&Effect::LoadSf2(key.clone())),
        "{effects:?}"
    );
    assert_eq!(m.view().shelf.loading_sound, Some(sfz(KIT)));
    let sound = SoundName::Sfz {
        name: "Room Kit".into(),
        file: KIT.into(),
    };
    assert_eq!(
        status(&m),
        Some(StatusMessage::AuditionNewTrackSound { sound })
    );
    let effects = m.handle(Input::Sf2Loaded(key));
    assert!(matches!(
        &ops(&effects)[..],
        [EngineOp::Instrument { seat: AUDITION_SEAT, instrument: InstrumentRef::Sfz(s) }]
            if &*s.sha256 == "cd34" && s.kit
    ));
    cmd(&mut m, Command::Shelf(ShelfCommand::ShelfConfirm));
    let view = m.view();
    let track = &view.song.tracks[1];
    assert_eq!(track.name, "Room Kit");
    assert_eq!(
        track.sound,
        SoundView::Sfz {
            file: KIT.into(),
            name: "Room Kit".into(),
            kit: true
        }
    );
    assert_eq!(track.stand_in, None);
    assert_eq!(
        track.drum_keys,
        Some(vec![42, 38, 36]),
        "the rows of the kit, top first"
    );

    // Its samples do not read after all: it leaves the shelf and the track sounds as the
    // sine wave.
    let problem = SfzProblem::TooBig { max_mb: 2048 };
    m.handle(Input::SfzUnplayable {
        key: Sf2Key::sfz(KIT),
        problem,
    });
    let view = m.view();
    assert_eq!(view.library.sfz.len(), 1);
    assert_eq!(view.song.tracks[1].stand_in, Some(StandIn::SfzMissing));
    assert_eq!(
        status(&m),
        Some(StatusMessage::SfzUnplayable {
            file: KIT.into(),
            problem
        })
    );
}

#[test]
fn a_song_with_an_sfz_file_this_pc_does_not_have() {
    let mut m = (rigged().with_sounds(BuiltinInstrument::all().collect()))
        .with_sfz(vec![info(KEYS, false)]);
    cmd(
        &mut m,
        Command::Shelf(ShelfCommand::OpenShelf {
            mode: ShelfMode::NewTrack,
        }),
    );
    cmd(
        &mut m,
        Command::Shelf(ShelfCommand::ShelfSelectSound {
            sound: Some(sfz(KEYS)),
        }),
    );
    cmd(&mut m, Command::Shelf(ShelfCommand::ShelfConfirm));
    m.handle(Input::SfzUnplayable {
        key: Sf2Key::sfz(KEYS),
        problem: SfzProblem::NoSamples,
    });
    let view = m.view();
    assert_eq!(view.song.tracks[1].stand_in, Some(StandIn::SfzMissing));
    assert_eq!(
        view.shelf.missing,
        [MissingView::Sfz {
            file: KEYS.into(),
            tracks: 1
        }]
    );
    m.say_missing();
    assert_eq!(
        status(&m),
        Some(StatusMessage::SfzMissing {
            file: KEYS.into(),
            tracks: 1
        })
    );
    // Added again: the track is tied to it.
    let effects = m.handle(Input::SfzAdded(Box::new(info(KEYS, false))));
    assert!(
        effects.contains(&Effect::LoadSf2(Sf2Key::sfz(KEYS))),
        "{effects:?}"
    );
    assert_eq!(m.view().song.tracks[1].stand_in, None);
    // Or taken out of the song, as one step.
    m.handle(Input::SfzUnplayable {
        key: Sf2Key::sfz(KEYS),
        problem: SfzProblem::NoSamples,
    });
    let steps = m.view().history.total;
    cmd(
        &mut m,
        Command::Tracks(TracksCommand::RemoveMissing {
            missing: MissingRef::Sfz { file: KEYS.into() },
        }),
    );
    let view = m.view();
    assert!(matches!(
        view.song.tracks[1].sound,
        SoundView::Builtin { .. }
    ));
    assert!(view.shelf.missing.is_empty());
    assert_eq!(view.history.total, steps + 1);
}
