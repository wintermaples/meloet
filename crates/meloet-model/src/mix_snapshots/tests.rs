use super::*;
use crate::edit::{add_track, delete_track, toggle_mute};
use crate::effects::compressor;
use crate::folders::group_tracks;
use crate::history::History;
use crate::instrument::PluginRef;
use crate::mixer::{
    add_effect, add_plugin_effect, add_return, move_insert, remove_effect, remove_return, set_gain,
    set_pan, set_param, set_send, set_send_pre, toggle_bypass,
};
use crate::{InstrumentRef, Language};

const T1: TrackId = TrackId(1);
const S1: StripId = StripId::Track(T1);

/// Three tracks: 1, 2 and 3.
fn three_tracks() -> Doc {
    let mut doc = Doc::new_default();
    for _ in 0..2 {
        let below = doc.tracks.last().map(|t| t.id);
        doc = add_track(&doc, below, InstrumentRef::SINE, Language::Ja)
            .unwrap()
            .0
            .doc;
    }
    doc
}

fn db(v: f64) -> Gain {
    Gain::from_db(v)
}

fn mverb() -> Arc<PluginRef> {
    Arc::new(PluginRef::new(
        "lv2:http://distrho.sf.net/plugins/MVerb",
        "MVerb",
        "DISTRHO",
        "/usr/lib/lv2/MVerb.lv2",
    ))
}

fn insert_id(doc: &Doc, strip: StripId, slot: usize) -> InsertId {
    doc.insert(strip, slot).unwrap().id
}

/// The mix of `then` laid on `now`.
fn applied(now: &Doc, then: &Doc) -> Doc {
    apply_mix(now, &Mix::of(then), None, None).unwrap().doc
}

#[test]
fn the_mix_of_a_song_changes_nothing_of_that_song() {
    let mut doc = three_tracks();
    doc = set_gain(&doc, S1, db(-6.0)).unwrap().doc;
    doc = add_effect(&doc, S1, 0, EffectKind::Compressor).unwrap().doc;
    doc = add_plugin_effect(&doc, StripId::Master, 1, mverb())
        .unwrap()
        .doc;
    let mix = Mix::of(&doc);
    assert_eq!(mix_diff(&doc, &mix, None), MixDiff::default());
    assert_eq!(
        apply_mix(&doc, &mix, None, None).unwrap_err(),
        EditError::Unchanged
    );
}

#[test]
fn faders_pans_sends_and_where_they_are_taken_come_back() {
    let then = three_tracks();
    let mut now = set_gain(&then, S1, db(-12.0)).unwrap().doc;
    now = set_pan(&now, StripId::Master, Pan::new(-30)).unwrap().doc;
    now = set_pan(&now, StripId::Return(Bus::B), Pan::new(40))
        .unwrap()
        .doc;
    now = set_send(&now, T1, Bus::B, db(-3.0)).unwrap().doc;
    now = set_send_pre(&now, T1, Bus::A, true).unwrap().doc;
    let diff = mix_diff(&now, &Mix::of(&then), None);
    assert_eq!(
        diff.changes,
        [
            MixChange::Gain(S1, Gain::UNITY),
            MixChange::SendPre(T1, Bus::A, false),
            MixChange::Send(T1, Bus::B, Gain::SILENT),
            MixChange::Pan(StripId::Return(Bus::B), Pan::CENTER),
            MixChange::Pan(StripId::Master, Pan::CENTER),
        ]
    );
    assert_eq!((diff.strips, diff.passed, diff.lost), (3, 0, 0));
    let e = apply_mix(&now, &Mix::of(&then), None, Some(2)).unwrap();
    assert_eq!(
        e.step,
        StepKind::ApplyMix {
            snapshot: Some(2),
            strip: None
        }
    );
    assert_eq!(e.doc, then);
}

#[test]
fn values_and_the_pass_of_an_effect_come_back_by_its_id_wherever_its_slot_is() {
    let mut then = Doc::new_default();
    then = add_effect(&then, S1, 0, EffectKind::Compressor)
        .unwrap()
        .doc;
    then = set_param(&then, S1, 0, EffectKind::Compressor, compressor::RATIO, 8.0)
        .unwrap()
        .doc;
    let id = insert_id(&then, S1, 0);
    let mut now = set_param(&then, S1, 0, EffectKind::Compressor, compressor::RATIO, 2.0)
        .unwrap()
        .doc;
    now = toggle_bypass(&now, S1, 0).unwrap().doc;
    now = move_insert(&now, S1, 0, 3).unwrap().doc;
    let diff = mix_diff(&now, &Mix::of(&then), None);
    assert_eq!(
        diff.changes,
        [
            MixChange::Bypass(S1, id, false),
            MixChange::Param(S1, id, compressor::RATIO, 8.0),
        ]
    );
    let back = applied(&now, &then);
    // The slot stays where the song has it now.
    let insert = back.insert(S1, 3).unwrap();
    assert_eq!(insert.value(compressor::RATIO), Some(8.0));
    assert!(!insert.bypassed);
    assert!(back.insert(S1, 0).is_none());
}

#[test]
fn an_effect_added_since_is_passed_by_and_one_taken_out_since_is_lost() {
    let mut then = Doc::new_default();
    then = add_effect(&then, S1, 0, EffectKind::Eq4).unwrap().doc;
    let mut now = remove_effect(&then, S1, 0).unwrap().doc;
    now = add_effect(&now, S1, 0, EffectKind::Compressor).unwrap().doc;
    now = add_plugin_effect(&now, S1, 1, mverb()).unwrap().doc;
    now = toggle_bypass(&now, S1, 1).unwrap().doc;
    let comp = insert_id(&now, S1, 0);
    let diff = mix_diff(&now, &Mix::of(&then), None);
    // The plugin is passed by already; both count as not of the mix.
    assert_eq!(diff.changes, [MixChange::Bypass(S1, comp, true)]);
    assert_eq!((diff.strips, diff.passed, diff.lost), (1, 2, 1));
    let back = applied(&now, &then);
    assert!(back.insert(S1, 0).unwrap().bypassed);
    assert_eq!(
        back.insert(S1, 0).unwrap().kind(),
        Some(EffectKind::Compressor)
    );
    assert_eq!(back.insert(S1, 1), now.insert(S1, 1));
}

#[test]
fn a_plugin_keeps_its_state_and_takes_only_its_pass() {
    let mut then = Doc::new_default();
    then = add_plugin_effect(&then, S1, 0, mverb()).unwrap().doc;
    let id = insert_id(&then, S1, 0);
    let now = toggle_bypass(&then, S1, 0).unwrap().doc;
    let mix = Mix::of(&then);
    assert_eq!(mix.tracks[0].strip.inserts[0].kind, None);
    assert_eq!(mix.tracks[0].strip.inserts[0].values, [] as [f32; 0]);
    let diff = mix_diff(&now, &mix, None);
    assert_eq!(diff.changes, [MixChange::Bypass(S1, id, false)]);
    let back = applied(&now, &then);
    assert_eq!(
        back.insert(S1, 0).unwrap().plugin_ref(),
        now.insert(S1, 0).unwrap().plugin_ref()
    );
}

#[test]
fn a_value_out_of_the_range_is_brought_into_it() {
    let mut then = Doc::new_default();
    then = add_effect(&then, S1, 0, EffectKind::Compressor)
        .unwrap()
        .doc;
    let id = insert_id(&then, S1, 0);
    let mut mix = Mix::of(&then);
    let most = EffectKind::Compressor.params()[compressor::RATIO as usize].max;
    mix.tracks[0].strip.inserts[0].values[compressor::RATIO as usize] = 1.0e9;
    // More values than the effect has are not looked at.
    mix.tracks[0].strip.inserts[0].values.push(3.0);
    let diff = mix_diff(&then, &mix, None);
    assert_eq!(
        diff.changes,
        [MixChange::Param(S1, id, compressor::RATIO, most)]
    );
    let new = apply_mix(&then, &mix, None, None).unwrap().doc;
    assert!(mix_diff(&new, &mix, None).changes.is_empty());
    // An effect of another kind under the same id takes no values.
    mix.tracks[0].strip.inserts[0].kind = Some(EffectKind::Eq4);
    assert!(mix_diff(&new, &mix, None).changes.is_empty());
}

#[test]
fn tracks_added_since_stay_and_tracks_gone_are_passed_over() {
    let then = three_tracks();
    let [_, t2, t3] = then.tracks.iter().map(|t| t.id).collect::<Vec<_>>()[..] else {
        panic!("three tracks")
    };
    let then = set_gain(&then, StripId::Track(t2), db(-9.0)).unwrap().doc;
    let then = set_gain(&then, StripId::Track(t3), db(-20.0)).unwrap().doc;
    let mut now = set_gain(&then, StripId::Track(t2), db(0.0)).unwrap().doc;
    now = delete_track(&now, t3).unwrap().doc;
    let (e, t4) = add_track(&now, Some(t2), InstrumentRef::SINE, Language::Ja).unwrap();
    now = set_gain(&e.doc, StripId::Track(t4), db(-1.0)).unwrap().doc;
    let diff = mix_diff(&now, &Mix::of(&then), None);
    assert_eq!(
        diff.changes,
        [MixChange::Gain(StripId::Track(t2), db(-9.0))]
    );
    let back = applied(&now, &then);
    assert_eq!(back.track(t4).unwrap().channel.gain, db(-1.0));
    assert_eq!(back.tracks.len(), now.tracks.len());
}

#[test]
fn a_send_to_a_return_made_since_is_silent_and_one_to_a_return_gone_is_passed_over() {
    let base = Doc::new_default();
    let (e, c) = add_return(&base).unwrap();
    let with_c = set_send(&e.doc, T1, c, db(-6.0)).unwrap().doc;
    // The mix is from before the return: nothing went to it.
    let diff = mix_diff(&with_c, &Mix::of(&base), None);
    assert_eq!(diff.changes, [MixChange::Send(T1, c, Gain::SILENT)]);
    // The mix has the return and the song does not: its strip and its send name nothing.
    let with_c = set_pan(&with_c, StripId::Return(c), Pan::new(10))
        .unwrap()
        .doc;
    let without = remove_return(&with_c, c).unwrap().doc;
    assert_eq!(
        mix_diff(&without, &Mix::of(&with_c), None),
        MixDiff::default()
    );
}

#[test]
fn folders_come_back_by_id() {
    let doc = three_tracks();
    let (e, folder) = group_tracks(&doc, &[T1], Language::Ja).unwrap();
    let strip = StripId::Folder(folder);
    let then = set_gain(&e.doc, strip, db(-4.0)).unwrap().doc;
    let now = set_gain(&then, strip, db(2.0)).unwrap().doc;
    assert_eq!(
        mix_diff(&now, &Mix::of(&then), None).changes,
        [MixChange::Gain(strip, db(-4.0))]
    );
    // A mix from before the folder leaves its bus as it is.
    assert_eq!(mix_diff(&now, &Mix::of(&doc), None), MixDiff::default());
    assert_eq!(applied(&now, &then), then);
}

#[test]
fn only_one_strip() {
    let then = three_tracks();
    let t2 = then.tracks[1].id;
    let mut now = set_gain(&then, S1, db(-12.0)).unwrap().doc;
    now = set_send(&now, T1, Bus::A, db(-30.0)).unwrap().doc;
    now = set_gain(&now, StripId::Track(t2), db(-12.0)).unwrap().doc;
    now = set_gain(&now, StripId::Master, db(-1.0)).unwrap().doc;
    let mix = Mix::of(&then);
    let e = apply_mix(&now, &mix, Some(S1), None).unwrap();
    assert_eq!(
        e.step,
        StepKind::ApplyMix {
            snapshot: None,
            strip: Some(S1)
        }
    );
    assert_eq!(e.doc.track(T1), then.track(T1));
    assert_eq!(e.doc.track(t2), now.track(t2));
    assert_eq!(e.doc.master, now.master);
    let e = apply_mix(&now, &mix, Some(StripId::Master), None).unwrap();
    assert_eq!(e.doc.master, then.master);
    assert_eq!(e.doc.tracks, now.tracks);
    // A strip the song does not have, and one that is as the mix says.
    let gone = Some(StripId::Track(TrackId(99)));
    assert_eq!(
        apply_mix(&now, &mix, gone, None).unwrap_err(),
        EditError::Unchanged
    );
    let t3 = Some(StripId::Track(then.tracks[2].id));
    assert_eq!(
        apply_mix(&now, &mix, t3, None).unwrap_err(),
        EditError::Unchanged
    );
}

#[test]
fn the_inserts_of_a_frozen_track_stay_and_its_fader_and_sends_come_back() {
    let mut then = Doc::new_default();
    then = add_effect(&then, S1, 0, EffectKind::Compressor)
        .unwrap()
        .doc;
    let mut now = set_param(&then, S1, 0, EffectKind::Compressor, compressor::RATIO, 2.0)
        .unwrap()
        .doc;
    now = add_effect(&now, S1, 1, EffectKind::Eq4).unwrap().doc;
    now = set_gain(&now, S1, db(-5.0)).unwrap().doc;
    now = set_send(&now, T1, Bus::A, db(-2.0)).unwrap().doc;
    now.frozen = Arc::new(std::collections::BTreeSet::from([T1]));
    let diff = mix_diff(&now, &Mix::of(&then), None);
    assert_eq!(
        diff.changes,
        [
            MixChange::Gain(S1, Gain::UNITY),
            MixChange::Send(T1, Bus::A, then.tracks[0].sends[0]),
        ]
    );
    assert_eq!((diff.passed, diff.lost), (0, 0));
    let back = applied(&now, &then);
    assert_eq!(
        back.track(T1).unwrap().channel.inserts,
        now.track(T1).unwrap().channel.inserts
    );
    assert!(crate::freeze::same_sound_track(
        now.track(T1).unwrap(),
        back.track(T1).unwrap()
    ));
}

#[test]
fn nothing_but_the_mix_changes() {
    let then = three_tracks();
    let mut now = set_gain(&then, S1, db(-12.0)).unwrap().doc;
    now = toggle_mute(&now, T1).unwrap().doc;
    now.name = "another".into();
    let back = applied(&now, &then);
    assert!(back.track(T1).unwrap().muted);
    assert_eq!(back.name, "another");
    assert_eq!(back.next_id, now.next_id);
    assert_eq!(back.mix_snapshots, now.mix_snapshots);
    // The tracks the mix leaves as they are stay shared.
    assert!(Arc::ptr_eq(&back.tracks[1], &now.tracks[1]));
    assert!(Arc::ptr_eq(&back.master, &now.master));
}

struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: u64) -> u64 {
        self.0 = (self.0)
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (self.0 >> 33) % sides
    }
}

/// `doc` after some edits of its mixer and its tracks, whichever fit.
fn shaken(doc: &Doc, dice: &mut Dice, edits: usize) -> Doc {
    const KINDS: [EffectKind; 3] = [EffectKind::Compressor, EffectKind::Eq4, EffectKind::Reverb];
    let mut doc = doc.clone();
    for _ in 0..edits {
        let tracks: Vec<TrackId> = doc.tracks.iter().map(|t| t.id).collect();
        let track = tracks[dice.roll(tracks.len() as u64) as usize];
        let strips = [
            StripId::Track(track),
            StripId::Master,
            StripId::Return(Bus::A),
            StripId::Return(Bus::C),
        ];
        let strip = strips[dice.roll(4) as usize];
        let slot = dice.roll(4) as usize;
        let bus = Bus::ALL[dice.roll(3) as usize];
        let level = db(-(dice.roll(70) as f64));
        let kind = KINDS[dice.roll(3) as usize];
        let edit = match dice.roll(14) {
            0 => set_gain(&doc, strip, level),
            1 => set_pan(&doc, strip, Pan::new(dice.roll(201) as i32 - 100)),
            2 => set_send(&doc, track, bus, level),
            3 => set_send_pre(&doc, track, bus, dice.roll(2) == 0),
            4 => add_effect(&doc, strip, slot, kind),
            5 => add_plugin_effect(&doc, strip, slot, mverb()),
            6 => remove_effect(&doc, strip, slot),
            7 => toggle_bypass(&doc, strip, slot),
            8 => move_insert(&doc, strip, slot, dice.roll(4) as usize),
            9 => {
                let value = dice.roll(200) as f32 - 100.0;
                set_param(&doc, strip, slot, kind, dice.roll(4) as u32, value)
            }
            10 => add_track(&doc, Some(track), InstrumentRef::SINE, Language::Ja).map(|e| e.0),
            11 if tracks.len() > 1 => delete_track(&doc, track),
            12 => add_return(&doc).map(|e| e.0),
            13 => remove_return(&doc, Bus::C),
            _ => continue,
        };
        if let Ok(e) = edit {
            doc = e.doc;
        }
    }
    doc
}

#[test]
fn a_mix_applied_is_the_mix_from_then_on_whatever_happened_between() {
    for seed in 0..300 {
        let dice = &mut Dice(seed);
        let then = shaken(&three_tracks(), dice, 30);
        let now = shaken(&then, dice, 30);
        let mix = Mix::of(&then);
        let diff = mix_diff(&now, &mix, None);
        let Ok(e) = apply_mix(&now, &mix, None, None) else {
            assert!(diff.changes.is_empty(), "seed {seed}");
            continue;
        };
        let after = mix_diff(&e.doc, &mix, None);
        assert!(after.changes.is_empty(), "seed {seed}: {:?}", after.changes);
        assert_eq!((after.passed, after.lost), (diff.passed, diff.lost));
        // Strip by strip gives the same song as all at once.
        let mut one_by_one = now.clone();
        let mut strips: Vec<StripId> = diff.changes.iter().map(MixChange::strip).collect();
        strips.dedup();
        for strip in strips {
            one_by_one = apply_mix(&one_by_one, &mix, Some(strip), None).unwrap().doc;
        }
        assert_eq!(one_by_one, e.doc, "seed {seed}");
        // What a mix does not hold is as it was: the tracks, their order, the slots.
        let slots = |doc: &Doc| -> Vec<Vec<Option<InsertId>>> {
            (doc.tracks.iter())
                .map(|t| {
                    t.channel
                        .inserts
                        .iter()
                        .map(|i| i.as_ref().map(|i| i.id))
                        .collect()
                })
                .collect()
        };
        assert_eq!(slots(&e.doc), slots(&now), "seed {seed}");
        assert_eq!(e.doc.returns.count(), now.returns.count());
        // The mix of the song after it names what the mix named of what the song has.
        let mut history = History::new();
        let mut doc = now.clone();
        history.apply(&mut doc, e);
        history.undo(&mut doc);
        assert_eq!(doc, now, "seed {seed}");
    }
}

#[test]
fn a_snapshot_is_kept_written_over_named_and_deleted() {
    let doc = three_tracks();
    assert_eq!(
        save_mix_snapshot(&doc, "  ", false).unwrap_err(),
        MixSnapshotError::BadName
    );
    assert_eq!(
        save_mix_snapshot(&doc, &"あ".repeat(MAX_NAME_CHARS + 1), false).unwrap_err(),
        MixSnapshotError::BadName
    );
    let e = save_mix_snapshot(&doc, "  サビ前 ", false).unwrap();
    assert_eq!(e.step, StepKind::SaveMixSnapshot { index: 0 });
    let kept = e.doc;
    assert_eq!(kept.mix_snapshots[0].name, "サビ前");
    assert_eq!(*kept.mix_snapshots[0].mix, Mix::of(&doc));
    assert_eq!(kept.mix_snapshot(" サビ前"), kept.mix_snapshots.first());
    assert_eq!(
        save_mix_snapshot(&kept, "サビ前", false).unwrap_err(),
        MixSnapshotError::Taken
    );
    assert_eq!(
        save_mix_snapshot(&kept, "サビ前", true).unwrap_err(),
        MixSnapshotError::Unchanged
    );
    let louder = set_gain(&kept, S1, db(3.0)).unwrap().doc;
    let e = save_mix_snapshot(&louder, "二つ目", false).unwrap();
    assert_eq!(e.step, StepKind::SaveMixSnapshot { index: 1 });
    let two = e.doc;
    let e = save_mix_snapshot(&two, "サビ前", true).unwrap();
    assert_eq!(e.step, StepKind::SaveMixSnapshot { index: 0 });
    assert_eq!(e.doc.mix_snapshots[0].mix.tracks[0].strip.gain, db(3.0));
    assert_eq!(e.doc.mix_snapshots.len(), 2);

    assert_eq!(
        rename_mix_snapshot(&two, "サビ前", "二つ目").unwrap_err(),
        MixSnapshotError::Taken
    );
    assert_eq!(
        rename_mix_snapshot(&two, "サビ前", " サビ前 ").unwrap_err(),
        MixSnapshotError::Unchanged
    );
    assert_eq!(
        rename_mix_snapshot(&two, "ない", "x").unwrap_err(),
        MixSnapshotError::NoSuchSnapshot
    );
    let e = rename_mix_snapshot(&two, "サビ前", "A").unwrap();
    assert_eq!(e.step, StepKind::RenameMixSnapshot { index: 0 });
    let names: Vec<&str> = e.doc.mix_snapshots.iter().map(|s| &*s.name).collect();
    assert_eq!(names, ["A", "二つ目"]);
    let e = delete_mix_snapshot(&e.doc, "A").unwrap();
    assert_eq!(e.step, StepKind::DeleteMixSnapshot { index: 0 });
    assert_eq!(e.doc.mix_snapshots.len(), 1);
    assert_eq!(
        delete_mix_snapshot(&e.doc, "A").unwrap_err(),
        MixSnapshotError::NoSuchSnapshot
    );
}

#[test]
fn a_song_holds_only_so_many_snapshots() {
    let mut doc = Doc::new_default();
    for n in 0..MAX_MIX_SNAPSHOTS {
        doc = save_mix_snapshot(&doc, &format!("{n}"), false).unwrap().doc;
    }
    assert_eq!(
        save_mix_snapshot(&doc, "one more", false).unwrap_err(),
        MixSnapshotError::TooMany
    );
    // Writing over one is not one more.
    let louder = set_gain(&doc, S1, db(1.0)).unwrap().doc;
    assert!(save_mix_snapshot(&louder, "3", true).is_ok());
}

#[test]
fn a_snapshot_stays_as_it_was_kept_and_goes_back_with_undo() {
    let mut doc = Doc::new_default();
    let mut history = History::new();
    let e = save_mix_snapshot(&doc, "a", false).unwrap();
    history.apply(&mut doc, e);
    let e = set_gain(&doc, S1, db(-10.0)).unwrap();
    history.apply(&mut doc, e);
    assert_eq!(doc.mix_snapshots[0].mix.tracks[0].strip.gain, Gain::UNITY);
    let mix = doc.mix_snapshots[0].mix.clone();
    let e = apply_mix(&doc, &mix, None, Some(0)).unwrap();
    history.apply(&mut doc, e);
    assert_eq!(doc.tracks[0].channel.gain, Gain::UNITY);
    history.undo(&mut doc);
    assert_eq!(doc.tracks[0].channel.gain, db(-10.0));
    history.undo(&mut doc);
    history.undo(&mut doc);
    assert!(doc.mix_snapshots.is_empty());
}
