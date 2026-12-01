use std::sync::Arc;

use super::*;
use crate::audio::clips::{ImportPlan, ImportedAudio, import_audio};
use crate::audio::fix::fix_pitch;
use crate::audio::stretch::set_clip_semitones;
use crate::audio::warp::set_warp;
use crate::audio::{WarpMarker, level::LevelPoint};
use crate::chords::{ChordQuality, add_chord, add_key_change};
use crate::history::History;
use crate::roll::ScaleMode;
use crate::song::Song;
use crate::time::TICKS_PER_QUARTER;
use crate::{ClipGain, NewAudio};

const Q: u64 = TICKS_PER_QUARTER;
const BAR: u64 = 4 * Q;
/// The default song is at 96: a quarter note is 0.625 seconds.
const RATE: u32 = 48_000;
const FRAMES_PER_Q: u64 = 30_000;

fn key(root: u8, mode: ScaleMode) -> SongKey {
    SongKey::new(root, mode).unwrap()
}

fn c_major() -> SongKey {
    key(0, ScaleMode::Major)
}

fn chord(root: u8, quality: ChordQuality) -> Chord {
    Chord::new(root, quality).unwrap()
}

/// The default song with a file of eight seconds (a little over three bars) brought in at
/// bar 2.
fn doc() -> (Doc, ClipId) {
    let song = Song::new_default();
    let file = ImportedAudio {
        audio: NewAudio {
            uid: [5; 16],
            file: "歌.wav".to_owned(),
            frames: 8 * u64::from(RATE),
            sample_rate: RATE,
            channels: 1,
            bits: Some(16),
        },
        sha256: [3; 32],
        name: "歌".to_owned(),
    };
    let (e, made) = import_audio(
        &song.doc,
        vec![file],
        ImportPlan::Separate,
        BAR,
        crate::Language::Ja,
    )
    .unwrap();
    (e.doc, made[0].clip)
}

fn shown(doc: &Doc, clip: ClipId) -> Arc<AudioTake> {
    let (_, c) = doc.clip(clip).unwrap();
    c.active_audio().unwrap().take.clone()
}

/// A blob of the quarter notes `from..to` of the file, sung at `note`.
fn blob(from: u64, to: u64, note: f32) -> SungBlob {
    SungBlob {
        from: from * FRAMES_PER_Q,
        to: to * FRAMES_PER_Q,
        note,
        cents: 0,
        flatten: 0,
    }
}

fn fix(from: u64, to: u64, cents: i16) -> BlobFix {
    BlobFix {
        from: from * FRAMES_PER_Q,
        to: to * FRAMES_PER_Q,
        cents,
        flatten: 0,
    }
}

fn fix_cents(h: &Harmony) -> Vec<i16> {
    (made_clip(h).active_audio().unwrap().take.fixes.iter())
        .map(|f| f.cents)
        .collect()
}

#[test]
fn the_scales_third_goes_along_the_scale() {
    let third = |k: i32, above: bool| third_of(k, above, None, c_major());
    // C D E F G A B: major and minor thirds as the scale has them.
    let up: Vec<i32> = [60, 62, 64, 65, 67, 69, 71]
        .iter()
        .map(|&k| third(k, true) - k)
        .collect();
    assert_eq!(up, [4, 3, 3, 4, 4, 3, 3]);
    let down: Vec<i32> = [60, 62, 64, 65, 67, 69, 71]
        .iter()
        .map(|&k| k - third(k, false))
        .collect();
    assert_eq!(down, [3, 3, 4, 3, 3, 4, 4]);
    // A key outside the scale: the note of the scale a minor third away first.
    assert_eq!(third(61, true), 64);
    assert_eq!(third(66, true), 69);
    assert_eq!(third(66, false), 62);
    assert_eq!(third(63, false), 60);
    // Harmonic minor in A: from F, G♯ and A are both there; two steps of the scale is A.
    let a_harmonic = key(9, ScaleMode::HarmonicMinor);
    assert_eq!(third_of(65, true, None, a_harmonic), 69);
    assert_eq!(third_of(64, true, None, a_harmonic), 68);
    // A pentatonic has no third above D (F and F♯ are not in it): the fourth, G.
    let penta = key(0, ScaleMode::MajorPentatonic);
    assert_eq!(third_of(62, true, None, penta), 67);
    assert_eq!(third_of(60, true, None, penta), 64);
    assert_eq!(third_of(67, false, None, penta), 64);
    // Blues in C: two steps above F is G, a second; the note within a fourth is B♭.
    assert_eq!(third_of(65, true, None, key(0, ScaleMode::Blues)), 70);
    // Every scale, every key, both ways: a third or a fourth, never a second.
    for mode in ScaleMode::ALL {
        for root in 0..12 {
            for k in 48..72 {
                for above in [true, false] {
                    let t = third_of(k, above, None, key(root, mode));
                    let d = if above { t - k } else { k - t };
                    assert!((3..=5).contains(&d), "{mode:?} {root} {k} {above}: {d}");
                    assert!(key(root, mode).contains(pc(t)), "{mode:?} {root} {k}");
                }
            }
        }
    }
}

#[test]
fn a_chord_takes_the_third_to_its_own_notes() {
    let c = Some(chord(0, ChordQuality::Major));
    let above = |k: i32, ch: Option<Chord>| third_of(k, true, ch, c_major());
    let below = |k: i32, ch: Option<Chord>| third_of(k, false, ch, c_major());
    // Over C: E → G, C → E, and G, whose scale third B is no note of the chord, → C.
    assert_eq!(above(64, c), 67);
    assert_eq!(above(60, c), 64);
    assert_eq!(above(67, c), 72);
    assert_eq!(below(64, c), 60);
    assert_eq!(below(67, c), 64);
    assert_eq!(below(72, c), 67);
    // A passing D over C: F is no note of the chord, G is a fourth above. Below, the chord
    // has nothing a third or a fourth away: the scale's third, B.
    assert_eq!(above(62, c), 67);
    assert_eq!(below(62, c), 59);
    // A chord from outside the key: over A♭ a sung C gets E♭, not E.
    assert_eq!(above(60, Some(chord(8, ChordQuality::Major))), 63);
    // Over E (E G♯ B) a sung E gets G♯, not the scale's G.
    assert_eq!(above(64, Some(chord(4, ChordQuality::Major))), 68);
    // G7: B → D, D → F, and F has no note of the chord above within a fourth: A.
    let g7 = Some(chord(7, ChordQuality::Seventh));
    assert_eq!(above(71, g7), 74);
    assert_eq!(above(62, g7), 65);
    assert_eq!(above(65, g7), 69);
    // A dim7 has a note 3 above every one of its notes.
    let dim = Some(chord(11, ChordQuality::DimSeventh));
    assert_eq!(above(71, dim), 74);
    // With a chord too: a third or a fourth, never a second, for every chord and key.
    for quality in ChordQuality::ALL {
        for root in 0..12 {
            for k in 48..72 {
                for up in [true, false] {
                    let t = third_of(k, up, Some(chord(root, quality)), c_major());
                    let d = if up { t - k } else { k - t };
                    assert!((3..=5).contains(&d), "{quality:?} {root} {k} {up}: {d}");
                }
            }
        }
    }
}

#[test]
fn a_pitch_between_two_keys() {
    let in_c = |k: i32| c_major().contains(pc(k));
    assert_eq!(sung_key(60.2, in_c), 60);
    assert_eq!(sung_key(59.8, in_c), 60);
    // Exactly between: the lower key, as the piano roll.
    assert_eq!(sung_key(60.5, in_c), 60);
    // 40 cents over C♯, which is not in the scale: D is. 20 cents over it: still C♯.
    assert_eq!(sung_key(61.4, in_c), 62);
    assert_eq!(sung_key(61.2, in_c), 61);
    assert_eq!(sung_key(60.6, in_c), 60);
    // Between two notes of the scale, and between two that are not: the nearest.
    assert_eq!(sung_key(64.4, in_c), 64);
    assert_eq!(sung_key(64.6, in_c), 65);
    assert_eq!(sung_key(61.4, |_| false), 61);
}

#[test]
fn each_blob_lands_on_its_key() {
    let place = (None, c_major());
    // E a little flat, G a little sharp, D.
    let blobs = [blob(0, 2, 63.9), blob(2, 4, 67.12), blob(5, 6, 62.0)];
    let fixes = third_fixes(&blobs, &[place; 3], true, 0.0, RATE);
    // E → G: 67 − 63.9; G → B: 71 − 67.12; D → F.
    assert_eq!(fixes, [fix(0, 2, 310), fix(2, 4, 388), fix(5, 6, 300)]);
    // The take's own fix counts as sung: C fixed up to D (200) gets F, 500 from the file.
    let fixed = SungBlob {
        cents: 200,
        flatten: 40,
        ..blob(0, 2, 60.0)
    };
    assert_eq!(
        third_fixes(&[fixed], &[place], true, 0.0, RATE),
        [BlobFix {
            flatten: 40,
            ..fix(0, 2, 500)
        }]
    );
    // The clip a semitone and 20 cents up: a file's B (71) sounds as C and 20 cents; its
    // third is E (76), which the file's 71 reaches with the clip's 1.2 and 380 more.
    assert_eq!(
        third_fixes(&[blob(0, 2, 71.0)], &[place], true, 1.2, RATE),
        [fix(0, 2, 380)]
    );
    // Below.
    assert_eq!(
        third_fixes(&[blob(0, 2, 64.0)], &[place], false, 0.0, RATE),
        [fix(0, 2, -400)]
    );
    // A blob without a pitch keeps what it has; with nothing, it is no fix.
    let silent = SungBlob {
        flatten: 30,
        ..blob(3, 4, f32::NAN)
    };
    let got = third_fixes(
        &[blob(0, 2, 64.0), blob(2, 3, f32::NAN), silent],
        &[place; 3],
        true,
        0.0,
        RATE,
    );
    assert_eq!(
        got,
        [
            fix(0, 2, 300),
            BlobFix {
                flatten: 30,
                ..fix(3, 4, 0)
            }
        ]
    );
    // Past what a fix can hold: an octave.
    let far = SungBlob {
        cents: 1000,
        ..blob(0, 2, 60.0)
    };
    assert_eq!(
        third_fixes(&[far], &[place], true, 0.0, RATE)[0].cents,
        1200
    );
    assert!(third_fixes(&[], &[], true, 0.0, RATE).is_empty());
}

/// A blob of `ms` milliseconds from `from_ms`.
fn ms_blob(from_ms: u64, ms: u64, note: f32) -> SungBlob {
    let f = |ms: u64| ms * u64::from(RATE) / 1000;
    SungBlob {
        from: f(from_ms),
        to: f(from_ms + ms),
        note,
        cents: 0,
        flatten: 0,
    }
}

#[test]
fn a_short_blob_moves_with_the_note_it_touches() {
    let place = (None, c_major());
    let cents = |blobs: &[SungBlob]| -> Vec<i16> {
        let places = vec![place; blobs.len()];
        let fixes = third_fixes(blobs, &places, true, 0.0, RATE);
        (blobs.iter())
            .map(|b| {
                (fixes.iter())
                    .find(|f| f.from == b.from)
                    .map_or(0, |f| f.cents)
            })
            .collect()
    };
    // A scoop of 80 ms from below into E (which goes up 300 to G): it moves by 300 too,
    // and not onto a key of its own.
    assert_eq!(
        cents(&[ms_blob(1000, 80, 62.6), ms_blob(1080, 500, 64.0)]),
        [300, 300]
    );
    // The way out of a note, 20 ms after it: with the note before.
    assert_eq!(
        cents(&[ms_blob(1000, 500, 60.0), ms_blob(1520, 100, 59.2)]),
        [400, 400]
    );
    // Between two notes: with the one nearer in pitch; as near, the earlier.
    let c = ms_blob(1000, 500, 60.0);
    let e = ms_blob(1600, 500, 64.0);
    assert_eq!(cents(&[c, ms_blob(1500, 100, 63.0), e]), [400, 300, 300]);
    assert_eq!(cents(&[c, ms_blob(1500, 100, 61.0), e]), [400, 400, 300]);
    assert_eq!(cents(&[c, ms_blob(1500, 100, 62.0), e]), [400, 400, 300]);
    // 120 ms is a note of its own: D → F.
    assert_eq!(cents(&[c, ms_blob(1500, 120, 62.0)]), [400, 300]);
    // Alone (the next blob 31 ms away), and beside another short one: its own third.
    assert_eq!(
        cents(&[ms_blob(1000, 100, 62.0), ms_blob(1131, 500, 60.0)]),
        [300, 400]
    );
    assert_eq!(
        cents(&[ms_blob(1000, 100, 62.0), ms_blob(1100, 100, 60.0)]),
        [300, 400]
    );
    // A neighbour without a pitch gives nothing to move with.
    assert_eq!(
        cents(&[ms_blob(1000, 500, f32::NAN), ms_blob(1500, 100, 62.0)]),
        [0, 300]
    );
}

fn make(doc: &Doc, clip: ClipId, blobs: &[SungBlob], kind: HarmonyKind) -> Harmony {
    let take = shown(doc, clip).id;
    make_harmony(doc, clip, take, blobs, kind, c_major(), crate::Language::Ja).unwrap()
}

fn made_clip(h: &Harmony) -> Arc<Clip> {
    let (_, c) = h.edit.doc.clip(h.clip).unwrap();
    c.clone()
}

#[test]
fn the_harmony_is_a_new_track_with_the_same_audio_in_the_same_place() {
    let (doc, clip) = doc();
    // The clip has a level line and a warp marker: the harmony sounds as it does.
    let take = shown(&doc, clip).id;
    let markers = vec![WarpMarker {
        src: 48_000,
        at: 50_000,
    }];
    let (e, take) = set_warp(&doc, clip, take, &markers, StepKind::WarpAudio { clip }).unwrap();
    let mut doc = e.doc;
    {
        let (ti, ci) = crate::edit::clip_index(&doc, clip).unwrap();
        let mut track = Track::clone(&doc.tracks[ti]);
        let mut c = Clip::clone(&track.clips[ci]);
        c.level = crate::ClipLevel::new(vec![LevelPoint {
            tick: 0,
            gain: ClipGain::from_db(-3.0).unwrap(),
        }]);
        track.clips[ci] = Arc::new(c);
        doc = with_track(&doc, ti, track);
    }
    let old = shown(&doc, clip);
    assert_eq!(old.id, take);
    let tracks_before = doc.tracks.len();
    let from_track = doc.clip(clip).unwrap().0.id;

    let h = make(&doc, clip, &[blob(0, 2, 64.0)], HarmonyKind::ThirdAbove);
    assert_eq!(h.edit.step, StepKind::MakeHarmony { track: h.track });
    let new = &h.edit.doc;
    assert_eq!(new.tracks.len(), tracks_before + 1);
    // Right below the clip's track, a vocal track named 「ハモリ」 with one clip.
    let at = new.tracks.iter().position(|t| t.id == from_track).unwrap();
    let track = &new.tracks[at + 1];
    assert_eq!(track.id, h.track);
    assert_eq!(track.name, "ハモリ");
    assert!(track.kind.is_vocal());
    assert_eq!(track.clips.len(), 1);
    let (_, lead) = doc.clip(clip).unwrap();
    let c = made_clip(&h);
    assert_eq!(
        (c.start, c.end, &c.name),
        (lead.start, lead.end, &lead.name)
    );
    assert_eq!(c.active_zero(), lead.active_zero());
    assert_eq!(c.level, lead.level);
    assert!(c.comp.is_empty());
    assert_eq!(c.takes.len(), 1);
    let t = &c.active_audio().unwrap().take;
    assert_eq!(t.id, h.take);
    assert!(Arc::ptr_eq(&t.source, &old.source));
    assert_eq!((t.first_frame, t.frames), (old.first_frame, old.frames));
    assert_eq!(t.sync, old.sync);
    assert_eq!(t.warp, markers);
    assert_eq!(t.fixes, [fix(0, 2, 300)]);
    // Ids no one had; the lead's clip is untouched (the same `Arc`).
    let ids = [h.track.0, h.clip.0, h.take.0];
    assert!(ids.iter().all(|&id| id >= doc.next_id && id < new.next_id));
    assert!(ids[0] != ids[1] && ids[1] != ids[2] && ids[0] != ids[2]);
    assert!(Arc::ptr_eq(new.clip(clip).unwrap().1, lead));
    // The shape: the clip's, with 「声の感じを保つ」 on and no 「音程を寄せる」.
    let shape = c.takes.shape().unwrap();
    assert_eq!(
        *shape,
        AudioShape {
            keep_formant: true,
            tune: None,
            ..*lead.takes.shape().unwrap()
        }
    );

    // One step: undo takes the track away, redo brings it back.
    let mut now = doc.clone();
    let mut history = History::new();
    history.apply(&mut now, h.edit.clone());
    assert_eq!(
        history.undo(&mut now),
        Some(StepKind::MakeHarmony { track: h.track })
    );
    assert_eq!(now.tracks, doc.tracks);
    history.redo(&mut now);
    assert_eq!(now, h.edit.doc);

    // A second harmony is 「ハモリ 2」, right below the lead again.
    let h2 = make(&now, clip, &[blob(0, 2, 64.0)], HarmonyKind::ThirdBelow);
    let names: Vec<&str> = h2.edit.doc.tracks.iter().map(|t| &*t.name).collect();
    let at = names.iter().position(|n| *n == "ハモリ 2").unwrap();
    assert_eq!(h2.edit.doc.tracks[at - 1].id, from_track);
    assert_eq!(names[at + 1], "ハモリ");
    assert_eq!(fix_cents(&h2), [-400]);
    // In English.
    let en = make_harmony(
        &doc,
        clip,
        old.id,
        &[],
        HarmonyKind::ThirdAbove,
        c_major(),
        crate::Language::En,
    )
    .unwrap();
    assert_eq!(en.edit.doc.track(en.track).unwrap().name, "Harmony");
}

#[test]
fn the_chord_under_most_of_a_blob_and_the_key_there() {
    let (plain, clip) = doc();
    // The clip starts at bar 2. C from bar 2, G from bar 3.
    let c = chord(0, ChordQuality::Major);
    let g = chord(7, ChordQuality::Major);
    let (e, _) = add_chord(&plain, BAR, c).unwrap();
    let (e, _) = add_chord(&e.doc, 2 * BAR, g).unwrap();
    let doc = e.doc;
    let map = TempoMap::new(&doc.timeline);
    let place = |from: u64, to: u64| place_of(&doc, &map, from, to, c_major());
    assert_eq!(place(BAR, BAR + Q).0, Some(c));
    assert_eq!(place(2 * BAR, 2 * BAR + Q).0, Some(g));
    // Before the first chord: none.
    assert_eq!(place(0, Q).0, None);
    // Sung an eighth early and held for a half note: the chord it is held over.
    assert_eq!(place(2 * BAR - Q / 2, 2 * BAR + 2 * Q).0, Some(g));
    // Half and half: the earlier. An empty range counts as one tick.
    assert_eq!(place(2 * BAR - Q, 2 * BAR + Q).0, Some(c));
    assert_eq!(place(2 * BAR, 2 * BAR).0, Some(g));
    // Mostly before the first chord: none; half and half: the chord.
    assert_eq!(place(BAR - 3 * Q, BAR + Q).0, None);
    assert_eq!(place(BAR - Q, BAR + Q).0, Some(c));

    // The key: the lane's where the chord starts under the blob, else the one given.
    assert_eq!(place(BAR, BAR + Q).1, c_major());
    let g_major = key(7, ScaleMode::Major);
    let (e, _) = add_key_change(&doc, 2 * BAR, g_major).unwrap();
    assert_eq!(
        place_of(&e.doc, &map, 2 * BAR - Q / 2, 2 * BAR + 2 * Q, c_major()),
        (Some(g), g_major)
    );
    assert_eq!(
        place_of(&e.doc, &map, BAR, BAR + Q, c_major()),
        (Some(c), c_major())
    );

    // In the harmony: the file's quarter notes 0..4 are bar 2 (C), 4..8 bar 3 (G, in G
    // major). A sung G gets C over C and B over G; a sung D gets G over both (F and F♯ are
    // in neither chord).
    let blobs = [
        blob(0, 1, 67.0),
        blob(1, 2, 62.0),
        blob(4, 5, 67.0),
        blob(5, 6, 62.0),
    ];
    let h = make(&e.doc, clip, &blobs, HarmonyKind::ThirdAbove);
    assert_eq!(fix_cents(&h), [500, 500, 400, 500]);
    // With no lane at all: the scale given.
    let h = make(&plain, clip, &blobs, HarmonyKind::ThirdAbove);
    assert_eq!(fix_cents(&h), [400, 300, 400, 300]);
}

#[test]
fn a_warped_blob_takes_the_chord_where_it_sounds() {
    let (doc, clip) = doc();
    let (e, _) = add_chord(&doc, BAR, chord(0, ChordQuality::Major)).unwrap();
    let (e, _) = add_chord(&e.doc, 2 * BAR, chord(7, ChordQuality::Major)).unwrap();
    // The file's quarter 3..4 (the last of bar 2) is moved a quarter later, into bar 3.
    let take = shown(&e.doc, clip).id;
    let markers = vec![
        WarpMarker { src: 0, at: 0 },
        WarpMarker {
            src: 3 * FRAMES_PER_Q,
            at: 4 * FRAMES_PER_Q,
        },
        WarpMarker {
            src: 6 * FRAMES_PER_Q,
            at: 6 * FRAMES_PER_Q,
        },
    ];
    let blobs = [blob(3, 4, 67.0)];
    let straight = make(&e.doc, clip, &blobs, HarmonyKind::ThirdAbove);
    assert_eq!(fix_cents(&straight), [500]);
    let (w, _) = set_warp(&e.doc, clip, take, &markers, StepKind::WarpAudio { clip }).unwrap();
    let warped = make(&w.doc, clip, &blobs, HarmonyKind::ThirdAbove);
    assert_eq!(fix_cents(&warped), [400]);
}

#[test]
fn an_octave_is_the_clips_own_move() {
    let (doc, clip) = doc();
    let take = shown(&doc, clip).id;
    let (e, take) = fix_pitch(&doc, clip, take, vec![fix(0, 2, 50)]).unwrap();
    let doc = e.doc;
    let blobs = [
        SungBlob {
            cents: 50,
            ..blob(0, 2, 60.0)
        },
        blob(2, 4, 62.0),
    ];
    for (kind, semitones) in [
        (HarmonyKind::OctaveAbove, 12),
        (HarmonyKind::OctaveBelow, -12),
    ] {
        let h = make(&doc, clip, &blobs, kind);
        let c = made_clip(&h);
        let shape = c.takes.shape().unwrap();
        assert_eq!((shape.semitones, shape.keep_formant), (semitones, true));
        // The fixes of the take as they are.
        assert_eq!(c.active_audio().unwrap().take.fixes, [fix(0, 2, 50)]);
    }
    // A clip moved up already cannot go 12 further: each blob goes by 1200, as far as a
    // fix holds (the fixed one stops at 1200).
    let e = set_clip_semitones(&doc, clip, 3).unwrap();
    assert_eq!(shown(&e.doc, clip).id, take);
    let h = make(&e.doc, clip, &blobs, HarmonyKind::OctaveAbove);
    let c = made_clip(&h);
    assert_eq!(c.takes.shape().unwrap().semitones, 3);
    assert_eq!(
        c.active_audio().unwrap().take.fixes,
        [fix(0, 2, 1200), fix(2, 4, 1200)]
    );
    // Down it still fits: 3 − 12.
    let h = make(&e.doc, clip, &blobs, HarmonyKind::OctaveBelow);
    assert_eq!(made_clip(&h).takes.shape().unwrap().semitones, -9);
}

#[test]
fn what_no_harmony_is_made_of() {
    let (doc, clip) = doc();
    let take = shown(&doc, clip).id;
    let ja = crate::Language::Ja;
    let third = HarmonyKind::ThirdAbove;
    let run = |doc: &Doc, clip: ClipId, take: TakeId, blobs: &[SungBlob]| {
        make_harmony(doc, clip, take, blobs, third, c_major(), ja).map(|h| h.track)
    };
    assert_eq!(
        run(&doc, ClipId(999), take, &[]).unwrap_err(),
        EditError::NoSuchClip(ClipId(999))
    );
    // A take the clip does not show any more.
    assert_eq!(
        run(&doc, clip, TakeId(take.0 + 50), &[]).unwrap_err(),
        EditError::NoSuchTake(0)
    );
    // Blobs out of order or one over another.
    assert_eq!(
        run(&doc, clip, take, &[blob(2, 4, 60.0), blob(0, 2, 60.0)]).unwrap_err(),
        EditError::BadTake(0)
    );
    assert_eq!(
        run(&doc, clip, take, &[blob(0, 3, 60.0), blob(2, 4, 60.0)]).unwrap_err(),
        EditError::BadTake(0)
    );
    // A clip of 「いいとこ取り」.
    let (ti, ci) = crate::edit::clip_index(&doc, clip).unwrap();
    let mut track = Track::clone(&doc.tracks[ti]);
    let mut c = Clip::clone(&track.clips[ci]);
    c.comp = vec![crate::CompPiece { from: 0, take: 0 }];
    track.clips[ci] = Arc::new(c);
    let comped = with_track(&doc, ti, track);
    assert_eq!(
        run(&comped, clip, take, &[]).unwrap_err(),
        EditError::WrongKind
    );
    // With no blobs at all the harmony is still made: the same voice, to be fixed by hand.
    assert!(run(&doc, clip, take, &[]).is_ok());
}
