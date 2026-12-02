use std::collections::BTreeSet;

use super::*;
use crate::audio::clips::{ImportPlan, ImportedAudio, import_audio};
use crate::edit::{EditError, NewTake, add_recording, add_track, delete_track};
use crate::instrument::InstrumentRef;
use crate::quantize::{Aim, pulled, quantize, quantize_hearing, target, unquantize};
use crate::roll::{QuantizeAlign, QuantizeSettings};
use crate::song::Note;
use crate::tempo_map::{MeterChange, Timeline};
use crate::time::{Meter, Tempo};
use crate::{Language, NewAudio};

const T1: TrackId = TrackId(1);
const Q: u64 = TICKS_PER_QUARTER;
const S: u64 = Q / 4;
const BAR: u64 = 4 * Q;

fn slot(shift: i32, velocity: u8) -> GrooveSlot {
    GrooveSlot {
        shift,
        velocity: Some(velocity),
    }
}

fn sixteenths() -> Grid {
    Grid::new(16, false).unwrap()
}

fn settings(strength: u8, groove: GrooveChoice, velocity: bool) -> QuantizeSettings {
    QuantizeSettings::new(sixteenths(), strength, 0, QuantizeAlign::Start)
        .unwrap()
        .with_groove(groove, velocity)
}

fn note(start: u64, velocity: u8) -> Note {
    Note {
        start,
        length: 100,
        key: 60,
        velocity,
        from: None,
        made: crate::Made::Person,
    }
}

/// A clip [BAR, 3 BAR) of one recorded take on `track`; the notes' starts are song ticks.
fn recorded(doc: &Doc, track: TrackId, notes: Vec<Note>) -> (Doc, ClipId) {
    let take = NewTake {
        origin: BAR,
        length: 2 * BAR,
        notes: (notes.into_iter())
            .map(|n| Note {
                start: n.start - BAR,
                ..n
            })
            .collect(),
        controls: Vec::new(),
    };
    let (e, added) = add_recording(doc, track, vec![take], 0).unwrap();
    (e.doc, added.clip)
}

fn second_track(doc: &Doc) -> (Doc, TrackId) {
    let (e, id) = add_track(doc, None, InstrumentRef::SINE, Language::Ja).unwrap();
    (e.doc, id)
}

/// `(start, velocity)` of the clip's shown notes, in song ticks.
fn played(doc: &Doc, clip: ClipId) -> Vec<(u64, u8)> {
    (song_notes(doc.clip(clip).unwrap().1).iter())
        .map(|n| (n.start, n.velocity))
        .collect()
}

fn keep(doc: &Doc, groove: Groove) -> (Doc, GrooveId) {
    let id = GrooveId(doc.next_id);
    let mut book = GrooveBook::clone(&doc.grooves);
    book.stored.push(StoredGroove {
        id,
        name: "型".to_owned(),
        groove: Arc::new(groove),
    });
    let doc = Doc {
        grooves: Arc::new(book),
        next_id: doc.next_id + 1,
        ..doc.clone()
    };
    (doc, id)
}

/// A groove of 32 sixteenths (the two bars of [`recorded`]) with every shift a groove can
/// have at its edges, and a velocity in every cell.
fn made_groove() -> Groove {
    let slots = (0..32i32)
        .map(|i| match i {
            0 => slot(-240, 127),
            1 => slot(239, 1),
            2 => slot(-240, 64),
            _ => slot((i * 37) % 200 - 100, (20 + 3 * i) as u8),
        })
        .collect();
    Groove::new(S, slots).unwrap()
}

#[test]
fn the_built_in_grooves_are_grooves_with_their_own_names() {
    let ids: BTreeSet<&str> = BuiltinGroove::all().map(BuiltinGroove::id).collect();
    assert_eq!(ids.len(), BuiltinGroove::all().count());
    assert_eq!(ids.len(), 6);
    for b in BuiltinGroove::all() {
        let g = b.groove();
        assert_eq!(BuiltinGroove::from_id(b.id()), Some(b));
        // The first cell is on its line, and every cell says how hard.
        assert_eq!(g.slots()[0].shift, 0, "{}", b.id());
        assert!(g.slots().iter().all(|s| s.velocity.is_some()));
        // The row is a whole number of beats, so it lines up with any meter of quarters.
        assert_eq!(g.step() * g.slots().len() as u64 % Q, 0, "{}", b.id());
    }
    assert_eq!(BuiltinGroove::from_id("nothing"), None);
    // The swing of two thirds puts the second sixteenth on the triplet.
    let heavy = BuiltinGroove::from_id("swing16Heavy").unwrap().groove();
    assert_eq!(heavy.nearest(S).0, 2 * (2 * S) / 3);
}

#[test]
fn a_groove_that_cannot_be() {
    let ok = |step, slots: Vec<GrooveSlot>| Groove::new(step, slots).is_some();
    assert!(ok(S, vec![slot(-240, 1), slot(239, 127)]));
    assert!(!ok(S, vec![slot(240, 100)]), "half a step later");
    assert!(!ok(S, vec![slot(-241, 100)]));
    assert!(!ok(S, vec![slot(0, 0)]));
    assert!(!ok(S, vec![slot(0, 128)]));
    assert!(!ok(S, Vec::new()));
    assert!(!ok(0, vec![slot(0, 100)]));
    assert!(!ok(GROOVE_STEP_MAX + 1, vec![slot(0, 100)]));
    assert!(ok(S, vec![GrooveSlot::default(); GROOVE_SLOTS_MAX]));
    assert!(!ok(S, vec![GrooveSlot::default(); GROOVE_SLOTS_MAX + 1]));
    // An odd step: twice the shift is under the step.
    assert!(ok(5, vec![slot(2, 100), slot(-2, 100)]));
    assert!(!ok(5, vec![slot(3, 100)]));
}

#[test]
fn the_nearest_place_of_a_groove() {
    let g = Groove::new(S, vec![slot(0, 100), slot(100, 60)]).unwrap();
    // Cells at 0, 580, 960, 1540, ...
    assert_eq!(g.nearest(0), (0, Some(100)));
    assert_eq!(g.nearest(289), (0, Some(100)));
    // As near to both: the cell whose line is nearest (480 is nearer to 290 than 0).
    assert_eq!(g.nearest(290), (580, Some(60)));
    assert_eq!(g.nearest(580), (580, Some(60)));
    // 760 is nearest to the line of the cell at 960, but the place 580 is nearer.
    assert_eq!(g.nearest(760), (580, Some(60)));
    assert_eq!(g.nearest(771), (960, Some(100)));
    // The row repeats.
    assert_eq!(g.nearest(2 * S + 1), (2 * S, Some(100)));
    assert_eq!(g.nearest(101 * S + 90), (101 * S + 100, Some(60)));

    // Early cells: the first of all is not before the head.
    let early = Groove::new(S, vec![slot(-200, 100)]).unwrap();
    assert_eq!(early.nearest(0).0, 0);
    assert_eq!(early.nearest(100).0, 0);
    assert_eq!(early.nearest(141).0, S - 200);
    assert_eq!(early.nearest(S).0, S - 200);
}

#[test]
fn a_groove_from_hits() {
    let hit = |t, v| (t, Some(v));
    // Two cells: the first hit twice, 10 and 21 late (a half goes up), the second never.
    let g = Groove::of_hits(S, 2, &[hit(10, 100), hit(2 * S + 21, 51)]).unwrap();
    assert_eq!(g.slots(), [slot(16, 76), GrooveSlot::default()]);
    assert_eq!(g.step(), S);
    // Early hits belong to the line after them; the mean of -3 and -4 is -3.
    let g = Groove::of_hits(S, 2, &[hit(S - 3, 100), hit(3 * S - 4, 100)]).unwrap();
    assert_eq!(g.slots()[1].shift, -3);
    // Half a step before a line is that line's, half a step after is the next one's.
    let g = Groove::of_hits(S, 4, &[(S / 2, None), (2 * S + S / 2 - 1, None)]).unwrap();
    let shifts: Vec<i32> = g.slots().iter().map(|s| s.shift).collect();
    assert_eq!(shifts, [0, -240, 239, 0]);
    assert!(g.slots().iter().all(|s| s.velocity.is_none()));

    assert_eq!(Groove::of_hits(S, 2, &[]), None);
    assert_eq!(Groove::of_hits(0, 2, &[hit(0, 100)]), None);
    assert_eq!(Groove::of_hits(S, 0, &[hit(0, 100)]), None);
    assert_eq!(
        Groove::of_hits(S, GROOVE_SLOTS_MAX + 1, &[hit(0, 100)]),
        None
    );
}

/// A made groove put on straight notes, then taken out of them, is the groove again.
#[test]
fn applied_then_extracted() {
    let g = made_groove();
    let straight = (0..32).map(|k| note(BAR + k * S, 90)).collect();
    let (doc, clip) = recorded(&Doc::new_default(), T1, straight);
    let (doc, id) = keep(&doc, g.clone());
    let (e, count) = quantize(
        &doc,
        clip,
        &[],
        settings(100, GrooveChoice::Stored(id), true),
    )
    .unwrap();
    assert_eq!(count, 32);
    let doc = e.edit.doc;
    // The cells are counted from the head of the song: the clip starts at cell 16 of the row.
    let want: Vec<(u64, u8)> = (0..32u64)
        .map(|k| {
            let s = g.slots()[((16 + k) % 32) as usize];
            (
                (BAR + k * S).saturating_add_signed(i64::from(s.shift)),
                s.velocity.unwrap(),
            )
        })
        .collect();
    assert_eq!(played(&doc, clip), want);

    let (e, taken) = extract_groove(&doc, clip, sixteenths(), "取ったノリ", &[]).unwrap();
    assert_eq!(e.step, StepKind::ExtractGroove { index: 1 });
    let kept = e.doc.grooves.get(taken).unwrap();
    assert_eq!(*kept.groove, g);
    assert_eq!(kept.name, "取ったノリ");
    assert_eq!(e.doc.next_id, doc.next_id + 1);
    assert_ne!(taken, id);
}

/// A groove taken out of a played clip puts straight notes of another track where the played
/// ones are, as hard as they are.
#[test]
fn extracted_then_applied() {
    // One note in every second sixteenth, each off its line in its own way.
    let drums: Vec<Note> = (0..16u64)
        .map(|j| {
            let off = [0i64, 60, -45, 200, -239, 7, 130, -100][(j % 8) as usize];
            note(
                (BAR + 2 * j * S).saturating_add_signed(off),
                40 + 5 * j as u8,
            )
        })
        .collect();
    let want: Vec<(u64, u8)> = drums.iter().map(|n| (n.start, n.velocity)).collect();
    let (doc, drum_clip) = recorded(&Doc::new_default(), T1, drums);
    let (doc, bass) = second_track(&doc);
    let straight = (0..16).map(|j| note(BAR + 2 * j * S, 100)).collect();
    let (doc, bass_clip) = recorded(&doc, bass, straight);

    let (e, id) = extract_groove(&doc, drum_clip, sixteenths(), "ドラム", &[]).unwrap();
    let doc = e.doc;
    let g = &doc.grooves.get(id).unwrap().groove;
    assert_eq!(g.slots().len(), 32);
    assert_eq!(g.slots()[1], GrooveSlot::default(), "no note, nothing said");

    let s = settings(100, GrooveChoice::Stored(id), true);
    let (e, _) = quantize(&doc, bass_clip, &[], s).unwrap();
    assert_eq!(played(&e.edit.doc, bass_clip), want);
    // Without the velocities, only the places.
    let s = settings(100, GrooveChoice::Stored(id), false);
    let (e, _) = quantize(&doc, bass_clip, &[], s).unwrap();
    let places: Vec<(u64, u8)> = want.iter().map(|&(t, _)| (t, 100)).collect();
    assert_eq!(played(&e.edit.doc, bass_clip), places);
    // The clip the groove came from is where the groove is already.
    assert_eq!(
        quantize(&doc, drum_clip, &[], s).unwrap_err(),
        EditError::Unchanged
    );
}

#[test]
fn the_strength_pulls_place_and_velocity_from_where_they_were_played() {
    let g = Groove::new(S, vec![slot(0, 100), slot(100, 40)]).unwrap();
    let (doc, clip) = recorded(&Doc::new_default(), T1, vec![note(BAR + S + 20, 80)]);
    let (doc, id) = keep(&doc, g);
    let half = settings(50, GrooveChoice::Stored(id), true);
    let (e, _) = quantize(&doc, clip, &[], half).unwrap();
    let doc = e.edit.doc;
    // 80 ticks and 40 of velocity to go: half of each.
    assert_eq!(played(&doc, clip), [(BAR + S + 60, 60)]);
    // Again with the same settings: from where it was played, so nothing moves.
    assert_eq!(
        quantize(&doc, clip, &[], half).unwrap_err(),
        EditError::Unchanged
    );
    let (e, _) = quantize(
        &doc,
        clip,
        &[],
        settings(100, GrooveChoice::Stored(id), true),
    )
    .unwrap();
    let doc = e.edit.doc;
    assert_eq!(played(&doc, clip), [(BAR + S + 100, 40)]);
    // The settings of the last quantize are kept with the take.
    let (_, c) = doc.clip(clip).unwrap();
    let origin = c.active_take().take.origin.as_ref().unwrap();
    assert_eq!(origin.settings.groove, GrooveChoice::Stored(id));
    assert!(origin.settings.groove_velocity);
    // 「もとの位置へ戻す」 takes the place back; the velocity stays, as for every quantize.
    let back = unquantize(&doc, clip, &[]).unwrap();
    assert_eq!(played(&back.edit.doc, clip), [(BAR + S + 20, 40)]);
    // Strength 0 with a groove moves nothing.
    assert_eq!(pulled(100, 500, 0), 100);
}

#[test]
fn a_groove_ignores_the_grid_and_the_swing_and_a_lost_one_is_the_grid() {
    let (doc, clip) = recorded(&Doc::new_default(), T1, vec![note(BAR + S + 250, 80)]);
    let swing8 = BuiltinGroove::from_id("swing8").unwrap();
    let s = QuantizeSettings::new(Grid::new(4, false).unwrap(), 100, 100, QuantizeAlign::Start)
        .unwrap()
        .with_groove(GrooveChoice::Builtin(swing8), false);
    let (e, _) = quantize(&doc, clip, &[], s).unwrap();
    // The eighth after the bar line, a triplet late; not the quarter of the grid.
    assert_eq!(played(&e.edit.doc, clip), [(BAR + 2 * S + 320, 80)]);
    // A kept groove the song does not have: the grid.
    let s = settings(100, GrooveChoice::Stored(GrooveId(999)), true);
    let (e, _) = quantize(&doc, clip, &[], s).unwrap();
    assert_eq!(played(&e.edit.doc, clip), [(BAR + 2 * S, 80)]);
}

#[test]
fn start_and_end_with_a_groove() {
    let g = Groove::new(S, vec![slot(0, 100), slot(100, 40)]).unwrap();
    let long = Note {
        length: S + 30,
        ..note(BAR + 10, 80)
    };
    let short = Note {
        length: 20,
        ..note(BAR + 4 * S + 10, 80)
    };
    let (doc, clip) = recorded(&Doc::new_default(), T1, vec![long, short]);
    let (doc, id) = keep(&doc, g);
    let s = QuantizeSettings::new(sixteenths(), 100, 0, QuantizeAlign::StartAndEnd)
        .unwrap()
        .with_groove(GrooveChoice::Stored(id), false);
    let (e, _) = quantize(&doc, clip, &[], s).unwrap();
    let notes = song_notes(e.edit.doc.clip(clip).unwrap().1);
    // The end goes to the groove too; a note that would end on its start is one cell long.
    assert_eq!((notes[0].start, notes[0].length), (BAR, S + 100));
    assert_eq!((notes[1].start, notes[1].length), (BAR + 4 * S, S));
}

#[test]
fn the_cells_start_again_at_a_meter_change() {
    let mut timeline = Timeline::new(Tempo::from_centi(12_000).unwrap(), Meter::FOUR_FOUR);
    timeline.meter_changes.push(MeterChange {
        bar: 1,
        meter: Meter::new(3, 4).unwrap(),
    });
    let map = TempoMap::new(&timeline);
    let g = Groove::new(S, vec![slot(0, 100), slot(50, 90), slot(0, 80)]).unwrap();
    let s = settings(100, GrooveChoice::Grid, false);
    let aim = Aim::Groove {
        groove: &g,
        velocity: true,
    };
    let at = |tick| {
        let t = target(tick, s, &aim, &map);
        (t.tick, t.velocity)
    };
    // 16 sixteenths in the first bar: the last is cell 15, the first of the row again.
    assert_eq!(at(15 * S + 10), (15 * S, Some(100)));
    // The cell after it would be the second of the row, but the meter changes: its head, and
    // the row starts again there.
    assert_eq!(at(BAR - 10), (BAR, Some(90)));
    assert_eq!(at(BAR + 10), (BAR, Some(100)));
    assert_eq!(at(BAR + S + 40), (BAR + S + 50, Some(90)));
    let quiet = Aim::Groove {
        groove: &g,
        velocity: false,
    };
    assert_eq!(target(BAR + S, s, &quiet, &map).velocity, None);
}

fn with_parent(doc: &Doc, track: Option<TrackId>) -> Doc {
    set_groove_parent(doc, track).unwrap().doc
}

#[test]
fn the_parent_is_one_track_and_one_step() {
    let (doc, t2) = second_track(&Doc::new_default());
    assert_eq!(doc.groove_parent(), None);
    assert_eq!(
        set_groove_parent(&doc, None).unwrap_err(),
        GrooveError::Unchanged
    );
    assert_eq!(
        set_groove_parent(&doc, Some(TrackId(77))).unwrap_err(),
        GrooveError::NoSuchTrack
    );
    let e = set_groove_parent(&doc, Some(T1)).unwrap();
    assert_eq!(
        e.step,
        StepKind::SetGrooveParent {
            track: T1,
            on: true
        }
    );
    assert_eq!(e.doc.groove_parent(), Some(T1));
    assert_eq!(
        set_groove_parent(&e.doc, Some(T1)).unwrap_err(),
        GrooveError::Unchanged
    );
    // Another track takes the mark.
    let e = set_groove_parent(&e.doc, Some(t2)).unwrap();
    assert_eq!(
        e.step,
        StepKind::SetGrooveParent {
            track: t2,
            on: true
        }
    );
    assert_eq!(e.doc.groove_parent(), Some(t2));
    let off = set_groove_parent(&e.doc, None).unwrap();
    assert_eq!(
        off.step,
        StepKind::SetGrooveParent {
            track: t2,
            on: false
        }
    );
    assert_eq!(off.doc.groove_parent(), None);
    // A parent that is deleted is no parent, and the mark can be given again.
    let gone = delete_track(&e.doc, t2).unwrap().doc;
    assert_eq!(gone.groove_parent(), None);
    assert_eq!(
        set_groove_parent(&gone, None).unwrap_err(),
        GrooveError::Unchanged
    );
    assert_eq!(with_parent(&gone, Some(T1)).groove_parent(), Some(T1));
}

#[test]
fn notes_follow_the_parent_where_it_sounds_and_the_grid_elsewhere() {
    // The drums: a sixteenth 70 late, one 200 early, and two notes at one place.
    let drums = vec![
        note(BAR + 70, 100),
        note(BAR + 4 * S - 200, 100),
        note(BAR + 8 * S + 30, 100),
        note(BAR + 8 * S + 30, 90),
    ];
    let (doc, drum_clip) = recorded(&Doc::new_default(), T1, drums);
    let (doc, bass) = second_track(&doc);
    let bass_notes = vec![
        note(BAR + 10, 100),          // 60 before the drum at BAR + 70
        note(BAR + 4 * S + 40, 100),  // 240 after the early drum: half a step, still its
        note(BAR + 6 * S + 25, 100),  // no drum near: the grid
        note(BAR + 8 * S - 211, 100), // 241 before a drum: too far, the grid
    ];
    let (doc, bass_clip) = recorded(&doc, bass, bass_notes);
    let follow = settings(100, GrooveChoice::Parent, true);

    // No parent yet: the grid.
    let (e, _) = quantize(&doc, bass_clip, &[], follow).unwrap();
    let grid: Vec<u64> = played(&e.edit.doc, bass_clip).iter().map(|n| n.0).collect();
    assert_eq!(grid, [BAR, BAR + 4 * S, BAR + 6 * S, BAR + 8 * S]);

    let doc = with_parent(&doc, Some(T1));
    assert_eq!(
        parent_ticks(&doc, 1, &[]),
        [BAR + 70, BAR + 4 * S - 200, BAR + 8 * S + 30]
    );
    let (e, _) = quantize(&doc, bass_clip, &[], follow).unwrap();
    let after = e.edit.doc;
    assert_eq!(
        played(&after, bass_clip),
        [
            (BAR + 70, 100),
            (BAR + 4 * S - 200, 100),
            (BAR + 6 * S, 100),
            (BAR + 8 * S, 100),
        ]
    );
    // By half: half the way to the drum.
    let (e, _) = quantize(
        &doc,
        bass_clip,
        &[0],
        settings(50, GrooveChoice::Parent, false),
    )
    .unwrap();
    assert_eq!(played(&e.edit.doc, bass_clip)[0].0, BAR + 40);

    // The parent is moved (its first drum 20 later): quantizing again follows it, from where
    // the bass was played.
    let moved = crate::notes::move_notes(&after, drum_clip, &[0], 20, 0, false)
        .unwrap()
        .edit
        .doc;
    let (e, _) = quantize(&moved, bass_clip, &[], follow).unwrap();
    assert_eq!(played(&e.edit.doc, bass_clip)[0].0, BAR + 90);

    // The parent does not follow itself: the grid.
    let (e, _) = quantize(&doc, drum_clip, &[], follow).unwrap();
    let own: Vec<u64> = played(&e.edit.doc, drum_clip).iter().map(|n| n.0).collect();
    assert_eq!(own, [BAR, BAR + 4 * S, BAR + 8 * S, BAR + 8 * S]);
    assert!(parent_ticks(&doc, 0, &[5]).is_empty());
}

fn audio_file() -> ImportedAudio {
    ImportedAudio {
        audio: NewAudio {
            uid: [5; 16],
            file: "ループ.wav".to_owned(),
            frames: 4 * 44_100,
            sample_rate: 44_100,
            channels: 1,
            bits: Some(16),
        },
        sha256: [3; 32],
        name: "ループ".to_owned(),
    }
}

#[test]
fn audio_gives_its_onsets() {
    let (e, made) = import_audio(
        &Doc::new_default(),
        vec![audio_file()],
        ImportPlan::Separate,
        BAR,
        Language::Ja,
    )
    .unwrap();
    let (doc, loop_clip) = (e.doc, made[0].clip);
    let (track, c) = doc.clip(loop_clip).unwrap();
    let (vocal, start, end) = (track.id, c.start, c.end);
    assert!(end >= start + BAR);

    // Extracting: the onsets inside the clip, with no velocity; those outside are not its.
    let onsets = [start - 5, start + 12, start + S + 100, end];
    let (e, id) = extract_groove(&doc, loop_clip, sixteenths(), "ループ", &onsets).unwrap();
    let g = &e.doc.grooves.get(id).unwrap().groove;
    let first = (start / S) as usize % g.slots().len();
    let shifts: Vec<(usize, i32)> = (g.slots().iter().enumerate())
        .filter(|(_, s)| s.shift != 0)
        .map(|(i, s)| (i, s.shift))
        .collect();
    assert_eq!(shifts, [(first, 12), (first + 1, 100)]);
    assert!(g.slots().iter().all(|s| s.velocity.is_none()));
    assert_eq!(
        extract_groove(&doc, loop_clip, sixteenths(), "ループ", &[]).unwrap_err(),
        GrooveError::NoHits
    );
    // Asked for velocities, a groove without them leaves the velocities alone.
    let (keys, clip) = recorded(&e.doc, T1, vec![note(start + S + 10, 77)]);
    let s = settings(100, GrooveChoice::Stored(id), true);
    let (q, _) = quantize(&keys, clip, &[], s).unwrap();
    assert_eq!(played(&q.edit.doc, clip), [(start + S + 100, 77)]);

    // As the parent: the caller hears the audio and hands the ticks over, in any order.
    let doc = with_parent(&keys, Some(vocal));
    let follow = settings(100, GrooveChoice::Parent, false);
    let heard = [start + S + 60, start + S + 60, start + 12];
    let (q, _) = quantize_hearing(&doc, clip, &[], follow, &heard).unwrap();
    assert_eq!(played(&q.edit.doc, clip), [(start + S + 60, 77)]);
    assert_eq!(parent_ticks(&doc, 0, &heard), [start + 12, start + S + 60]);
}

#[test]
fn keeping_and_deleting_grooves() {
    let (doc, clip) = recorded(&Doc::new_default(), T1, vec![note(BAR + 30, 80)]);
    assert_eq!(
        extract_groove(&doc, ClipId(999), sixteenths(), "x", &[]).unwrap_err(),
        GrooveError::NoSuchClip
    );
    let long = "あ".repeat(MAX_GROOVE_NAME_CHARS + 5);
    let (e, a) = extract_groove(&doc, clip, sixteenths(), &long, &[]).unwrap();
    assert_eq!(
        e.doc.grooves.stored[0].name.chars().count(),
        MAX_GROOVE_NAME_CHARS
    );
    let (e, b) = extract_groove(&e.doc, clip, sixteenths(), "二つめ", &[]).unwrap();
    assert_eq!(e.step, StepKind::ExtractGroove { index: 1 });
    let doc2 = e.doc;

    let e = delete_groove(&doc2, a).unwrap();
    assert_eq!(e.step, StepKind::DeleteGroove { index: 0 });
    assert_eq!(e.doc.grooves.stored.len(), 1);
    assert_eq!(e.doc.grooves.stored[0].id, b);
    assert_eq!(
        delete_groove(&e.doc, a).unwrap_err(),
        GrooveError::NoSuchGroove
    );

    // The grid decides the cells: a bar a cell covers two bars with two cells, and the finest
    // grid of triplets still fits one bar... of the two the clip has, as many as fit.
    let bars = Grid::new(0, false).unwrap();
    let (e, id) = extract_groove(&doc, clip, bars, "小節", &[]).unwrap();
    let g = &e.doc.grooves.get(id).unwrap().groove;
    assert_eq!((g.step(), g.slots().len()), (BAR, 2));
    let fine = Grid::new(32, true).unwrap();
    let (e, id) = extract_groove(&doc, clip, fine, "細かい", &[]).unwrap();
    let g = &e.doc.grooves.get(id).unwrap().groove;
    assert_eq!((g.step(), g.slots().len()), (160, 96));

    let mut full = doc.clone();
    for i in 0..MAX_GROOVES {
        full = extract_groove(&full, clip, sixteenths(), &i.to_string(), &[])
            .unwrap()
            .0
            .doc;
    }
    assert_eq!(
        extract_groove(&full, clip, sixteenths(), "x", &[]).unwrap_err(),
        GrooveError::TooMany
    );
}
