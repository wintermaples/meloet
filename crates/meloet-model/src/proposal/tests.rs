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

fn plugin(key: &str) -> InstrumentRef {
    InstrumentRef::Plugin(Arc::new(crate::PluginRef::new(key, "P", "V", "")))
}

fn lanes_of(doc: &Doc, id: TrackId) -> Vec<AutoTarget> {
    let lanes = doc.track(id).unwrap().automation.iter();
    lanes.map(|l| l.target).collect()
}

fn insert_id(doc: &Doc, id: TrackId, slot: usize) -> InsertId {
    let inserts = &doc.track(id).unwrap().channel.inserts;
    inserts[slot].as_ref().unwrap().id
}

fn send_of(doc: &Doc, id: TrackId, bus: Bus) -> (Gain, bool) {
    let t = doc.track(id).unwrap();
    (t.sends[bus.index()], t.sends_pre[bus.index()])
}

const NO_SEND: (Gain, bool) = (Gain::SILENT, false);

/// Whether everything in the song that names another thing names one the song has: a lane
/// its target, a send its return, a track the folder its sound goes to, an insert the track
/// it listens to (and never round in a loop), a folder its tracks, a vocal clip its file,
/// the book the things it marks; and no clip is twice in the song.
fn whole(doc: &Doc) -> Result<(), String> {
    use crate::mixer::{OutTo, can_listen, drop_bad_keys, mend_routing};
    doc.check_lanes()?;
    let mut clips = BTreeSet::new();
    for t in &doc.tracks {
        for bus in Bus::ALL {
            if !doc.returns.has(bus) && send_of(doc, t.id, bus) != NO_SEND {
                return Err(format!("{:?} sends to {bus:?}, which is not there", t.id));
            }
        }
        if let Some(OutTo::Folder(folder)) = t.output
            && doc.folder(folder).is_none()
        {
            return Err(format!("{:?} goes to {folder:?}, which is not there", t.id));
        }
        for key in t.channel.inserts.iter().flatten().filter_map(|i| i.key) {
            if !can_listen(doc, t.id, key) {
                return Err(format!("{:?} may not listen to {key:?}", t.id));
            }
        }
        for clip in &t.clips {
            if !clips.insert(clip.id) || clip.id.0 >= doc.next_id {
                return Err(format!("{:?} is twice in the song", clip.id));
            }
            if let crate::song::ClipTakes::Vocal { takes, .. } = &clip.takes {
                let listed = |id| doc.audio.iter().any(|a| a.id == id);
                if !takes.iter().all(|t| listed(t.take.source.id)) {
                    return Err(format!("{:?} plays a file the song does not list", clip.id));
                }
            }
        }
    }
    if !crate::folders::folders_ok(doc) {
        return Err("a folder names a track that is not there".into());
    }
    // What reading a song from its file puts right.
    let mut read = doc.clone();
    drop_bad_keys(&mut read);
    mend_routing(&mut read);
    if read != *doc {
        return Err("the song would not be the same after it is saved and opened".into());
    }
    if crate::MadeBook::for_doc(doc, doc.made.iter()) != *doc.made {
        return Err("the book marks a thing that is not there".into());
    }
    Ok(())
}

/// The song with `picked` taken, after checking that it is whole, that taking is one step of
/// the AI link, and that undo gives the song before.
fn taken(base: &Doc, to: &Doc, picked: &[PartKey]) -> Doc {
    use crate::{Author, History};
    let got = take(base, to, picked);
    whole(&got).unwrap_or_else(|e| panic!("{picked:?}: {e}"));
    let Ok(edit) = accept(base, to, picked) else {
        return got;
    };
    let (mut doc, mut h) = (base.clone(), History::new());
    h.set_author(Author::Ai);
    h.apply(&mut doc, edit);
    whole(&doc).unwrap_or_else(|e| panic!("{picked:?}, as a step: {e}"));
    let mut ties = doc.knob_ties.iter();
    assert!(ties.all(|t| doc.has_knob_target(t.target)));
    assert_eq!(h.undo_count(), 1);
    h.undo(&mut doc);
    doc.next_id = base.next_id;
    assert_eq!(doc, *base, "{picked:?}: undo");
    got
}

#[test]
fn the_sound_alone_leaves_the_lanes_of_the_old_sound_behind() {
    let (mut base, [a, _, _]) = song();
    base = set_instrument(&base, a, plugin("vst3:aa")).unwrap().doc;
    let lane = AutoTarget::Instrument { param: 5 };
    base = add_lane(&base, a, lane, false).unwrap().0.doc;
    base = add_lane(&base, a, AutoTarget::Volume, false).unwrap().0.doc;
    let sound = track(a, PartKind::Sound);
    // Another plugin has another parameter 5; a sound of meloet has none.
    for other in [plugin("vst3:bb"), InstrumentRef::SINE] {
        let to = set_instrument(&base, a, other.clone()).unwrap().doc;
        let got = taken(&base, &to, &[sound]);
        assert_eq!(got.track(a).unwrap().instrument, other);
        assert_eq!(lanes_of(&got, a), [AutoTarget::Volume]);
        assert_eq!(got, to);
        assert!(Arc::ptr_eq(got.track(a).unwrap(), to.track(a).unwrap()));
    }
    // The same plugin under another name keeps its lanes, as 「音色を変える」 does.
    let again = InstrumentRef::Plugin(Arc::new(crate::PluginRef::new("vst3:aa", "P2", "V", "")));
    let to = set_instrument(&base, a, again).unwrap().doc;
    let got = taken(&base, &to, &[sound]);
    assert_eq!(lanes_of(&got, a), [lane, AutoTarget::Volume]);
}

#[test]
fn a_lane_of_another_sound_takes_the_sound_along() {
    let (base, [a, _, _]) = song();
    let mut to = set_instrument(&base, a, plugin("vst3:aa")).unwrap().doc;
    let lane = AutoTarget::Instrument { param: 5 };
    to = add_lane(&to, a, lane, false).unwrap().0.doc;
    let all = parts(&base, &to);
    let (lanes, sound) = (track(a, PartKind::Automation), track(a, PartKind::Sound));
    assert_eq!(keys_of(&all), [lanes, sound]);
    assert_eq!(all[0].needs, [sound]);
    assert_eq!(all[1].needs, []);
    assert_eq!(taken(&base, &to, &[lanes]), to);
    assert_eq!(lanes_of(&taken(&base, &to, &[sound]), a), []);
    // A lane of the fader needs no sound.
    let to = add_lane(&base, a, AutoTarget::Volume, false).unwrap().0.doc;
    let to = set_instrument(&to, a, plugin("vst3:aa")).unwrap().doc;
    assert_eq!(parts(&base, &to)[0].needs, []);
}

#[test]
fn the_effects_alone_take_the_lanes_of_an_effect_that_went_away() {
    let (mut base, [a, _, _]) = song();
    base = add_effect(&base, StripId::Track(a), 0, EffectKind::Compressor)
        .unwrap()
        .doc;
    let lane = AutoTarget::Insert {
        insert: insert_id(&base, a, 0),
        param: 0,
    };
    base = add_lane(&base, a, lane, false).unwrap().0.doc;
    base = add_lane(&base, a, AutoTarget::Pan, false).unwrap().0.doc;
    let effects = track(a, PartKind::Effects);
    let removed = crate::mixer::remove_effect(&base, StripId::Track(a), 0)
        .unwrap()
        .doc;
    let replaced = crate::mixer::replace_effect(&base, StripId::Track(a), 0, EffectKind::Eq4)
        .unwrap()
        .doc;
    for to in [removed, replaced] {
        assert_eq!(lanes_of(&to, a), [AutoTarget::Pan]);
        let got = taken(&base, &to, &[effects]);
        assert_eq!(lanes_of(&got, a), [AutoTarget::Pan]);
        assert_eq!(got.track(a).unwrap().channel, to.track(a).unwrap().channel);
    }
}

#[test]
fn a_send_to_a_return_that_did_not_come_is_silent() {
    use crate::mixer::{add_return, set_send_pre};
    let (base, [a, b, c]) = song();
    let (edit, bus) = add_return(&base).unwrap();
    assert_eq!(bus, Bus::C);
    let mut to = set_send(&edit.doc, a, bus, Gain::from_db(-6.0))
        .unwrap()
        .doc;
    to = set_gain(&to, StripId::Track(a), Gain::from_db(-3.0))
        .unwrap()
        .doc;
    to = set_send_pre(&to, b, bus, true).unwrap().doc;
    to = add_lane(&to, c, AutoTarget::Send(bus), false)
        .unwrap()
        .0
        .doc;
    to = add_lane(&to, c, AutoTarget::Volume, false).unwrap().0.doc;
    let (new, n) = add_track(&to, None, InstrumentRef::SINE, Language::Ja).unwrap();
    to = set_send(&new.doc, n, bus, Gain::from_db(-9.0)).unwrap().doc;
    let other = key(PartOf::Song, PartKind::Other);
    let mine = [
        track(a, PartKind::Mix),
        track(b, PartKind::Mix),
        track(c, PartKind::Automation),
        track(n, PartKind::NewTrack),
    ];
    let mut all = mine.to_vec();
    all.push(other);
    assert_eq!(keys_of(&parts(&base, &to)), all);

    for picked in [&mine[..1], &mine[1..2], &mine[2..3], &mine[3..], &mine[..]] {
        let got = taken(&base, &to, picked);
        assert!(!got.returns.has(bus));
        for t in &got.tracks {
            assert_eq!(send_of(&got, t.id, bus), NO_SEND, "{picked:?}");
        }
        // The return the person adds later starts with nothing sent to it.
        let (later, again) = add_return(&got).unwrap();
        assert_eq!(again, bus);
        whole(&later.doc).unwrap();
    }
    // What else the parts hold comes as it is.
    let got = taken(&base, &to, &mine);
    assert_eq!(got.track(a).unwrap().channel.gain, Gain::from_db(-3.0));
    assert_eq!(lanes_of(&got, c), [AutoTarget::Volume]);
    assert_eq!(got.tracks.len(), 4);
    assert!(Arc::ptr_eq(got.track(b).unwrap(), base.track(b).unwrap()));
    // With the return, the sends are as the proposal has them.
    assert_eq!(taken(&base, &to, &all), to);
    let with = taken(&base, &to, &[mine[0], other]);
    assert_eq!(send_of(&with, a, bus), (Gain::from_db(-6.0), false));
}

#[test]
fn a_return_taken_away_takes_the_sends_to_it_along() {
    use crate::mixer::{add_return, remove_return, set_send_pre};
    let (base, [a, b, c]) = song();
    let (edit, bus) = add_return(&base).unwrap();
    let mut base = set_send(&edit.doc, a, bus, Gain::from_db(-6.0))
        .unwrap()
        .doc;
    base = set_send_pre(&base, a, bus, true).unwrap().doc;
    base = add_lane(&base, b, AutoTarget::Send(bus), false)
        .unwrap()
        .0
        .doc;
    let mut to = remove_return(&base, bus).unwrap().doc;
    to = set_pan(&to, StripId::Track(a), Pan::new(-20)).unwrap().doc;
    to = add_lane(&to, b, AutoTarget::Pan, false).unwrap().0.doc;
    let other = key(PartOf::Song, PartKind::Other);
    let (mix, lanes) = (track(a, PartKind::Mix), track(b, PartKind::Automation));
    assert_eq!(keys_of(&parts(&base, &to)), [mix, lanes, other]);

    let got = taken(&base, &to, &[other]);
    assert!(!got.returns.has(bus));
    assert_eq!(send_of(&got, a, bus), NO_SEND);
    assert_eq!(lanes_of(&got, b), []);
    assert_eq!(
        got.track(a).unwrap().channel.pan,
        base.track(a).unwrap().channel.pan
    );
    assert!(Arc::ptr_eq(got.track(c).unwrap(), base.track(c).unwrap()));
    // The other parts alone: the return stays, with what the proposal sends to it.
    let kept = taken(&base, &to, &[mix, lanes]);
    assert!(kept.returns.has(bus));
    assert_eq!(send_of(&kept, a, bus), NO_SEND);
    assert_eq!(lanes_of(&kept, b), [AutoTarget::Pan]);
    assert_eq!(taken(&base, &to, &[mix, lanes, other]), to);
}

#[test]
fn keys_that_would_go_round_are_let_go() {
    let (mut base, [a, b, _]) = song();
    for t in [a, b] {
        base = add_effect(&base, StripId::Track(t), 0, EffectKind::Compressor)
            .unwrap()
            .doc;
    }
    base = set_key(&base, a, 0, Some(b)).unwrap().doc;
    // The proposal turns the two around.
    let mut to = set_key(&base, a, 0, None).unwrap().doc;
    to = set_key(&to, b, 0, Some(a)).unwrap().doc;
    let (of_a, of_b) = (track(a, PartKind::Effects), track(b, PartKind::Effects));
    assert_eq!(keys_of(&parts(&base, &to)), [of_a, of_b]);
    let listens = |doc: &Doc, t| {
        let inserts = &doc.track(t).unwrap().channel.inserts;
        inserts[0].as_ref().unwrap().key
    };
    let got = taken(&base, &to, &[of_b]);
    assert!(listens(&got, a).is_none() || listens(&got, b).is_none());
    let got = taken(&base, &to, &[of_a]);
    assert_eq!((listens(&got, a), listens(&got, b)), (None, None));
    assert_eq!(taken(&base, &to, &[of_a, of_b]), to);
}

/// One case for each kind of thing that names another: the proposal, and the parts taken
/// that leave out what the thing names.
#[test]
fn what_names_a_thing_that_did_not_come_is_let_go_and_the_song_is_whole() {
    use crate::audio::clips::{ImportPlan, ImportedAudio, import_audio};
    use crate::edit::add_vocal_track;
    use crate::mixer::{OutTo, set_track_output};
    use crate::ties::{KnobTarget, KnobTie, assign_knob};
    let (base, [a, b, c]) = song();
    let other = key(PartOf::Song, PartKind::Other);
    let with_track = |doc: &Doc| {
        let (edit, id) = add_track(doc, None, InstrumentRef::SINE, Language::Ja).unwrap();
        (edit.doc, id)
    };

    // A folder → its tracks; a track → the folder its sound goes to.
    let (to, new) = with_track(&base);
    let (edit, folder) = group_tracks(&to, &[c, new], Language::Ja).unwrap();
    let (edit, outer) = group_tracks(&edit.doc, &[a], Language::Ja).unwrap();
    let to = set_track_output(&edit.doc, b, OutTo::Folder(outer))
        .unwrap()
        .doc;
    let got = taken(&base, &to, &[other]);
    assert_eq!(got.folder(folder).unwrap().tracks, [c]);
    let got = taken(&base, &to, &[track(b, PartKind::Mix)]);
    assert_eq!(got.track(b).unwrap().output, None);
    taken(&base, &to, &[track(new, PartKind::NewTrack)]);

    // A mute set → its tracks: one that is not there is skipped when the set is recalled.
    let (to, new) = with_track(&base);
    let to = crate::mute_sets::save_mute_set(&to, &BTreeSet::new(), "A", false)
        .unwrap()
        .doc;
    let got = taken(&base, &to, &[other]);
    assert!(got.mute_sets[0].tracks.contains(&new));
    assert!(got.track(new).is_none());

    // A keyboard knob → what it moves: let go by the step that takes the parts.
    let (to, new) = with_track(&base);
    let tie = KnobTie {
        channel: 0,
        cc: 20,
        target: KnobTarget::Gain(StripId::Track(new)),
    };
    let to = assign_knob(&to, tie).unwrap().doc;
    taken(&base, &to, &[other]);

    // An insert → the track it listens to.
    let (to, new) = with_track(&base);
    let mut to = add_effect(&to, StripId::Track(a), 0, EffectKind::Compressor)
        .unwrap()
        .doc;
    to = set_key(&to, a, 0, Some(new)).unwrap().doc;
    taken(&base, &to, &[track(a, PartKind::Effects)]);

    // A vocal clip → its take and the file the take plays.
    let (edit, vocal) = add_vocal_track(&base, None, Language::Ja).unwrap();
    let base = edit.doc;
    let file = ImportedAudio {
        audio: crate::NewAudio {
            uid: [7; 16],
            file: "歌.wav".to_owned(),
            frames: 96_000,
            sample_rate: 48_000,
            channels: 1,
            bits: Some(24),
        },
        sha256: [7; 32],
        name: "歌".to_owned(),
    };
    let plan = ImportPlan::InRow(Some(vocal));
    let (edit, made) = import_audio(&base, vec![file], plan, 0, Language::Ja).unwrap();
    let to = set_gain(&edit.doc, StripId::Track(a), Gain::from_db(-3.0))
        .unwrap()
        .doc;
    let clips = track(vocal, PartKind::Clips);
    assert_eq!(
        keys_of(&parts(&base, &to)),
        [track(a, PartKind::Mix), clips]
    );
    let got = taken(&base, &to, &[clips]);
    assert_eq!(got.audio.len(), 1);
    assert_eq!(got.clip(made[0].clip).unwrap().0.id, vocal);
    let got = taken(&base, &to, &[track(a, PartKind::Mix)]);
    assert!(got.track(vocal).unwrap().clips.is_empty());

    // A clip → the track it sits on, once.
    let clip = base.track(a).unwrap().clips[0].id;
    let to = move_clips(&base, &[clip], 0, 1, false).unwrap().edit.doc;
    assert_eq!(taken(&base, &to, &[track(b, PartKind::Notes)]), to);
}

/// A proposal in which things that depend on one another change on both sides.
fn tangled() -> (Doc, Doc, [TrackId; 3]) {
    use crate::mixer::{add_return, remove_effect, remove_return, set_send_pre};
    let (mut base, ids) = song();
    let [a, b, c] = ids;
    base = set_instrument(&base, a, plugin("vst3:aa")).unwrap().doc;
    let lane = |doc: &Doc, t: TrackId, target| add_lane(doc, t, target, false).unwrap().0.doc;
    base = lane(&base, a, AutoTarget::Instrument { param: 5 });
    for t in [b, c] {
        base = add_effect(&base, StripId::Track(t), 0, EffectKind::Compressor)
            .unwrap()
            .doc;
    }
    let insert = insert_id(&base, b, 0);
    base = lane(&base, b, AutoTarget::Insert { insert, param: 0 });
    base = set_key(&base, b, 0, Some(c)).unwrap().doc;
    let (edit, gone) = add_return(&base).unwrap();
    base = set_send(&edit.doc, c, gone, Gain::from_db(-6.0))
        .unwrap()
        .doc;
    base = set_send_pre(&base, c, gone, true).unwrap().doc;
    base = lane(&base, c, AutoTarget::Send(gone));
    whole(&base).unwrap();

    let mut to = set_instrument(&base, a, plugin("vst3:bb")).unwrap().doc;
    to = lane(&to, a, AutoTarget::Instrument { param: 7 });
    to = remove_effect(&to, StripId::Track(b), 0).unwrap().doc;
    to = add_effect(&to, StripId::Track(b), 1, EffectKind::Eq4)
        .unwrap()
        .doc;
    let insert = insert_id(&to, b, 1);
    to = lane(&to, b, AutoTarget::Insert { insert, param: 0 });
    to = set_key(&to, c, 0, Some(a)).unwrap().doc;
    let (edit, new) = add_return(&to).unwrap();
    to = set_send(&edit.doc, a, new, Gain::from_db(-9.0))
        .unwrap()
        .doc;
    to = lane(&to, a, AutoTarget::Send(new));
    to = remove_return(&to, gone).unwrap().doc;
    let (edit, n) = add_track(&to, Some(a), InstrumentRef::SINE, Language::Ja).unwrap();
    to = set_send(&edit.doc, n, new, Gain::from_db(-12.0))
        .unwrap()
        .doc;
    to = add_effect(&to, StripId::Track(a), 0, EffectKind::Compressor)
        .unwrap()
        .doc;
    to = set_key(&to, a, 0, Some(n)).unwrap().doc;
    to = group_tracks(&to, &[n, b], Language::Ja).unwrap().0.doc;
    to = set_tempo(&to, Tempo::from_centi(12_000).unwrap())
        .unwrap()
        .doc;
    whole(&to).unwrap();
    (base, to, ids)
}

#[test]
fn every_subset_of_a_tangled_proposal_is_a_whole_song_and_one_step() {
    let (base, to, [a, b, c]) = tangled();
    let all = parts(&base, &to);
    let needs = |k: PartKey| all.iter().find(|p| p.key == k).unwrap().needs.clone();
    assert_eq!(
        needs(track(a, PartKind::Automation)),
        [track(a, PartKind::Sound)]
    );
    assert_eq!(
        needs(track(b, PartKind::Automation)),
        [track(b, PartKind::Effects)]
    );
    assert_eq!(needs(track(c, PartKind::Mix)), []);
    let all = keys_of(&all);
    assert!(all.len() >= 11, "{all:?}");
    let tempo = key(PartOf::Song, PartKind::Tempo);
    for bits in 0u32..(1 << all.len()) {
        let picked: Vec<PartKey> = (all.iter().enumerate())
            .filter(|(i, _)| bits & (1 << i) != 0)
            .map(|(_, k)| *k)
            .collect();
        let doc = taken(&base, &to, &picked);
        // A track nothing of which was taken, and which lost nothing, is the song's.
        if picked == [tempo] {
            for t in &base.tracks {
                assert!(Arc::ptr_eq(doc.track(t.id).unwrap(), t));
            }
        }
    }
    let mut named = to.clone();
    named.name.clone_from(&base.name);
    assert_eq!(take(&base, &to, &all), named);
}

/// A proposal that differs from the song in every kind of part, with parts that bring
/// nothing when they are taken alone: a send and a lane of a send to a return of the
/// proposal, a key to a track of the proposal and one that would go round with a key the
/// song has. Returns the two and those parts.
fn hollow() -> (Doc, Doc, Vec<PartKey>) {
    use crate::mixer::{add_return, set_send_pre};
    let (mut base, [a, b, c]) = song();
    let (edit, d) = add_track(&base, Some(c), InstrumentRef::SINE, Language::Ja).unwrap();
    base = edit.doc;
    for (t, slot, kind) in [
        (a, 0, EffectKind::Compressor),
        (b, 0, EffectKind::Compressor),
        (b, 1, EffectKind::Gate),
    ] {
        base = add_effect(&base, StripId::Track(t), slot, kind)
            .unwrap()
            .doc;
    }
    base = set_key(&base, a, 0, Some(b)).unwrap().doc;
    whole(&base).unwrap();

    let (edit, bus) = add_return(&base).unwrap();
    let mut to = set_send(&edit.doc, a, bus, Gain::from_db(-6.0))
        .unwrap()
        .doc;
    to = add_lane(&to, b, AutoTarget::Send(bus), false)
        .unwrap()
        .0
        .doc;
    to = set_send_pre(&to, c, bus, true).unwrap().doc;
    to = set_gain(&to, StripId::Track(c), Gain::from_db(-3.0))
        .unwrap()
        .doc;
    let (edit, n) = add_track(&to, Some(d), InstrumentRef::SINE, Language::Ja).unwrap();
    to = set_key(&edit.doc, a, 0, None).unwrap().doc;
    to = set_key(&to, b, 0, Some(a)).unwrap().doc;
    to = set_key(&to, b, 1, Some(n)).unwrap().doc;
    to = group_tracks(&to, &[n], Language::Ja).unwrap().0.doc;
    to = write_notes(&to, WriteAt::Track(a), &[note(960, 67)])
        .unwrap()
        .edit
        .doc;
    to = set_instrument(&to, c, InstrumentRef::GRAND_PIANO)
        .unwrap()
        .doc;
    to = rename_track(&to, c, "ベース").unwrap().doc;
    to = delete_track(&to, d).unwrap().doc;
    to = set_pan(&to, StripId::Master, Pan::new(10)).unwrap().doc;
    to = add_effect(&to, StripId::Return(Bus::B), 1, EffectKind::Compressor)
        .unwrap()
        .doc;
    to = set_tempo(&to, Tempo::from_centi(12_000).unwrap())
        .unwrap()
        .doc;
    to = add_marker(&to, BAR, "サビ").unwrap().0.doc;
    whole(&to).unwrap();
    let nothing = vec![
        track(a, PartKind::Mix),
        track(b, PartKind::Effects),
        track(b, PartKind::Automation),
    ];
    (base, to, nothing)
}

#[test]
fn some_parts_bring_nothing_when_taken_alone() {
    let (base, to, nothing) = hollow();
    let all = keys_of(&parts(&base, &to));
    let kinds: BTreeSet<PartKind> = all.iter().map(|k| k.kind).collect();
    for kind in [
        PartKind::Notes,
        PartKind::Mix,
        PartKind::Effects,
        PartKind::Automation,
        PartKind::Sound,
        PartKind::Name,
        PartKind::NewTrack,
        PartKind::RemovedTrack,
        PartKind::Tempo,
        PartKind::Markers,
        PartKind::Other,
    ] {
        assert!(kinds.contains(&kind), "{kind:?}");
    }
    let alone: Vec<PartKey> = (all.iter().copied())
        .filter(|&k| brings_nothing(&base, &to, &[k]))
        .collect();
    assert_eq!(alone, nothing);
    // Taking them is no step, whatever ids the proposal gave out.
    assert!(to.next_id > base.next_id);
    for k in &nothing {
        assert!(accept(&base, &to, &[*k]).is_err(), "{k:?}");
    }
    assert!(accept(&base, &to, &nothing).is_err());
    // With the part that brings what it names, a send comes.
    let other = key(PartOf::Song, PartKind::Other);
    assert!(!brings_nothing(&base, &to, &[other]));
    let with = take(&base, &to, &[nothing[0], other]);
    assert_eq!(with.tracks[0].sends, to.tracks[0].sends);
    assert_ne!(with.tracks[0].sends, base.tracks[0].sends);
}

#[test]
fn chosen_parts_bring_nothing_only_when_each_of_them_brings_nothing_alone() {
    let (base, to, _) = hollow();
    let all = parts(&base, &to);
    let alone: Vec<bool> = (all.iter())
        .map(|p| brings_nothing(&base, &to, &[p.key]))
        .collect();
    assert_eq!(all.len(), 15);
    for bits in 0u32..(1 << all.len()) {
        let picked: Vec<PartKey> = (all.iter().enumerate())
            .filter(|(i, _)| bits & (1 << i) != 0)
            .map(|(_, p)| p.key)
            .collect();
        let chosen = closed(&all, &picked);
        let each = (all.iter().zip(&alone)).all(|(p, alone)| *alone || !chosen.contains(&p.key));
        assert_eq!(brings_nothing(&base, &to, &picked), each, "{picked:?}");
        assert_eq!(accept(&base, &to, &picked).is_err(), each, "{picked:?}");
    }
}

#[test]
fn a_folder_of_a_track_that_did_not_come_brings_nothing_with_what_goes_to_it() {
    use crate::mixer::{OutTo, set_track_output};
    let (base, [a, _, _]) = song();
    let (edit, n) = add_track(&base, None, InstrumentRef::SINE, Language::Ja).unwrap();
    let (edit, folder) = group_tracks(&edit.doc, &[n], Language::Ja).unwrap();
    let to = set_track_output(&edit.doc, a, OutTo::Folder(folder))
        .unwrap()
        .doc;
    let all = parts(&base, &to);
    let (mix, new) = (track(a, PartKind::Mix), track(n, PartKind::NewTrack));
    let other = key(PartOf::Song, PartKind::Other);
    assert_eq!(keys_of(&all), [mix, new, other]);
    for bits in 0u32..8 {
        let picked: Vec<PartKey> = (all.iter().enumerate())
            .filter(|(i, _)| bits & (1 << i) != 0)
            .map(|(_, p)| p.key)
            .collect();
        // The folder is there only with its track.
        let nothing = !picked.contains(&new);
        assert_eq!(brings_nothing(&base, &to, &picked), nothing, "{picked:?}");
        assert_eq!(accept(&base, &to, &picked).is_err(), nothing, "{picked:?}");
    }
}
