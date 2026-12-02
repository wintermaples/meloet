//! The tracks rendered on several threads sound as on one, bit for bit (docs/architecture.md
//! 27-41): every sample, every meter, the rings for listening, with any number of workers and
//! whatever the threads' timing. The whole set of songs is `render_same.rs` with
//! `MELOET_SAME=workers:0,1,2,3,7`; this is the small version that always runs.

#[path = "support/same/mod.rs"]
mod same;
mod support;

use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

use same::{Kit, PLANS, Plan, Rig, Run, Song, compare, render, songs};

/// The batches of tracks the engines of this test handed to their workers.
static BATCHES: AtomicU64 = AtomicU64::new(0);

fn plan(name: &str) -> &'static Plan {
    let found = PLANS.iter().find(|plan| plan.name == name);
    found.expect("a plan of the compare tool")
}

fn found(name: &str) -> Song {
    let found = songs().into_iter().find(|song| song.name == name);
    found.expect("a song of the compare tool")
}

fn counted(rig: &mut Rig, kit: &Kit, name: &str) {
    (found(name).play)(rig, kit);
    BATCHES.fetch_add(rig.parts.handle.meters().crew_batches(), Relaxed);
}

fn mixer(rig: &mut Rig, kit: &Kit) {
    counted(rig, kit, "mixer")
}

fn keys(rig: &mut Rig, kit: &Kit) {
    counted(rig, kit, "keys")
}

fn listen(rig: &mut Rig, kit: &Kit) {
    counted(rig, kit, "listen")
}

fn swaps(rig: &mut Rig, kit: &Kit) {
    counted(rig, kit, "swaps")
}

/// The song `name` of the compare tool, counting what its engine handed to workers.
fn song(name: &'static str) -> Song {
    let play = match name {
        "mixer" => mixer,
        "keys" => keys,
        "listen" => listen,
        _ => swaps,
    };
    Song {
        play,
        ..found(name)
    }
}

/// The song of `silence_exact.rs` (a keyed compressor, automation, a bus, returns, bypass and
/// fader changes, stop, audition), the keys (a chain of three levels, two tracks that hear
/// each other), the strips that are compared and watched (their rings hold the same frames),
/// and swaps of instruments and effects with a folder cleared: with 1, 3 and 7 workers
/// against none, in blocks of mixed sizes and in pieces shorter than a block.
fn with_workers_every_sample_and_meter_is_the_same(kit: &Kit) {
    for name in ["mixer", "keys", "listen", "swaps"] {
        let song = song(name);
        for plan in [plan("mixed"), plan("pieces")] {
            let run = |workers| Run {
                plan,
                workers,
                jitter: 0,
            };
            let alone = render(&song, &run(0), kit);
            assert_eq!(BATCHES.swap(0, Relaxed), 0, "no workers, no batches");
            for workers in [1, 3, 7] {
                let shared = render(&song, &run(workers), kit);
                let name = format!("{name} ({}) with {workers} workers", plan.name);
                let report = compare(&name, &alone, &shared);
                assert!(report.same(), "{report}");
                assert!(
                    BATCHES.swap(0, Relaxed) > 0,
                    "{name}: nothing was shared out"
                );
            }
        }
    }
}

/// The same with the threads spinning and yielding for random times at every step of handing
/// out the tracks, 20 times over (with the engine's `dev-hooks`; without, 20 plain runs).
fn the_timing_of_the_threads_changes_nothing(kit: &Kit) {
    let song = found("keys");
    let plan = plan("b256");
    let run = |workers, jitter| Run {
        plan,
        workers,
        jitter,
    };
    let alone = render(&song, &run(0, 0), kit);
    for seed in 1..=20 {
        let shared = render(&song, &run(3, seed), kit);
        let report = compare(&format!("keys, seed {seed}"), &alone, &shared);
        assert!(report.same(), "{report}");
    }
}

/// One test: the songs' sample files are made once, in one place.
#[test]
fn rendered_on_several_threads_a_song_is_the_same() {
    let kit = Kit::new();
    with_workers_every_sample_and_meter_is_the_same(&kit);
    the_timing_of_the_threads_changes_nothing(&kit);
}
