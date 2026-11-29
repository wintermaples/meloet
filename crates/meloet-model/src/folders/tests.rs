use super::*;
use crate::InstrumentRef;
use crate::edit::{self, add_track, delete_track, duplicate_track, move_track};
use crate::effects::EffectKind;
use crate::history::History;
use crate::mixer::{self, Gain, StripId};

/// A song with `n` tracks (ids in order).
fn song(n: usize) -> (Doc, Vec<TrackId>) {
    let mut doc = Doc::new_default();
    let mut ids = vec![doc.tracks[0].id];
    for _ in 1..n {
        let last = *ids.last().unwrap();
        let (e, id) =
            add_track(&doc, Some(last), InstrumentRef::GRAND_PIANO, Language::Ja).unwrap();
        doc = e.doc;
        ids.push(id);
    }
    (doc, ids)
}

fn order(doc: &Doc) -> Vec<TrackId> {
    doc.tracks.iter().map(|t| t.id).collect()
}

fn group(doc: &Doc, tracks: &[TrackId]) -> (Doc, FolderId) {
    let (e, id) = group_tracks(doc, tracks, Language::Ja).unwrap();
    assert!(folders_ok(&e.doc));
    (e.doc, id)
}

#[test]
fn grouping_brings_the_chosen_tracks_together_under_the_first() {
    let (doc, t) = song(5);
    let (doc, f) = group(&doc, &[t[3], t[1]]);
    assert_eq!(order(&doc), vec![t[0], t[1], t[3], t[2], t[4]]);
    let folder = doc.folder(f).unwrap();
    assert_eq!(folder.tracks, vec![t[1], t[3]]);
    assert_eq!(folder.name, "フォルダ");
    assert_eq!(folder.channel, Channel::default());
    let (doc, g) = group(&doc, &[t[4]]);
    assert_eq!(doc.folder(g).unwrap().name, "フォルダ 2");
    assert_eq!(
        doc.folders.iter().map(|f| f.id).collect::<Vec<_>>(),
        vec![f, g]
    );
}

#[test]
fn a_track_in_a_folder_cannot_be_grouped_again_and_there_are_at_most_sixteen() {
    let (doc, t) = song(20);
    let (doc, _) = group(&doc, &[t[0]]);
    assert_eq!(
        group_tracks(&doc, &[t[0], t[1]], Language::Ja).unwrap_err(),
        EditError::NoSuchTrack(t[0])
    );
    let mut doc = doc;
    for &track in &t[1..16] {
        doc = group(&doc, &[track]).0;
    }
    assert_eq!(doc.folders.len(), MAX_FOLDERS);
    assert_eq!(
        group_tracks(&doc, &[t[17]], Language::Ja).unwrap_err(),
        EditError::TooManyFolders
    );
    assert_eq!(
        group_tracks(&doc, &[], Language::Ja).unwrap_err(),
        EditError::Unchanged
    );
}

#[test]
fn ungrouping_leaves_the_tracks_where_they_are() {
    let (doc, t) = song(4);
    let (grouped, f) = group(&doc, &[t[1], t[2]]);
    let e = ungroup(&grouped, f).unwrap();
    assert!(e.doc.folders.is_empty());
    assert_eq!(order(&e.doc), order(&grouped));
    assert_eq!(e.step, StepKind::Ungroup { folder: f });
}

#[test]
fn placing_a_track_moves_it_in_and_out() {
    let (doc, t) = song(5);
    // 0 [F: 1 2] 3 4
    let (doc, f) = group(&doc, &[t[1], t[2]]);
    // 4 goes right below 2, into F.
    let e = place_track(&doc, t[4], 3, Some(f)).unwrap();
    assert_eq!(
        e.step,
        StepKind::IntoFolder {
            track: t[4],
            folder: f
        }
    );
    assert_eq!(order(&e.doc), vec![t[0], t[1], t[2], t[4], t[3]]);
    assert_eq!(e.doc.folder(f).unwrap().tracks, vec![t[1], t[2], t[4]]);
    // 3, right below the folder's last, joins it without moving.
    let e2 = place_track(&doc, t[3], 3, Some(f)).unwrap();
    assert_eq!(e2.doc.folder(f).unwrap().tracks, vec![t[1], t[2], t[3]]);
    assert_eq!(order(&e2.doc), order(&doc));
    // 2 leaves without moving.
    let e3 = place_track(&doc, t[2], 2, None).unwrap();
    assert_eq!(
        e3.step,
        StepKind::OutOfFolder {
            track: t[2],
            folder: f
        }
    );
    assert_eq!(e3.doc.folder(f).unwrap().tracks, vec![t[1]]);
    // A move inside the folder is a move.
    let e4 = place_track(&doc, t[2], 1, Some(f)).unwrap();
    assert_eq!(e4.step, StepKind::MoveTrack { track: t[2] });
    assert_eq!(e4.doc.folder(f).unwrap().tracks, vec![t[2], t[1]]);
    // Not between two of a folder unless into it, and not far from the folder named.
    assert_eq!(
        place_track(&doc, t[0], 1, None).unwrap_err(),
        EditError::Unchanged
    );
    assert_eq!(
        place_track(&doc, t[4], 0, Some(f)).unwrap_err(),
        EditError::Unchanged
    );
    let e5 = place_track(&doc, t[0], 1, Some(f)).unwrap();
    assert_eq!(e5.doc.folder(f).unwrap().tracks, vec![t[1], t[0], t[2]]);
    for e in [e, e2, e3, e4, e5] {
        assert!(folders_ok(&e.doc));
    }
}

#[test]
fn the_last_track_out_takes_the_folder_with_it() {
    let (doc, t) = song(3);
    let (doc, f) = group(&doc, &[t[1]]);
    let e = place_track(&doc, t[1], 2, None).unwrap();
    assert!(e.doc.folders.is_empty());
    assert_eq!(
        e.step,
        StepKind::OutOfFolder {
            track: t[1],
            folder: f
        }
    );
    // Moving the only track carries its folder along.
    let e = place_track(&doc, t[1], 0, Some(f)).unwrap();
    assert_eq!(e.doc.folder(f).unwrap().tracks, vec![t[1]]);
    assert_eq!(order(&e.doc), vec![t[1], t[0], t[2]]);
}

#[test]
fn a_track_deleted_leaves_its_folder_and_the_last_one_takes_it() {
    let (doc, t) = song(4);
    let (doc, f) = group(&doc, &[t[1], t[2]]);
    let doc2 = delete_track(&doc, t[1]).unwrap().doc;
    assert_eq!(doc2.folder(f).unwrap().tracks, vec![t[2]]);
    let doc3 = delete_track(&doc2, t[2]).unwrap().doc;
    assert!(doc3.folders.is_empty());
    let mut history = History::new();
    let mut now = doc.clone();
    let e = delete_track(&now, t[1]).unwrap();
    history.apply(&mut now, e);
    let e = delete_track(&now, t[2]).unwrap();
    history.apply(&mut now, e);
    assert!(now.folders.is_empty());
    history.undo(&mut now);
    history.undo(&mut now);
    assert_eq!(now, doc);
}

#[test]
fn new_tracks_and_copies_below_a_folder_track_go_into_its_folder() {
    let (doc, t) = song(3);
    let (doc, f) = group(&doc, &[t[1]]);
    let (e, added) = add_track(&doc, Some(t[1]), InstrumentRef::GRAND_PIANO, Language::Ja).unwrap();
    assert_eq!(e.doc.folder(f).unwrap().tracks, vec![t[1], added]);
    let (e, below) = add_track(&doc, Some(t[2]), InstrumentRef::GRAND_PIANO, Language::Ja).unwrap();
    assert_eq!(e.doc.folder(f).unwrap().tracks, vec![t[1]]);
    assert!(e.doc.folder_of(below).is_none());
    let made = duplicate_track(&doc, t[1]).unwrap();
    assert_eq!(
        made.edit.doc.folder(f).unwrap().tracks,
        vec![t[1], made.track]
    );
}

#[test]
fn a_move_that_does_not_say_keeps_the_folder_while_it_can() {
    let (doc, t) = song(5);
    let (doc, f) = group(&doc, &[t[1], t[2], t[3]]);
    // Inside: stays.
    let e = move_track(&doc, t[1], 2).unwrap();
    assert_eq!(e.step, StepKind::MoveTrack { track: t[1] });
    assert_eq!(e.doc.folder(f).unwrap().tracks, vec![t[2], t[1], t[3]]);
    // Up past the track above: out.
    let e = move_track(&doc, t[1], 0).unwrap();
    assert_eq!(
        e.step,
        StepKind::OutOfFolder {
            track: t[1],
            folder: f
        }
    );
    // Down into the middle: in.
    let e = move_track(&doc, t[4], 2).unwrap();
    assert_eq!(
        e.step,
        StepKind::IntoFolder {
            track: t[4],
            folder: f
        }
    );
    assert_eq!(
        e.doc.folder(f).unwrap().tracks,
        vec![t[1], t[4], t[2], t[3]]
    );
    assert!(folders_ok(&e.doc));
}

#[test]
fn rename_mute_and_the_bus_strip_are_steps() {
    let (doc, t) = song(2);
    let (doc, f) = group(&doc, &[t[0], t[1]]);
    assert_eq!(
        rename_folder(&doc, f, "  ").unwrap_err(),
        EditError::Unchanged
    );
    assert_eq!(
        rename_folder(&doc, f, "フォルダ").unwrap_err(),
        EditError::Unchanged
    );
    let e = rename_folder(&doc, f, " ドラム ").unwrap();
    assert_eq!(e.doc.folder(f).unwrap().name, "ドラム");
    let e = toggle_folder_mute(&doc, f).unwrap();
    assert_eq!(
        e.step,
        StepKind::MuteFolder {
            folder: f,
            muted: true
        }
    );
    assert!(e.doc.folder(f).unwrap().muted);
    let strip = StripId::Folder(f);
    let e = mixer::set_gain(&doc, strip, Gain::from_db(-6.0)).unwrap();
    assert_eq!(e.doc.folder(f).unwrap().channel.gain, Gain::from_db(-6.0));
    let e = mixer::add_effect(&e.doc, strip, 0, EffectKind::Compressor).unwrap();
    assert!(e.doc.insert(strip, 0).is_some());
    assert_eq!(
        mixer::set_gain(&doc, StripId::Folder(FolderId(999)), Gain::UNITY).unwrap_err(),
        EditError::NoSuchFolder
    );
}

#[test]
fn undo_brings_membership_back_for_every_step() {
    let (start, t) = song(5);
    let mut history = History::new();
    let mut doc = start.clone();
    let mut seen = vec![doc.clone()];
    let (e, f) = group_tracks(&doc, &[t[1], t[3]], Language::Ja).unwrap();
    history.apply(&mut doc, e);
    seen.push(doc.clone());
    type Step<'a> = Box<dyn Fn(&Doc) -> Edit + 'a>;
    let steps: Vec<Step> = vec![
        Box::new(|d| place_track(d, t[4], 3, Some(f)).unwrap()),
        Box::new(|d| place_track(d, t[1], 0, None).unwrap()),
        Box::new(|d| rename_folder(d, f, "うた").unwrap()),
        Box::new(|d| toggle_folder_mute(d, f).unwrap()),
        Box::new(|d| edit::delete_track(d, t[3]).unwrap()),
        Box::new(|d| ungroup(d, f).unwrap()),
    ];
    for step in &steps {
        let e = step(&doc);
        history.apply(&mut doc, e);
        assert!(folders_ok(&doc));
        seen.push(doc.clone());
    }
    // Ids once given out are not given again: undo leaves `next_id` where it got to.
    for back in seen.iter().rev().skip(1) {
        history.undo(&mut doc);
        assert_eq!(
            Doc {
                next_id: back.next_id,
                ..doc.clone()
            },
            *back
        );
    }
    assert_eq!(doc.tracks, start.tracks);
    assert!(doc.folders.is_empty());
}

#[test]
fn a_song_from_a_file_is_mended() {
    let (doc, t) = song(5);
    let mut bad = doc.clone();
    let folder = |id: u32, tracks: Vec<TrackId>| {
        Arc::new(Folder {
            output: None,
            id: FolderId(id),
            name: "f".to_owned(),
            tracks,
            channel: Channel::default(),
            muted: false,
        })
    };
    bad.folders = vec![
        folder(100, vec![t[0], t[1], t[3]]),
        folder(101, vec![t[1], t[4], TrackId(999)]),
        folder(100, vec![t[2]]),
        folder(102, vec![]),
    ];
    assert!(!folders_ok(&bad));
    mend_folders(&mut bad);
    assert!(folders_ok(&bad));
    assert_eq!(bad.folders.len(), 2);
    assert_eq!(bad.folders[0].tracks, vec![t[0], t[1]]);
    assert_eq!(bad.folders[1].tracks, vec![t[4]]);
}
