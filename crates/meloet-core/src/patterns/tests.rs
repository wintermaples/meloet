use std::collections::BTreeMap;

use meloet_model::drums::DrumPiece;
use meloet_protocol::PatternGroup;

use super::*;

/// The rows of P4 (spec 7-readings), in the order of the list: id, group, bars.
const ROWS: &[(&str, PatternGroup, u32)] = {
    use PatternGroup::{Basic, Dance, Fill, FunkHipHop, RockPop, World};
    &[
        ("eightBeat", Basic, 1),
        ("eightBeatOpen", Basic, 1),
        ("sixteenBeat", Basic, 1),
        ("fourOnTheFloor", Basic, 1),
        ("shuffle", Basic, 1),
        ("halfTime", Basic, 1),
        ("rideEightBeat", Basic, 1),
        ("ballad", Basic, 1),
        ("slowRock", RockPop, 1),
        ("punk", RockPop, 1),
        ("motown", RockPop, 1),
        ("cityPop", RockPop, 1),
        ("polka", RockPop, 1),
        ("dBeat", RockPop, 1),
        ("doubleBass", RockPop, 1),
        ("gallop", RockPop, 1),
        ("disco", Dance, 1),
        ("house", Dance, 1),
        ("techno", Dance, 1),
        ("drumAndBass", Dance, 1),
        ("breakbeat", Dance, 2),
        ("funk", FunkHipHop, 1),
        ("funkSixteen", FunkHipHop, 1),
        ("halfTimeShuffle", FunkHipHop, 1),
        ("boomBap", FunkHipHop, 1),
        ("neoSoul", FunkHipHop, 1),
        ("trap", FunkHipHop, 2),
        ("oneDrop", World, 1),
        ("steppers", World, 1),
        ("ska", World, 1),
        ("bossaNova", World, 2),
        ("samba", World, 1),
        ("mambo", World, 2),
        ("swing", World, 1),
        ("slowTwelveEight", World, 1),
        ("march", World, 1),
        ("snareRoll", Fill, 1),
        ("tomFill", Fill, 1),
        ("crashStop", Fill, 1),
        ("smallFill", Fill, 1),
        ("snareHalf", Fill, 1),
        ("tomEighths", Fill, 1),
        ("tomSixteenths", Fill, 1),
        ("snareToTom", Fill, 1),
        ("flamFill", Fill, 1),
        ("tripletFill", Fill, 1),
        ("hiHatTriplets", Fill, 1),
        ("endingStabs", Fill, 1),
        ("buildUp", Fill, 4),
    ]
};

#[test]
fn the_patterns_of_the_spec_in_their_groups() {
    let rows: Vec<(&str, PatternGroup, u32)> =
        all().iter().map(|p| (&p.id[..], p.group, p.bars)).collect();
    assert_eq!(rows, ROWS);
    let mut groups: Vec<PatternGroup> = all().iter().map(|p| p.group).collect();
    groups.dedup();
    assert_eq!(groups, PatternGroup::ALL, "the groups in order, each once");
    assert!(find("tomFill").is_some());
    assert!(find("nope").is_none());
}

/// Where a note may start: on the pattern's grid, with the few that are played off it.
fn on_grid(p: &Pattern, h: &Hit) -> bool {
    match &p.id[..] {
        // The e and a sixteenths are played 120 ticks late.
        "neoSoul" => matches!(h.at % 960, 0 | 600),
        // A roll of three thirty-seconds on the hi-hat.
        "trap" => {
            h.at.is_multiple_of(480)
                || (h.at.is_multiple_of(240) && h.piece == DrumPiece::ClosedHiHat)
        }
        // A grace note 77 ticks before each main note, softer.
        "flamFill" => {
            h.at.is_multiple_of(p.grid)
                || (p.notes.iter())
                    .any(|m| m.piece == h.piece && m.at == h.at + 77 && m.velocity > h.velocity)
        }
        // The first half is the 8-beat, on eighths.
        "tripletFill" | "hiHatTriplets" => {
            h.at.is_multiple_of(if h.at < 3_840 { 960 } else { p.grid })
        }
        _ => h.at.is_multiple_of(p.grid),
    }
}

#[test]
fn every_pattern_is_whole_bars_on_its_grid_with_keys_of_the_kit() {
    for p in all() {
        let id = &p.id;
        assert!([1, 2, 4].contains(&p.bars), "{id}");
        assert_eq!(p.ticks(), u64::from(p.bars) * 7_680, "{id}");
        assert!(
            [480, 640, 960].contains(&p.grid),
            "{id}: sixteenths, eighth triplets or eighths"
        );
        assert!(!p.notes.is_empty(), "{id}");
        assert!(
            (p.notes.iter()).any(|h| matches!(h.piece, DrumPiece::Kick | DrumPiece::Snare)),
            "{id}: a kick or a snare"
        );
        for h in &p.notes {
            assert!(on_grid(p, h), "{id}: {h:?} is on the grid");
            assert!(h.length > 0 && h.at + h.length <= p.ticks(), "{id}: {h:?}");
            assert!((1..=127).contains(&h.velocity), "{id}: {h:?}");
            assert_eq!(DrumPiece::from_note(h.piece.note()), Some(h.piece));
        }
        let mut seen: Vec<(u64, DrumPiece)> = p.notes.iter().map(|h| (h.at, h.piece)).collect();
        seen.dedup();
        assert_eq!(seen.len(), p.notes.len(), "{id}: a sound once at a time");
        for h in p.notes.iter().filter(|h| h.piece == DrumPiece::OpenHiHat) {
            assert!(
                !(p.notes.iter()).any(|c| c.piece == DrumPiece::ClosedHiHat && c.at == h.at),
                "{id}: the hi-hat open and closed at {}",
                h.at
            );
        }
        for n in p.notes_at(7_680) {
            assert!(n.start >= 7_680 && n.end() <= 7_680 + p.ticks(), "{id}");
            assert!(DrumPiece::from_note(n.key).is_some(), "{id}");
        }
    }
}

/// The feet play the kick and the pedal hi-hat; the hands everything else.
#[test]
fn a_person_can_play_each_one_two_hands_and_two_feet() {
    for p in all() {
        let mut at: BTreeMap<u64, (usize, usize)> = BTreeMap::new();
        for h in &p.notes {
            let (hands, feet) = at.entry(h.at).or_default();
            match h.piece {
                DrumPiece::Kick | DrumPiece::PedalHiHat => *feet += 1,
                _ => *hands += 1,
            }
        }
        for (tick, (hands, feet)) in at {
            assert!(hands <= 2 && feet <= 2, "{} at {tick}", p.id);
        }
    }
}

#[test]
fn they_have_strong_and_weak_hits() {
    // 「クラッシュで止める」 is one blow.
    for p in all().iter().filter(|p| p.id != "crashStop") {
        let low = p.notes.iter().map(|h| h.velocity).min().unwrap();
        let high = p.notes.iter().map(|h| h.velocity).max().unwrap();
        assert!(high >= low + 10, "{}: {low}..{high}", p.id);
        // The head of the bar is not weaker than what comes after it. The jazz swing is soft
        // throughout, the one drop leaves the head empty, and 「盛り上げ」 starts soft.
        if ["swing", "oneDrop", "buildUp"].contains(&&p.id[..]) {
            continue;
        }
        let head = p.notes.iter().filter(|h| h.at == 0).map(|h| h.velocity);
        assert!(head.max().unwrap() >= 96, "{}", p.id);
    }
}

#[test]
fn a_bad_file_is_not_taken() {
    let one = |piece: &str| {
        format!(
            r#"{{"format": "meloet-drum-patterns", "version": 1, "patterns": [{{"id": "a",
            "group": "fill", "bars": 1, "grid": 480,
            "notes": [{{"piece": "{piece}", "at": 0, "length": 240, "velocity": 100}}]}}]}}"#
        )
    };
    assert_eq!(
        parse(&one("kick")).unwrap()[0].notes[0].piece,
        DrumPiece::Kick
    );
    assert!(parse(&one("cowbell")).is_err());
    assert!(parse(&one("kick").replace("\"version\": 1", "\"version\": 2")).is_err());
}
