//! The boundary every plugin format sits behind, in two halves by thread:
//!
//! - [`Processor`] lives on the audio thread of this process (`crate::rt`).
//! - [`Controller`] lives on the main thread (`crate::control`), with the plugin's window.
//!
//! Nothing of a format (COM pointers, lilv types) shows outside its module. Parameter values
//! are 0..=1 here; a format maps them to the plugin's own ranges.
//!
//! How a parameter change travels: from meloet's audio thread it arrives in the block's
//! events. From the main thread (`Controller::set_param`, asked for over the socket),
//! `crate::control` also hands it to the audio thread, which puts it into the next block's
//! events. So a `Processor` learns of every change through [`ProcessBlock::events`] and of
//! nothing else, and a `Controller` never has to reach its `Processor` itself.

#[cfg(any(test, feature = "dev-hooks"))]
pub mod fake;
pub mod outputs;
pub mod vst3;

/// LV2 is read on Linux only; elsewhere it answers that it is not supported.
pub use crate::os::lv2;

use std::path::{Path, PathBuf};
use std::sync::atomic::{
    AtomicU8, AtomicU32, AtomicU64, Ordering::Acquire, Ordering::Relaxed, Ordering::Release,
    Ordering::SeqCst,
};
use std::time::{Duration, Instant};

use meloet_os::clock::monotonic_ns;
use meloet_plugin::ipc::{FromPlugin, ToPlugin, Transport};
use meloet_plugin::wire::{KeyName, LoadedPlugin, OutputSettings, ParamInfo, ParamNow, PresetInfo};
use meloet_plugin::{PluginFormat, PluginKey, PluginRole};

use outputs::Outputs;

/// What a plugin is made ready for.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Activation {
    pub sample_rate: f64,
    /// No block is longer than this.
    pub max_frames: usize,
    /// For an export: the blocks come as fast as the plugin answers them, not as time
    /// passes (VST3 `kOffline`, LV2 `lv2:freeWheeling`).
    pub offline: bool,
    /// On a track or in an insert slot: which outputs are heard, and whether they are
    /// output sets, follow this, not what the plugin says it is.
    pub role: PluginRole,
}

/// Keeps the audio thread and the main thread out of a plugin at the same time, for the calls
/// a format does not allow together with `run` (LV2 `restore`, VST3 `setActive`), and for
/// putting a state back ([`Door`]). The audio thread never waits here: while the main thread
/// is inside, its block goes without the plugin.
#[derive(Default)]
pub struct Gate(AtomicU8);

const GATE_FREE: u8 = 0;
const GATE_AUDIO: u8 = 1;
const GATE_MAIN: u8 = 2;

impl Gate {
    /// On the audio thread. False while the main thread is inside; then the plugin must not
    /// be touched this block. After true, [`Gate::leave`].
    pub fn enter(&self) -> bool {
        self.0
            .compare_exchange(GATE_FREE, GATE_AUDIO, SeqCst, SeqCst)
            .is_ok()
    }

    pub fn leave(&self) {
        self.0.store(GATE_FREE, SeqCst);
    }

    /// On the main thread: waits for the audio thread to come out of the plugin, for `within`
    /// at most (it may be stuck inside a plugin that hangs).
    pub fn claim(&self, within: Duration) -> Option<Claim<'_>> {
        let until = Instant::now() + within;
        loop {
            if let Some(claim) = self.try_claim() {
                return Some(claim);
            }
            if Instant::now() > until {
                return None;
            }
            std::thread::sleep(Duration::from_micros(100));
        }
    }

    /// On the main thread: inside at once, or `None`.
    pub fn try_claim(&self) -> Option<Claim<'_>> {
        // A `Claim` lets the gate go when dropped: made only once the gate is taken.
        match (self.0).compare_exchange(GATE_FREE, GATE_MAIN, SeqCst, SeqCst) {
            Ok(_) => Some(Claim(self)),
            Err(_) => None,
        }
    }
}

pub struct Claim<'a>(&'a Gate);

impl Drop for Claim<'_> {
    fn drop(&mut self) {
        self.0.0.store(GATE_FREE, SeqCst);
    }
}

/// How long the main thread waits at a [`Gate`].
pub const GATE_WAIT: Duration = Duration::from_secs(2);

/// A plugin's [`Gate`], with the polite way through it for the calls that change the plugin's
/// sound at once (putting a state back): the main thread asks ([`Door::hold`]); the audio
/// thread fades the plugin's sound out ([`Fade`]) and then stays out; the main thread takes the
/// gate then; when it lets go, the plugin comes back in by a fade.
pub struct Door {
    pub gate: Gate,
    /// The number of the main thread's ask to have the plugin to itself; 0 for none.
    wanted: AtomicU32,
    /// The ask the audio thread has faded the plugin's sound out for. It stays out of the gate
    /// until the ask ends.
    stepped_aside: AtomicU32,
    asks: AtomicU32,
    /// When the audio thread last came for a block (`monotonic_ns`); 0 before the first.
    came_ns: AtomicU64,
    /// No block for this long: the audio thread is not running the plugin now.
    idle_ns: u64,
}

impl Door {
    pub fn new(activation: &Activation) -> Door {
        Door {
            // Two of the longest blocks, and a little more.
            idle_ns: (2e9 * activation.max_frames as f64 / activation.sample_rate) as u64
                + 20_000_000,
            ..Door::default()
        }
    }

    /// On the main thread: the plugin to itself, as inside the gate, once the audio thread
    /// has faded its sound out and stays out, or runs no blocks. `None` when that did not
    /// happen within `GATE_WAIT` (a block stuck in the plugin): the sound goes on.
    pub fn hold(&self) -> Option<Hold<'_>> {
        let ask = self.asks.fetch_add(1, Relaxed).wrapping_add(1).max(1);
        self.wanted.store(ask, SeqCst);
        let until = Instant::now() + GATE_WAIT;
        let ready = || {
            let came = self.came_ns.load(SeqCst);
            let idle = came == 0 || monotonic_ns().saturating_sub(came) > self.idle_ns;
            idle || self.stepped_aside.load(SeqCst) == ask
        };
        loop {
            if ready()
                && let Some(claim) = self.gate.try_claim()
            {
                // Asked again with the gate taken: the end of the block that let it go last is
                // seen now, and a long block is not taken for no block.
                if ready() {
                    return Some(Hold {
                        wanted: &self.wanted,
                        _claim: claim,
                    });
                }
                drop(claim);
            }
            if Instant::now() > until {
                self.wanted.store(0, SeqCst);
                return None;
            }
            std::thread::sleep(Duration::from_micros(100));
        }
    }
}

/// For a plugin no blocks are run for (a probe): every hold is at once.
impl Default for Door {
    fn default() -> Door {
        Door {
            gate: Gate::default(),
            wanted: AtomicU32::new(0),
            stepped_aside: AtomicU32::new(0),
            asks: AtomicU32::new(0),
            came_ns: AtomicU64::new(0),
            idle_ns: 0,
        }
    }
}

/// [`Door::hold`]: the audio thread comes back in, by a fade, when it is dropped.
pub struct Hold<'a> {
    wanted: &'a AtomicU32,
    _claim: Claim<'a>,
}

impl Drop for Hold<'_> {
    fn drop(&mut self) {
        self.wanted.store(0, SeqCst);
    }
}

/// How long the plugin's sound takes to go to that of a block passed round it, and back.
const FADE_S: f64 = 0.010;

/// The audio thread's side of a [`Door`]: the plugin's share of the sound, against that of a
/// block passed round it (silence for an instrument, the input for an effect); it moves by a
/// step a frame.
pub struct Fade {
    share: f32,
    step: f32,
    /// The main thread's ask as the block began.
    wanted: u32,
}

impl Fade {
    pub fn new(sample_rate: f64) -> Fade {
        Fade::over((sample_rate * FADE_S).round() as usize)
    }

    fn over(frames: usize) -> Fade {
        Fade {
            share: 1.0,
            step: 1.0 / frames.max(1) as f32,
            wanted: 0,
        }
    }

    /// The plugin is not heard: a block may go round it with no step in the sound.
    fn is_out(&self) -> bool {
        self.share == 0.0
    }

    /// First in a block. True: the plugin may be run in it, inside the gate; then
    /// [`Fade::mix`] or [`Fade::cut`], and [`Fade::leave`]. False: the block goes round the
    /// plugin ([`Fade::passed`]).
    pub fn enter(&mut self, door: &Door) -> bool {
        door.came_ns.store(monotonic_ns(), Relaxed);
        self.wanted = door.wanted.load(Acquire);
        !(self.wanted != 0 && self.is_out()) && door.gate.enter()
    }

    /// A block went round the plugin, also one that never came to [`Fade::enter`]: the next
    /// one the plugin is heard in starts from nothing.
    pub fn passed(&mut self, door: &Door) {
        door.came_ns.store(monotonic_ns(), Relaxed);
        self.wanted = door.wanted.load(Acquire);
        self.cut();
        if self.wanted != 0 {
            door.stepped_aside.store(self.wanted, Release);
        }
    }

    /// The plugin's sound is not heard in this block after all.
    pub fn cut(&mut self) {
        self.share = 0.0;
    }

    /// `outputs` hold the plugin's sound, `inputs` that of a block passed round it: mixes
    /// them, the plugin's share moving toward nothing while the main thread asks, else toward
    /// all.
    pub fn mix(&mut self, outputs: &mut [&mut [f32]; 2], inputs: [&[f32]; 2]) {
        self.blend(self.wanted == 0, outputs, inputs);
    }

    fn blend(&mut self, up: bool, outputs: &mut [&mut [f32]; 2], inputs: [&[f32]; 2]) {
        if self.share == if up { 1.0 } else { 0.0 } {
            return;
        }
        let mut share = self.share;
        for (output, input) in outputs.iter_mut().zip(inputs) {
            share = self.share;
            for (out, &passed) in output.iter_mut().zip(input) {
                share = if up {
                    (share + self.step).min(1.0)
                } else {
                    (share - self.step).max(0.0)
                };
                *out = if share > 0.0 {
                    passed + (*out - passed) * share
                } else {
                    passed
                };
            }
        }
        self.share = share;
    }

    /// Last in a block [`Fade::enter`] let into the plugin.
    pub fn leave(&mut self, door: &Door) {
        // A long block is not taken for one that never came.
        door.came_ns.store(monotonic_ns(), Relaxed);
        door.gate.leave();
        if self.wanted != 0 && self.is_out() {
            door.stepped_aside.store(self.wanted, Release);
        }
    }
}

/// What a plugin did by itself, as its controller tells it on the main thread
/// ([`Controller::poll`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Said {
    /// The last number of these three: when the plugin said it ([`now_us`]).
    ParamBegin(u32, u64),
    /// Goes to meloet and to the plugin's own processor.
    ParamChanged(u32, f64, u64),
    ParamEnd(u32, u64),
    /// The plugin loaded a program or a preset by itself (VST3 `kParamValuesChanged`,
    /// `kParamTitlesChanged`): a change the person made in its window.
    Preset,
    Latency(u32),
    /// Any parameter may have another value now.
    ParamsChanged,
    /// The plugin wants its window to have this size.
    Resized(u32, u32),
    /// The plugin closed its window by itself.
    Closed,
    /// [`Controller::key_names`] gives other names than before: a state was put back, or the
    /// plugin renamed its keys by itself.
    KeyNames,
}

/// A plugin's window, just put into the X11 window it was given.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Opened {
    /// The size the plugin wants; `None` when it does not say (then the size of the window
    /// it made inside is taken).
    pub size: Option<(u32, u32)>,
    /// The person may give the window another size ([`Controller::resize_editor`]).
    pub resizable: bool,
}

/// What a typed text stands for.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Read {
    /// 0..=1.
    pub value: f64,
    /// Whether the text named a value outside the range; `None` when the format cannot
    /// tell.
    pub clamped: Option<bool>,
}

/// What a processor tells meloet during a block. Holds a fixed number of events; more are
/// dropped.
pub struct EventSink {
    events: Vec<FromPlugin>,
}

impl EventSink {
    pub fn with_capacity(capacity: usize) -> EventSink {
        EventSink {
            events: Vec::with_capacity(capacity),
        }
    }

    /// False when it is full.
    pub fn push(&mut self, event: FromPlugin) -> bool {
        let fits = self.events.len() < self.events.capacity();
        if fits {
            self.events.push(event);
        }
        fits
    }

    pub fn events(&self) -> &[FromPlugin] {
        &self.events
    }

    pub fn clear(&mut self) {
        self.events.clear();
    }
}

/// One block. All four slices have the block's length, 1..=`Activation::max_frames`.
pub struct ProcessBlock<'a> {
    /// Left and right. Silence for an instrument.
    pub inputs: [&'a [f32]; 2],
    /// Left and right, to be overwritten completely.
    pub outputs: [&'a mut [f32]; 2],
    /// In the order they were sent; each one's frame is inside the block.
    pub events: &'a [ToPlugin],
    pub transport: &'a Transport,
    pub sink: &'a mut EventSink,
}

/// The half of a plugin on the audio thread. `process` and `reset` must not allocate, lock or
/// block. It is dropped on the main thread.
pub trait Processor: Send {
    /// False when the plugin was not run (its [`Gate`] was taken): the block's events are
    /// handed to it again with the next block.
    fn process(&mut self, block: &mut ProcessBlock<'_>) -> bool;
    /// Silence at once; parameters stay.
    fn reset(&mut self);
    /// The plugin's delay in frames, as of the last `process`. `crate::rt` tells meloet when
    /// it changes.
    fn latency(&self) -> u32 {
        0
    }
    /// Its output sets, which the main thread changes while no block runs at the plugin;
    /// `None` when the format makes none.
    fn outputs(&mut self) -> Option<&mut Outputs> {
        None
    }
}

/// What a plugin whose format has no presets meloet reads answers about them.
const NO_PRESETS: &str = "meloet reads no presets of this plugin's format";

/// The half of a plugin on the main thread.
pub trait Controller {
    /// Every parameter a person can move, with its value now.
    fn params(&mut self) -> Vec<ParamInfo>;
    /// The value now and the text the plugin shows for it; `None` for a parameter it does
    /// not have.
    fn param(&mut self, id: u32) -> Option<ParamNow>;
    /// The text the plugin shows for a value, 0..=1.
    fn text(&mut self, id: u32, value: f64) -> Option<String>;
    /// The value a typed text stands for; `None` when it cannot be read.
    fn read_text(&mut self, id: u32, text: &str) -> Option<Read>;
    fn set_param(&mut self, id: u32, value: f64);
    fn save_state(&mut self) -> Result<Vec<u8>, String>;
    fn load_state(&mut self, state: &[u8]) -> Result<(), String>;
    /// The names the plugin gives its keys as last read, lowest key first; `None` when it has
    /// no way to name them. Read at load and when they may have changed, never here: this must
    /// not reach into a plugin that may be running.
    fn key_names(&mut self) -> Option<Vec<KeyName>> {
        None
    }
    /// The presets the plugin's format lists for it, with those of the preset bundles
    /// `bundles` (LV2).
    fn presets(&mut self, _bundles: &[PathBuf]) -> Result<Vec<PresetInfo>, String> {
        Err(NO_PRESETS.into())
    }
    /// The state of one of [`Controller::presets`], as `save_state` would give it with the
    /// preset loaded, made without changing the plugin.
    fn preset_state(&mut self, _uri: &str, _bundles: &[PathBuf]) -> Result<Vec<u8>, String> {
        Err(NO_PRESETS.into())
    }
    /// Writes the plugin's state now as a preset named `label`, described in `file` of the
    /// bundle folder `dir`; the preset as [`Controller::presets`] lists it.
    fn save_preset(
        &mut self,
        _dir: &Path,
        _file: &str,
        _label: &str,
    ) -> Result<PresetInfo, String> {
        Err(NO_PRESETS.into())
    }
    /// Puts the plugin's window into the X11 window `parent`.
    fn open_editor(&mut self, parent: u32) -> Result<Opened, String>;
    /// Takes the plugin's window out again. Before `parent` goes.
    fn close_editor(&mut self);
    /// The person gave the window this size; what the plugin makes of it.
    fn resize_editor(&mut self, width: u32, height: u32) -> (u32, u32) {
        (width, height)
    }
    /// The person left the plugin's window: what they changed there may not all have been
    /// told.
    fn editor_left(&mut self) {}
    /// Called about 60 times a second on the main thread while a window is open.
    fn idle(&mut self);
    /// Called on the main thread many times a second and after every request: the plugin's
    /// housekeeping outside its window, and what it did by itself since the last call.
    fn poll(&mut self, said: &mut Vec<Said>);
    /// The person's settings of the output sets, before the processor's gains take them
    /// ([`Outputs::set`]): what the format does for them besides (VST3 switches buses on).
    fn set_outputs(&mut self, _settings: &OutputSettings) -> Result<(), String> {
        Ok(())
    }
}

/// CLOCK_MONOTONIC in microseconds: the clock of meloet's engine, so meloet can place what
/// the person did in a window in the song (docs/architecture.md 21-9).
pub fn now_us() -> u64 {
    meloet_os::clock::monotonic_ns() / 1000
}

/// A text as a person types it, with the digits, signs and point of the wide Japanese forms
/// ("３０", "－１２．５") made the plain ones plugins read.
pub fn half_width(text: &str) -> String {
    (text.chars())
        .map(|c| match c {
            '０'..='９' => char::from_digit(c as u32 - '０' as u32, 10).unwrap_or(c),
            '−' | '－' => '-',
            '＋' => '+',
            '．' => '.',
            c => c,
        })
        .collect()
}

/// A name as JUCE gives the parameters it makes only to take a keyboard's knobs:
/// "MIDI CC 0|0" to "MIDI CC 15|129" (channel, then controller).
pub fn named_midi_cc(name: &str) -> bool {
    let digits = |text: &str| !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit());
    (name.trim().strip_prefix("MIDI CC "))
        .and_then(|rest| rest.split_once('|'))
        .is_some_and(|(channel, number)| digits(channel) && digits(number))
}

/// The number a text starts with.
pub fn leading_number(text: &str) -> Option<f64> {
    number_and_rest(text).map(|(number, _)| number)
}

/// The number a text starts with ("-12.5 dB", "+3", "−inf dB") and what follows it.
pub fn number_and_rest(text: &str) -> Option<(f64, &str)> {
    let text = text.trim_start();
    let (sign, rest) = match text.chars().next()? {
        '-' | '−' => (-1.0, &text[text.chars().next()?.len_utf8()..]),
        '+' => (1.0, &text[1..]),
        _ => (1.0, text),
    };
    let rest = rest.trim_start();
    let endless = match rest.get(..3) {
        Some(inf) if inf.eq_ignore_ascii_case("inf") => Some(&rest[3..]),
        _ => rest.strip_prefix('∞'),
    };
    if let Some(after) = endless {
        return Some((sign * f64::INFINITY, after));
    }
    let end = rest
        .char_indices()
        .find(|(_, c)| !(c.is_ascii_digit() || *c == '.'))
        .map_or(rest.len(), |(at, _)| at);
    let number = rest[..end].parse::<f64>().ok()?;
    Some((sign * number, &rest[end..]))
}

/// A plugin a bundle says it holds, before it is read. `id` is what its `PluginKey::id` will
/// be and what `--skip` names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    pub id: String,
    pub name: Option<String>,
}

pub struct Loaded {
    pub plugin: LoadedPlugin,
    pub controller: Box<dyn Controller>,
    pub processor: Box<dyn Processor>,
}

/// Loads the plugin and makes it ready to run. On the main thread. A format that must know
/// the settings of the output sets before the plugin runs (VST3) reads `outputs`; the
/// processor's gains are still to be set.
pub fn load(
    key: &PluginKey,
    bundle: &Path,
    activation: Activation,
    outputs: &OutputSettings,
) -> Result<Loaded, String> {
    #[cfg(any(test, feature = "dev-hooks"))]
    if let Some(loaded) = fake::load(key, activation) {
        return loaded;
    }
    match key.format() {
        PluginFormat::Vst3 => vst3::load(key, bundle, activation, outputs),
        PluginFormat::Lv2 => lv2::load(key, bundle, activation),
    }
}

/// Whether a typed text names a value past the end of the range its value was put at, as far
/// as the numbers in the texts tell. For the formats that cannot say it themselves.
pub fn past_the_end(typed: &str, value: f64, low: Option<&str>, high: Option<&str>) -> bool {
    let number = |text: Option<&str>| text.and_then(leading_number);
    let (Some(typed), Some(low), Some(high)) = (leading_number(typed), number(low), number(high))
    else {
        return false;
    };
    // One end may be without bound ("-inf dB"); the other is still an end.
    let span = high - low;
    if span.is_nan() || span == 0.0 {
        return false;
    }
    let slack = if span.is_finite() {
        span.abs() * 1e-6
    } else {
        1e-9
    };
    if value >= 1.0 {
        (typed - high) * span.signum() > slack
    } else if value <= 0.0 {
        (low - typed) * span.signum() > slack
    } else {
        false
    }
}

/// What a typed text stands for, where the plugin's own reading cannot be relied on: JUCE's
/// VST3 plugins answer every text, with an end of the range (not always the near one) for
/// what they could not read or what lies outside. `answer` is the plugin's reading, `low`
/// and `high` the texts it shows at the ends, `shown` the text it shows for a value.
pub fn judge_typed(
    typed: &str,
    answer: Option<f64>,
    low: Option<&str>,
    high: Option<&str>,
    shown: impl FnOnce(f64) -> Option<String>,
) -> Option<Read> {
    let typed = typed.trim();
    let answer = answer.filter(|answer| answer.is_finite());
    let Some((number, unit)) = number_and_rest(typed) else {
        // Without a number, only a text the plugin itself shows for what it read.
        let value = answer?.clamp(0.0, 1.0);
        let same = shown(value).is_some_and(|text| text.trim().eq_ignore_ascii_case(typed));
        return same.then_some(Read {
            value,
            clamped: Some(false),
        });
    };
    // A number in the unit of the ends is past an end whatever the plugin made of it.
    if let (Some((low_number, low_unit)), Some((high_number, high_unit))) = (
        low.and_then(number_and_rest),
        high.and_then(number_and_rest),
    ) {
        let unit = unit.trim();
        let known = unit.is_empty()
            || [low_unit, high_unit]
                .iter()
                .any(|end| end.trim().eq_ignore_ascii_case(unit));
        let span = high_number - low_number;
        if known && !span.is_nan() && span != 0.0 {
            let slack = if span.is_finite() {
                span.abs() * 1e-6
            } else {
                1e-9
            };
            let past = |value| Read {
                value,
                clamped: Some(true),
            };
            if (number - high_number) * span.signum() > slack {
                return Some(past(1.0));
            }
            if (low_number - number) * span.signum() > slack {
                return Some(past(0.0));
            }
        }
    }
    let answer = answer?;
    let value = answer.clamp(0.0, 1.0);
    let outside = !(-1e-9..=1.0 + 1e-9).contains(&answer);
    Some(Read {
        value,
        clamped: Some(outside || past_the_end(typed, value, low, high)),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A plugin that gives 1.0 where a block passed round it gives 0.0: out and back in blocks
    /// of all lengths, the sound moves by one step a frame at most, and nothing allocates.
    #[test]
    fn the_sound_moves_by_a_step_a_frame_between_the_plugin_and_a_passed_block() {
        const FRAMES: usize = 480;
        let mut fade = Fade::over(FRAMES);
        let passed = [0.0f32; 256];
        let mut heard = Vec::with_capacity(8 * FRAMES);
        let before = crate::rtcheck::count();
        let mut length = 1;
        for up in [false, true] {
            let mut frames = 0;
            while if up { fade.share < 1.0 } else { !fade.is_out() } {
                length = length % 211 + 37;
                let (mut left, mut right) = ([1.0f32; 256], [1.0f32; 256]);
                {
                    let _audio = crate::rtcheck::enter();
                    let mut outputs = [&mut left[..length], &mut right[..length]];
                    fade.blend(up, &mut outputs, [&passed[..length], &passed[..length]]);
                }
                assert_eq!(left[..length], right[..length]);
                heard.extend_from_slice(&left[..length]);
                frames += length;
                assert!(frames < 2 * FRAMES, "never got there");
            }
            assert!(frames >= FRAMES - 1, "{frames}");
            if !up {
                assert!(fade.is_out() && heard.last() == Some(&0.0));
            }
        }
        assert_eq!(heard.last(), Some(&1.0));
        let step = 1.0 / FRAMES as f32;
        let jump = (heard.windows(2)).fold(1.0 - heard[0], |most, w| most.max((w[1] - w[0]).abs()));
        assert!(jump <= step * 1.001, "{jump} against {step}");
        assert_eq!(
            crate::rtcheck::count(),
            before,
            "allocated on the audio thread"
        );
    }

    #[test]
    fn wide_digits_are_made_plain() {
        assert_eq!(half_width("３０"), "30");
        assert_eq!(half_width("－１２．５ dB"), "-12.5 dB");
        assert_eq!(half_width("−３"), "-3");
        assert_eq!(half_width("＋７"), "+7");
        assert_eq!(half_width("Hall"), "Hall");
        assert_eq!(leading_number(&half_width("３０")), Some(30.0));
    }

    /// A plugin as Surge XT's VST3 is: it answers every text.
    #[test]
    fn typed_texts_a_plugin_answers_whatever_they_are() {
        let ends = (Some("-48.00 dB"), Some("0.00 dB"));
        let shown = |value: f64| Some(format!("{:.2} dB", -48.0 + 48.0 * value));
        let judge =
            |typed: &str, answer: f64| judge_typed(typed, Some(answer), ends.0, ends.1, shown);
        let read = |value, clamped| {
            Some(Read {
                value,
                clamped: Some(clamped),
            })
        };
        // Above the range, which the plugin put at the low end.
        assert_eq!(judge("3 dB", 0.0), read(1.0, true));
        assert_eq!(judge("99999999", 0.0), read(1.0, true));
        assert_eq!(judge("3db", 0.0), read(1.0, true));
        assert_eq!(judge("-99999999", 0.0), read(0.0, true));
        // Inside the range the plugin is believed.
        assert_eq!(judge("-6", 0.875), read(0.875, false));
        assert_eq!(judge("-6 dB", 0.875), read(0.875, false));
        assert_eq!(judge("0", 1.0), read(1.0, false));
        assert_eq!(judge("-48", 0.0), read(0.0, false));
        // No number: unreadable, whatever the plugin answered.
        assert_eq!(judge("???", 1.0), None);
        assert_eq!(judge("abc", 0.3), None);
        assert_eq!(judge("", 1.0), None);
        // A unit of another kind is the plugin's to read.
        assert_eq!(judge("2 kHz", 0.5), read(0.5, false));
        // The plugin could not read a number inside the range.
        assert_eq!(judge_typed("-6", None, ends.0, ends.1, shown), None);
        // The plugin could not read a number past the end: it is past the end all the same.
        assert_eq!(
            judge_typed("7", None, ends.0, ends.1, shown),
            read(1.0, true)
        );
    }

    #[test]
    fn typed_names_are_what_the_plugin_shows() {
        let shown = |value: f64| Some(if value >= 0.5 { "Hall" } else { "Room" }.to_string());
        let judge = |typed: &str, answer: f64| {
            judge_typed(typed, Some(answer), Some("Room"), Some("Hall"), shown)
        };
        assert_eq!(judge("hall", 1.0).map(|read| read.value), Some(1.0));
        assert_eq!(judge("Plate", 0.0), None);
        // A number where the ends show none: the plugin's answer, as it gave it.
        assert_eq!(judge("1", 1.0).map(|read| read.value), Some(1.0));
        assert_eq!(judge("5", 1.5).and_then(|read| read.clamped), Some(true));
        // An end without a bound.
        let ends = (Some("-inf dB"), Some("6.00 dB"));
        let shown = |_| Some("-inf dB".to_string());
        assert_eq!(
            judge_typed("-inf", Some(0.0), ends.0, ends.1, shown).map(|read| read.value),
            Some(0.0)
        );
        assert_eq!(
            judge_typed("12", Some(0.0), ends.0, ends.1, shown),
            Some(Read {
                value: 1.0,
                clamped: Some(true)
            })
        );
    }

    #[test]
    fn names_of_parameters_that_only_take_a_keyboards_knobs() {
        for name in ["MIDI CC 0|0", "MIDI CC 15|129", " MIDI CC 3|74 "] {
            assert!(named_midi_cc(name), "{name}");
        }
        for name in [
            "MIDI CC",
            "MIDI CC 3",
            "MIDI CC 3|",
            "MIDI CC |4",
            "MIDI CC a|4",
            "MIDI CC 3|4 Depth",
            "Midi CC 3|4",
            "CC 3|4",
            "Global Volume",
        ] {
            assert!(!named_midi_cc(name), "{name}");
        }
    }

    #[test]
    fn numbers_at_the_start_of_texts() {
        assert_eq!(leading_number("523.25 Hz"), Some(523.25));
        assert_eq!(leading_number(" -12.5 dB"), Some(-12.5));
        assert_eq!(leading_number("−3 st"), Some(-3.0));
        assert_eq!(leading_number("+7"), Some(7.0));
        assert_eq!(leading_number("-inf dB"), Some(f64::NEG_INFINITY));
        assert_eq!(leading_number("Hall"), None);
        assert_eq!(leading_number(""), None);
    }

    #[test]
    fn a_typed_value_past_the_end_is_seen_from_the_texts() {
        let ends = (Some("0.00 %"), Some("100.00 %"));
        assert!(past_the_end("150", 1.0, ends.0, ends.1));
        assert!(past_the_end("-5 %", 0.0, ends.0, ends.1));
        assert!(!past_the_end("100", 1.0, ends.0, ends.1));
        assert!(!past_the_end("0", 0.0, ends.0, ends.1));
        assert!(!past_the_end("50", 0.5, ends.0, ends.1));
        // A range that runs downward.
        assert!(!past_the_end("30", 1.0, Some("20 dB"), Some("-60 dB")));
        assert!(past_the_end("-70", 1.0, Some("20 dB"), Some("-60 dB")));
        assert!(past_the_end("30", 0.0, Some("20 dB"), Some("-60 dB")));
        // Texts without numbers say nothing.
        assert!(!past_the_end("Hall", 1.0, Some("Room"), Some("Hall")));
        assert!(!past_the_end("-80", 0.0, Some("-inf dB"), Some("0 dB")));
        assert!(past_the_end("30", 1.0, Some("-inf dB"), Some("20.00 dB")));
        assert!(!past_the_end("20", 1.0, Some("-inf dB"), Some("20.00 dB")));
    }
}
