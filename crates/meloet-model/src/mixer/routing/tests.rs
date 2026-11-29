use super::*;
use crate::automation::{add_lane, add_point};
use crate::edit::{add_track, delete_track};
use crate::folders::{folders_ok, group_tracks, ungroup};
use crate::mixer::{Gain, MAX_RETURNS, set_send};
use crate::{InstrumentRef, Language};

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

fn group(doc: &Doc, tracks: &[TrackId]) -> (Doc, FolderId) {
    let (e, id) = group_tracks(doc, tracks, Language::Ja).unwrap();
    (e.doc, id)
}

fn letters(doc: &Doc) -> String {
    doc.returns.lettered().map(|(b, _)| b.letter()).collect()
}

#[test]
fn returns_are_added_on_the_first_free_letter_up_to_eight() {
    let mut doc = Doc::new_default();
    assert_eq!(letters(&doc), "AB");
    for want in [Bus::C, Bus::D, Bus::E, Bus::F, Bus::G, Bus::H] {
        let (e, bus) = add_return(&doc).unwrap();
        assert_eq!(bus, want);
        assert_eq!(e.step, StepKind::AddReturn { bus });
        let new = e.doc.returns.get(bus).unwrap();
        assert_eq!((&new.channel, new.muted), (&Channel::default(), false));
        doc = e.doc;
    }
    assert_eq!(doc.returns.count(), MAX_RETURNS);
    assert_eq!(add_return(&doc).unwrap_err(), EditError::TooManyReturns);
    // A letter given back is the next one given out; the others keep theirs.
    let doc = remove_return(&doc, Bus::D).unwrap().doc;
    assert_eq!(letters(&doc), "ABCEFGH");
    assert_eq!(add_return(&doc).unwrap().1, Bus::D);
}

#[test]
fn a_and_b_stay_and_a_return_that_is_not_there_cannot_go() {
    let doc = Doc::new_default();
    assert_eq!(remove_return(&doc, Bus::A), Err(EditError::Unchanged));
    assert_eq!(remove_return(&doc, Bus::B), Err(EditError::Unchanged));
    assert_eq!(remove_return(&doc, Bus::C), Err(EditError::NoSuchReturn));
}

#[test]
fn a_return_that_goes_takes_its_sends_their_lanes_and_pre_marks_in_the_step() {
    let (doc, t) = song(3);
    let doc = add_return(&doc).unwrap().0.doc;
    let doc = set_send(&doc, t[0], Bus::C, Gain::from_db(-6.0))
        .unwrap()
        .doc;
    let doc = set_send_pre(&doc, t[0], Bus::C, true).unwrap().doc;
    let (e, _) = add_lane(&doc, t[1], AutoTarget::Send(Bus::C), false).unwrap();
    let (e, _) = add_lane(&e.doc, t[1], AutoTarget::Send(Bus::A), false).unwrap();
    let doc = e.doc;
    let e = remove_return(&doc, Bus::C).unwrap();
    assert_eq!(e.step, StepKind::RemoveReturn { bus: Bus::C });
    let after = &e.doc;
    assert!(!after.returns.has(Bus::C));
    assert_eq!(after.tracks[0].sends[Bus::C.index()], Gain::SILENT);
    assert!(!after.tracks[0].sends_pre[Bus::C.index()]);
    assert_eq!(after.tracks[0].sends[0], doc.tracks[0].sends[0]);
    let lanes: Vec<_> = after.tracks[1]
        .automation
        .iter()
        .map(|l| l.target)
        .collect();
    assert_eq!(lanes, vec![AutoTarget::Send(Bus::A)]);
    // A track that had nothing to do with it is the same one.
    assert!(Arc::ptr_eq(&doc.tracks[2], &after.tracks[2]));
    assert_eq!(after.check_lanes(), Ok(()));
    // A return added again on the letter starts with nothing sent to it.
    let again = add_return(after).unwrap().0.doc;
    assert_eq!(again.tracks[0].sends[Bus::C.index()], Gain::SILENT);
}

#[test]
fn nothing_is_sent_or_laned_to_a_return_the_song_does_not_have() {
    let (doc, t) = song(1);
    let gain = Gain::from_db(-6.0);
    assert_eq!(
        set_send(&doc, t[0], Bus::C, gain),
        Err(EditError::NoSuchReturn)
    );
    assert_eq!(
        set_send_pre(&doc, t[0], Bus::C, true),
        Err(EditError::NoSuchReturn)
    );
    assert_eq!(
        add_lane(&doc, t[0], AutoTarget::Send(Bus::C), false).unwrap_err(),
        EditError::NoSuchInsert
    );
    assert_eq!(
        crate::mixer::toggle_return_mute(&doc, Bus::C),
        Err(EditError::NoSuchReturn)
    );
    assert_eq!(
        crate::mixer::set_gain(&doc, StripId::Return(Bus::C), gain),
        Err(EditError::NoSuchReturn)
    );
    let doc = add_return(&doc).unwrap().0.doc;
    assert!(set_send(&doc, t[0], Bus::C, gain).is_ok());
    assert!(add_lane(&doc, t[0], AutoTarget::Send(Bus::C), false).is_ok());
}

use crate::mixer::StripId;

#[test]
fn a_send_is_taken_before_or_after_the_fader_as_one_step() {
    let (doc, t) = song(2);
    assert_eq!(doc.tracks[0].sends_pre, [false; MAX_RETURNS]);
    let e = set_send_pre(&doc, t[0], Bus::B, true).unwrap();
    assert_eq!(
        e.step,
        StepKind::SetSendPre {
            track: t[0],
            bus: Bus::B,
            pre: true
        }
    );
    assert!(e.doc.tracks[0].sends_pre[1] && !e.doc.tracks[0].sends_pre[0]);
    assert_eq!(e.doc.tracks[0].sends, doc.tracks[0].sends);
    assert!(Arc::ptr_eq(&doc.tracks[1], &e.doc.tracks[1]));
    assert_eq!(
        set_send_pre(&e.doc, t[0], Bus::B, true),
        Err(EditError::Unchanged)
    );
    assert_eq!(
        set_send_pre(&doc, TrackId(99), Bus::A, true),
        Err(EditError::NoSuchTrack(TrackId(99)))
    );
}

#[test]
fn a_track_goes_to_its_folder_or_the_master_until_the_person_chooses() {
    let (doc, t) = song(4);
    let (doc, f) = group(&doc, &[t[0], t[1]]);
    let (doc, g) = group(&doc, &[t[2]]);
    assert_eq!(track_output(&doc, t[0]), Some(OutTo::Folder(f)));
    assert_eq!(track_output(&doc, t[3]), Some(OutTo::Master));
    assert_eq!(track_output(&doc, TrackId(99)), None);
    // Where it goes already: nothing.
    assert_eq!(
        set_track_output(&doc, t[0], OutTo::Folder(f)),
        Err(EditError::Unchanged)
    );
    assert_eq!(
        set_track_output(&doc, t[3], OutTo::Master),
        Err(EditError::Unchanged)
    );
    assert_eq!(
        set_track_output(&doc, t[3], OutTo::Folder(FolderId(999))),
        Err(EditError::NoSuchFolder)
    );
    // A track outside every folder into a bus, and a track of a folder past its bus.
    let e = set_track_output(&doc, t[3], OutTo::Folder(g)).unwrap();
    assert_eq!(
        e.step,
        StepKind::SetTrackOutput {
            track: t[3],
            to: OutTo::Folder(g)
        }
    );
    assert_eq!(track_output(&e.doc, t[3]), Some(OutTo::Folder(g)));
    // The rows do not move: it is in no folder.
    assert!(e.doc.folder_of(t[3]).is_none());
    assert!(folders_ok(&e.doc));
    let doc = set_track_output(&e.doc, t[0], OutTo::Master).unwrap().doc;
    assert_eq!(doc.tracks[0].output, Some(OutTo::Master));
    assert_eq!(track_output(&doc, t[0]), Some(OutTo::Master));
    // Back to where it sits: no choice is kept, so it follows its folder again.
    let doc = set_track_output(&doc, t[0], OutTo::Folder(f)).unwrap().doc;
    assert_eq!(doc.tracks[0].output, None);
    let doc = set_track_output(&doc, t[3], OutTo::Master).unwrap().doc;
    assert_eq!(doc.tracks[3].output, None);
}

#[test]
fn a_bus_never_gets_its_own_sound_back() {
    let (doc, t) = song(4);
    let (doc, a) = group(&doc, &[t[0]]);
    let (doc, b) = group(&doc, &[t[1]]);
    let (doc, c) = group(&doc, &[t[2]]);
    assert_eq!(folder_output(&doc, a), Some(OutTo::Master));
    assert_eq!(
        set_folder_output(&doc, a, OutTo::Master),
        Err(EditError::Unchanged)
    );
    assert_eq!(
        set_folder_output(&doc, a, OutTo::Folder(a)),
        Err(EditError::OutputLoop)
    );
    assert_eq!(
        set_folder_output(&doc, a, OutTo::Folder(FolderId(999))),
        Err(EditError::NoSuchFolder)
    );
    assert_eq!(
        set_folder_output(&doc, FolderId(999), OutTo::Master),
        Err(EditError::NoSuchFolder)
    );
    let e = set_folder_output(&doc, a, OutTo::Folder(b)).unwrap();
    assert_eq!(
        e.step,
        StepKind::SetFolderOutput {
            folder: a,
            to: OutTo::Folder(b)
        }
    );
    let doc = e.doc;
    assert_eq!(folder_output(&doc, a), Some(OutTo::Folder(b)));
    // Two in a ring, then three.
    assert_eq!(
        set_folder_output(&doc, b, OutTo::Folder(a)),
        Err(EditError::OutputLoop)
    );
    let doc = set_folder_output(&doc, b, OutTo::Folder(c)).unwrap().doc;
    assert_eq!(
        set_folder_output(&doc, c, OutTo::Folder(a)),
        Err(EditError::OutputLoop)
    );
    assert_eq!(
        set_folder_output(&doc, c, OutTo::Folder(b)),
        Err(EditError::OutputLoop)
    );
    assert!(!folder_can_go_to(&doc, c, OutTo::Folder(a)));
    assert!(folder_can_go_to(&doc, a, OutTo::Folder(c)));
    assert!(folder_can_go_to(&doc, c, OutTo::Master));
    // Two buses into one is no loop.
    let doc = set_folder_output(&doc, a, OutTo::Folder(c)).unwrap().doc;
    assert_eq!(folder_output(&doc, b), Some(OutTo::Folder(c)));
    // Out of the chain again: the ring that was refused can now be closed the other way.
    let doc = set_folder_output(&doc, b, OutTo::Master).unwrap().doc;
    assert!(set_folder_output(&doc, c, OutTo::Folder(b)).is_ok());
}

#[test]
fn a_folder_that_goes_takes_the_choices_that_named_it() {
    let (doc, t) = song(4);
    let (doc, a) = group(&doc, &[t[0]]);
    let (doc, b) = group(&doc, &[t[1]]);
    let doc = set_folder_output(&doc, a, OutTo::Folder(b)).unwrap().doc;
    let doc = set_track_output(&doc, t[3], OutTo::Folder(b)).unwrap().doc;
    // Ungrouped.
    let after = ungroup(&doc, b).unwrap().doc;
    assert_eq!(after.folder(a).unwrap().output, None);
    assert_eq!(after.tracks[3].output, None);
    assert_eq!(track_output(&after, t[3]), Some(OutTo::Master));
    // Its last track deleted.
    let after = delete_track(&doc, t[1]).unwrap().doc;
    assert!(after.folder(b).is_none());
    assert_eq!(after.folder(a).unwrap().output, None);
    assert!(after.tracks.iter().all(|t| t.output.is_none()));
    // The last folder of the song.
    let (doc, t) = song(2);
    let (doc, f) = group(&doc, &[t[0]]);
    let doc = set_track_output(&doc, t[1], OutTo::Folder(f)).unwrap().doc;
    let after = delete_track(&doc, t[0]).unwrap().doc;
    assert!(after.folders.is_empty());
    assert_eq!(after.tracks[0].output, None);
}

#[test]
fn a_song_from_a_file_is_mended() {
    let (doc, t) = song(3);
    let (doc, a) = group(&doc, &[t[0]]);
    let (doc, b) = group(&doc, &[t[1]]);
    let mut doc = doc;
    // A ring of two, a bus to itself is the same; a send, a pre mark and a lane to H; an
    // output to a folder that is not there.
    Arc::make_mut(&mut doc.folders[0]).output = Some(b);
    Arc::make_mut(&mut doc.folders[1]).output = Some(a);
    {
        let track = Arc::make_mut(&mut doc.tracks[2]);
        track.sends[Bus::H.index()] = Gain::UNITY;
        track.sends_pre[Bus::H.index()] = true;
        track.output = Some(OutTo::Folder(FolderId(999)));
    }
    let with_h = add_return(&doc).unwrap().0.doc;
    assert!(with_h.returns.has(Bus::C));
    mend_routing(&mut doc);
    // The first in the song's order keeps its choice; the one that closed the ring loses it.
    assert_eq!(doc.folder(a).unwrap().output, Some(b));
    assert_eq!(doc.folder(b).unwrap().output, None);
    assert_eq!(doc.tracks[2].sends[Bus::H.index()], Gain::SILENT);
    assert!(!doc.tracks[2].sends_pre[Bus::H.index()]);
    assert_eq!(doc.tracks[2].output, None);
    let mut same = doc.clone();
    mend_routing(&mut same);
    assert_eq!(same, doc);
    let mut alone = doc.clone();
    Arc::make_mut(&mut alone.folders[1]).output = Some(b);
    mend_routing(&mut alone);
    assert_eq!(alone.folder(b).unwrap().output, None);
}

#[test]
fn a_lane_of_a_send_moves_only_a_send_that_is_there() {
    let (doc, t) = song(1);
    let doc = add_return(&doc).unwrap().0.doc;
    let (e, lane) = add_lane(&doc, t[0], AutoTarget::Send(Bus::C), false).unwrap();
    let e = add_point(&e.doc, lane, 0, Some(0.5), 0.0).unwrap().0;
    assert_eq!(e.doc.check_lanes(), Ok(()));
    let gone = remove_return(&e.doc, Bus::C).unwrap().doc;
    assert!(gone.tracks[0].automation.is_empty());
    assert_eq!(gone.check_lanes(), Ok(()));
}
