use super::*;
use crate::arrange::move_clips;
use crate::automation::add_lane;
use crate::edit::{add_track, delete_track, move_track, rename_track, set_instrument, toggle_mute};
use crate::effects::EffectKind;
use crate::folders::group_tracks;
use crate::mixer::{StripId, add_effect, set_gain, set_key, set_pan, set_param, set_send};
use crate::notes::{WriteAt, write_notes};
use crate::timeline::{add_marker, set_loop, set_tempo};
use crate::{Gain, InstrumentRef, Language, Note, Pan, Tempo, TickRange};

const T1: TrackId = TrackId(1);
const BAR: u64 = 4 * crate::TICKS_PER_QUARTER;

fn key(of: PartOf, kind: PartKind) -> PartKey {
    PartKey::new(of, kind)
}

fn track(id: TrackId, kind: PartKind) -> PartKey {
    key(PartOf::Track(id), kind)
}

fn note(start: u64, k: u8) -> Note {
    Note {
        made: crate::Made::Person,
        start,
        length: 480,
        key: k,
        velocity: 100,
        from: None,
    }
}

/// Three keys tracks, the first with a clip of two notes at bar 1.
fn song() -> (Doc, [TrackId; 3]) {
    let mut doc = Doc::new_default();
    for _ in 0..2 {
        let below = doc.tracks.last().map(|t| t.id);
        doc = add_track(&doc, below, InstrumentRef::SINE, Language::Ja)
            .unwrap()
            .0
            .doc;
    }
    doc = write_notes(&doc, WriteAt::Track(T1), &[note(0, 60), note(480, 64)])
        .unwrap()
        .edit
        .doc;
    let ids = [doc.tracks[0].id, doc.tracks[1].id, doc.tracks[2].id];
    (doc, ids)
}

fn keys_of(parts: &[Part]) -> Vec<PartKey> {
    parts.iter().map(|p| p.key).collect()
}

/// The proposal made by an AI that did a bit of everything.
fn busy_proposal(base: &Doc, [a, b, c]: [TrackId; 3]) -> Doc {
    let mut to = write_notes(base, WriteAt::Track(a), &[note(960, 67)])
        .unwrap()
        .edit
        .doc;
    to = write_notes(&to, WriteAt::Track(b), &[note(0, 36), note(BAR, 38)])
        .unwrap()
        .edit
        .doc;
    to = set_gain(&to, StripId::Track(a), Gain::from_db(-6.0))
        .unwrap()
        .doc;
    to = set_send(&to, b, Bus::A, Gain::from_db(-9.0)).unwrap().doc;
    to = add_effect(&to, StripId::Track(c), 0, EffectKind::Compressor)
        .unwrap()
        .doc;
    to = set_pan(&to, StripId::Master, Pan::new(10)).unwrap().doc;
    to = add_effect(&to, StripId::Return(Bus::B), 1, EffectKind::Compressor)
        .unwrap()
        .doc;
    to = set_tempo(&to, Tempo::from_centi(12_000).unwrap())
        .unwrap()
        .doc;
    to = add_marker(&to, BAR, "サビ").unwrap().0.doc;
    to = rename_track(&to, c, "ベース").unwrap().doc;
    to = set_instrument(&to, b, InstrumentRef::GRAND_PIANO)
        .unwrap()
        .doc;
    to = set_loop(&to, TickRange::new(0, BAR).unwrap()).unwrap().doc;
    to
}

#[test]
fn the_same_song_has_no_parts() {
    let (base, _) = song();
    assert_eq!(parts(&base, &base.clone()), []);
    assert_eq!(take(&base, &base, &[]), base);
    assert_eq!(
        accept(&base, &base, &[track(T1, PartKind::Notes)]).unwrap_err(),
        EditError::Unchanged
    );
}

#[test]
fn each_change_is_in_the_part_of_its_strip_and_kind() {
    let (base, ids) = song();
    let [a, b, c] = ids;
    let to = busy_proposal(&base, ids);
    assert_eq!(
        keys_of(&parts(&base, &to)),
        [
            track(a, PartKind::Notes),
            track(a, PartKind::Mix),
            track(b, PartKind::Notes),
            track(b, PartKind::Mix),
            track(b, PartKind::Sound),
            track(c, PartKind::Effects),
            track(c, PartKind::Name),
            key(PartOf::Return(Bus::B), PartKind::Effects),
            key(PartOf::Master, PartKind::Mix),
            key(PartOf::Song, PartKind::Tempo),
            key(PartOf::Song, PartKind::Markers),
            key(PartOf::Song, PartKind::Other),
        ]
    );
}

#[test]
fn the_counts_say_what_a_part_holds() {
    let (base, ids) = song();
    let [a, b, c] = ids;
    let to = busy_proposal(&base, ids);
    let all = parts(&base, &to);
    let of = |k: PartKey| all.iter().find(|p| p.key == k).unwrap();
    let counted = |k: PartKey| (of(k).added, of(k).removed, of(k).changed);
    assert_eq!(counted(track(a, PartKind::Notes)), (1, 0, 0));
    assert_eq!(counted(track(b, PartKind::Notes)), (2, 0, 0));
    assert_eq!(counted(track(a, PartKind::Mix)), (0, 0, 1));
    assert_eq!(counted(track(c, PartKind::Effects)), (1, 0, 0));
    assert_eq!(counted(key(PartOf::Song, PartKind::Markers)), (1, 0, 0));
    assert_eq!(of(track(c, PartKind::Name)).name, "ベース");
    assert_eq!(of(key(PartOf::Master, PartKind::Mix)).name, "");
}

#[test]
fn all_parts_are_the_proposal_and_none_is_the_song() {
    let (base, ids) = song();
    let to = busy_proposal(&base, ids);
    let all = keys_of(&parts(&base, &to));
    assert_eq!(take(&base, &to, &[]), base);
    let mut named = to.clone();
    named.name.clone_from(&base.name);
    assert_eq!(take(&base, &to, &all), named);
    // And nothing is left to take afterwards.
    assert_eq!(parts(&take(&base, &to, &all), &to), []);
}

#[test]
fn every_subset_gives_a_song_whose_parts_are_those_and_only_those() {
    let (base, ids) = song();
    let to = busy_proposal(&base, ids);
    let all = keys_of(&parts(&base, &to));
    for bits in 0u32..(1 << all.len()) {
        let picked: Vec<PartKey> = (all.iter().enumerate())
            .filter(|(i, _)| bits & (1 << i) != 0)
            .map(|(_, k)| *k)
            .collect();
        let doc = take(&base, &to, &picked);
        // What was taken is as the proposal has it, the rest as the song has it.
        assert_eq!(keys_of(&parts(&base, &doc)), picked, "taken {bits:b}");
        let left: Vec<PartKey> = (all.iter().copied())
            .filter(|k| !picked.contains(k))
            .collect();
        assert_eq!(keys_of(&parts(&doc, &to)), left, "left {bits:b}");
    }
}

/// A song the AI link and the person have both worked on: its notes and its book carry
/// marks of every kind.
fn song_with_marks() -> (Doc, [TrackId; 3]) {
    use crate::{Author, History};
    let (mut doc, ids) = song();
    let [a, b, c] = ids;
    let mut h = History::new();
    let mut step = |doc: &mut Doc, author: Author, edit: Edit| {
        h.set_author(author);
        h.apply(doc, edit);
    };
    let new = |start, k| Note {
        made: crate::Made::New,
        ..note(start, k)
    };
    let ai = Author::Ai;
    let w = write_notes(&doc, WriteAt::Track(a), &[new(1440, 72), new(2 * BAR, 72)]).unwrap();
    step(&mut doc, ai, w.edit);
    let w = write_notes(&doc, WriteAt::Track(c), &[new(0, 48)]).unwrap();
    step(&mut doc, ai, w.edit);
    for strip in [StripId::Track(a), StripId::Track(b), StripId::Master] {
        let edit = set_gain(&doc, strip, Gain::from_db(-3.0)).unwrap();
        step(&mut doc, ai, edit);
    }
    let edit = set_send(&doc, b, Bus::A, Gain::from_db(-12.0)).unwrap();
    step(&mut doc, ai, edit);
    let edit = add_effect(&doc, StripId::Track(c), 2, EffectKind::Eq4).unwrap();
    step(&mut doc, ai, edit);
    let edit = set_tempo(&doc, Tempo::from_centi(9_000).unwrap()).unwrap();
    step(&mut doc, ai, edit);
    // The person changes some of what the AI link set.
    let edit = set_gain(&doc, StripId::Track(b), Gain::from_db(-4.0)).unwrap();
    step(&mut doc, Author::Person, edit);
    let w = write_notes(&doc, WriteAt::Track(c), &[new(480, 50)]).unwrap();
    step(&mut doc, Author::Person, w.edit);
    assert!(doc.made.iter().count() >= 6);
    (doc, ids)
}

#[test]
fn the_marks_go_with_the_parts_as_a_step_of_the_ai_would_set_them() {
    use crate::made::settle;
    use crate::{Author, Made, Thing};
    let (base, ids) = song_with_marks();
    let [a, b, _] = ids;
    // The proposal as a batch of the AI link leaves it.
    let mut to = busy_proposal(&base, ids);
    settle(&base, &mut to, Author::Ai);
    assert_ne!(to.made, base.made);
    assert_eq!(to.made.of(Thing::Volume(StripId::Track(a))), Made::Ai);
    assert_eq!(to.made.of(Thing::Volume(StripId::Track(b))), Made::AiEdited);

    // The marks are no part of their own.
    let all = keys_of(&parts(&base, &to));
    assert_eq!(all.len(), 12);
    assert!(Arc::ptr_eq(&take(&base, &to, &[]).made, &base.made));
    assert!(Arc::ptr_eq(&take(&base, &to, &all).made, &to.made));

    for bits in 0u32..(1 << all.len()) {
        let picked: Vec<PartKey> = (all.iter().enumerate())
            .filter(|(i, _)| bits & (1 << i) != 0)
            .map(|(_, k)| *k)
            .collect();
        let doc = take(&base, &to, &picked);
        assert_eq!(keys_of(&parts(&base, &doc)), picked, "taken {bits:b}");
        let left: Vec<PartKey> = (all.iter().copied())
            .filter(|k| !picked.contains(k))
            .collect();
        assert_eq!(keys_of(&parts(&doc, &to)), left, "left {bits:b}");
        // The step that takes the parts is the AI link's: it leaves every mark, of the
        // notes and of the book, as the parts brought it.
        let mut settled = doc.clone();
        settle(&base, &mut settled, Author::Ai);
        assert_eq!(settled.made, doc.made, "book {bits:b}");
        assert_eq!(settled, doc, "notes {bits:b}");
        // And the book holds the mark of each thing from the side its part came from.
        let fader = |t: TrackId| doc.made.of(Thing::Volume(StripId::Track(t)));
        let from = |key: PartKey| if picked.contains(&key) { &to } else { &base };
        let mix = from(track(a, PartKind::Mix));
        assert_eq!(fader(a), mix.made.of(Thing::Volume(StripId::Track(a))));
        let tempo = from(key(PartOf::Song, PartKind::Tempo));
        assert_eq!(doc.made.of(Thing::Tempo(0)), tempo.made.of(Thing::Tempo(0)));
    }
}

#[test]
fn a_song_that_differs_in_marks_alone_has_no_parts() {
    use crate::Thing;
    let (base, _) = song_with_marks();
    let mut to = base.clone();
    to.made = Arc::new(crate::MadeBook::for_doc(
        &base,
        [(Thing::Pan(StripId::Master), crate::Made::Ai)],
    ));
    assert_ne!(to.made, base.made);
    assert_eq!(parts(&base, &to), []);
    assert_eq!(
        accept(&base, &to, &[key(PartOf::Song, PartKind::Other)]).unwrap_err(),
        EditError::Unchanged
    );
}

#[test]
fn a_part_not_picked_keeps_the_songs_tracks_as_they_are() {
    let (base, ids) = song();
    let [a, b, _] = ids;
    let to = busy_proposal(&base, ids);
    let doc = take(&base, &to, &[track(a, PartKind::Mix)]);
    // The same `Arc`s: the engine is told only what differs.
    assert!(Arc::ptr_eq(base.track(b).unwrap(), doc.track(b).unwrap()));
    assert!(Arc::ptr_eq(
        &base.track(a).unwrap().clips[0],
        &doc.track(a).unwrap().clips[0]
    ));
    assert_eq!(
        doc.track(a).unwrap().channel.gain,
        to.track(a).unwrap().channel.gain
    );
    assert_eq!(doc.timeline, base.timeline);
}

#[test]
fn accepting_is_one_step_that_says_how_many_parts() {
    let (base, ids) = song();
    let [a, _, c] = ids;
    let to = busy_proposal(&base, ids);
    let picked = [track(c, PartKind::Effects), track(a, PartKind::Notes)];
    let edit = accept(&base, &to, &picked).unwrap();
    assert_eq!(edit.step, StepKind::AcceptProposal { parts: 2, of: 12 });
    assert_eq!(edit.doc, take(&base, &to, &picked));
    assert_eq!(accept(&base, &to, &[]).unwrap_err(), EditError::Unchanged);
    // A part the proposal does not have is nothing.
    assert_eq!(
        accept(&base, &to, &[track(c, PartKind::Notes)]).unwrap_err(),
        EditError::Unchanged
    );
}

#[test]
fn ids_given_out_by_the_proposal_are_not_given_out_again() {
    let (base, ids) = song();
    let to = busy_proposal(&base, ids);
    assert!(to.next_id > base.next_id);
    let doc = take(&base, &to, &[track(ids[0], PartKind::Mix)]);
    assert_eq!(doc.next_id, to.next_id);
}

#[test]
fn a_clip_moved_to_another_track_takes_both_tracks_notes() {
    let (base, [a, b, _]) = song();
    let clip = base.track(a).unwrap().clips[0].id;
    let to = move_clips(&base, &[clip], 0, 1, false).unwrap().edit.doc;
    let all = parts(&base, &to);
    let (from, into) = (track(a, PartKind::Notes), track(b, PartKind::Notes));
    assert_eq!(keys_of(&all), [from, into]);
    assert_eq!(all[0].needs, [into]);
    assert_eq!(all[1].needs, [from]);
    for picked in [[from], [into]] {
        let doc = take(&base, &to, &picked);
        assert_eq!(doc, to, "the clip is once in the song");
    }
}

#[test]
fn a_new_track_is_a_part_and_goes_behind_the_track_before_it() {
    let (base, [a, b, c]) = song();
    let (edit, new) = add_track(&base, Some(a), InstrumentRef::SINE, Language::Ja).unwrap();
    let mut to = write_notes(&edit.doc, WriteAt::Track(new), &[note(0, 48)])
        .unwrap()
        .edit
        .doc;
    to = set_gain(&to, StripId::Track(c), Gain::from_db(-3.0))
        .unwrap()
        .doc;
    let all = parts(&base, &to);
    let added = track(new, PartKind::NewTrack);
    assert_eq!(keys_of(&all), [added, track(c, PartKind::Mix)]);
    assert_eq!(all[0].name, to.track(new).unwrap().name);

    let only_mix = take(&base, &to, &[track(c, PartKind::Mix)]);
    assert!(only_mix.track(new).is_none());
    let only_track = take(&base, &to, &[added]);
    let order: Vec<TrackId> = only_track.tracks.iter().map(|t| t.id).collect();
    assert_eq!(order, [a, new, b, c]);
    assert_eq!(only_track.track(new), to.track(new));
    assert_eq!(
        only_track.track(c).unwrap().channel.gain,
        base.track(c).unwrap().channel.gain
    );
}

#[test]
fn a_clip_moved_into_a_new_track_comes_with_the_track() {
    let (base, [a, _, c]) = song();
    let (edit, new) = add_track(&base, Some(c), InstrumentRef::SINE, Language::Ja).unwrap();
    let clip = base.track(a).unwrap().clips[0].id;
    let to = move_clips(&edit.doc, &[clip], 0, 3, false)
        .unwrap()
        .edit
        .doc;
    assert_eq!(to.track(new).unwrap().clips[0].id, clip);
    let all = parts(&base, &to);
    let (notes, added) = (track(a, PartKind::Notes), track(new, PartKind::NewTrack));
    assert_eq!(keys_of(&all), [notes, added]);
    assert_eq!(take(&base, &to, &[added]), to);
    assert_eq!(take(&base, &to, &[notes]), to);
}

#[test]
fn a_track_taken_out_is_a_part() {
    let (mut base, [a, b, c]) = song();
    base = add_effect(&base, StripId::Track(a), 0, EffectKind::Compressor)
        .unwrap()
        .doc;
    let mut to = delete_track(&base, b).unwrap().doc;
    to = add_effect(&to, StripId::Track(c), 0, EffectKind::Compressor)
        .unwrap()
        .doc;
    to = set_key(&to, c, 0, Some(a)).unwrap().doc;
    let all = parts(&base, &to);
    let gone = track(b, PartKind::RemovedTrack);
    assert_eq!(keys_of(&all), [track(c, PartKind::Effects), gone]);
    assert_eq!(all[1].name, base.track(b).unwrap().name);
    let doc = take(&base, &to, &[gone]);
    let order: Vec<TrackId> = doc.tracks.iter().map(|t| t.id).collect();
    assert_eq!(order, [a, c]);
    let kept = take(&base, &to, &[track(c, PartKind::Effects)]);
    assert_eq!(kept.tracks.len(), 3);
    let insert = kept.track(c).unwrap().channel.inserts[0].clone().unwrap();
    assert_eq!(insert.key, Some(a));
}

#[test]
fn a_key_to_a_track_that_did_not_come_is_let_go() {
    let (base, [a, _, _]) = song();
    let (edit, new) = add_track(&base, None, InstrumentRef::SINE, Language::Ja).unwrap();
    let mut to = add_effect(&edit.doc, StripId::Track(a), 0, EffectKind::Compressor)
        .unwrap()
        .doc;
    to = set_key(&to, a, 0, Some(new)).unwrap().doc;
    let doc = take(&base, &to, &[track(a, PartKind::Effects)]);
    let insert = doc.track(a).unwrap().channel.inserts[0].clone().unwrap();
    assert_eq!(insert.key, None);
    assert_eq!(insert.kind(), Some(EffectKind::Compressor));
    let both = take(
        &base,
        &to,
        &[track(a, PartKind::Effects), track(new, PartKind::NewTrack)],
    );
    assert_eq!(both, to);
}

#[test]
fn a_lane_of_a_new_effect_takes_the_effect_along() {
    let (base, [a, _, _]) = song();
    let mut to = add_effect(&base, StripId::Track(a), 0, EffectKind::Compressor)
        .unwrap()
        .doc;
    let insert = to.track(a).unwrap().channel.inserts[0].as_ref().unwrap().id;
    to = add_lane(&to, a, AutoTarget::Insert { insert, param: 0 }, false)
        .unwrap()
        .0
        .doc;
    let all = parts(&base, &to);
    let (effects, lanes) = (track(a, PartKind::Effects), track(a, PartKind::Automation));
    assert_eq!(keys_of(&all), [effects, lanes]);
    assert_eq!(all[1].needs, [effects]);
    assert_eq!(all[0].needs, []);
    assert_eq!(take(&base, &to, &[lanes]), to);
    let alone = take(&base, &to, &[effects]);
    assert!(alone.track(a).unwrap().automation.is_empty());
}

#[test]
fn the_order_of_the_tracks_and_the_folders_are_the_other_part() {
    let (base, [a, b, c]) = song();
    let mut to = move_track(&base, c, 0).unwrap().doc;
    to = group_tracks(&to, &[a, b], Language::Ja).unwrap().0.doc;
    to = toggle_mute(&to, a).unwrap().doc;
    let other = key(PartOf::Song, PartKind::Other);
    assert_eq!(
        keys_of(&parts(&base, &to)),
        [track(a, PartKind::Mix), other]
    );
    let doc = take(&base, &to, &[other]);
    let order: Vec<TrackId> = doc.tracks.iter().map(|t| t.id).collect();
    assert_eq!(order, [c, a, b]);
    assert_eq!(doc.folders, to.folders);
    assert!(!doc.track(a).unwrap().muted);
    let mix = take(&base, &to, &[track(a, PartKind::Mix)]);
    assert!(mix.folders.is_empty());
    assert!(mix.track(a).unwrap().muted);
}

#[test]
fn the_values_of_an_effect_both_have_are_the_effects_part() {
    let (mut base, [a, _, _]) = song();
    base = add_effect(&base, StripId::Track(a), 0, EffectKind::Compressor)
        .unwrap()
        .doc;
    let was = base.track(a).unwrap().channel.inserts[0]
        .as_ref()
        .unwrap()
        .values()[0];
    let to = set_param(
        &base,
        StripId::Track(a),
        0,
        EffectKind::Compressor,
        0,
        was + 1.0,
    )
    .unwrap()
    .doc;
    let all = parts(&base, &to);
    assert_eq!(keys_of(&all), [track(a, PartKind::Effects)]);
    assert_eq!((all[0].added, all[0].removed, all[0].changed), (0, 0, 1));
}

#[test]
fn what_is_heard_is_what_plays_and_the_mixer_of_the_parts_that_can_be() {
    let (base, ids) = song();
    let [a, b, c] = ids;
    let to = busy_proposal(&base, ids);
    let all = keys_of(&parts(&base, &to));
    let h = heard(&base, &to, &all);
    assert_eq!(
        h.parts,
        [
            track(a, PartKind::Notes),
            track(a, PartKind::Mix),
            track(b, PartKind::Notes),
            track(b, PartKind::Mix),
            track(c, PartKind::Effects),
            key(PartOf::Return(Bus::B), PartKind::Effects),
            key(PartOf::Master, PartKind::Mix),
            key(PartOf::Song, PartKind::Tempo),
        ]
    );
    // What plays: the notes and the tempo, under the song's mixer and instruments.
    assert_eq!(h.plays.track(a).unwrap().clips, to.track(a).unwrap().clips);
    assert_eq!(h.plays.timeline, to.timeline);
    assert_eq!(
        h.plays.track(a).unwrap().channel,
        base.track(a).unwrap().channel
    );
    assert_eq!(h.plays.track(b).unwrap().instrument, InstrumentRef::SINE);
    assert_eq!(h.plays.markers, base.markers);
    // The mixer: the song's clips under the proposal's mixer.
    assert_eq!(
        h.mixed.track(a).unwrap().channel,
        to.track(a).unwrap().channel
    );
    assert_eq!(
        h.mixed.track(a).unwrap().clips,
        base.track(a).unwrap().clips
    );
    assert_eq!(h.mixed.master, to.master);
    assert_eq!(h.mixed.timeline, base.timeline);

    let none = heard(&base, &to, &[track(c, PartKind::Name)]);
    assert_eq!(none.parts, []);
    assert_eq!(none.plays, base);
    assert_eq!(none.mixed, base);
}

#[test]
fn a_clip_moved_into_a_new_track_is_heard_nowhere() {
    let (base, [a, b, c]) = song();
    let (edit, new) = add_track(&base, Some(c), InstrumentRef::SINE, Language::Ja).unwrap();
    let clip = base.track(a).unwrap().clips[0].id;
    let mut to = move_clips(&edit.doc, &[clip], 0, 3, false)
        .unwrap()
        .edit
        .doc;
    to = write_notes(&to, WriteAt::Track(b), &[note(0, 40)])
        .unwrap()
        .edit
        .doc;
    let all = parts(&base, &to);
    let h = heard(&base, &to, &keys_of(&all));
    assert_eq!(h.parts, [track(b, PartKind::Notes)]);
    assert!(h.plays.track(new).is_none());
    // The clip is still where the song has it, once.
    assert_eq!(h.plays.track(a).unwrap().clips[0].id, clip);
}
