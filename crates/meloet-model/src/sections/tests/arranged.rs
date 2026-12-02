//! Round 14 K1: sections moved, copied and put in another order.

use super::*;
use crate::chords::{Chord, ChordQuality, SongKey, add_chord, add_key_change, chord_at, key_at};
use crate::lyrics::add_lyric;
use crate::roll::ScaleMode;
use crate::sections::{
    Arrangement, Piece, arranged, move_section, reorder_sections, section_boxes, section_move,
    section_order,
};
use crate::timeline::set_marker_color;

fn pieces(of: &[(u64, u64)], tail: u64) -> Arrangement {
    Arrangement {
        pieces: (of.iter())
            .filter(|&&(from, to)| from < to)
            .map(|&(from, to)| Piece::new(from, to))
            .collect(),
        tail,
    }
}

/// Where the clips of a track are, without their ids (the order of the cuts gives them).
fn places(doc: &Doc, track: TrackId) -> Vec<(u64, u64)> {
    (spans(doc, track).into_iter())
        .map(|(_, start, end)| (start, end))
        .collect()
}

fn chord(root: u8, quality: ChordQuality) -> Chord {
    Chord::new(root, quality).unwrap()
}

/// `rich` with chords, key changes and lyric lines.
fn richer(tempos: Tempos, crossing: bool) -> Doc {
    let mut doc = rich(tempos, crossing);
    let b = |n: u64| bar(&doc, n);
    let chords = [
        (b(0), chord(0, ChordQuality::Major)),
        (b(1), chord(7, ChordQuality::Major)),
        (b(3), chord(9, ChordQuality::Minor)),
        (b(4), chord(5, ChordQuality::Major)),
        (b(7) + Q, chord(2, ChordQuality::Minor)),
        (b(10), chord(0, ChordQuality::Major)),
    ];
    let keys = [
        (b(0), SongKey::new(0, ScaleMode::Major).unwrap()),
        (b(5), SongKey::new(2, ScaleMode::Major).unwrap()),
    ];
    let lines = [
        (b(2), "ひとつめ"),
        (b(3) + Q, "ふたつめ"),
        (b(8), "みっつめ"),
    ];
    for (tick, c) in chords {
        doc = add_chord(&doc, tick, c).unwrap().0.doc;
    }
    for (tick, k) in keys {
        doc = add_key_change(&doc, tick, k).unwrap().0.doc;
    }
    for (tick, text) in lines {
        doc = add_lyric(&doc, tick, text).unwrap().0.doc;
    }
    doc
}

/// Checks that `new` is the pieces of `old` one after another and then its tail: inside
/// every piece the time between ticks, the tempo, the meter, the values of every lane, the
/// chord and the key, the notes that start there, the audio, the markers and the lyric
/// lines are those of the old song.
fn is_arranged(old: &Doc, new: &Doc, to: &Arrangement, what: &str) {
    check(new);
    let (was, now) = (TempoMap::new(&old.timeline), TempoMap::new(&new.timeline));
    let end = was.tick_of_bar(14);
    const SECONDS: f64 = 2e-3;
    let mut notes: Vec<Vec<(u64, bool, u8)>> = vec![Vec::new(); old.tracks.len()];
    let mut markers: Vec<(u64, String, Option<TrackColor>)> = Vec::new();
    let mut lines = Vec::new();
    // Clips are cut at every end of a piece: the notes of the old song as they are then.
    let mut cut = old.clone();
    for p in to.placed() {
        cut = cut_clips(&cut, p.from).unwrap();
        if p.to != u64::MAX {
            cut = cut_clips(&cut, p.to).unwrap();
        }
    }
    for p in to.placed() {
        let to_tick = p.to.min(end + BAR);
        let at = |tick: u64| tick - p.from + p.at;
        let mut tick = p.from;
        while tick < to_tick {
            let a = was.seconds_at(tick as f64) - was.seconds_at(p.from as f64);
            let b = now.seconds_at(at(tick) as f64) - now.seconds_at(p.at as f64);
            assert!((a - b).abs() < SECONDS, "{what}: time from {tick}: {a} {b}");
            let (a, b) = (was.tempo_at(tick as f64), now.tempo_at(at(tick) as f64));
            assert!((a - b).abs() < 0.021, "{what}: tempo at {tick}: {a} {b}");
            let (a, b) = (was.meter_at(tick), now.meter_at(at(tick)));
            assert_eq!(a.meter, b.meter, "{what}: meter at {tick}");
            assert_eq!(
                tick - a.bar_tick,
                at(tick) - b.bar_tick,
                "{what}: place in the bar at {tick}"
            );
            for (a, b) in lanes(old).into_iter().zip(lanes(new)) {
                assert_eq!((a.target, a.step, a.resting), (b.target, b.step, b.resting));
                if let (Some(x), y) = (a.value_at(tick), b.value_at(at(tick))) {
                    let y = y.expect("the lane still has points");
                    assert!(
                        (x - y).abs() < 1e-4,
                        "{what}: lane {:?} at {tick}: {x} {y}",
                        a.target
                    );
                }
            }
            // A chord sounds on to the song's end: past it there is nothing to keep.
            if tick < song_end(old, &was) {
                let (a, b) = (chord_at(old, &was, tick), chord_at(new, &now, at(tick)));
                assert_eq!(
                    a.map(|c| c.chord),
                    b.map(|c| c.chord),
                    "{what}: chord at {tick}"
                );
            }
            assert_eq!(key_at(old, tick), key_at(new, at(tick)), "{what}: key");
            tick += Q / 2;
        }
        // The last tick of the piece still has the values of the piece.
        if p.to != u64::MAX {
            let last = p.to - 1;
            for (a, b) in lanes(old).into_iter().zip(lanes(new)) {
                if let (Some(x), Some(y)) = (a.value_at(last), b.value_at(at(last))) {
                    assert!((x - y).abs() < 1e-4, "{what}: lane at the end of a piece");
                }
            }
            let (a, b) = (was.tempo_at(last as f64), now.tempo_at(at(last) as f64));
            assert!((a - b).abs() < 0.021, "{what}: tempo at the end: {a} {b}");
        }
        for (i, t) in cut.tracks.iter().enumerate() {
            notes[i].extend(
                (ons(&cut, t.id).into_iter())
                    .filter(|&(tick, on, _)| on && p.from <= tick && tick < p.to)
                    .map(|(tick, on, key)| (at(tick), on, key)),
            );
        }
        markers.extend(
            (old.markers.iter())
                .filter(|m| p.from <= m.tick && m.tick < p.to)
                .map(|m| (at(m.tick), m.name.clone(), m.color)),
        );
        lines.extend(
            (old.lyrics.iter())
                .filter(|l| p.from <= l.tick && l.tick < p.to)
                .map(|l| (at(l.tick), l.text.clone())),
        );
        // Audio: the same take plays over every tick it played over, at the same place.
        for t in &cut.tracks {
            let plays = |doc: &Doc, tick: u64| {
                (doc.track(t.id).unwrap().clips.iter())
                    .filter(|c| (c.start..c.end).contains(&tick))
                    .flat_map(|c| c.takes.vocal().iter().map(|ct| (c.zero(ct), ct.take.id)))
                    .map(|(zero, take)| (tick as i64 - zero, take))
                    .next()
            };
            let mut tick = p.from;
            while tick < to_tick {
                assert_eq!(plays(&cut, tick), plays(new, at(tick)), "{what}: audio");
                tick += Q / 2;
            }
        }
    }
    for (i, t) in old.tracks.iter().enumerate() {
        let after: Vec<_> = (ons(new, t.id).into_iter())
            .filter(|&(_, on, _)| on)
            .collect();
        assert_eq!(after, notes[i], "{what}: notes of track {}", t.id.0);
    }
    let have: Vec<_> = (new.markers.iter())
        .map(|m| (m.tick, m.name.clone(), m.color))
        .collect();
    assert_eq!(have, markers, "{what}: markers");
    let have: Vec<_> = (new.lyrics.iter())
        .map(|l| (l.tick, l.text.clone()))
        .collect();
    assert_eq!(have, lines, "{what}: lyric lines");
    // No id is there twice.
    let mut ids: Vec<u32> = (new.tracks.iter().flat_map(|t| &t.clips).map(|c| c.id.0))
        .chain(new.markers.iter().map(|m| m.id.0))
        .chain(new.lyrics.iter().map(|l| l.id.0))
        .chain(new.chords.chords.iter().map(|c| c.id.0))
        .chain(new.chords.keys.iter().map(|k| k.id.0))
        .chain(lanes(new).into_iter().map(|l| l.id.0))
        .collect();
    let n = ids.len();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), n, "{what}: an id twice");
    assert!(ids.iter().all(|&id| id < new.next_id), "{what}: next_id");
}

#[test]
fn the_pieces_of_a_copy_and_of_a_section_taken_out_give_what_the_whole_section_rule_gives() {
    for tempos in ALL_TEMPOS {
        for crossing in [false, true] {
            let doc = richer(tempos, crossing);
            for (i, (from, to, _)) in cuts(&doc).into_iter().enumerate() {
                let what = format!("{tempos:?}, crossing {crossing}, section {i}");
                let twice = arranged(&doc, &pieces(&[(0, to), (from, to)], to)).unwrap();
                let want = duplicate_range(&doc, from, to).unwrap();
                assert_eq!(twice.timeline, want.timeline, "{what}: copy");
                for (a, b) in lanes(&twice).into_iter().zip(lanes(&want)) {
                    assert_eq!(lane_points(a), lane_points(b), "{what}: copy");
                }
                for t in &doc.tracks {
                    assert_eq!(ons(&twice, t.id), ons(&want, t.id), "{what}: copy");
                    assert_eq!(places(&twice, t.id), places(&want, t.id), "{what}: copy");
                }
                assert_eq!(twice.markers, want.markers, "{what}: copy");
                let plain = |doc: &Doc| -> Vec<_> {
                    (doc.chords.chords.iter().map(|c| (c.tick, c.chord))).collect()
                };
                assert_eq!(plain(&twice), plain(&want), "{what}: copy");

                let gone = match arranged(&doc, &pieces(&[(0, from)], to)) {
                    Ok(gone) => gone,
                    Err(e) => panic!("{what}: {e:?}"),
                };
                let want = remove_time(&doc, from, to).unwrap();
                assert_eq!(gone.timeline, want.timeline, "{what}: out");
                for (a, b) in lanes(&gone).into_iter().zip(lanes(&want)) {
                    assert_eq!(lane_points(a), lane_points(b), "{what}: out");
                }
                for t in &doc.tracks {
                    assert_eq!(places(&gone, t.id), places(&want, t.id), "{what}: out");
                }
                assert_eq!(gone.markers, want.markers, "{what}: out");
            }
        }
    }
}

#[test]
fn every_section_goes_to_every_place_with_all_it_holds_and_comes_back() {
    for tempos in ALL_TEMPOS {
        for crossing in [false, true] {
            let doc = richer(tempos, crossing);
            let map = TempoMap::new(&doc.timeline);
            let boxes = section_boxes(&doc, &map);
            assert_eq!(boxes.len(), 6);
            for (i, moved) in boxes.iter().enumerate() {
                let places = (boxes.iter().map(|b| Some(b.marker))).chain([None]);
                for (j, before) in places.enumerate() {
                    let what = format!("{tempos:?}, crossing {crossing}, {i} before {j}");
                    for copy in [false, true] {
                        let stays = !copy && (j == i || j == i + 1);
                        let plan = section_move(&doc, moved.marker, before, copy);
                        if stays {
                            assert_eq!(plan, Err(EditError::Unchanged), "{what}");
                            continue;
                        }
                        let (plan, bars) = plan.unwrap();
                        assert_eq!(Some(bars), moved.bars);
                        let e = move_section(&doc, moved.marker, before, copy).unwrap();
                        is_arranged(&doc, &e.doc, &plan, &format!("{what}, copy {copy}"));
                        IdBook::new(&doc).saw(&e.doc, Some(&doc)).unwrap();
                        let names = |doc: &Doc| -> Vec<String> {
                            let map = TempoMap::new(&doc.timeline);
                            (section_boxes(doc, &map).iter())
                                .map(|b| doc.marker(b.marker).unwrap().name.clone())
                                .collect()
                        };
                        let mut want = names(&doc);
                        let name = want[i].clone();
                        if copy {
                            want.insert(j, name);
                        } else {
                            want.remove(i);
                            want.insert(if j > i { j - 1 } else { j }, name);
                        }
                        assert_eq!(names(&e.doc), want, "{what}");
                        if copy {
                            continue;
                        }
                        // The marker and the clips of the section are the same ones.
                        let now = TempoMap::new(&e.doc.timeline);
                        let after = section_boxes(&e.doc, &now);
                        let at = after.iter().find(|b| b.marker == moved.marker).unwrap();
                        assert_eq!(at.to - at.from, moved.to - moved.from, "{what}");
                        // Back where it was: the song as it was, but for the clips that
                        // were cut and the points a seam left on a line.
                        let home = match after.iter().position(|b| b.marker == moved.marker) {
                            Some(k) if i < k => Some(after[i].marker),
                            Some(_) => after.get(i + 1).map(|b| b.marker),
                            None => unreachable!(),
                        };
                        let back = move_section(&e.doc, moved.marker, home, false).unwrap();
                        let whole = pieces(&[], 0);
                        is_arranged(&doc, &back.doc, &whole, &format!("{what}, back"));
                        assert_eq!(back.doc.markers, doc.markers, "{what}: back");
                        assert_eq!(back.doc.lyrics, doc.lyrics, "{what}: back");
                        assert_eq!(back.doc.loop_range, doc.loop_range, "{what}: back");
                        if !crossing {
                            for t in &doc.tracks {
                                assert_eq!(spans(&back.doc, t.id), spans(&doc, t.id), "{what}");
                            }
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn another_order_is_the_boxes_in_that_order_with_the_head_and_the_tail_where_they_were() {
    for tempos in ALL_TEMPOS {
        for crossing in [false, true] {
            let mut doc = richer(tempos, crossing);
            // The first box starts at bar 2: what is before it is no section.
            let first = doc.markers[0].id;
            doc = crate::timeline::delete_marker(&doc, first).unwrap().doc;
            let map = TempoMap::new(&doc.timeline);
            let boxes = section_boxes(&doc, &map);
            let m: Vec<MarkerId> = boxes.iter().map(|b| b.marker).collect();
            assert_eq!(m.len(), 5);
            for order in [
                vec![m[4], m[3], m[2], m[1], m[0]],
                vec![m[0], m[1], m[2], m[1], m[2], m[2], m[3], m[4]],
                vec![m[2]],
                vec![m[1], m[0], m[2], m[3], m[4]],
                vec![m[0], m[1], m[3], m[4]],
            ] {
                let what = format!("{tempos:?}, crossing {crossing}, {order:?}");
                let plan = section_order(&doc, &order).unwrap();
                assert_eq!(plan.pieces[0], Piece::new(0, bar(&doc, 2)));
                assert_eq!(plan.tail, bar(&doc, 12));
                let e = reorder_sections(&doc, &order).unwrap();
                assert_eq!(
                    e.step,
                    StepKind::ReorderSections {
                        sections: order.len() as u32
                    }
                );
                is_arranged(&doc, &e.doc, &plan, &what);
                IdBook::new(&doc).saw(&e.doc, Some(&doc)).unwrap();
                let now = TempoMap::new(&e.doc.timeline);
                let after = section_boxes(&e.doc, &now);
                assert_eq!(after.len(), order.len(), "{what}");
                let name = |doc: &Doc, id: MarkerId| doc.marker(id).unwrap().name.clone();
                for (b, &was) in after.iter().zip(&order) {
                    assert_eq!(name(&e.doc, b.marker), name(&doc, was), "{what}");
                }
            }
            // The order the song has is no change.
            assert_eq!(reorder_sections(&doc, &m), Err(EditError::Unchanged));
            assert_eq!(reorder_sections(&doc, &[]), Err(EditError::Unchanged));
            assert_eq!(
                reorder_sections(&doc, &[MarkerId(9_999)]),
                Err(EditError::NoSuchPoint)
            );
        }
    }
}

#[test]
fn what_comes_twice_keeps_its_ids_where_it_stays_and_else_in_the_first() {
    let (doc, a, b) = clips_song();
    let m = |i: usize| doc.markers[i].id;
    // 「A メロ」 (bars 2 and 3, the second half of clip `a`) copied to the head.
    let e = move_section(&doc, m(1), Some(m(0)), true).unwrap();
    assert_eq!(
        e.step,
        StepKind::CopySection {
            marker: m(1),
            bars: 2
        }
    );
    // The half of `a` that the cut at bar 2 made.
    let halved = cut_clips(&doc, 2 * BAR).unwrap();
    let cut = halved.tracks[0].clips[1].id.0;
    let fresh = halved.next_id;
    assert_eq!(
        spans(&e.doc, T1),
        [
            (fresh, 0, BAR),
            (a.0, 3 * BAR, 4 * BAR),
            (cut, 4 * BAR, 5 * BAR),
            (b.0, 6 * BAR, 7 * BAR),
        ]
    );
    let ids: Vec<(u32, u64)> = e.doc.markers.iter().map(|m| (m.id.0, m.tick)).collect();
    assert_eq!(
        ids,
        [
            (fresh + 1, 0),
            (m(0).0, 2 * BAR),
            (m(1).0, 4 * BAR),
            (m(2).0, 6 * BAR)
        ]
    );
    // Moved, everything keeps its id.
    let e = move_section(&doc, m(2), Some(m(0)), false).unwrap();
    assert_eq!(
        e.step,
        StepKind::MoveSection {
            marker: m(2),
            bars: 1
        }
    );
    assert_eq!(spans(&e.doc, T1), [(b.0, 0, BAR), (a.0, 2 * BAR, 4 * BAR)]);
    assert_eq!(
        marks(&e.doc),
        [(0, "サビ"), (BAR, "イントロ"), (3 * BAR, "A メロ")]
    );
    let ids: Vec<u32> = e.doc.markers.iter().map(|m| m.id.0).collect();
    assert_eq!(ids, [m(2).0, m(0).0, m(1).0]);
    // The takes are the same ones: a take never changes.
    let take = |doc: &Doc, clip: u32| Arc::clone(&doc.clip(ClipId(clip)).unwrap().1.keys()[0].take);
    assert!(Arc::ptr_eq(&take(&doc, b.0), &take(&e.doc, b.0)));
    // A track nothing moved on is the same track.
    let mut two = doc.clone();
    two.tracks.push(Arc::new(Track {
        id: T2,
        ..Track::clone(&doc.tracks[0])
    }));
    track_mut(&mut two, T2).clips.clear();
    let e = move_section(&two, m(2), Some(m(0)), false).unwrap();
    assert!(Arc::ptr_eq(&two.tracks[1], &e.doc.tracks[1]));
}

#[test]
fn a_note_held_over_the_edge_of_a_section_ends_there_as_s_cuts_it() {
    let (doc, a, _) = clips_song();
    let m = |i: usize| doc.markers[i].id;
    // Clip `a` is over the head of bar 2 with a note from bar 1 beat 4 to bar 2 beat 2.
    let e = move_section(&doc, m(0), None, false).unwrap();
    let on: Vec<_> = ons(&e.doc, T1);
    // 「イントロ」 is now bars 3 and 4: its half of the clip, the note ending at the edge.
    assert!(on.contains(&(3 * BAR + 2 * BAR - Q, true, 60)));
    assert!(on.contains(&(5 * BAR, false, 60)));
    assert_eq!(e.doc.clip(a).unwrap().1.range().start(), 4 * BAR);
}

#[test]
fn the_loop_goes_with_its_section_and_else_stays_where_it_is() {
    let (mut doc, _, _) = clips_song();
    let m = |i: usize| doc.markers[i].id;
    let (m0, m2) = (m(0), m(2));
    doc.loop_range = TickRange::new(4 * BAR, 5 * BAR);
    let e = move_section(&doc, m2, Some(m0), false).unwrap();
    assert_eq!(e.doc.loop_range, TickRange::new(0, BAR));
    let e = move_section(&doc, m2, Some(m0), true).unwrap();
    assert_eq!(e.doc.loop_range, TickRange::new(5 * BAR, 6 * BAR));
    doc.loop_range = TickRange::new(BAR, 3 * BAR);
    let e = move_section(&doc, m2, Some(m0), false).unwrap();
    assert_eq!(e.doc.loop_range, TickRange::new(2 * BAR, 4 * BAR));
    // Over an edge of what moves: it is on no one piece.
    doc.loop_range = TickRange::new(3 * BAR, 5 * BAR);
    let e = move_section(&doc, m2, Some(m0), false).unwrap();
    assert_eq!(e.doc.loop_range, TickRange::new(3 * BAR, 5 * BAR));
    // Its section is left out: the loop goes.
    doc.loop_range = TickRange::new(4 * BAR, 5 * BAR);
    let e = reorder_sections(&doc, &[m(1), m0]).unwrap();
    assert_eq!(e.doc.loop_range, None);
}

#[test]
fn boxes_are_one_for_a_tick_and_only_whole_bars_move() {
    let (mut doc, _, _) = clips_song();
    let map = TempoMap::new(&doc.timeline);
    let m: Vec<MarkerId> = doc.markers.iter().map(|m| m.id).collect();
    let twin = mark(&mut doc, 2 * BAR, "もうひとつ");
    let late = mark(&mut doc, 9 * BAR, "おわりの後");
    let boxes = section_boxes(&doc, &map);
    let got: Vec<_> = (boxes.iter().map(|b| (b.marker, b.from, b.to, b.bars))).collect();
    assert_eq!(
        got,
        [
            (m[0], 0, 2 * BAR, Some(2)),
            (m[1], 2 * BAR, 4 * BAR, Some(2)),
            (m[2], 4 * BAR, 9 * BAR, Some(5)),
        ]
    );
    for gone in [twin, late] {
        assert_eq!(
            move_section(&doc, gone, None, false),
            Err(EditError::NoSuchPoint)
        );
    }
    // The second marker of a tick moves with its section.
    let e = move_section(&doc, m[1], Some(m[0]), false).unwrap();
    assert_eq!(
        marks(&e.doc)[..3],
        [(0, "A メロ"), (0, "もうひとつ"), (2 * BAR, "イントロ")]
    );
    let off = mark(&mut doc, BAR + Q, "半端");
    let boxes = section_boxes(&doc, &map);
    assert_eq!(boxes[0].bars, None);
    assert_eq!(boxes[1].bars, None);
    assert_eq!((boxes[1].marker, boxes[1].to), (off, 2 * BAR));
    assert_eq!(boxes[2].bars, Some(2));
    assert_eq!(
        move_section(&doc, m[0], None, false),
        Err(EditError::Unchanged)
    );
    // A whole one can not go to a place that is not the head of a bar.
    assert_eq!(
        move_section(&doc, m[2], Some(off), false),
        Err(EditError::Unchanged)
    );
    assert!(move_section(&doc, m[2], Some(m[1]), false).is_ok());
    assert_eq!(reorder_sections(&doc, &[m[2]]), Err(EditError::Unchanged));
}

#[test]
fn a_box_has_a_color_that_goes_with_it() {
    let (doc, _, _) = clips_song();
    let m = doc.markers[2].id;
    let color = TrackColor::new(3);
    let e = set_marker_color(&doc, m, color).unwrap();
    assert_eq!(e.step, StepKind::SetSectionColor { marker: m });
    assert_eq!(
        set_marker_color(&e.doc, m, color),
        Err(EditError::Unchanged)
    );
    assert_eq!(
        set_marker_color(&doc, MarkerId(999), color),
        Err(EditError::NoSuchPoint)
    );
    let moved = move_section(&e.doc, m, Some(doc.markers[0].id), true).unwrap();
    let colors: Vec<_> = moved.doc.markers.iter().map(|m| m.color).collect();
    assert_eq!(colors, [color, None, None, color]);
    let twice = duplicate_section(&e.doc, m).unwrap();
    assert_eq!(twice.doc.markers[3].color, color);
}

#[test]
fn a_last_tempo_point_that_says_it_ramps_finds_nothing_to_ramp_to() {
    let mut doc = plain(10_000, false, &[point(2 * BAR, 14_000, true)]);
    record(&mut doc, T1, 0, 6 * BAR, vec![note(0, Q, 60)]);
    let a = mark(&mut doc, 0, "A");
    mark(&mut doc, 2 * BAR, "B");
    mark(&mut doc, 4 * BAR, "C");
    let e = move_section(&doc, a, None, false).unwrap();
    let map = TempoMap::new(&e.doc.timeline);
    for (tick, want) in [
        (0, 140.0),
        (3 * BAR, 140.0),
        (4 * BAR, 100.0),
        (6 * BAR - 1, 100.0),
    ] {
        assert_eq!(map.tempo_at(tick as f64), want, "at {tick}");
    }
}

#[test]
fn a_curve_over_the_edge_of_a_section_is_cut_and_each_side_keeps_its_part() {
    let (mut doc, _, _) = clips_song();
    let mut l = (*lane(
        &mut doc,
        AutoTarget::Volume,
        false,
        &[(BAR, 0.0), (3 * BAR, 1.0)],
    ))
    .clone();
    let mut points = l.points.to_vec();
    points[0].curve = Curve::new(crate::automation::CurveKind::Bend, 0.6);
    l.points = points.into_iter().collect();
    track_mut(&mut doc, T1).automation = vec![Arc::new(l)];
    let m = |i: usize| doc.markers[i].id;
    let (plan, _) = section_move(&doc, m(0), None, false).unwrap();
    let e = move_section(&doc, m(0), None, false).unwrap();
    is_arranged(&doc, &e.doc, &plan, "a curve");
    doc.check_lanes().unwrap();
}

#[test]
fn a_song_that_would_get_too_long_or_a_piece_off_the_bars_is_refused() {
    let (doc, _, _) = clips_song();
    assert_eq!(
        arranged(&doc, &pieces(&[(0, BAR + 1)], BAR + 1)),
        Err(EditError::Unchanged)
    );
    assert_eq!(
        arranged(&doc, &pieces(&[(0, BAR)], BAR)),
        Err(EditError::Unchanged)
    );
    assert_eq!(arranged(&doc, &pieces(&[], 0)), Err(EditError::Unchanged));
    assert_eq!(
        arranged(&doc, &pieces(&[(BAR, BAR)], 0)),
        Err(EditError::Unchanged)
    );
}
