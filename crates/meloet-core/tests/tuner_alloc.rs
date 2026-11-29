//! The tuner (round 13 V9) is worked on the analysis thread every 10 ms: once it listens, it
//! takes no memory however many blocks come, lost ones too. In its own test binary because it
//! counts with the global allocator.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::sync::atomic::{AtomicUsize, Ordering};

use meloet_core::analysis::tuner::{Tuner, TunerInput};
use meloet_engine::{InputEnds, input_ends};
use meloet_model::{TrackId, VocalInput};

struct Counting;

static ALLOCS: AtomicUsize = AtomicUsize::new(0);

thread_local! {
    static WATCHED: Cell<bool> = const { Cell::new(false) };
}

// SAFETY: every call is passed on to `System` unchanged.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if WATCHED.try_with(Cell::get).unwrap_or(false) {
            ALLOCS.fetch_add(1, Ordering::Relaxed);
        }
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        if WATCHED.try_with(Cell::get).unwrap_or(false) {
            ALLOCS.fetch_add(1, Ordering::Relaxed);
        }
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static A: Counting = Counting;

#[test]
fn the_tuner_takes_no_memory_while_blocks_come() {
    let rate = 96_000;
    let InputEnds {
        mut tap, meters, ..
    } = input_ends(2, rate);
    let mut tuner = Tuner::default();
    tuner.set_input(Some(TunerInput {
        reader: tap.take_tuner().unwrap(),
        meters,
    }));
    tuner.want(Some((TrackId(3), VocalInput::Stereo12)));
    let voice: Vec<f32> = (0..2 * 3 * rate as usize)
        .map(|n| {
            let t = (n / 2) as f64 / f64::from(rate);
            (0.4 * (std::f64::consts::TAU * 196.0 * t).sin()) as f32
        })
        .collect();

    WATCHED.with(|w| w.set(true));
    let mut found = 0;
    for (i, block) in voice.chunks(2 * 960).enumerate() {
        tap.block(block, 0, 0);
        // Every second the thread is away for 0.6 s: more than the ring holds is lost.
        if i % 100 < 40 {
            found += usize::from(tuner.pump().is_some_and(|(_, p)| p.is_some()));
        }
    }
    for _ in 0..30 {
        tuner.pump();
    }
    WATCHED.with(|w| w.set(false));

    assert!(found > 60, "{found}");
    assert_eq!(ALLOCS.load(Ordering::Relaxed), 0);
}
