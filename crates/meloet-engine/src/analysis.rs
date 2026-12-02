//! The master's sound for an analysis thread (round 12: the spectrum of E7, the loudness of
//! M3), taken after the master's inserts and before the test tone, the latency click and the
//! metronome. Only for listening: nothing here changes what comes out.
//!
//! The ring is made with the engine; the audio thread writes into it only while the reader has
//! been taken ([`crate::EngineHandle::take_analysis`]) and not dropped, so an engine nobody
//! analyses (an export) copies nothing. A piece that does not fit is dropped whole.
//!
//! With the frames the reader learns whether the song is heard playing (playing or recording,
//! not counting in) and how many times it started to ([`AnalysisReader::playing`]), as of the
//! last piece written. The reader applies it to all it takes at one wake, so a start or a stop
//! is placed within about one wake (10 ms) and one piece.

use std::sync::Arc;
use std::sync::atomic::{
    AtomicBool, AtomicU32, AtomicU64, Ordering::Acquire, Ordering::Relaxed, Ordering::Release,
};

use rtrb::{Consumer, Producer, RingBuffer};

/// Frames the ring holds: 341 ms at 48 kHz, 171 ms at 96 kHz.
pub const ANALYSIS_RING_FRAMES: usize = 1 << 14;

struct Shared {
    /// The reader is out of the handle and not dropped.
    reading: AtomicBool,
    /// Frames the audio thread could not put into the ring.
    dropped: AtomicU64,
    sample_rate: AtomicU32,
    /// The pieces written last were heard playing.
    playing: AtomicBool,
    /// Times the song started to be heard playing.
    plays: AtomicU32,
    // round 14 M11
    /// The number of what the compare ring carries now ([`CompareWriter::set_serial`]).
    compare_serial: AtomicU32,
    // round 14 M5
    /// The number of the slot the watch ring carries now ([`WatchWriter::set_serial`]).
    watch_serial: AtomicU32,
}

/// The audio thread's end.
pub(crate) struct AnalysisTap {
    ring: Producer<[f32; 2]>,
    /// Round 13 P3: the reference as it is heard, while its toggle is on.
    reference: Producer<[f32; 2]>,
    shared: Arc<Shared>,
    playing: bool,
}

/// The analysis thread's end: left and right frames, in order, with gaps where the ring was
/// full ([`AnalysisReader::dropped`]).
pub struct AnalysisReader {
    ring: Consumer<[f32; 2]>,
    reference: Consumer<[f32; 2]>,
    compare: Consumer<[f32; 4]>,
    watch: Consumer<[f32; 2]>,
    shared: Arc<Shared>,
}

/// Round 14 M11: the audio thread's end of the compare ring. The insert slot being compared
/// writes what goes into it and what comes out of it, frame by frame: left in, right in,
/// left out, right out. Written only while the reader is taken; a piece that does not fit is
/// dropped whole (a loudness measured over seconds does not miss it).
pub(crate) struct CompareWriter {
    ring: Producer<[f32; 4]>,
    shared: Arc<Shared>,
}

/// Round 14 M5: the audio thread's end of the watch ring. The one insert slot of the engine
/// that is watched (the built-in EQ whose drawn view is open) writes what comes out of it, left
/// and right. Written only while the reader is taken; a piece that does not fit is dropped
/// whole (the spectrum it is for only misses a moment).
pub(crate) struct WatchWriter {
    ring: Producer<[f32; 2]>,
    shared: Arc<Shared>,
}

impl WatchWriter {
    /// On the audio thread, before the frames of the slot watched under `serial` are written:
    /// the reader drops what the ring holds when it sees another number.
    pub fn set_serial(&self, serial: u32) {
        self.shared.watch_serial.store(serial, Release);
    }

    /// On the audio thread. A frame that is not a number goes in as silence.
    pub fn write(&mut self, left: &[f32], right: &[f32]) {
        if self.shared.reading.load(Relaxed) {
            put(&mut self.ring, left, right);
        }
    }
}

pub(crate) fn analysis_ring(
    sample_rate: u32,
) -> (AnalysisTap, CompareWriter, WatchWriter, AnalysisReader) {
    let (tx, rx) = RingBuffer::new(ANALYSIS_RING_FRAMES);
    let (reference_tx, reference_rx) = RingBuffer::new(ANALYSIS_RING_FRAMES);
    let (compare_tx, compare_rx) = RingBuffer::new(ANALYSIS_RING_FRAMES);
    let (watch_tx, watch_rx) = RingBuffer::new(ANALYSIS_RING_FRAMES);
    let shared = Arc::new(Shared {
        reading: AtomicBool::new(false),
        dropped: AtomicU64::new(0),
        sample_rate: AtomicU32::new(sample_rate),
        playing: AtomicBool::new(false),
        plays: AtomicU32::new(0),
        compare_serial: AtomicU32::new(0),
        watch_serial: AtomicU32::new(0),
    });
    (
        AnalysisTap {
            ring: tx,
            reference: reference_tx,
            shared: shared.clone(),
            playing: false,
        },
        CompareWriter {
            ring: compare_tx,
            shared: shared.clone(),
        },
        WatchWriter {
            ring: watch_tx,
            shared: shared.clone(),
        },
        AnalysisReader {
            ring: rx,
            reference: reference_rx,
            compare: compare_rx,
            watch: watch_rx,
            shared,
        },
    )
}

impl CompareWriter {
    /// On the audio thread, before the frames of what is compared under `serial` are
    /// written: the reader drops what the ring holds when it sees another number.
    pub fn set_serial(&self, serial: u32) {
        self.shared.compare_serial.store(serial, Release);
    }

    /// On the audio thread. A frame that is not a number goes in as silence.
    pub fn write(&mut self, in_l: &[f32], in_r: &[f32], out_l: &[f32], out_r: &[f32]) {
        if !self.shared.reading.load(Relaxed) {
            return;
        }
        let frames = in_l.len().min(in_r.len()).min(out_l.len()).min(out_r.len());
        let Ok(chunk) = self.ring.write_chunk_uninit(frames) else {
            return;
        };
        let frame = |i: usize| {
            let f = [in_l[i], in_r[i], out_l[i], out_r[i]];
            if f.iter().all(|s| s.is_finite()) {
                f
            } else {
                [0.0; 4]
            }
        };
        chunk.fill_from_iter((0..frames).map(frame));
    }
}

impl AnalysisTap {
    /// Outside the audio thread, with the engine (`Engine::prepare`).
    pub fn set_sample_rate(&self, sample_rate: u32) {
        self.shared.sample_rate.store(sample_rate, Relaxed);
    }

    /// On the audio thread, once a piece. `playing`: the song is heard playing at its end. A
    /// frame that is not a number goes in as silence, as it comes out.
    pub fn write(&mut self, left: &[f32], right: &[f32], playing: bool) {
        if playing != self.playing {
            self.playing = playing;
            if playing {
                self.shared.plays.fetch_add(1, Release);
            }
            self.shared.playing.store(playing, Release);
        }
        if !self.shared.reading.load(Relaxed) {
            return;
        }
        if !put(&mut self.ring, left, right) {
            let frames = left.len().min(right.len());
            self.shared.dropped.fetch_add(frames as u64, Relaxed);
        }
    }

    /// On the audio thread, once a piece while the reference's toggle is on (round 13 P3):
    /// the reference as it is heard. A piece that does not fit is dropped; the bars of the
    /// reference only fall a little later.
    pub fn write_reference(&mut self, left: &[f32], right: &[f32]) {
        if self.shared.reading.load(Relaxed) {
            put(&mut self.reference, left, right);
        }
    }
}

/// Whether the piece went into the ring whole; nothing of it goes in when it does not fit.
fn put(ring: &mut Producer<[f32; 2]>, left: &[f32], right: &[f32]) -> bool {
    let frames = left.len().min(right.len());
    let Ok(chunk) = ring.write_chunk_uninit(frames) else {
        return false;
    };
    chunk.fill_from_iter(left.iter().zip(right).map(|(&l, &r)| {
        if l.is_finite() && r.is_finite() {
            [l, r]
        } else {
            [0.0, 0.0]
        }
    }));
    true
}

impl AnalysisReader {
    /// From now on the audio thread writes (it wrote nothing while the reader was in the handle).
    pub(crate) fn start(self) -> AnalysisReader {
        self.shared.reading.store(true, Relaxed);
        self
    }

    /// Hands every frame that is in the ring to `take`, in at most two slices, and frees them.
    /// Returns how many there were.
    pub fn read(&mut self, mut take: impl FnMut(&[[f32; 2]])) -> usize {
        let Ok(chunk) = self.ring.read_chunk(self.ring.slots()) else {
            return 0;
        };
        let (first, second) = chunk.as_slices();
        let frames = first.len() + second.len();
        for part in [first, second] {
            if !part.is_empty() {
                take(part);
            }
        }
        chunk.commit_all();
        frames
    }

    /// As [`AnalysisReader::read`], for the reference's ring (round 13 P3).
    pub fn read_reference(&mut self, mut take: impl FnMut(&[[f32; 2]])) -> usize {
        let Ok(chunk) = self.reference.read_chunk(self.reference.slots()) else {
            return 0;
        };
        let (first, second) = chunk.as_slices();
        let frames = first.len() + second.len();
        for part in [first, second] {
            if !part.is_empty() {
                take(part);
            }
        }
        chunk.commit_all();
        frames
    }

    // round 14 M11
    /// The number of what the compare ring carries ([`CompareWriter::set_serial`]). Read
    /// before [`AnalysisReader::read_compare`]: what the ring holds when it changes is of what
    /// was compared before, or of the same thing before it changed.
    pub fn compare_serial(&self) -> u32 {
        self.shared.compare_serial.load(Acquire)
    }

    /// As [`AnalysisReader::read`], for the compare ring: left in, right in, left out, right
    /// out of the insert slot being compared (round 14 M11).
    pub fn read_compare(&mut self, mut take: impl FnMut(&[[f32; 4]])) -> usize {
        let Ok(chunk) = self.compare.read_chunk(self.compare.slots()) else {
            return 0;
        };
        let (first, second) = chunk.as_slices();
        let frames = first.len() + second.len();
        for part in [first, second] {
            if !part.is_empty() {
                take(part);
            }
        }
        chunk.commit_all();
        frames
    }

    // round 14 M5
    /// The number of the slot the watch ring carries ([`WatchWriter::set_serial`]); 0: none is
    /// watched. Read before [`AnalysisReader::read_watch`], as `compare_serial`.
    pub fn watch_serial(&self) -> u32 {
        self.shared.watch_serial.load(Acquire)
    }

    /// As [`AnalysisReader::read`], for the watch ring: what comes out of the watched slot.
    pub fn read_watch(&mut self, mut take: impl FnMut(&[[f32; 2]])) -> usize {
        let Ok(chunk) = self.watch.read_chunk(self.watch.slots()) else {
            return 0;
        };
        let (first, second) = chunk.as_slices();
        let frames = first.len() + second.len();
        for part in [first, second] {
            if !part.is_empty() {
                take(part);
            }
        }
        chunk.commit_all();
        frames
    }

    /// Frames lost so far because the ring was full: when this grows, what was read before
    /// and what is read now do not join.
    pub fn dropped(&self) -> u64 {
        self.shared.dropped.load(Relaxed)
    }

    /// Whether the song is heard playing, and how many times it started to, as of the last
    /// piece written. Read before [`AnalysisReader::read`]: the frames it hands over are those
    /// pieces, and perhaps a few written since.
    pub fn playing(&self) -> (bool, u32) {
        let plays = self.shared.plays.load(Acquire);
        (self.shared.playing.load(Acquire), plays)
    }

    /// The rate of the engine's stream. It changes only while no stream runs; a few frames
    /// of the rate before may still be in the ring then.
    pub fn sample_rate(&self) -> u32 {
        self.shared.sample_rate.load(Relaxed)
    }
}

impl Drop for AnalysisReader {
    fn drop(&mut self) {
        self.shared.reading.store(false, Relaxed);
    }
}
