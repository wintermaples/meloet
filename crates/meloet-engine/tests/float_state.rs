//! The floating-point control state (MXCSR: flush-to-zero, denormals-are-zero, rounding,
//! exception masks) is the same on the audio thread and on the crew's workers, so a track
//! sounds the same whichever thread rendered it (docs/architecture.md 27-41). meloet never
//! sets FTZ or DAZ; small values are set to 0 in the loops.

#![cfg(target_arch = "x86_64")]

use std::hint::black_box;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering::Relaxed};

use meloet_engine::crew::CrewPriority;
use meloet_engine::{BlockTiming, Engine, EngineConfig, Instrument, InstrumentEvent};

const TRACKS: usize = 8;
const BLOCK: usize = 256;
/// The exception flags (bits 0 to 5) are sticky results of what was computed, not control.
const CONTROL: u32 = !0x3f;
const DAZ: u32 = 1 << 6;
const ROUNDING: u32 = 0b11 << 13;
const FTZ: u32 = 1 << 15;

/// `_mm_getcsr` is deprecated in favour of inline assembly.
fn mxcsr() -> u32 {
    let mut csr = 0u32;
    // SAFETY: `stmxcsr` only stores the 32-bit register into `csr`.
    unsafe {
        std::arch::asm!("stmxcsr [{}]", in(reg) &mut csr, options(nostack, preserves_flags));
    }
    csr
}

#[derive(Default)]
struct Seen {
    on_audio: AtomicU64,
    on_workers: AtomicU64,
    /// Calls whose control state was not the audio thread's, or that lost a denormal.
    other: AtomicU64,
    other_csr: AtomicU32,
}

struct Probe {
    expected: u32,
    seen: Arc<Seen>,
}

impl Instrument for Probe {
    fn prepare(&mut self, _sample_rate: f32, _max_frames: usize) {}
    fn event(&mut self, _ev: InstrumentEvent) {}
    fn render(&mut self, left: &mut [f32], right: &mut [f32]) {
        let csr = mxcsr() & CONTROL;
        let tiny = black_box(f32::MIN_POSITIVE) * black_box(0.5);
        let kept = black_box(tiny) * black_box(1.0) != 0.0;
        if csr != self.expected || !kept {
            self.seen.other.fetch_add(1, Relaxed);
            self.seen.other_csr.store(csr, Relaxed);
        }
        let thread = std::thread::current();
        let counter = match thread.name().is_some_and(|n| n.starts_with("meloet-crew")) {
            true => &self.seen.on_workers,
            false => &self.seen.on_audio,
        };
        counter.fetch_add(1, Relaxed);
        left.fill(0.0);
        right.fill(0.0);
    }
    fn reset(&mut self) {}
}

#[test]
fn workers_render_with_the_float_state_of_the_audio_thread() {
    let expected = mxcsr() & CONTROL;
    assert_eq!(
        expected & (FTZ | DAZ),
        0,
        "FTZ or DAZ is set: {expected:#x}"
    );
    assert_eq!(
        expected & ROUNDING,
        0,
        "not round to nearest: {expected:#x}"
    );

    let seen = Arc::new(Seen::default());
    let mut parts = Engine::new(EngineConfig {
        sample_rate: 48_000,
        max_frames: 1024,
        max_tracks: 16,
        workers: 3,
        worker_priority: CrewPriority::Normal,
    });
    parts.engine.crew_always();
    for track in 0..TRACKS {
        let probe = Box::new(Probe {
            expected,
            seen: seen.clone(),
        });
        assert!(parts.handle.swap_instrument(track, probe).is_ok());
    }
    let mut out = [0.0f32; BLOCK * 2];
    for _ in 0..2_000 {
        parts.engine.process(&mut out, BlockTiming::default());
        parts.handle.drop_retired();
        if seen.on_workers.load(Relaxed) >= 100 && seen.on_audio.load(Relaxed) >= 100 {
            break;
        }
    }
    let (on_audio, on_workers) = (seen.on_audio.load(Relaxed), seen.on_workers.load(Relaxed));
    assert!(on_audio > 0 && on_workers > 0, "{on_audio} {on_workers}");
    assert_eq!(
        seen.other.load(Relaxed),
        0,
        "a job ran with {:#x}, the audio thread has {expected:#x}",
        seen.other_csr.load(Relaxed)
    );
}
