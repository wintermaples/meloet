//! The rules of meloet's WASAPI output and input that need no Windows: which period to ask for,
//! how much to write at a wake, when a block reaches the DAC, what counts as an underrun, how
//! the engine's stereo goes into the endpoint's mix format, and when an input's packets were
//! captured. The calls themselves are in `windows/output.rs` and `windows/input.rs`; these are
//! here so that their tests run on every OS.
//!
//! What they rest on, read on a PC with Windows 11 and IAudioClient3 (mix format float, 2
//! channels, 48 kHz; periods: default 480, fundamental 32, least 128, most 480):
//! `InitializeSharedAudioStream` at 128 frames gives a buffer of 280 frames; the audio engine
//! takes one whole period at each of its passes and sets the event; when one period is written
//! at every wake, the buffer is empty at the next wake and the device position (`IAudioClock`,
//! the frame playing through the speakers) is two periods behind what was written; it stands
//! at 0 for the first two wakes; after a late wake it reaches what was written and then
//! stands still until the frames written after it play.

use crate::engine::BlockTiming;

/// What `IAudioClient3::GetSharedModeEnginePeriod` offers for the mix format, in frames.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Periods {
    pub default: u32,
    pub fundamental: u32,
    pub min: u32,
    pub max: u32,
}

/// The period to ask for: a multiple of the fundamental period between the least and the
/// most, the largest that is not above `wish` (the buffer of the sound settings), else the
/// least. As PipeWire's `node.latency`, the wish is an upper bound the PC may go below.
pub(crate) fn choose_period(wish: u32, offered: Periods) -> u32 {
    let Periods {
        default,
        fundamental,
        min,
        max,
    } = offered;
    if fundamental == 0 || min > max {
        return default;
    }
    let lowest = min.max(1).div_ceil(fundamental) * fundamental;
    let highest = max / fundamental * fundamental;
    if lowest > highest {
        return default;
    }
    let below = wish.min(highest) / fundamental * fundamental;
    below.max(lowest)
}

/// How many frames to write at a wake with `padding` frames still in a buffer of `buffer`: one
/// whole period when less than a period waits and a period fits, else none (the wake is let
/// go). The engine takes whole periods, so every block is a period long, and a wake that comes
/// late (with the event set again behind it) does not leave an extra period in the buffer for
/// good.
pub(crate) fn frames_to_write(padding: u32, period: u32, buffer: u32) -> u32 {
    let block = period.min(buffer);
    if block == 0 || padding >= block || buffer - padding < block {
        return 0;
    }
    block
}

/// A device position read with `IAudioClock::GetPosition`: in frames (position ÷ frequency ×
/// rate), and the performance counter of the moment it was read, in microseconds of
/// [`meloet_os::clock`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Position {
    pub frames: f64,
    pub at_us: f64,
}

/// The times of the blocks of one stream, and its underruns.
///
/// A block's first frame is frame `written` of the stream (every frame given to the device
/// before it, the silence before the start too). The position is the frame playing through
/// the speakers at `at_us`, so frame `written` plays at `at_us + (written − position) ÷ rate`.
/// Nothing else is added: `GetStreamLatency` says 0 for these streams, and the position already
/// stands at the speakers; what the device adds after it (its converter) Windows does not know
/// either. That measure anchors the times: later blocks follow from it by their lengths, and it
/// takes a sixteenth of each new measure's difference, so a position read a little early or
/// late moves no recorded key; a difference over [`JUMP`] periods is taken at once.
///
/// Until the position first moves, and after an underrun until it passes the frame it stood at,
/// it says nothing of the times: a block then plays two periods after its wake (what the
/// position shows once it moves) and never before the end of the block before.
///
/// An underrun is a wake at which the device has played everything written (the position has
/// reached `written`), or at which a block plays more than [`JUMP`] periods later than the
/// anchor said (the device played silence in between).
pub(crate) struct OutClock {
    rate: f64,
    period_us: f64,
    written: u64,
    /// When frame `written` plays, as the position says; `None` while it says nothing.
    next_us: Option<f64>,
    /// The position that has to be passed before it says something again.
    hold: f64,
    /// The start and the end of the last block, as given.
    last: Option<(f64, f64)>,
    /// The start of the block [`OutClock::block`] gave last.
    given: f64,
}

/// A measure further from the anchor than this many periods moves it at once.
pub(crate) const JUMP: f64 = 0.75;
/// The share of a measure's difference that the anchor takes.
const FOLLOW: f64 = 1.0 / 16.0;

/// What [`OutClock::block`] says of the block about to be written.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Block {
    pub timing: BlockTiming,
    pub xrun: bool,
}

impl OutClock {
    pub(crate) fn new(rate: u32, period: u32) -> Self {
        let rate = f64::from(rate.max(1));
        OutClock {
            rate,
            period_us: f64::from(period.max(1)) * 1e6 / rate,
            written: 0,
            next_us: None,
            hold: 0.0,
            last: None,
            given: 0.0,
        }
    }

    /// `frames` of silence were given to the device before the start.
    pub(crate) fn silence(&mut self, frames: u32) {
        self.written += u64::from(frames);
    }

    /// The block about to be written at `now_us`, `at` being the position read at this wake
    /// (`None` when it could not be read).
    pub(crate) fn block(&mut self, now_us: u64, at: Option<Position>) -> Block {
        let now = now_us as f64;
        let written = self.written as f64;
        let mut xrun = false;
        if let Some(p) = at {
            let measured = p.at_us + (written - p.frames) * 1e6 / self.rate;
            if self.written > 0 && p.frames + 0.5 >= written {
                xrun = true;
                self.next_us = None;
                self.hold = p.frames;
            } else if p.frames > self.hold + 0.5 {
                self.next_us = Some(match self.next_us {
                    None => measured,
                    Some(next) => {
                        let off = measured - next;
                        if off.abs() > JUMP * self.period_us {
                            xrun = off > 0.0;
                            measured
                        } else {
                            next + off * FOLLOW
                        }
                    }
                });
            }
        }
        let mut playback = match (self.next_us, self.last) {
            (Some(next), _) => next,
            (None, Some((_, end))) => (now + 2.0 * self.period_us).max(end),
            (None, None) => now + 2.0 * self.period_us,
        };
        if let Some((start, _)) = self.last {
            playback = playback.max(start);
        }
        playback = playback.max(now);
        self.given = playback;
        Block {
            timing: BlockTiming {
                callback_us: now_us,
                playback_us: playback.round() as u64,
            },
            xrun,
        }
    }

    /// `frames` were written for the block [`OutClock::block`] gave last.
    pub(crate) fn wrote(&mut self, frames: u32) {
        self.written += u64::from(frames);
        let length = f64::from(frames) * 1e6 / self.rate;
        if let Some(next) = self.next_us.as_mut() {
            *next += length;
        }
        self.last = Some((self.given, self.given + length));
    }
}

/// The sample of a mix format, as meloet writes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Sample {
    F32,
    I16,
    /// Three bytes a sample.
    I24,
    /// Four bytes a sample, whether 24 or 32 of its bits count.
    I32,
}

/// What the sub-format of a `WAVEFORMATEXTENSIBLE` says the samples are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Float,
    Pcm,
    Other,
}

/// The fields of a `WAVEFORMATEX` (and of its extensible form) that meloet reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct RawFormat {
    pub tag: u16,
    pub channels: u16,
    pub rate: u32,
    pub bits: u16,
    pub block_align: u16,
    /// The sub-format when the tag is `WAVE_FORMAT_EXTENSIBLE`.
    pub kind: Kind,
}

/// The format of a shared stream: the endpoint's mix format, which the stream must use for
/// IAudioClient3's short periods (no conversion in the audio engine).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct MixFormat {
    pub rate: u32,
    pub channels: u16,
    pub sample: Sample,
    pub block_align: u16,
}

const WAVE_FORMAT_PCM: u16 = 1;
const WAVE_FORMAT_IEEE_FLOAT: u16 = 3;
const WAVE_FORMAT_EXTENSIBLE: u16 = 0xFFFE;

impl MixFormat {
    pub(crate) fn read(raw: RawFormat) -> Result<MixFormat, String> {
        let kind = match raw.tag {
            WAVE_FORMAT_PCM => Kind::Pcm,
            WAVE_FORMAT_IEEE_FLOAT => Kind::Float,
            WAVE_FORMAT_EXTENSIBLE => raw.kind,
            _ => Kind::Other,
        };
        let sample = match (kind, raw.bits) {
            (Kind::Float, 32) => Sample::F32,
            (Kind::Pcm, 16) => Sample::I16,
            (Kind::Pcm, 24) => Sample::I24,
            (Kind::Pcm, 32) => Sample::I32,
            _ => {
                return Err(format!(
                    "the output's mix format is not one meloet writes ({raw:?})"
                ));
            }
        };
        let bytes = u32::from(raw.bits / 8) * u32::from(raw.channels);
        if raw.channels == 0 || raw.rate == 0 || u32::from(raw.block_align) != bytes {
            return Err(format!("the output's mix format does not add up ({raw:?})"));
        }
        Ok(MixFormat {
            rate: raw.rate,
            channels: raw.channels,
            sample,
            block_align: raw.block_align,
        })
    }

    /// The engine's stereo f32 can be written straight into the endpoint's buffer.
    pub(crate) fn is_stereo_f32(&self) -> bool {
        self.channels == 2 && self.sample == Sample::F32
    }

    /// Writes the interleaved stereo `stereo` into `out`, a buffer of this format with as many
    /// frames: left and right on the first two channels, nothing on the others; a mono output
    /// gets their mean. Takes no memory.
    pub(crate) fn spread(&self, stereo: &[f32], out: &mut [u8]) {
        let channels = usize::from(self.channels);
        let width = usize::from(self.block_align) / channels;
        for (&[left, right], bytes) in stereo
            .as_chunks::<2>()
            .0
            .iter()
            .zip(out.chunks_exact_mut(width * channels))
        {
            for (channel, sample) in bytes.chunks_exact_mut(width).enumerate() {
                let value = match (channels, channel) {
                    (1, _) => 0.5 * (left + right),
                    (_, 0) => left,
                    (_, 1) => right,
                    _ => 0.0,
                };
                put(self.sample, value, sample);
            }
        }
    }
}

fn put(kind: Sample, value: f32, into: &mut [u8]) {
    let clamped = if value.is_nan() {
        0.0
    } else {
        value.clamp(-1.0, 1.0)
    };
    match kind {
        Sample::F32 => into.copy_from_slice(&value.to_le_bytes()),
        Sample::I16 => into.copy_from_slice(&((clamped * 32_767.0).round() as i16).to_le_bytes()),
        Sample::I24 => {
            let word = (f64::from(clamped) * 8_388_607.0).round() as i32;
            into.copy_from_slice(&word.to_le_bytes()[..3]);
        }
        Sample::I32 => {
            let word = (f64::from(clamped) * 2_147_483_647.0).round() as i32;
            into.copy_from_slice(&word.to_le_bytes());
        }
    }
}

/// The capture times of one input stream's packets, in microseconds of [`meloet_os::clock`].
///
/// `IAudioCaptureClient::GetBuffer` says when the first frame of a packet was captured, as the
/// performance counter in 100 ns. When it gives no time, or flags the time as wrong, the packet
/// follows the last one that had a time by the frames between them; before any had one, the
/// packet ends at the wake that read it.
pub(crate) struct InClock {
    rate: f64,
    /// A capture time said, and the frame of the stream it is the time of.
    anchor: Option<(f64, u64)>,
    next_frame: u64,
}

impl InClock {
    pub(crate) fn new(rate: u32) -> Self {
        InClock {
            rate: f64::from(rate.max(1)),
            anchor: None,
            next_frame: 0,
        }
    }

    /// The capture time of the first frame of the next packet, `frames` long, read at `now_us`;
    /// `qpc` and `wrong` as GetBuffer gave them.
    pub(crate) fn packet(&mut self, qpc: u64, wrong: bool, frames: u32, now_us: u64) -> u64 {
        let at = if qpc != 0 && !wrong {
            let said = qpc as f64 / 10.0;
            self.anchor = Some((said, self.next_frame));
            said
        } else if let Some((us, frame)) = self.anchor {
            us + (self.next_frame - frame) as f64 * 1e6 / self.rate
        } else {
            now_us as f64 - f64::from(frames) * 1e6 / self.rate
        };
        self.next_frame += u64::from(frames);
        at.max(0.0).round() as u64
    }
}

/// The first `kept` channels of the frames of `all` f32 channels in `bytes` (little-endian, at
/// any alignment), interleaved into `into`: as many frames as both hold. Takes no memory.
pub(crate) fn first_channels(bytes: &[u8], all: usize, kept: usize, into: &mut [f32]) {
    let width = all.max(1) * size_of::<f32>();
    for (frame, out) in bytes
        .chunks_exact(width)
        .zip(into.chunks_exact_mut(kept.max(1)))
    {
        for (sample, word) in out.iter_mut().zip(frame.as_chunks::<4>().0) {
            *sample = f32::from_le_bytes(*word);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const THIS_PC: Periods = Periods {
        default: 480,
        fundamental: 32,
        min: 128,
        max: 480,
    };

    #[test]
    fn the_period_is_the_largest_offered_one_not_above_the_wish() {
        assert_eq!(
            choose_period(64, THIS_PC),
            128,
            "below the least: the least"
        );
        assert_eq!(choose_period(128, THIS_PC), 128);
        assert_eq!(choose_period(256, THIS_PC), 256);
        assert_eq!(
            choose_period(300, THIS_PC),
            288,
            "a multiple of the fundamental"
        );
        assert_eq!(choose_period(512, THIS_PC), 480, "above the most: the most");
        assert_eq!(choose_period(1024, THIS_PC), 480);
        // The example of the documentation of GetSharedModeEnginePeriod (44.1 kHz).
        let docs = Periods {
            default: 448,
            fundamental: 4,
            min: 48,
            max: 448,
        };
        assert_eq!(choose_period(64, docs), 64);
        assert_eq!(choose_period(98, docs), 96);
        assert_eq!(choose_period(1024, docs), 448);
        assert_eq!(choose_period(16, docs), 48);
    }

    #[test]
    fn periods_that_offer_nothing_give_the_default() {
        let none = Periods {
            fundamental: 0,
            ..THIS_PC
        };
        assert_eq!(choose_period(128, none), 480);
        let crossed = Periods {
            min: 500,
            ..THIS_PC
        };
        assert_eq!(choose_period(128, crossed), 480);
        let no_multiple = Periods {
            default: 441,
            fundamental: 100,
            min: 410,
            max: 480,
        };
        assert_eq!(choose_period(1024, no_multiple), 441);
        let fixed = Periods {
            default: 480,
            fundamental: 480,
            min: 480,
            max: 480,
        };
        assert_eq!(choose_period(64, fixed), 480);
    }

    #[test]
    fn a_wake_writes_one_whole_period_or_nothing() {
        assert_eq!(frames_to_write(0, 128, 280), 128);
        assert_eq!(frames_to_write(28, 128, 280), 128);
        assert_eq!(frames_to_write(128, 128, 280), 0, "a period waits already");
        assert_eq!(frames_to_write(200, 128, 280), 0);
        assert_eq!(frames_to_write(0, 480, 1056), 480);
        assert_eq!(
            frames_to_write(0, 480, 400),
            400,
            "never more than the buffer holds"
        );
        assert_eq!(frames_to_write(100, 480, 400), 0);
        assert_eq!(frames_to_write(0, 0, 280), 0);
    }

    const RATE: f64 = 48_000.0;
    const PERIOD: f64 = 128.0;
    /// One period of the PC above, in microseconds.
    const STEP: f64 = PERIOD * 1e6 / RATE;
    const T0: f64 = 1_000_000.0;

    fn at(frames: f64, at_us: f64) -> Option<Position> {
        Some(Position { frames, at_us })
    }

    /// The device of the PC above, seen from the stream: frame `f` reaches the speakers one
    /// period after the wake that follows its writing, `late_us` later from frame `from` on
    /// (it played silence in between); `rate` is its own clock.
    struct Device {
        rate: f64,
        silence: Option<(f64, f64)>,
    }

    impl Device {
        fn plays(&self, frame: f64) -> f64 {
            let late = match self.silence {
                Some((from, late_us)) if frame >= from => late_us,
                _ => 0.0,
            };
            T0 + STEP + frame * 1e6 / self.rate + late
        }

        fn position(&self, t: f64) -> f64 {
            let plain = (t - T0 - STEP) * self.rate / 1e6;
            let heard = match self.silence {
                Some((from, late_us)) if plain > from => {
                    (plain - late_us * self.rate / 1e6).max(from)
                }
                _ => plain,
            };
            heard.max(0.0)
        }
    }

    /// Wakes `wakes` times, one period apart, and writes a period at each; the position is read
    /// `jitter(wake)` microseconds off. The largest difference between a block's time and when
    /// the device plays it from the wake `settled` on, and the underruns.
    fn run(
        device: &Device,
        wakes: usize,
        settled: usize,
        jitter: impl Fn(usize) -> f64,
    ) -> (f64, u32) {
        let mut clock = OutClock::new(RATE as u32, PERIOD as u32);
        clock.silence(PERIOD as u32);
        let mut worst = 0.0f64;
        let mut xruns = 0;
        for wake in 0..wakes {
            let now = T0 + wake as f64 * STEP;
            let read = now - 3.0;
            let position = device.position(read);
            let block = clock.block(now as u64, at(position, read + jitter(wake)));
            xruns += u32::from(block.xrun);
            assert_eq!(block.timing.callback_us, now as u64);
            assert!(block.timing.playback_us as f64 >= now.floor());
            if wake >= settled {
                let truth = device.plays(clock.written as f64);
                worst = worst.max((block.timing.playback_us as f64 - truth).abs());
            }
            clock.wrote(PERIOD as u32);
        }
        (worst, xruns)
    }

    #[test]
    fn a_block_plays_where_the_position_says() {
        let device = Device {
            rate: RATE,
            silence: None,
        };
        let (worst, xruns) = run(&device, 400, 0, |_| 0.0);
        assert_eq!(xruns, 0);
        assert!(worst < 5.0, "{worst} us off");
    }

    #[test]
    fn before_the_position_moves_a_block_plays_two_periods_after_its_wake() {
        let mut clock = OutClock::new(48_000, 128);
        clock.silence(128);
        let first = clock.block(1_000_000, at(0.0, 1_000_000.0));
        assert_eq!(first.timing.playback_us, 1_005_333);
        assert!(!first.xrun);
        clock.wrote(128);
        // The next wake comes early, before the position has moved: after the first block.
        let second = clock.block(1_001_000, at(0.0, 1_001_000.0));
        assert_eq!(second.timing.playback_us, 1_008_000);
        clock.wrote(128);
        let third = clock.block(1_006_000, None);
        assert_eq!(third.timing.playback_us, 1_011_333, "no position: the same");
        clock.wrote(128);
        // The position moves: it anchors the times.
        let fourth = clock.block(1_008_000, at(100.0, 1_008_000.0));
        let said: f64 = 1_008_000.0 + (512.0 - 100.0) * 1e6 / 48_000.0;
        assert_eq!(fourth.timing.playback_us, said.round() as u64);
    }

    #[test]
    fn a_block_never_plays_before_the_one_before_or_before_now() {
        let mut clock = OutClock::new(48_000, 128);
        clock.silence(128);
        let first = clock.block(1_000_000, at(10.0, 1_000_000.0));
        clock.wrote(128);
        // A read far off, back in time.
        let second = clock.block(1_000_010, at(250.0, 990_000.0));
        assert!(!second.xrun, "earlier is no underrun");
        assert!(second.timing.playback_us >= first.timing.playback_us);
        assert!(second.timing.playback_us >= 1_000_010);
    }

    /// Reads up to 0.3 ms early or late move the times by much less.
    #[test]
    fn a_position_read_early_or_late_moves_the_times_little() {
        let device = Device {
            rate: RATE,
            silence: None,
        };
        let noise = |wake: usize| {
            let x = (wake as u64).wrapping_mul(6_364_136_223_846_793_005) >> 33;
            (x % 601) as f64 - 300.0
        };
        let (worst, xruns) = run(&device, 2_000, 40, noise);
        assert_eq!(xruns, 0);
        assert!(worst < 120.0, "{worst} us off");
    }

    /// A device clock 100 ppm fast moves 0.5 ms in 5 s; the times follow it.
    #[test]
    fn the_times_follow_a_device_clock_a_little_off() {
        let device = Device {
            rate: RATE * (1.0 + 100e-6),
            silence: None,
        };
        let (worst, xruns) = run(&device, 2_000, 0, |_| 0.0);
        assert_eq!(xruns, 0);
        assert!(worst < 20.0, "{worst} us off");
    }

    /// The device played a period of silence while the stream was on time: the position stood
    /// still for a period and never reached what was written.
    #[test]
    fn silence_the_position_did_not_run_dry_for_is_one_underrun() {
        let device = Device {
            rate: RATE,
            silence: Some((20.0 * PERIOD, STEP)),
        };
        let (worst, xruns) = run(&device, 200, 40, |_| 0.0);
        assert_eq!(xruns, 1);
        assert!(worst < 20.0, "{worst} us off");
    }

    /// The late wake read on the PC: everything written has played, and the position stands
    /// there until the frames written after it play.
    #[test]
    fn a_late_wake_is_one_underrun() {
        let mut clock = OutClock::new(48_000, 128);
        clock.silence(128);
        let mut xruns = 0;
        let mut t = T0;
        for _ in 0..10 {
            let position = (clock.written as f64 - 256.0).max(0.0);
            let block = clock.block(t as u64, at(position, t));
            xruns += u32::from(block.xrun);
            clock.wrote(128);
            t += STEP;
        }
        assert_eq!(xruns, 0);
        // 8 ms late.
        t += 8_000.0;
        let standing = clock.written as f64;
        let late = clock.block(t as u64, at(standing, t));
        assert!(late.xrun);
        let wake = (t as u64) as f64;
        assert_eq!(late.timing.playback_us, (wake + 2.0 * STEP).round() as u64);
        clock.wrote(128);
        // The wake right after it finds a period waiting and writes nothing; the next one
        // still finds the position standing.
        t += 2_300.0;
        let next = clock.block(t as u64, at(standing, t));
        assert!(!next.xrun);
        clock.wrote(128);
        t += 2_850.0;
        let moving = clock.block(t as u64, at(standing + 10.0, t));
        assert!(!moving.xrun);
        let said = t + (clock.written as f64 - standing - 10.0) * 1e6 / 48_000.0;
        assert_eq!(moving.timing.playback_us, said.round() as u64);
        clock.wrote(128);
        let mut position = standing + 10.0;
        for _ in 0..10 {
            t += STEP;
            position += 128.0;
            let block = clock.block(t as u64, at(position, t));
            xruns += u32::from(block.xrun);
            clock.wrote(128);
        }
        assert_eq!(xruns, 0);
    }

    fn raw(tag: u16, channels: u16, bits: u16, kind: Kind) -> RawFormat {
        RawFormat {
            tag,
            channels,
            rate: 48_000,
            bits,
            block_align: channels * bits / 8,
            kind,
        }
    }

    #[test]
    fn mix_formats_are_read() {
        let float = MixFormat::read(raw(0xFFFE, 2, 32, Kind::Float)).unwrap();
        assert_eq!(float.sample, Sample::F32);
        assert!(float.is_stereo_f32());
        assert_eq!(
            MixFormat::read(raw(3, 6, 32, Kind::Other)).unwrap().sample,
            Sample::F32
        );
        assert_eq!(
            MixFormat::read(raw(1, 2, 16, Kind::Other)).unwrap().sample,
            Sample::I16
        );
        let pcm24 = MixFormat::read(raw(0xFFFE, 2, 24, Kind::Pcm)).unwrap();
        assert_eq!(pcm24.sample, Sample::I24);
        assert!(!pcm24.is_stereo_f32());
        assert_eq!(
            MixFormat::read(raw(0xFFFE, 8, 32, Kind::Pcm))
                .unwrap()
                .sample,
            Sample::I32
        );
        assert!(MixFormat::read(raw(0xFFFE, 2, 32, Kind::Other)).is_err());
        assert!(MixFormat::read(raw(0xFFFE, 2, 64, Kind::Float)).is_err());
        assert!(MixFormat::read(raw(0x55, 2, 16, Kind::Other)).is_err());
        let mut odd = raw(1, 2, 16, Kind::Other);
        odd.block_align = 6;
        assert!(MixFormat::read(odd).is_err());
        assert!(MixFormat::read(raw(1, 0, 16, Kind::Other)).is_err());
    }

    #[test]
    fn stereo_goes_to_the_first_two_channels() {
        let format = MixFormat::read(raw(0xFFFE, 4, 32, Kind::Float)).unwrap();
        let stereo = [0.5f32, -0.25, 1.0, 0.0];
        let mut out = [0xAAu8; 2 * 4 * 4];
        format.spread(&stereo, &mut out);
        let read: Vec<f32> = out
            .as_chunks::<4>()
            .0
            .iter()
            .map(|b| f32::from_le_bytes(*b))
            .collect();
        assert_eq!(read, [0.5, -0.25, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0]);
    }

    #[test]
    fn integers_and_mono_are_written_in_their_width() {
        let mono16 = MixFormat::read(raw(1, 1, 16, Kind::Other)).unwrap();
        let mut out = [0u8; 4];
        mono16.spread(&[1.0, 0.0, -2.0, -2.0], &mut out);
        assert_eq!(i16::from_le_bytes([out[0], out[1]]), 16_384);
        assert_eq!(i16::from_le_bytes([out[2], out[3]]), -32_767, "clamped");

        let pcm24 = MixFormat::read(raw(0xFFFE, 2, 24, Kind::Pcm)).unwrap();
        let mut out = [0u8; 6];
        pcm24.spread(&[1.0, f32::NAN], &mut out);
        assert_eq!(&out[..3], &[0xFF, 0xFF, 0x7F]);
        assert_eq!(&out[3..], &[0, 0, 0], "a NaN is silence");

        let pcm32 = MixFormat::read(raw(0xFFFE, 2, 32, Kind::Pcm)).unwrap();
        let mut out = [0u8; 8];
        pcm32.spread(&[-1.0, 0.5], &mut out);
        assert_eq!(
            i32::from_le_bytes([out[0], out[1], out[2], out[3]]),
            -2_147_483_647
        );
        assert_eq!(
            i32::from_le_bytes([out[4], out[5], out[6], out[7]]),
            1_073_741_824
        );
    }

    #[test]
    fn a_packet_is_captured_when_getbuffer_says_or_follows_the_last_one_that_said() {
        let mut clock = InClock::new(48_000);
        // No time yet: the packet ends at the wake.
        assert_eq!(clock.packet(0, false, 480, 1_010_000), 1_000_000);
        // 100 ns of the performance counter.
        assert_eq!(clock.packet(10_100_000, false, 480, 1_020_500), 1_010_000);
        // A time flagged as wrong, then none: 480 frames after the last that was said, each.
        assert_eq!(clock.packet(99, true, 480, 1_030_700), 1_020_000);
        assert_eq!(clock.packet(0, false, 240, 1_040_000), 1_030_000);
        assert_eq!(clock.packet(10_350_000, false, 480, 1_050_000), 1_035_000);
        assert_eq!(clock.packet(0, false, 480, 1_060_000), 1_045_000);
    }

    #[test]
    fn the_first_channels_are_taken_from_samples_at_any_alignment() {
        let frames = [[1.0f32, 2.0, 3.0], [4.0, 5.0, 6.0]];
        let mut bytes = vec![0xEEu8];
        for sample in frames.as_flattened() {
            bytes.extend_from_slice(&sample.to_le_bytes());
        }
        let mut into = [0.0f32; 4];
        first_channels(&bytes[1..], 3, 2, &mut into);
        assert_eq!(into, [1.0, 2.0, 4.0, 5.0]);
        let mut all = [0.0f32; 6];
        first_channels(&bytes[1..], 3, 3, &mut all);
        assert_eq!(all, [1.0, 2.0, 3.0, 4.0, 5.0, 6.0]);
        let mut one = [9.0f32; 3];
        first_channels(&bytes[1..], 3, 1, &mut one[..2]);
        assert_eq!(one, [1.0, 4.0, 9.0], "no more frames than both hold");
    }
}
