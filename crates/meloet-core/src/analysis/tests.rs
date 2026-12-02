use std::time::Instant;

use meloet_engine::{
    BlockTiming, Engine, EngineCommand, EngineConfig, EngineParts, Instrument, InstrumentEvent,
    MixStrip,
};

use super::*;

/// The same value on every frame.
struct Dc;

impl Instrument for Dc {
    fn prepare(&mut self, _sample_rate: f32, _max_frames: usize) {}
    fn event(&mut self, _ev: InstrumentEvent) {}
    fn render(&mut self, left: &mut [f32], right: &mut [f32]) {
        left.fill(0.25);
        right.fill(0.5);
    }
    fn reset(&mut self) {}
}

fn engine() -> EngineParts {
    let mut parts = Engine::new(EngineConfig::default());
    assert!(parts.handle.swap_instrument(0, Box::new(Dc)).is_ok());
    parts
}

fn blocks(parts: &mut EngineParts, count: usize) {
    let mut out = [0.0f32; 512];
    for _ in 0..count {
        parts.engine.process(&mut out, BlockTiming::default());
    }
}

#[test]
fn the_thread_takes_what_the_engine_writes_and_ends_with_its_owner() {
    let mut parts = engine();
    let analysis = Analysis::spawn(parts.handle.take_analysis());
    let readings = analysis.readings().clone();
    // Four times what the ring holds, a quarter of it at a time: the thread empties it.
    let burst = meloet_engine::ANALYSIS_RING_FRAMES / 4 / 256;
    let until = Instant::now() + Duration::from_secs(10);
    let mut written = 0;
    for _ in 0..16 {
        blocks(&mut parts, burst);
        written += burst as u64 * 256;
        while readings.frames() < written && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(2));
        }
    }
    assert_eq!(readings.frames(), written);
    // The bands are off until told; M3 fills the rest, until then they say none.
    assert_eq!(readings.spectrum(), [0; SPECTRUM_BANDS]);
    assert_eq!(
        (
            readings.lufs_short(),
            readings.lufs_integrated(),
            readings.true_peak()
        ),
        (TELEMETRY_NO_VALUE, TELEMETRY_NO_VALUE, TELEMETRY_NO_VALUE)
    );
    drop(analysis);
    // The reader went with the thread: the engine writes no more.
    blocks(&mut parts, 100);
    assert_eq!(readings.frames(), written);
}

#[test]
fn a_reader_of_an_engine_made_anew_takes_the_place_of_the_old_one() {
    let mut parts = engine();
    let mut side = Side::new(Arc::default());
    side.set_reader(parts.handle.take_analysis().expect("the reader"));
    blocks(&mut parts, 3);
    assert_eq!(side.pump(), 768);
    assert_eq!(side.pump(), 0);

    blocks(&mut parts, 2);
    let (engine, _) = parts.handle.rebuild();
    parts.engine = engine;
    assert!(parts.handle.swap_instrument(0, Box::new(Dc)).is_ok());
    side.set_reader(
        parts
            .handle
            .take_analysis()
            .expect("the new engine's reader"),
    );
    blocks(&mut parts, 1);
    assert_eq!(side.pump(), 256, "only the new engine's");
    assert_eq!(side.readings.frames(), 768 + 256);
}

#[test]
fn an_engine_whose_reader_is_not_taken_writes_nothing() {
    let mut parts = engine();
    blocks(&mut parts, 100);
    let mut side = Side::new(Arc::default());
    side.set_reader(parts.handle.take_analysis().expect("the reader"));
    assert_eq!(side.pump(), 0, "nothing from before");
}

/// A sine at `hz`, both sides, full scale.
struct Sine {
    hz: f32,
    rate: f32,
    at: f32,
}

impl Instrument for Sine {
    fn prepare(&mut self, sample_rate: f32, _max_frames: usize) {
        self.rate = sample_rate;
    }
    fn event(&mut self, _ev: InstrumentEvent) {}
    fn render(&mut self, left: &mut [f32], right: &mut [f32]) {
        for (l, r) in left.iter_mut().zip(right) {
            *l = (std::f32::consts::TAU * self.at).sin();
            *r = *l;
            self.at = (self.at + self.hz / self.rate).fract();
        }
    }
    fn reset(&mut self) {}
}

fn sine_engine(hz: f32) -> EngineParts {
    let mut parts = Engine::new(EngineConfig::default());
    let sine = Sine {
        hz,
        rate: 48_000.0,
        at: 0.0,
    };
    assert!(parts.handle.swap_instrument(0, Box::new(sine)).is_ok());
    parts
}

/// 1 kHz is in band 12 (800 Hz to 1027 Hz).
const KHZ_BAND: usize = 12;

#[test]
fn the_bands_are_worked_only_while_the_spectrum_is_on() {
    let mut parts = sine_engine(1000.0);
    let mut side = Side::new(Arc::default());
    side.set_reader(parts.handle.take_analysis().expect("the reader"));
    blocks(&mut parts, 40);
    assert_eq!(side.pump(), 40 * 256);
    assert_eq!(side.spectrum.ffts(), 0, "off: no FFT");
    assert_eq!(side.readings.spectrum(), [0; SPECTRUM_BANDS]);

    side.set_spectrum(true);
    blocks(&mut parts, 40);
    side.pump();
    let ffts = side.spectrum.ffts();
    assert_eq!(ffts, 10, "one every 1024 frames");
    let bars = side.readings.spectrum();
    assert!(bars[KHZ_BAND] >= 245, "{bars:?}");
    assert_eq!(bars.iter().max(), Some(&bars[KHZ_BAND]));

    side.set_spectrum(false);
    assert_eq!(
        side.readings.spectrum(),
        [0; SPECTRUM_BANDS],
        "off reads 0 at once"
    );
    blocks(&mut parts, 40);
    side.pump();
    assert_eq!(side.spectrum.ffts(), ffts);
}

#[test]
fn when_no_frames_come_the_bars_fall_to_nothing() {
    let mut parts = sine_engine(1000.0);
    let mut side = Side::new(Arc::default());
    side.set_reader(parts.handle.take_analysis().expect("the reader"));
    side.set_spectrum(true);
    blocks(&mut parts, 40);
    side.pump();
    let start = side.readings.spectrum()[KHZ_BAND];
    // A few wakes with nothing (a large block on its way) change nothing.
    for _ in 0..STALLED_WAKES {
        side.pump();
    }
    assert_eq!(side.readings.spectrum()[KHZ_BAND], start);
    // Then the stream is taken as stopped: 30 dB a second by the time.
    for _ in 0..100 {
        side.pump();
    }
    let fallen = side.readings.spectrum()[KHZ_BAND];
    assert!(
        (f64::from(start) - 30.0 * 255.0 / 72.0 - f64::from(fallen)).abs() <= 1.0,
        "{start} → {fallen}"
    );
    for _ in 0..300 {
        side.pump();
    }
    assert_eq!(side.readings.spectrum(), [0; SPECTRUM_BANDS]);
}

#[test]
fn a_new_reader_or_lost_frames_start_the_bands_from_silence() {
    let mut parts = sine_engine(1000.0);
    let mut side = Side::new(Arc::default());
    side.set_spectrum(true);
    side.set_reader(parts.handle.take_analysis().expect("the reader"));
    blocks(&mut parts, 40);
    side.pump();
    assert!(side.readings.spectrum()[KHZ_BAND] > 0);

    // The ring overflows: what it holds came before the gap and is let go of; the bands start
    // again with what comes after.
    let ffts = side.spectrum.ffts();
    blocks(&mut parts, 100);
    assert_eq!(side.pump(), meloet_engine::ANALYSIS_RING_FRAMES);
    assert_eq!(side.readings.spectrum(), [0; SPECTRUM_BANDS]);
    assert_eq!(side.spectrum.ffts(), ffts);
    blocks(&mut parts, 40);
    side.pump();
    assert!(side.readings.spectrum()[KHZ_BAND] >= 245);

    let (engine, _) = parts.handle.rebuild();
    parts.engine = engine;
    side.set_reader(parts.handle.take_analysis().expect("the new reader"));
    assert_eq!(side.readings.spectrum(), [0; SPECTRUM_BANDS]);
}

/// Renders `seconds` of the engine, taking what the ring holds every 16 blocks.
fn hear(parts: &mut EngineParts, side: &mut Side, seconds: f64) {
    let total = (seconds * 48_000.0 / 256.0).round() as usize;
    let mut done = 0;
    while done < total {
        let n = 16.min(total - done);
        blocks(parts, n);
        side.pump();
        done += n;
    }
}

fn tell(parts: &mut EngineParts, command: EngineCommand) {
    assert!(parts.handle.send(command).is_ok());
}

/// Short-term, integrated, true peak.
fn loudness(side: &Side) -> [i16; 3] {
    let r = &side.readings;
    [r.lufs_short(), r.lufs_integrated(), r.true_peak()]
}

/// Within 0.2 dB of `want`.
fn reads(value: i16, want: f64) -> bool {
    value != TELEMETRY_NO_VALUE && (f64::from(value) / 100.0 - want).abs() <= 0.2
}

const NONE: [i16; 3] = [TELEMETRY_NO_VALUE; 3];

#[test]
fn the_loudness_is_worked_only_while_it_is_wanted() {
    let mut parts = sine_engine(1000.0);
    let mut side = Side::new(Arc::default());
    side.set_reader(parts.handle.take_analysis().expect("the reader"));
    hear(&mut parts, &mut side, 1.0);
    assert!(
        side.loudness.is_none(),
        "no meters while nothing shows them"
    );
    assert_eq!(loudness(&side), NONE);

    side.set_loudness(true);
    hear(&mut parts, &mut side, 4.0);
    // A full-scale 1 kHz sine on both sides is 0 LUFS; the song does not play.
    let [short, integrated, peak] = loudness(&side);
    assert!(reads(short, 0.0), "{short}");
    assert_eq!((integrated, peak), (TELEMETRY_NO_VALUE, TELEMETRY_NO_VALUE));

    side.set_loudness(false);
    assert!(side.loudness.is_none());
    assert_eq!(loudness(&side), NONE, "none at once");
    hear(&mut parts, &mut side, 1.0);
    assert_eq!(loudness(&side), NONE);
}

#[test]
fn a_play_is_measured_from_its_start_and_its_values_stay_after_it_stops() {
    let mut parts = sine_engine(1000.0);
    let mut side = Side::new(Arc::default());
    side.set_reader(parts.handle.take_analysis().expect("the reader"));
    side.set_loudness(true);
    hear(&mut parts, &mut side, 1.0);

    tell(&mut parts, EngineCommand::Play { from: 0 });
    hear(&mut parts, &mut side, 5.0);
    let [short, integrated, peak] = loudness(&side);
    assert!(reads(short, 0.0) && reads(integrated, 0.0) && reads(peak, 0.0));

    // Stopped, 12 dB quieter: what is heard now changes, the play's values stay.
    tell(&mut parts, EngineCommand::Stop { t_us: 0 });
    let quieter = EngineCommand::SetStrip {
        strip: MixStrip::Master,
        gain: 0.25,
        pan: 0.0,
    };
    tell(&mut parts, quieter);
    hear(&mut parts, &mut side, 4.0);
    let [short, integrated, peak] = loudness(&side);
    assert!(reads(short, -12.04), "{short}");
    assert!(reads(integrated, 0.0) && reads(peak, 0.0));

    // The next play starts anew: only what it plays counts.
    tell(&mut parts, EngineCommand::Play { from: 0 });
    hear(&mut parts, &mut side, 0.1);
    assert_eq!(loudness(&side)[1], TELEMETRY_NO_VALUE, "under 400 ms");
    hear(&mut parts, &mut side, 5.0);
    let [_, integrated, peak] = loudness(&side);
    assert!(reads(integrated, -12.04), "{integrated}");
    assert!(reads(peak, -12.04), "{peak}");
}

#[test]
fn when_no_frames_come_what_is_heard_now_goes_and_the_play_stays() {
    let mut parts = sine_engine(1000.0);
    let mut side = Side::new(Arc::default());
    side.set_reader(parts.handle.take_analysis().expect("the reader"));
    side.set_loudness(true);
    tell(&mut parts, EngineCommand::Play { from: 0 });
    hear(&mut parts, &mut side, 5.0);
    for _ in 0..STALLED_WAKES {
        side.pump();
    }
    assert!(reads(loudness(&side)[0], 0.0), "a large block on its way");
    side.pump();
    let [short, integrated, peak] = loudness(&side);
    assert_eq!(short, TELEMETRY_NO_VALUE);
    assert!(reads(integrated, 0.0) && reads(peak, 0.0));
}

#[test]
fn a_new_reader_starts_the_loudness_from_silence() {
    let mut parts = sine_engine(1000.0);
    let mut side = Side::new(Arc::default());
    side.set_loudness(true);
    side.set_reader(parts.handle.take_analysis().expect("the reader"));
    tell(&mut parts, EngineCommand::Play { from: 0 });
    hear(&mut parts, &mut side, 5.0);
    assert!(reads(loudness(&side)[1], 0.0));
    let (engine, _) = parts.handle.rebuild();
    parts.engine = engine;
    side.set_reader(parts.handle.take_analysis().expect("the new reader"));
    assert_eq!(loudness(&side), NONE);
}

#[test]
fn the_songs_loudness_for_a_reference_comes_after_three_seconds_of_a_play() {
    let mut parts = sine_engine(1000.0);
    let mut side = Side::new(Arc::default());
    side.set_reader(parts.handle.take_analysis().expect("the reader"));
    side.set_loudness(true);
    hear(&mut parts, &mut side, 4.0);
    assert_eq!(
        side.readings.song_lufs(),
        TELEMETRY_NO_VALUE,
        "not while standing still"
    );
    tell(&mut parts, EngineCommand::Play { from: 0 });
    hear(&mut parts, &mut side, 2.5);
    assert!(reads(loudness(&side)[1], 0.0));
    assert_eq!(side.readings.song_lufs(), TELEMETRY_NO_VALUE, "under 3 s");
    hear(&mut parts, &mut side, 1.0);
    assert!(reads(side.readings.song_lufs(), 0.0));
    // The next play is measured anew.
    tell(&mut parts, EngineCommand::Stop { t_us: 0 });
    hear(&mut parts, &mut side, 0.5);
    tell(&mut parts, EngineCommand::Play { from: 0 });
    hear(&mut parts, &mut side, 1.0);
    assert_eq!(side.readings.song_lufs(), TELEMETRY_NO_VALUE);
}

#[test]
fn the_bands_of_the_reference_are_worked_only_while_wanted() {
    use meloet_engine::{
        ClipRegion, ClipTable, REFERENCE_SEAT, StreamChunk, StreamWant, stream_ring,
    };
    let mut parts = sine_engine(250.0);
    let (mut writer, reader) = stream_ring(48_000);
    assert!(
        parts
            .handle
            .set_stream(REFERENCE_SEAT, Some(reader))
            .is_ok()
    );
    let whole = ClipRegion {
        start: 0,
        end: 10_000_000,
        fade_in: 0,
        fade_out: 0,
        gain: 1.0,
    };
    let table = ClipTable::new(vec![whole]).unwrap();
    assert!(
        parts
            .handle
            .set_clips(REFERENCE_SEAT, Some(table), true)
            .is_ok()
    );
    let mut wants = parts.handle.take_stream_wants().unwrap();
    let mut side = Side::new(Arc::default());
    side.set_reader(parts.handle.take_analysis().expect("the reader"));
    side.set_spectrum(true);
    assert_eq!(side.readings.reference_spectrum(), None);
    tell(
        &mut parts,
        EngineCommand::SetReference {
            on: true,
            gain: 1.0,
        },
    );
    tell(&mut parts, EngineCommand::Play { from: 0 });
    blocks(&mut parts, 1);
    // The reference: a 1 kHz sine from the song's head, as the read-ahead thread lays it.
    let mut want: Option<StreamWant> = None;
    while let Ok(w) = wants.pop() {
        if w.track == REFERENCE_SEAT as u32 {
            want = Some(w);
        }
    }
    let want = want.expect("the engine asks for the reference");
    let frames = 48_000u32;
    let samples: Vec<f32> = (0..frames)
        .flat_map(|i| {
            let at = (u64::from(i) + want.frame) as f32 / 48_000.0;
            let s = (std::f32::consts::TAU * 1000.0 * at).sin();
            [s, s]
        })
        .collect();
    let chunk = StreamChunk {
        generation: want.generation,
        first_frame: want.frame,
        frames,
    };
    assert!(writer.push(chunk, &samples));
    side.set_reference(true);
    hear(&mut parts, &mut side, 0.5);
    let bars = side.readings.reference_spectrum().expect("worked");
    assert!(bars[KHZ_BAND] >= 240, "{bars:?}");
    assert_eq!(bars.iter().max(), Some(&bars[KHZ_BAND]));
    // The song's own bars are the song's (250 Hz), not the reference's.
    let song = side.readings.spectrum();
    assert!(song[KHZ_BAND] < bars[KHZ_BAND], "{song:?}");
    side.set_reference(false);
    assert_eq!(side.readings.reference_spectrum(), None);
}

/// Halves what goes through it.
struct Half;

impl meloet_engine::Effect for Half {
    fn prepare(&mut self, _sample_rate: f32, _max_frames: usize) {}
    fn set_param(&mut self, _index: u32, _value: f32) {}
    fn process(
        &mut self,
        left: &mut [f32],
        right: &mut [f32],
        _ctx: &meloet_engine::EffectContext,
    ) {
        for s in left.iter_mut().chain(right.iter_mut()) {
            *s *= 0.5;
        }
    }
    fn reset(&mut self) {}
}

fn compare_slot(parts: &mut EngineParts, at: Option<usize>, out: bool, serial: u32) {
    tell(
        parts,
        EngineCommand::SetListenSlot {
            at: at.map(|slot| (MixStrip::Track(0), slot)),
            out,
            heard: 1.0,
            passed: 1.0,
            serial,
        },
    );
}

#[test]
fn the_compared_slot_is_measured_after_3_s_of_sound_whichever_of_the_two_is_heard() {
    let mut parts = sine_engine(1000.0);
    let half: Box<dyn meloet_engine::Effect> = Box::new(Half);
    assert!(
        (parts.handle)
            .set_effect(MixStrip::Track(0), 0, Some(half))
            .is_ok()
    );
    let mut side = Side::new(Arc::default());
    side.set_reader(parts.handle.take_analysis().expect("the reader"));
    hear(&mut parts, &mut side, 1.0);
    assert_eq!(side.readings.compare(), None, "nothing is compared");

    compare_slot(&mut parts, Some(0), false, 4);
    hear(&mut parts, &mut side, 2.5);
    assert_eq!(side.readings.compare(), None, "not yet");
    // Heard passed by from here on: measured all the same.
    compare_slot(&mut parts, Some(0), true, 4);
    hear(&mut parts, &mut side, 1.5);
    let (serial, louder) = side.readings.compare().expect("measured");
    assert_eq!(serial, 4);
    assert!((-603..=-601).contains(&louder), "{louder}");

    // Measured anew under another number: none until it has heard 3 s again.
    compare_slot(&mut parts, Some(0), true, 5);
    hear(&mut parts, &mut side, 0.5);
    assert_eq!(side.readings.compare(), None);
    hear(&mut parts, &mut side, 3.0);
    assert_eq!(side.readings.compare().map(|(s, _)| s), Some(5));

    // Nothing compared: nothing read.
    compare_slot(&mut parts, None, false, 0);
    hear(&mut parts, &mut side, 0.5);
    assert_eq!(side.readings.compare(), None);
}

/// Round 14 M5: the band of the EQ's spectrum `hz` is in.
fn eq_band_of(hz: f64) -> usize {
    let (low, high) = (EQ_SPECTRUM_LOWEST_HZ, EQ_SPECTRUM_HIGHEST_HZ);
    ((hz / low).ln() / (high / low).ln() * EQ_SPECTRUM_BANDS as f64) as usize
}

fn watch_slot(parts: &mut EngineParts, at: Option<usize>, serial: u32) {
    tell(
        parts,
        EngineCommand::SetWatchSlot {
            at: at.map(|slot| (MixStrip::Track(0), slot)),
            serial,
        },
    );
}

#[test]
fn the_watched_slot_is_read_into_the_bands_of_the_eq() {
    let mut parts = sine_engine(1000.0);
    let half: Box<dyn meloet_engine::Effect> = Box::new(Half);
    assert!(
        (parts.handle)
            .set_effect(MixStrip::Track(0), 1, Some(half))
            .is_ok()
    );
    let mut side = Side::new(Arc::default());
    side.set_reader(parts.handle.take_analysis().expect("the reader"));
    hear(&mut parts, &mut side, 0.5);
    assert_eq!(side.readings.eq_spectrum(), None, "nothing is watched");

    watch_slot(&mut parts, Some(1), 3);
    hear(&mut parts, &mut side, 0.5);
    let bars = side.readings.eq_spectrum().expect("watched");
    let band = eq_band_of(1000.0);
    // Half of full scale: 6 dB down from the top, a little less where the main lobe of the
    // sine reaches into the next band (a band is 1/9.6 octave, 75 Hz at 1 kHz).
    let want = (255.0 - 6.02 * 255.0 / 72.0_f64).round() as u8;
    assert!(
        (want - 6..=want + 1).contains(&bars[band]),
        "{} vs {want}",
        bars[band]
    );
    assert_eq!(bars.iter().max(), Some(&bars[band]));
    assert!(bars[eq_band_of(100.0)] < 100 && bars[eq_band_of(10_000.0)] < 100);

    // Another number: the bands start from silence.
    watch_slot(&mut parts, Some(1), 4);
    blocks(&mut parts, 1);
    side.pump();
    side.pump();
    assert_eq!(side.readings.eq_spectrum(), Some([0; EQ_SPECTRUM_BANDS]));

    // None watched: none.
    watch_slot(&mut parts, None, 0);
    hear(&mut parts, &mut side, 0.2);
    assert_eq!(side.readings.eq_spectrum(), None);
}

#[test]
fn the_bands_of_the_eq_fall_when_its_sound_stops_or_no_frames_come() {
    let mut parts = sine_engine(1000.0);
    let mut side = Side::new(Arc::default());
    side.set_reader(parts.handle.take_analysis().expect("the reader"));
    let half: Box<dyn meloet_engine::Effect> = Box::new(Half);
    assert!(
        (parts.handle)
            .set_effect(MixStrip::Track(0), 1, Some(half))
            .is_ok()
    );
    watch_slot(&mut parts, Some(1), 3);
    hear(&mut parts, &mut side, 0.5);
    let band = eq_band_of(1000.0);
    let bar = |side: &Side| side.readings.eq_spectrum().expect("watched")[band];
    let start = bar(&side);
    // The stream stops: after a few wakes the bars fall by the time, 30 dB a second.
    for _ in 0..STALLED_WAKES + 100 {
        side.pump();
    }
    let fallen = bar(&side);
    assert!(
        (f64::from(start) - 30.0 * 255.0 / 72.0 - f64::from(fallen)).abs() <= 2.0,
        "{start} → {fallen}"
    );
    // The sound stops: they fall by the time heard.
    hear(&mut parts, &mut side, 0.5);
    let start = bar(&side);
    assert!(parts.handle.swap_instrument(0, Box::new(Silence)).is_ok());
    hear(&mut parts, &mut side, 1.0);
    let fallen = bar(&side);
    assert!(
        f64::from(start) - f64::from(fallen) >= 25.0 * 255.0 / 72.0,
        "{start} → {fallen}"
    );
}

struct Silence;

impl Instrument for Silence {
    fn prepare(&mut self, _sample_rate: f32, _max_frames: usize) {}
    fn event(&mut self, _ev: InstrumentEvent) {}
    fn render(&mut self, left: &mut [f32], right: &mut [f32]) {
        left.fill(0.0);
        right.fill(0.0);
    }
    fn reset(&mut self) {}
}
