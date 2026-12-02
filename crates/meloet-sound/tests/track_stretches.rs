//! A track is cut into stretches at its own notes, not at the notes of the other tracks
//! (docs/architecture.md 27-41): with the built-in sounds and effects, what a track sounds
//! like is the same, bit for bit, whatever plays beside it, and the levels the tracks' jobs
//! run in change nothing.

#[path = "support/same/mod.rs"]
mod same;
mod support;

use same::{Kit, PLANS, Rig, Run, Song, compare, render, songs};

fn plans() -> impl Iterator<Item = Run> {
    // One size of block, sizes in turn, blocks of 7 frames, pieces shorter than a block.
    (PLANS.iter())
        .filter(|plan| ["b256", "mixed", "b7", "pieces"].contains(&plan.name))
        .map(|plan| Run {
            plan,
            workers: 0,
            jitter: 0,
        })
}

/// A track with an EQ, a compressor, a delay that follows the tempo and lanes on its fader,
/// its pan and the delay: the same with a silent track beside it that plays nothing, that
/// plays many notes, or that a solo keeps from playing, at one tempo and through a ramp.
fn a_track_sounds_the_same_whatever_plays_beside_it(kit: &Kit) {
    for [one, other] in same::songs::beside() {
        for run in plans() {
            let name = format!("{} and {} ({})", one.name, other.name, run.plan.name);
            let report = compare(&name, &render(&one, &run, kit), &render(&other, &run, kit));
            assert!(report.same(), "{report}");
        }
    }
}

fn keys_in_order(rig: &mut Rig, kit: &Kit) {
    rig.parts.engine.run_jobs_in_order();
    (the_keys().play)(rig, kit);
}

/// The song of the compare tool where slots hear other tracks: a chain of three levels, two
/// tracks that hear each other, a track that only the keys hear.
fn the_keys() -> Song {
    let found = songs().into_iter().find(|song| song.name == "keys");
    found.expect("the song with the keys")
}

/// The jobs of the tracks run level after level (each track after the tracks its slots
/// hear): that gives the sound of running them in the order the tracks are summed in.
fn the_levels_of_the_keys_change_nothing(kit: &Kit) {
    let by_levels = the_keys();
    let in_order = Song {
        play: keys_in_order,
        ..the_keys()
    };
    for run in plans() {
        let name = format!("keys ({})", run.plan.name);
        let report = compare(
            &name,
            &render(&by_levels, &run, kit),
            &render(&in_order, &run, kit),
        );
        assert!(report.same(), "{report}");
    }
}

/// One test: the songs' sample files are made once, in one place.
#[test]
fn tracks_are_cut_at_their_own_points() {
    let kit = Kit::new();
    a_track_sounds_the_same_whatever_plays_beside_it(&kit);
    the_levels_of_the_keys_change_nothing(&kit);
}
