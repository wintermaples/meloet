//! Audio engine: instrument and effect interfaces, placeholder synth, mixer (strips, sends,
//! returns, master), meters, transport (song
//! position, loop, metronome, count-in, recording stamps), the output (cpal on Linux, a WASAPI
//! stream of its own on Windows).
//!
//! The audio thread never allocates, never frees, never locks. Everything crossing the thread
//! boundary goes through `rtrb` rings or atomics.

#[cfg(not(any(target_os = "linux", windows)))]
compile_error!("meloet-engine is written for Linux and Windows only");

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
use linux as imp;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows as imp;

mod analysis;
mod automation;
mod clipplay;
mod clips;
mod clock;
pub mod crew;
mod effect;
mod engine;
mod input;
mod instrument;
pub mod knobs;
mod listen;
mod mixer;
mod output;
mod outside;
mod plugin;
mod priority;
mod probe;
pub mod rt;
mod stream;
mod synth;
mod transport;
#[cfg_attr(not(windows), allow(dead_code))]
mod wasapi;

pub use analysis::{ANALYSIS_RING_FRAMES, AnalysisReader};
pub use automation::{
    AutoLane, AutoSet, EFFECT_STEP, HOLDS, MIX_STEP, PLUGIN_POINTS, curved_place_at, place_at,
};
pub use clips::{
    ClipRegion, ClipTable, LEVEL_STEP, LevelFrame, LineCursor, song_frame, song_frame_at,
};
pub use clock::{HeardPosition, TransportClock, TransportState};
pub use effect::{Effect, EffectContext};
pub use engine::{
    BlockTiming, Chord, Engine, EngineCommand, EngineConfig, EngineHandle, EngineMeters,
    EngineParts, FADE_S, KeyRoutes, LatencyRecord, MAX_ALSO_KEYS, MAX_TRACKS, MidiFeed, MidiIn,
    ProbeSent, REFERENCE_GAIN_MAX, REFERENCE_SEAT, ROUTE_TARGET, RecentAt, Recorded, Voice,
    monotonic_us,
};
pub use input::{
    AudioInput, InputBlock, InputEnds, InputError, InputFeed, InputMeters, InputRingReader,
    InputRingWriter, InputTap, InputTarget, MAX_INPUT_CHANNELS, MONITOR_RING_SECONDS,
    RECORD_RING_SECONDS, RunningInput, TUNER_RING_SECONDS, input_ends, input_ring,
};
pub use instrument::{Instrument, InstrumentEvent, SongPlace};
pub use knobs::{KNOB_DEFAULTS, KNOB_GLIDE_S, KNOBS, VoiceKnobs};
pub use listen::LISTEN_DELAY_FRAMES;
pub use mixer::{FOLDER_BUSES, INSERT_SLOTS, MixStrip, RAMP_S, RETURNS, pan_gains, sends_ab};
pub use output::{AudioOutput, DeviceReading, OpenError, OutputTarget, RunningOutput};
pub use outside::{ClockMessage, OUTSIDE_RING, Outside, OutsideItem, OutsideReader, outside_ring};
pub use plugin::{
    PLUGIN_WAIT_SHARE, PluginBlock, PluginEffect, PluginInstrument, PluginSlot, PluginWatch,
};
pub use probe::{
    FrameClock, PROBE_LISTEN_S, PROBE_PEAK, ProbeFound, ProbeHeard, ProbeVerdict, find_probe,
    judge_probes, probe_wave,
};
pub use stream::{
    STREAM_CHANNELS, STREAM_REFILL_SECONDS, STREAM_RING_SECONDS, StreamChunk, StreamLayout,
    StreamRead, StreamReader, StreamWant, StreamWants, StreamWriter, stream_ring, want_ring,
};
pub use synth::PlaceholderSynth;
pub use transport::{ClickSound, Sequence, SequenceEvent, TrackSet};
