//! The analysis thread (round 12): the master's sound as it is heard, read from the engine's
//! ring ([`AnalysisReader`]), for the telemetry's 24 bands (E7) and loudness (M3). Only for
//! listening: an export has no such thread and its engine writes no ring.
//!
//! The thread is the core's, at the usual priority. It wakes every [`ANALYSIS_TICK`], takes
//! what is in the ring and writes what it finds into [`Readings`], which the telemetry thread
//! reads without waiting. A reader of a new engine ([`Analysis::set_reader`]), a new rate or
//! frames the ring had no room for start the analysis afresh.
//!
//! Only what the screen shows is worked ([`Analysis::want`]): the bands ([`spectrum`]) while
//! 「音の動きを見せる」 is on or the mixer is open, the loudness ([`loudness`]) while the mixer
//! is open. What is not worked reads 0 (the bands) or none (the loudness).
//!
//! The thread also works the tuner ([`tuner`], round 13 V9) from a ring of the PC's input
//! ([`Analysis::set_input`]), while 「チューナー」 is on and a vocal track is shown; and the
//! loudness of the insert slot being compared ([`compare`], round 14 M11), from the engine's
//! compare ring, whenever a slot is compared (the engine writes nothing otherwise); and the
//! bands of what comes out of the watched slot (round 14 M5, the sound behind the drawn EQ),
//! from the engine's watch ring, whenever a slot is watched.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicI16, AtomicU8, AtomicU64, Ordering::Relaxed};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread::JoinHandle;
use std::time::Duration;

use meloet_engine::AnalysisReader;
use meloet_model::{TrackId, VocalInput};
use meloet_protocol::{
    EQ_SPECTRUM_BANDS, EQ_SPECTRUM_HIGHEST_HZ, EQ_SPECTRUM_LOWEST_HZ, MicPitch, SPECTRUM_BANDS,
    TELEMETRY_NO_VALUE,
};

use compare::CompareMeter;
use loudness::Loudness;
use spectrum::Spectrum;
use tuner::{Tuner, TunerInput, TunerReading};

pub mod compare;
pub mod loudness;
pub mod spectrum;
pub mod tuner;

/// How often the thread takes what is in the ring: a tenth of what the ring holds at 96 kHz.
pub const ANALYSIS_TICK: Duration = Duration::from_millis(10);

/// Wakes in a row with no frames after which the stream is taken as stopped and the bars fall
/// by the time: longer than a block of the largest quantum the PC may force (8192 at 44.1 kHz).
const STALLED_WAKES: u32 = 20;

/// Round 13 P3: how much of a play is measured before its loudness is what a reference is
/// made as loud as.
const SONG_LUFS_AFTER_S: u32 = 3;

/// Round 14 M5: frames of one FFT of the sound behind the drawn EQ: 85 ms at 48 kHz, so that
/// two low notes a few Hz apart read apart (a bin is 11.7 Hz).
const EQ_FFT_FRAMES: usize = 4096;

/// What the analysis found last, in the telemetry's units. Only the analysis thread writes.
pub struct Readings {
    spectrum: [AtomicU8; SPECTRUM_BANDS],
    lufs_short: AtomicI16,
    lufs_integrated: AtomicI16,
    true_peak: AtomicI16,
    /// Frames taken from the ring so far.
    frames: AtomicU64,
    /// The tuner's reading ([`tuner_word`]).
    tuner: AtomicU64,
    // round 13 P3
    /// The bars of the reference as it is heard, while they are worked.
    reference: [AtomicU8; SPECTRUM_BANDS],
    reference_on: AtomicBool,
    /// `lufs_integrated` once [`SONG_LUFS_AFTER_S`] of the play were measured.
    song_lufs: AtomicI16,
    // round 14 M11
    /// The compared slot's difference ([`compare_word`]).
    compare: AtomicU64,
    // round 14 M5
    /// The bands of what comes out of the watched slot, while one is watched.
    eq: [AtomicU8; EQ_SPECTRUM_BANDS],
    eq_on: AtomicBool,
}

impl Default for Readings {
    fn default() -> Readings {
        Readings {
            spectrum: std::array::from_fn(|_| AtomicU8::new(0)),
            lufs_short: AtomicI16::new(TELEMETRY_NO_VALUE),
            lufs_integrated: AtomicI16::new(TELEMETRY_NO_VALUE),
            true_peak: AtomicI16::new(TELEMETRY_NO_VALUE),
            frames: AtomicU64::new(0),
            tuner: AtomicU64::new(0),
            reference: std::array::from_fn(|_| AtomicU8::new(0)),
            reference_on: AtomicBool::new(false),
            song_lufs: AtomicI16::new(TELEMETRY_NO_VALUE),
            compare: AtomicU64::new(0),
            eq: std::array::from_fn(|_| AtomicU8::new(0)),
            eq_on: AtomicBool::new(false),
        }
    }
}

impl Readings {
    /// The 24 bands, low to high, each −72..0 dB as 0..255 (E7).
    pub fn spectrum(&self) -> [u8; SPECTRUM_BANDS] {
        std::array::from_fn(|band| self.spectrum[band].load(Relaxed))
    }

    /// Short-term loudness, 0.01 LU; `TELEMETRY_NO_VALUE`: none (M3).
    pub fn lufs_short(&self) -> i16 {
        self.lufs_short.load(Relaxed)
    }

    /// Integrated loudness since the play started, 0.01 LU (M3).
    pub fn lufs_integrated(&self) -> i16 {
        self.lufs_integrated.load(Relaxed)
    }

    /// True peak since the play started, 0.01 dBTP (M3).
    pub fn true_peak(&self) -> i16 {
        self.true_peak.load(Relaxed)
    }

    pub fn frames(&self) -> u64 {
        self.frames.load(Relaxed)
    }

    /// Round 13 V9: the track the tuner listens to and the pitch it hears there.
    pub fn tuner(&self) -> TunerReading {
        tuner_reading(self.tuner.load(Relaxed))
    }

    /// Round 14 R9: the tuner's reading with how long before `now_us` (on the clock of the
    /// output's `playback` times) its voice was sung, in ms; `None` for that when not known
    /// or 255 ms or more.
    pub fn tuner_heard(&self, now_us: u64) -> (TunerReading, Option<u8>) {
        let word = self.tuner.load(Relaxed);
        let reading = tuner_reading(word);
        let pitched = reading.is_some_and(|(_, p)| p.is_some());
        let stamp = word >> 48 & STAMP_MASK;
        let ago = ((now_us / 1000) & STAMP_MASK).wrapping_sub(stamp) & STAMP_MASK;
        let ago = (pitched && word >> 61 & 1 == 1 && ago < 255).then_some(ago as u8);
        (reading, ago)
    }

    /// Round 13 P3: the reference's 24 bands as `spectrum`, while they are worked.
    pub fn reference_spectrum(&self) -> Option<[u8; SPECTRUM_BANDS]> {
        (self.reference_on.load(Relaxed))
            .then(|| std::array::from_fn(|band| self.reference[band].load(Relaxed)))
    }

    /// Round 13 P3: the integrated loudness of the play going on in 0.01 LU, once
    /// [`SONG_LUFS_AFTER_S`] of it were measured; `TELEMETRY_NO_VALUE` before.
    pub fn song_lufs(&self) -> i16 {
        self.song_lufs.load(Relaxed)
    }

    /// Round 14 M5: the bands of what comes out of the watched slot (the built-in EQ whose
    /// drawn view is open), as `spectrum`, while a slot is watched.
    pub fn eq_spectrum(&self) -> Option<[u8; EQ_SPECTRUM_BANDS]> {
        (self.eq_on.load(Relaxed)).then(|| std::array::from_fn(|band| self.eq[band].load(Relaxed)))
    }

    /// Round 14 M11: the number the compared slot is measured under, and how much louder it
    /// makes the sound in 0.01 dB, once it is measured.
    pub fn compare(&self) -> Option<(u32, i16)> {
        let word = self.compare.load(Relaxed);
        (word >> 63 == 1).then_some((word as u32, (word >> 32) as u16 as i16))
    }
}

/// A reading of the compared slot in one word, so that the number and the difference are read
/// together: bit 63 it was measured, bits 0..32 the number, bits 32..48 the hundredths.
fn compare_word(serial: u32, hundredths: i16) -> u64 {
    1 << 63 | u64::from(hundredths as u16) << 32 | u64::from(serial)
}

/// Bits of the millisecond a reading was sung at (round 14 R9): it is read within 8 s.
const STAMP_MASK: u64 = (1 << 13) - 1;

/// A reading of the tuner in one word, so that the track and its pitch are read together:
/// bit 63 a track is listened to, bits 0..32 its id, bit 62 a pitch was found, bits 32..40
/// the note, bits 40..48 the cents; round 14 R9: bit 61 bits 48..61 hold the millisecond
/// (of `heard_us`, on the clock of the output's `playback` times) its voice was sung at.
fn tuner_word(reading: TunerReading, heard_us: Option<f64>) -> u64 {
    let Some((track, pitch)) = reading else {
        return 0;
    };
    let mut word = 1 << 63 | u64::from(track.0);
    if let Some(p) = pitch {
        word |= 1 << 62 | u64::from(p.note) << 32 | u64::from(p.cents.to_le_bytes()[0]) << 40;
        if let Some(us) = heard_us.filter(|us| *us >= 0.0) {
            word |= 1 << 61 | ((us / 1000.0) as u64 & STAMP_MASK) << 48;
        }
    }
    word
}

fn tuner_reading(word: u64) -> TunerReading {
    (word >> 63 == 1).then(|| {
        let pitch = (word >> 62 & 1 == 1).then(|| MicPitch {
            note: (word >> 32) as u8,
            cents: i8::from_le_bytes([(word >> 40) as u8]),
        });
        (TrackId(word as u32), pitch)
    })
}

/// What the screen shows of the analysis: only that is worked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Wants {
    /// The 24 bands: 「音の動きを見せる」 (E7), or the mixer's 「仕上げのメーター」 (M3).
    pub spectrum: bool,
    /// The loudness and the true peak: 「仕上げのメーター」, and a reference that can be heard
    /// (round 13 P3: it is made as loud as the song).
    pub loudness: bool,
    /// The pitch of what comes into this vocal track, from these channels: 「チューナー」.
    pub tuner: Option<(TrackId, VocalInput)>,
    // round 13 P3
    /// The reference's bands: its toggle is on and 「音の動きを見せる」 is.
    pub reference: bool,
    // round 14 R9
    /// How much later than captured the input is heard as sung (`HeardLine::x_us`): the
    /// tuner's readings are placed with it.
    pub tuner_x_us: i64,
}

enum Msg {
    Reader(AnalysisReader),
    Wants(Wants),
    Input(Option<TunerInput>),
    Quit,
}

/// The thread, from its start to its end (with the owner: dropping this stops it).
pub(crate) struct Analysis {
    tx: Sender<Msg>,
    thread: Option<JoinHandle<()>>,
    readings: Arc<Readings>,
    /// As last told; nothing at the start.
    wants: Wants,
}

impl Analysis {
    pub fn spawn(reader: Option<AnalysisReader>) -> Analysis {
        let (tx, rx) = mpsc::channel();
        let readings = Arc::new(Readings::default());
        let mut side = Side::new(readings.clone());
        if let Some(reader) = reader {
            side.set_reader(reader);
        }
        let thread = std::thread::Builder::new()
            .name("meloet-analysis".into())
            .spawn(move || side.run(&rx))
            .inspect_err(|e| eprintln!("meloet: no thread for the analysis of the sound: {e}"))
            .ok();
        Analysis {
            tx,
            thread,
            readings,
            wants: Wants::default(),
        }
    }

    /// The reader of an engine made anew: the one before is dropped.
    pub fn set_reader(&self, reader: AnalysisReader) {
        let _ = self.tx.send(Msg::Reader(reader));
    }

    /// The PC's input was opened (its tuner ring), or closed.
    pub fn set_input(&self, input: Option<TunerInput>) {
        let _ = self.tx.send(Msg::Input(input));
    }

    /// Nothing is wanted at the start. The same again is not sent.
    pub fn want(&mut self, wants: Wants) {
        if wants != self.wants {
            self.wants = wants;
            let _ = self.tx.send(Msg::Wants(wants));
        }
    }

    pub fn readings(&self) -> &Arc<Readings> {
        &self.readings
    }
}

impl Drop for Analysis {
    fn drop(&mut self) {
        let _ = self.tx.send(Msg::Quit);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// The work of the thread, apart from its waking.
struct Side {
    reader: Option<AnalysisReader>,
    /// `AnalysisReader::dropped` and the rate as last seen.
    dropped: u64,
    sample_rate: u32,
    readings: Arc<Readings>,
    spectrum: Spectrum,
    spectrum_on: bool,
    /// `None` while off, or at a rate the meters do not take.
    loudness: Option<Loudness>,
    loudness_on: bool,
    /// `AnalysisReader::playing`'s count of plays as last seen.
    plays: u32,
    /// Frames fed to the loudness since its readings were written.
    unread: usize,
    /// Wakes in a row that found no frames.
    idle: u32,
    tuner: Tuner,
    // round 13 P3
    reference: Spectrum,
    reference_on: bool,
    /// Frames of the play going on fed to the loudness.
    play_fed: usize,
    // round 14 M11
    /// Made with the first slot compared.
    compare: Option<CompareMeter>,
    /// `AnalysisReader::compare_serial` as last seen.
    compare_serial: u32,
    /// Frames fed to `compare` since its reading was written.
    compare_unread: usize,
    // round 14 M5
    eq: Spectrum<EQ_SPECTRUM_BANDS>,
    /// `AnalysisReader::watch_serial` as last seen; 0: no slot is watched.
    watch_serial: u32,
}

impl Side {
    fn new(readings: Arc<Readings>) -> Side {
        Side {
            reader: None,
            dropped: 0,
            sample_rate: 0,
            readings,
            spectrum: Spectrum::new(0),
            spectrum_on: false,
            loudness: None,
            loudness_on: false,
            plays: 0,
            unread: 0,
            idle: 0,
            tuner: Tuner::default(),
            reference: Spectrum::new(0),
            reference_on: false,
            play_fed: 0,
            compare: None,
            compare_serial: 0,
            compare_unread: 0,
            eq: Spectrum::with(
                0,
                (EQ_SPECTRUM_LOWEST_HZ, EQ_SPECTRUM_HIGHEST_HZ),
                EQ_FFT_FRAMES,
            ),
            watch_serial: 0,
        }
    }

    fn run(mut self, rx: &Receiver<Msg>) {
        loop {
            match rx.recv_timeout(ANALYSIS_TICK) {
                Ok(Msg::Reader(reader)) => self.set_reader(reader),
                Ok(Msg::Wants(wants)) => {
                    self.set_spectrum(wants.spectrum);
                    self.set_loudness(wants.loudness);
                    self.tuner.want(wants.tuner);
                    self.tuner.set_x_us(wants.tuner_x_us);
                    self.set_reference(wants.reference);
                }
                Ok(Msg::Input(input)) => self.tuner.set_input(input),
                Ok(Msg::Quit) | Err(RecvTimeoutError::Disconnected) => return,
                Err(RecvTimeoutError::Timeout) => {}
            }
            self.pump();
        }
    }

    fn set_reader(&mut self, reader: AnalysisReader) {
        self.dropped = reader.dropped();
        self.sample_rate = reader.sample_rate();
        self.plays = reader.playing().1;
        self.compare_serial = reader.compare_serial();
        self.watch_serial = reader.watch_serial();
        self.reader = Some(reader);
        self.afresh();
    }

    fn set_spectrum(&mut self, on: bool) {
        if on != self.spectrum_on {
            self.spectrum_on = on;
            self.spectrum.restart(self.sample_rate);
            self.write_spectrum();
        }
    }

    fn set_reference(&mut self, on: bool) {
        if on != self.reference_on {
            self.reference_on = on;
            self.reference.restart(self.sample_rate);
            self.write_spectrum();
        }
    }

    fn set_loudness(&mut self, on: bool) {
        if on != self.loudness_on {
            self.loudness_on = on;
            self.loudness = None;
            if on {
                self.restart_loudness();
            } else {
                self.write_loudness();
            }
        }
    }

    /// What was heard before does not join what comes next.
    fn afresh(&mut self) {
        self.spectrum.restart(self.sample_rate);
        self.reference.restart(self.sample_rate);
        self.write_spectrum();
        if self.loudness_on {
            self.restart_loudness();
        }
        self.restart_compare();
        self.eq.restart(self.sample_rate);
        self.write_eq();
    }

    /// Takes what is in the watch ring (round 14 M5). `heard`: the frames the master's ring
    /// gave at this wake; when the watched slot gave none of them (its strip was not run, as
    /// a silent track's is not), its bars fall by that time.
    fn pump_watch(&mut self, heard: usize) {
        let Some(reader) = self.reader.as_mut() else {
            return;
        };
        let serial = reader.watch_serial();
        if serial != self.watch_serial {
            // What the ring holds is of the slot watched before.
            reader.read_watch(|_| {});
            self.watch_serial = serial;
            self.eq.restart(self.sample_rate);
            self.write_eq();
            return;
        }
        let eq = &mut self.eq;
        let frames = reader.read_watch(|frames| eq.push(frames));
        if serial == 0 {
            return;
        }
        if frames == 0 && heard > 0 {
            let seconds = heard as f64 / f64::from(self.sample_rate.max(1));
            self.eq.fall_for(Duration::from_secs_f64(seconds));
        } else if frames == 0 && self.idle > STALLED_WAKES {
            self.eq.fall_for(ANALYSIS_TICK);
        }
        self.write_eq();
    }

    fn write_eq(&self) {
        for (band, bar) in self.readings.eq.iter().zip(self.eq.bars()) {
            band.store(bar, Relaxed);
        }
        (self.readings.eq_on).store(self.watch_serial != 0, Relaxed);
    }

    /// The compared slot is measured from now on; made anew only for another rate.
    fn restart_compare(&mut self) {
        match &mut self.compare {
            Some(meter) if meter.rate() == self.sample_rate => meter.restart(),
            _ if self.compare_serial == 0 => self.compare = None,
            _ => self.compare = CompareMeter::new(self.sample_rate),
        }
        self.compare_unread = 0;
        self.write_compare();
    }

    /// Takes what is in the compare ring.
    fn pump_compare(&mut self) {
        let Some(reader) = self.reader.as_mut() else {
            return;
        };
        let serial = reader.compare_serial();
        if serial != self.compare_serial {
            // What the ring holds is of the slot as it was compared before.
            reader.read_compare(|_| {});
            self.compare_serial = serial;
            self.restart_compare();
            return;
        }
        let Side {
            reader, compare, ..
        } = self;
        let mut fed = 0;
        if let (Some(reader), Some(meter)) = (reader.as_mut(), compare.as_mut()) {
            reader.read_compare(|frames| {
                meter.feed(frames);
                fed += frames.len();
            });
        } else if let Some(reader) = reader.as_mut() {
            reader.read_compare(|_| {});
        }
        self.compare_unread += fed;
        if self.compare_unread >= (self.sample_rate / 10).max(1) as usize {
            self.compare_unread = 0;
            self.write_compare();
        }
    }

    fn write_compare(&self) {
        let louder = self.compare.as_ref().and_then(CompareMeter::louder_db);
        let word = louder.map_or(0, |db| {
            compare_word(self.compare_serial, hundredths(Some(db)))
        });
        self.readings.compare.store(word, Relaxed);
    }

    /// The meters start from silence; made anew only for another rate.
    fn restart_loudness(&mut self) {
        match &mut self.loudness {
            Some(loudness) if loudness.rate() == self.sample_rate => loudness.restart(),
            _ => self.loudness = Loudness::new(self.sample_rate),
        }
        self.unread = 0;
        self.play_fed = 0;
        self.write_loudness();
    }

    /// Takes what is in the ring. Returns how many frames.
    fn pump(&mut self) -> usize {
        let mut dropped_frames = 0;
        if let Some(reader) = self.reader.as_mut() {
            let (dropped, sample_rate) = (reader.dropped(), reader.sample_rate());
            if (dropped, sample_rate) != (self.dropped, self.sample_rate) {
                // What the ring holds came before the gap (or at the rate before).
                dropped_frames = reader.read(|_| {});
                (self.dropped, self.sample_rate) = (dropped, sample_rate);
                self.afresh();
            }
        }
        let (playing, plays) = self
            .reader
            .as_ref()
            .map_or((false, self.plays), AnalysisReader::playing);
        if plays != self.plays {
            self.plays = plays;
            if let Some(loudness) = &mut self.loudness {
                loudness.start_play();
                self.unread = 0;
                self.play_fed = 0;
                self.write_loudness();
            }
        }
        let spectrum_on = self.spectrum_on;
        let Side {
            reader,
            spectrum,
            loudness,
            ..
        } = self;
        let mut fed = 0;
        let frames = reader.as_mut().map_or(0, |reader| {
            reader.read(|frames| {
                if spectrum_on {
                    spectrum.push(frames);
                }
                if let Some(loudness) = loudness.as_mut() {
                    loudness.feed(frames, playing);
                    fed += frames.len();
                }
            })
        }) + dropped_frames;
        let (reference_on, reference) = (self.reference_on, &mut self.reference);
        let reference_frames = self.reader.as_mut().map_or(0, |r| {
            r.read_reference(|frames| {
                if reference_on {
                    reference.push(frames);
                }
            })
        });
        self.readings.frames.fetch_add(frames as u64, Relaxed);
        self.unread += fed;
        if playing {
            self.play_fed += fed;
        }
        // The readings sum the last 3 s: ten times a second is often enough.
        if self.unread >= (self.sample_rate / 10).max(1) as usize {
            self.unread = 0;
            self.write_loudness();
        }
        self.idle = if frames == 0 {
            self.idle.saturating_add(1)
        } else {
            0
        };
        if self.reference_on && reference_frames == 0 && self.idle > STALLED_WAKES {
            self.reference.fall_for(ANALYSIS_TICK);
        }
        if spectrum_on && self.idle > STALLED_WAKES {
            self.spectrum.fall_for(ANALYSIS_TICK);
        }
        if spectrum_on || self.reference_on {
            self.write_spectrum();
        }
        if self.idle == STALLED_WAKES + 1
            && let Some(loudness) = &mut self.loudness
        {
            // The stream stopped: nothing is heard now; what the play measured stays.
            loudness.stop_hearing();
            self.write_loudness();
        }
        let tuner = tuner_word(self.tuner.pump(), self.tuner.heard_us());
        self.readings.tuner.store(tuner, Relaxed);
        self.pump_compare();
        self.pump_watch(frames);
        frames
    }

    /// None while off.
    fn write_loudness(&self) {
        let loudness = self.loudness.as_ref();
        let r = &self.readings;
        r.lufs_short
            .store(hundredths(loudness.and_then(Loudness::short_term)), Relaxed);
        r.lufs_integrated
            .store(hundredths(loudness.and_then(Loudness::integrated)), Relaxed);
        r.true_peak.store(
            hundredths(loudness.and_then(Loudness::true_peak_db)),
            Relaxed,
        );
        let settled = self.play_fed >= (SONG_LUFS_AFTER_S * self.sample_rate) as usize;
        let song = loudness.filter(|_| settled).and_then(Loudness::integrated);
        r.song_lufs.store(hundredths(song), Relaxed);
    }

    fn write_spectrum(&self) {
        let bars = self.spectrum.bars();
        for (band, bar) in self.readings.spectrum.iter().zip(bars) {
            band.store(bar, Relaxed);
        }
        let bars = self.reference.bars();
        for (band, bar) in self.readings.reference.iter().zip(bars) {
            band.store(bar, Relaxed);
        }
        (self.readings.reference_on).store(self.reference_on, Relaxed);
    }
}

/// In the telemetry's units: hundredths, `TELEMETRY_NO_VALUE` for none.
fn hundredths(value: Option<f64>) -> i16 {
    value.map_or(TELEMETRY_NO_VALUE, |v| {
        (v * 100.0)
            .round()
            .clamp(-f64::from(i16::MAX), f64::from(i16::MAX)) as i16
    })
}

#[cfg(test)]
mod tests;
