//! The mixer the audio thread owns ([`Engine`]) and its control side ([`EngineHandle`]).
//!
//! Between the two there are only `rtrb` rings and atomics.

use std::collections::VecDeque;
use std::f32::consts::TAU;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::time::Instant;

use rtrb::{Consumer, Producer, RingBuffer};

use crate::analysis::{AnalysisReader, AnalysisTap, analysis_ring};
use crate::automation::{AutoClock, AutoSet, HOLDS, MIX_STEP};
use crate::clipplay::{ClipPlayer, StreamCtx, StreamNow, StreamPlace};
use crate::clips::ClipTable;
use crate::clock::{HeardPosition, Segment, TransportClock, TransportState, heard};
use crate::crew::{Crew, CrewPriority, MOST_WORKERS};
use crate::effect::{Effect, EffectContext};
use crate::input::{InputFeed, MAX_INPUT_CHANNELS};
use crate::instrument::{Instrument, InstrumentEvent};
use crate::knobs::{KNOB_DEFAULTS, KNOBS, knob_place};
use crate::listen::ListenAid;
use crate::mixer::{
    FOLDER_BUSES, INSERT_SLOTS, Io, Keys, MixStrip, RAMP_S, RETURNS, Ramp, SlotAuto, SlotListen,
    Strip,
};
use crate::outside::{OutsideReader, outside_ring};
use crate::plugin::{PLUGIN_WAIT_SHARE, PluginBlock};
use crate::probe::probe_wave;
use crate::rt;
use crate::stream::{STREAM_CHANNELS, StreamReader, StreamWant, want_ring};
use crate::transport::{Click, ClickSound, Lane, Sequence, TrackSet};
use meloet_model::{Arp, AutoTarget, Beat, Meter, TICKS_PER_QUARTER, Tempo, TempoMap, Timeline};
use meloet_os::clock::monotonic_ns;
use meloet_plugin::ipc::Transport as PluginTransport;

mod arp;
use arp::ArpPlayer;
mod routing;
use routing::{BusRoutes, Route};
mod reference;
use reference::Reference;
pub use reference::{REFERENCE_GAIN_MAX, REFERENCE_SEAT};

mod clockout;
use clockout::{ClockOut, Stretch};

mod sharing;
use sharing::Sharing;

#[cfg(test)]
mod job_tests;
#[cfg(test)]
mod now_tests;

const COMMAND_RING: usize = 256;
const MIDI_RING: usize = 1024;
const TYPED_RING: usize = 256;
const LATENCY_RING: usize = 1024;
const RECORDED_RING: usize = 4096;
/// Slots of that ring left to what a recording says: the keys played outside one
/// ([`Recorded::Recent`]) stop coming while fewer are free.
const RECORDED_HEADROOM: usize = 256;
const MAP_RING: usize = 16;
const INPUT_RING: usize = 4;
const PROBE_RING: usize = 16;
/// Wants of every track at once, a few times over.
const WANTS_PER_TRACK: usize = 4;
/// Ticks per second for one quarter note per minute.
const TICKS_PER_S_PER_BPM: f64 = TICKS_PER_QUARTER as f64 / 60.0;

/// Microseconds on meloet's one clock: the clock of [`MidiIn::t_us`] and of [`BlockTiming`].
pub use meloet_os::clock::monotonic_us;

/// Control side to audio thread.
pub enum EngineCommand {
    /// The instrument must already be prepared for the engine's sample rate and block size;
    /// [`EngineHandle::swap_instrument`] does that. The old one fades out under the new one for
    /// [`FADE_S`] and then comes back on the retired ring.
    SwapInstrument {
        track: usize,
        instrument: Box<dyn Instrument>,
    },
    /// Fader and pan of a strip. `gain` is linear (1.0 = unity; a muted return gets 0), `pan`
    /// is −1.0 (all left) to 1.0 (all right), see [`crate::pan_gains`]. The strip gets there in
    /// a straight line over [`RAMP_S`]. A track with no instrument takes it at once, as every
    /// strip does while no stream runs ([`Engine::settle`]).
    SetStrip {
        strip: MixStrip,
        gain: f32,
        pan: f32,
    },
    /// How much of a track goes to each return (0 is A), linear. Bit `bus` of `pre` set: that
    /// send is taken before the track's fader and pan (after its slots); else after them. Gets
    /// there as `SetStrip` does, and a send goes over from one way to the other as smoothly.
    SetSends {
        track: usize,
        sends: [f32; RETURNS],
        pre: u8,
    },
    /// Use [`EngineHandle::set_effect`]. Puts the effect into an insert slot, or empties the
    /// slot. What the slot sounded like before fades into what it sounds like now over
    /// [`FADE_S`], and the effect that was there comes back on the retired ring.
    SetEffect {
        strip: MixStrip,
        slot: usize,
        effect: Option<Box<dyn Effect>>,
    },
    /// 「とばす」 and 「もどす」: the sound passes the slot by, or goes through its effect again;
    /// one fades into the other over [`FADE_S`]. The effect keeps running while it is passed
    /// by, so its tail is there when it comes back. The mark belongs to the slot: an effect
    /// put into it later comes in passed by, and `MoveEffect` takes it along.
    SetBypass {
        strip: MixStrip,
        slot: usize,
        bypassed: bool,
    },
    /// The slot `from` goes to `to` and the slots between move by one, with the effects as
    /// they sound. When that changes the order of effects that are heard, the moved one fades
    /// out of the chain over [`FADE_S`] and into it at its new place over another. Until it
    /// has landed, the other commands already number the slots as they will be.
    MoveEffect {
        strip: MixStrip,
        from: usize,
        to: usize,
    },
    /// The knobs of the track's sound as the hand put them ([`Instrument::set_knob`], places
    /// 0..=1 in the order of `crate::knobs`). Kept for the track, whatever instrument comes:
    /// the track's own instrument takes each one that no lane plays now (not the one tried
    /// out in its place); a knob whose lane stops playing, or is held, comes back to it.
    SetKnobs {
        track: usize,
        knobs: [f32; KNOBS],
    },
    /// [`Effect::set_param`] of the effect in the slot. Does nothing on an empty slot.
    SetEffectParam {
        strip: MixStrip,
        slot: usize,
        param: u32,
        value: f32,
    },
    /// The track that keyboard input plays. The track that was the target gets `AllNotesOff`.
    SetPlayTarget {
        track: usize,
    },
    /// Keyboard input plays no track (a song with no tracks). The track that was the target
    /// gets `AllNotesOff`.
    ClearPlayTarget,
    /// Which keyboard the play target takes, and the other tracks that sound keyboards. A
    /// track whose keyboard changes lets go of what the keyboards held on it.
    SetKeyRoutes {
        routes: KeyRoutes,
    },
    /// Use [`EngineHandle::try_instrument`]. Puts the instrument on the track for a trial: the
    /// track's own instrument fades out and is set aside, silent, and `EndTrial` brings it back.
    /// A trial instrument that is there already fades out and comes back on the retired ring.
    TryInstrument {
        track: usize,
        instrument: Box<dyn Instrument>,
    },
    /// Ends the trial on a track. `keep`: the trial instrument is now the track's own, and the
    /// one set aside comes back on the retired ring. Otherwise the one set aside plays again
    /// and the trial instrument fades out and comes back. Does nothing on a track with no trial.
    EndTrial {
        track: usize,
        keep: bool,
    },
    /// Moves the instrument of `from` to `to` as it sounds, held keys and all; `from` is left
    /// empty, and what `to` had comes back on the retired ring. If `from` was the play target,
    /// `to` is now. Sequences, strips and an instrument set aside stay where they are.
    MoveInstrument {
        from: usize,
        to: usize,
    },
    /// Empties a track: its instrument, an instrument set aside, its effects and its sequence
    /// come back on the retired rings, and its strip is a new one again (unity, the middle,
    /// no sends).
    ClearTrack {
        track: usize,
    },
    /// Use [`EngineHandle::play_sample`]. Puts the instrument on the sample seat: a place of its
    /// own beside the tracks, which no key, sequence, mute or solo reaches and no meter of a
    /// track shows. It goes to the master, with no sends. What it plays is the instrument's own business (a
    /// phrase it sounds by itself). One that is there already fades out and comes back on the
    /// retired ring. [`Engine::prepare`] empties the seat.
    PlaySample {
        instrument: Box<dyn Instrument>,
    },
    /// Empties the sample seat: its instrument fades out and comes back on the retired ring.
    StopSample,
    TestTone,
    /// The keyboards are gone: what they held on the play target is let go (their keys, and
    /// their pedal, bend and modulation back to rest), and the arpeggio ends. What the song
    /// and an `Audition` sound goes on.
    AllNotesOff,
    /// Sounds keys on a track, as the keyboard would, and lets go of the keys the last
    /// `Audition` sounded. Not recorded.
    Audition {
        track: usize,
        keys: Chord,
        velocity: u8,
    },
    /// Lets go of the keys the last `Audition` sounded.
    AuditionOff,
    /// The tracks whose sequence does not play (mute and solo). A track that goes silent lets
    /// go of what its sequence holds at once; one that comes back picks up at the position.
    /// Keys played and auditioned still sound on them. [`Engine::prepare`] empties the set.
    SetSilentTracks {
        tracks: TrackSet,
    },
    /// Use [`EngineHandle::swap_sequence`]. The old sequence comes back on the retired ring.
    /// Notes the old one left sounding are released, and the pedal, wheel and bend it moved go
    /// back to 0.
    SwapSequence {
        track: usize,
        sequence: Box<Sequence>,
    },
    /// Use [`EngineHandle::grow_sequence`]. As `SwapSequence`, for a sequence that has every
    /// event of the old one and more: what sounds goes on, and nothing the old one sent
    /// already is sent again.
    GrowSequence {
        track: usize,
        sequence: Box<Sequence>,
    },
    /// Use [`EngineHandle::set_tempo_map`]. The song's tempo and meter from now on; the
    /// position stays the tick it is at. The old map comes back on a retired ring. `map_gen`
    /// tells the maps apart and is written into every stretch of the clock.
    SetTempoMap {
        map: Arc<TempoMap>,
        map_gen: u32,
    },
    /// Use [`EngineHandle::set_automation`]. The lanes of a track that play from now on, in
    /// place of the ones before (`None`: no lane plays); the old set comes back on a retired
    /// ring. A fader, a pan or a send goes on from where the set before had got it to.
    SetAutomation {
        track: usize,
        set: Option<Box<AutoSet>>,
    },
    /// A person has hold of what the lane moves (docs/architecture.md 21-9, 21-11): until
    /// `on` is false the lane plays nothing, and the value is the hand's. Kept for the track,
    /// whatever sets come; at most [`HOLDS`] at once.
    HoldLane {
        track: usize,
        target: AutoTarget,
        on: bool,
    },
    /// Use [`EngineHandle::set_master_automation`]. As `SetAutomation`, for the lane of the
    /// master's fader, the only one the master has.
    SetMasterAutomation {
        set: Option<Box<AutoSet>>,
    },
    /// As `HoldLane`, for the lane of the master's fader.
    HoldMasterLane {
        on: bool,
    },
    /// Use [`EngineHandle::set_input`]. The PC's input, for the voices of the vocal tracks,
    /// in place of the one before (`None`: no input is open); the old feed comes back on a
    /// retired ring.
    SetInput {
        feed: Option<Box<InputFeed>>,
    },
    /// The track sounds the input instead of its instrument (a vocal track), or its
    /// instrument again (`None`). The voice comes and goes over [`RAMP_S`].
    SetVoice {
        track: usize,
        voice: Option<Voice>,
    },
    /// Use [`EngineHandle::set_stream`]. The ring the read-ahead thread fills with the
    /// audio of the track's vocal clips, in place of the one before (`None`: the track has
    /// none); the old reader comes back on a retired ring. The thread is told where to read
    /// from with a [`StreamWant`] of a new generation.
    SetStream {
        track: usize,
        reader: Option<Box<StreamReader>>,
    },
    /// Use [`EngineHandle::set_clips`]. Where the track's vocal clips are, their fades and
    /// their volumes, in place of the table before, which comes back on a retired ring.
    /// `refeed`: the clips are other audio or at other places now, so the thread starts
    /// again (a new generation; the track fades out over [`FADE_S`] and comes back when the
    /// audio does). Without it only volumes and fades changed: what the old table said goes
    /// over to what the new one says in [`RAMP_S`], and the ring stays as it is.
    SetClips {
        track: usize,
        table: Option<Box<ClipTable>>,
        refeed: bool,
    },
    /// The read-ahead thread has other audio for the clips of the track, in the same places
    /// (audio that was made for a clip is ready, 22-19 pass 2), and lays it over what it had, from
    /// where it is in the ring on: the ring stays, and what sounds goes on without a gap.
    /// When nothing of the track sounds (the song stands still, the track is muted, the
    /// place just jumped) a new generation starts instead, so that the seconds that wait
    /// in the ring are the new audio.
    SpliceClips {
        track: usize,
    },
    /// One click of the latency measurement, from the first frame of the next block, after
    /// the master. Which frame that was comes back as a [`ProbeSent`].
    Probe,
    /// `[start, end)` in ticks. A loop with `end <= start` does nothing.
    SetLoop {
        start: u64,
        end: u64,
        on: bool,
    },
    SetMetronome {
        on: bool,
    },
    /// 「モノで聞く」: what comes out of the master's inserts is left and right
    /// mixed into one, the same on both sides, before the master's meter and the analysis
    /// ring; it moves there and back over [`RAMP_S`]. Only for listening: an export's engine is
    /// never told.
    SetMonoListen {
        on: bool,
    },
    /// How the metronome sounds from its next click on; a click that sounds already is left
    /// as it is. `gain` is linear (1.0: the click as made; at most 2.0). `recording_only`:
    /// no clicks while playing. The count-in clicks either way.
    SetClick {
        sound: ClickSound,
        gain: f32,
        recording_only: bool,
    },
    Play {
        from: u64,
    },
    /// Count `count_in_beats` clicks of the metronome ([`Meter::ticks_per_click`]), then record
    /// from `from`. The tracks in `muted` do not play
    /// their sequence while recording.
    Record {
        from: u64,
        count_in_beats: u32,
        muted: TrackSet,
    },
    /// While playing: record from the next frame on, without moving and without a count-in, so
    /// nothing heard jumps. The recording starts where the listener is when the command is
    /// taken (`Started::from`); keys heard before it are kept within half a beat, as at the end
    /// of a count-in. When not playing, a `Started` and a `Stopped` come back at once.
    RecordHere {
        muted: TrackSet,
    },
    /// While recording: the tracks that do not play their sequence from now on, in place of
    /// the `muted` of `Record` or `RecordHere`. A track that goes quiet lets go of what its
    /// sequence holds; one that comes back picks up at the position.
    SetRecordMuted {
        muted: TrackSet,
    },
    /// 「パンチ」, for the next `Record` or `RecordHere` only: the `muted` tracks go quiet
    /// only where the song is inside `[start, end)` ticks, and play their sequence around it.
    RecordRange {
        start: u64,
        end: u64,
    },
    /// `t_us` is when the person asked to stop ([`monotonic_us`]). Keys after it are not recorded.
    Stop {
        t_us: u64,
    },
    Locate {
        tick: u64,
    },
    /// 「アルペジオ」 of a track. While it is on and the track is the play target, the keys
    /// of the keyboards do not sound: they are the chord, whose notes sound one at a time on
    /// the song's grid (while it stands still, from the first key on at the tempo there),
    /// and those notes are what is written down as played. Sequences, auditions and
    /// controllers are left alone. Turning it or its hold off lets go of what it holds.
    SetArp {
        track: usize,
        arp: Arp,
    },
    /// Use [`EngineHandle::set_voice_effects`]. What the track's voice goes through before it
    /// is heard (`None`: nothing), in place of what it went through before, which comes back
    /// on the effects' retired ring. Only the voice: never the vocal clips, nor the recording.
    SetVoiceEffects {
        track: usize,
        effects: Option<Box<dyn Effect>>,
    },
    /// A value of the track's voice effects ([`Effect::set_param`]). Nothing when it has none.
    SetVoiceEffectParam {
        track: usize,
        index: u32,
        value: f32,
    },
    /// 「何の音で下げるか」: the effect in insert `slot` of `track` hears the sound of track
    /// `source` after its fader and pan, over the same frames, in place of the sound it works
    /// on ([`crate::Effect::process_keyed`]); `None`: its own sound. The engine renders
    /// `source` before `track`. The mark belongs to the slot, as 「とばす」 does: an effect put
    /// into it later hears the same, and `MoveEffect` takes it along. Only for a track's
    /// slots; `source` being `track` itself is taken as `None`. Tracks that hear each other
    /// round in a loop (the core never asks for one) are rendered in their order, and a
    /// track not yet rendered in the stretch is heard as silence.
    SetKey {
        track: usize,
        slot: usize,
        source: Option<usize>,
    },
    /// The tracks only the keys hear (solo silences them, and a track that is heard listens
    /// to them): their sequence plays, and nothing of them reaches the master, the returns or
    /// their meter. In and out over [`RAMP_S`]. [`Engine::prepare`] empties the set.
    SetKeyOnlyTracks {
        tracks: TrackSet,
    },
    /// 「参考曲」: while `on` and the song plays (not counting in, not recording), what comes
    /// out is the reference on [`REFERENCE_SEAT`] instead of the song, going over in 10 ms; the
    /// song goes on under it, and its meters stay the song's. `gain` is linear (at most
    /// [`REFERENCE_GAIN_MAX`]) and moves over [`RAMP_S`]. Only for listening: an export's
    /// engine is never told.
    SetReference {
        on: bool,
        gain: f32,
    },
    /// Where the track's sound goes after its fader, pan and sends: the bus of a folder
    /// (0..[`FOLDER_BUSES`]), or the master (`None`). The sends stay as they are. The way
    /// before fades into the new one over [`FADE_S`]. The buses are summed after every
    /// track and before the master, in the same block, and each is processed over the whole
    /// block as a return is; the tracks that go to one read ahead by its delay too.
    SetTrackFolder {
        track: usize,
        folder: Option<usize>,
    },
    /// The bus of a folder is a new one again (unity, the middle, no effects); its effects
    /// come back on the retired ring.
    ClearFolder {
        folder: usize,
    },
    /// The insert slot heard in and out in turn, at the same loudness (`None`: none is; at
    /// most one in the engine, and the one before goes back to plain). Only for listening: an
    /// export's engine is never told.
    /// - `out`: heard passed by, with its effect's delay still counted and the sound that goes
    ///   past it delayed as much (up to [`crate::LISTEN_DELAY_FRAMES`]), so nothing moves in
    ///   time; one fades into the other over [`FADE_S`]. 「とばす」 is apart from it.
    /// - `heard`, `passed`: listen-only gains (linear) of what the slot gives while its effect
    ///   is heard and while it is passed by; they move over [`RAMP_S`]. They and `out` belong to
    ///   the slot (`MoveEffect` takes them along); a slot that is not compared any more goes
    ///   back to 1.0 over [`RAMP_S`].
    /// - What goes into the slot and what comes out of its effect go to the compare ring of
    ///   [`AnalysisReader`] under `serial` ([`AnalysisReader::compare_serial`]).
    SetListenSlot {
        at: Option<(MixStrip, usize)>,
        out: bool,
        heard: f32,
        passed: f32,
        serial: u32,
    },
    /// Where the bus of a folder goes after its fader and pan: the bus of another folder, or
    /// the master (`None`). The way before fades into the new one over [`FADE_S`]. A bus is
    /// rendered after every bus that goes to it, in the same block. A way that would bring
    /// the sound of the bus back to itself is not taken (the core never asks for one).
    SetFolderOut {
        folder: usize,
        to: Option<usize>,
    },
    /// 「フリーズ」: while `on`, the track's clips ([`EngineCommand::SetClips`]) are its baked
    /// sound, the sound it gave after its slots. They stand for its instrument and its slots,
    /// which are not run, and come in right after the slots; fader, pan, sends, key, meter
    /// and output stay live. One goes over into the other in [`FADE_S`]: into the baked sound
    /// once its audio is in the ring (until then the track sounds as before), back out of it
    /// at once. While the baked sound is all that is heard the track's sequence is not sent
    /// to its instrument; it picks up at the position when the track thaws. Not for a vocal
    /// track. Send it (with `on` or without) before the baked sound is set as the track's
    /// clips: clips set on a track that was never told this go through its slots, as a vocal
    /// track's do.
    SetFrozen {
        track: usize,
        on: bool,
    },
    /// Use [`EngineHandle::play_sample_on_beat`]. As `PlaySample`, but while the transport
    /// moves (count-in too) the instrument waits and goes on the sample seat at the next beat
    /// of the metronome's grid, whether the metronome sounds or not; the song stopping lets it
    /// in at once. One that waits already comes back on the retired ring; `PlaySample` and
    /// `StopSample` send a waiting one back too.
    PlaySampleOnBeat {
        instrument: Box<dyn Instrument>,
    },
    /// While the song plays: at the first frame at or past `at` the song goes on from `to`,
    /// as a `Locate` done on that frame (the notes that sound are let go, the vocal clips
    /// come in again after their fade, and the run of the transport ends there). One jump
    /// waits at most, and another takes its place. It is forgotten when the run ends before
    /// it (a stop, a `Locate`, a recording, the loop changing or going round), and at once
    /// when the song does not play or is at `at` or past it: that is how to take one back.
    JumpAt {
        at: u64,
        to: u64,
    },
    /// The insert slot whose sound, as it comes out of the slot, goes to the watch ring of
    /// [`AnalysisReader`] under `serial` ([`AnalysisReader::watch_serial`]): the built-in EQ
    /// whose drawn view is open. `None`: none (at most one in the engine). The mark belongs to
    /// the slot (`MoveEffect` takes it along). Only for listening: an export's engine is never
    /// told.
    SetWatchSlot {
        at: Option<(MixStrip, usize)>,
        serial: u32,
    },
    /// A gain (linear) on what comes out of the master's inserts, before 「モノで聞く」, the
    /// master's meter, the analysis ring and the output: the louder of two mixes heard in turn
    /// brought down to the other. It moves there over [`RAMP_S`]; at 1.0 and steady nothing is
    /// multiplied. Only for listening: an export's engine is never told.
    SetListenTrim {
        gain: f32,
    },
    /// The MIDI clock goes into the ring of [`EngineHandle::take_clock_out`] while `on`
    /// (`crate::outside`). Turned off while the song moves, a Stop goes first.
    SetMidiClock {
        on: bool,
    },
}

/// Up to [`Chord::CAPACITY`] keys, kept without allocating.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Chord {
    keys: [u8; Chord::CAPACITY],
    len: u8,
}

impl Chord {
    pub const CAPACITY: usize = 16;

    /// Keys past the capacity, over 127, or already in are left out.
    pub fn new(keys: &[u8]) -> Chord {
        let mut chord = Chord::default();
        for &key in keys {
            if usize::from(chord.len) == Chord::CAPACITY {
                break;
            }
            if key <= 127 && !chord.keys().contains(&key) {
                chord.keys[usize::from(chord.len)] = key;
                chord.len += 1;
            }
        }
        chord
    }

    pub fn keys(&self) -> &[u8] {
        &self.keys[..usize::from(self.len)]
    }
}

/// What a vocal track sounds: channels of the input, while its ● and its monitor are on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Voice {
    /// The input's channel that goes left, and the one that goes right (the same one for a
    /// mono input).
    pub left: u8,
    pub right: u8,
    /// Off: silence, with the strip still running.
    pub on: bool,
}

/// A click of the latency measurement left the engine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProbeSent {
    /// The click's first frame, counted as [`Recorded::Rolling::frame`] is.
    pub frame: u64,
}

/// What the audio thread hands back while recording, in the order it happened on that thread.
///
/// `frame` counts every frame the engine rendered since it was made (the output's frames,
/// as [`crate::InputBlock::first_frame`] counts the input's): with it a recording of the
/// input is placed by counting frames, not by reading the time again
/// (docs/architecture.md 22-6).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Recorded {
    /// Sent when the record command is taken, before anything else of this recording.
    /// `frame`: the first frame of the block that took it.
    Started {
        from: u64,
        count_in_beats: u32,
        frame: u64,
    },
    /// The song is at `tick` at `frame` and is recorded from there: at once, or when the
    /// count-in ends.
    Rolling { frame: u64, tick: f64 },
    /// A keyboard event and where the person was in the song when they played it.
    Event {
        event: InstrumentEvent,
        t_us: u64,
        /// Heard position, with the fraction. May be up to half a beat before `from`.
        tick: f64,
        lap: u32,
        /// The tracks it sounded on: [`ROUTE_TARGET`], and bit `i + 1` for
        /// `KeyRoutes::also[i]`. Never 0.
        routes: u16,
    },
    /// The loop went round while recording. `t_us` is when the first frame of the new lap
    /// reaches the DAC.
    /// `frame`: the first frame of the new lap, where the song is at the loop's start.
    LapChanged { lap: u32, t_us: u64, frame: u64 },
    /// The recording ended. `tick` and `lap` are the heard position at `t_us`. `frame`: the
    /// first frame of the block that took the stop.
    Stopped {
        t_us: u64,
        tick: f64,
        lap: u32,
        frame: u64,
    },
    /// A keyboard event while the transport is stopped or plays (not counting in, not
    /// recording): what was played can still be kept afterwards. `run` names the stretch of
    /// the transport the key belongs to: a new run begins whenever the play starts, stops or
    /// jumps, a recording starts, or the loop changes while playing. `at`: where the key was
    /// heard in a run that plays; `None` in a run that stands still, where only `t_us` tells
    /// the keys apart.
    Recent {
        event: InstrumentEvent,
        t_us: u64,
        run: u32,
        at: Option<RecentAt>,
    },
    /// Run `run` ended at `t_us`, and the next one began. `at`: where the listener was then,
    /// when the run played and the place is known. Comes before every key of later runs,
    /// but for the keys a stop finds played after its own time: those come first.
    RecentEnd {
        run: u32,
        t_us: u64,
        at: Option<RecentAt>,
    },
}

/// How many tracks besides the play target can sound keyboards ([`KeyRoutes`]).
pub const MAX_ALSO_KEYS: usize = 8;

/// The bit of the play target in the `routes` of [`Recorded::Event`]; the track of
/// `KeyRoutes::also[i]` has bit `i + 1`.
pub const ROUTE_TARGET: u16 = 1;

/// Which keyboards sound where. A keyboard is its [`MidiIn::source`], from 1; a `from` of 0
/// takes every keyboard. Events with source 0 (the PC keyboard) sound on the play target
/// only, whatever it takes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct KeyRoutes {
    /// The keyboard the play target takes.
    pub target_from: u8,
    /// Tracks that sound keyboards beside the play target, each with the keyboard it takes.
    /// None of them is the play target.
    pub also: [Option<(u16, u8)>; MAX_ALSO_KEYS],
}

/// Where in the song the listener was when a key of [`Recorded::Recent`] was played.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RecentAt {
    /// Heard position, with the fraction. May be before where the run started.
    pub tick: f64,
    /// How often the loop had gone round in this run.
    pub lap: u32,
}

/// One keyboard event, pushed by the MIDI thread straight into the engine's ring.
#[derive(Clone, Copy, Debug)]
pub struct MidiIn {
    pub event: InstrumentEvent,
    /// When the event was received, [`monotonic_us`].
    pub t_us: u64,
    /// The keyboard it came from, from 1 ([`KeyRoutes`]); 0: none in particular.
    pub source: u8,
}

/// The end of a ring of keys into the engine: the MIDI thread's, or the PC keyboard's
/// ([`EngineHandle::typed_in`]).
pub type MidiFeed = Producer<MidiIn>;

/// When this block was called and when its first frame reaches the DAC, [`monotonic_us`] clock.
#[derive(Clone, Copy, Debug, Default)]
pub struct BlockTiming {
    pub callback_us: u64,
    pub playback_us: u64,
}

/// Written for every NoteOn: `playback_us - key_us` is key-to-sound.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LatencyRecord {
    pub key_us: u64,
    pub callback_us: u64,
    pub playback_us: u64,
}

/// The most tracks an engine has ([`EngineConfig::max_tracks`] is cut to it): those of a song
/// ([`meloet_model::MAX_TRACKS`]), before its audition track.
pub const MAX_TRACKS: usize = meloet_model::MAX_TRACKS;

#[derive(Clone, Copy, Debug)]
pub struct EngineConfig {
    pub sample_rate: u32,
    /// Largest block handed to an instrument. Bigger device blocks are rendered in pieces.
    pub max_frames: usize,
    /// Tracks 0 to `max_tracks - 1`. One more comes after them, the audition track (number
    /// `max_tracks`): a place for an instrument that is tried out before it is on a track of
    /// the song. It takes every command a track takes and has a strip like the others.
    pub max_tracks: usize,
    /// Real-time threads beside the audio thread that render tracks ([`crate::crew`]; at most
    /// [`crate::crew::MOST_WORKERS`]). 0: the audio thread alone, and no thread is started.
    pub workers: usize,
    /// What priority the workers run at: the audio thread's for a stream, the one they start
    /// with where nothing is heard while it is made (an export).
    pub worker_priority: CrewPriority,
}

impl Default for EngineConfig {
    fn default() -> Self {
        EngineConfig {
            sample_rate: 48_000,
            max_frames: 1024,
            max_tracks: 64,
            workers: 0,
            worker_priority: CrewPriority::RealTime,
        }
    }
}

/// Meters shared with the control side. Peaks are "largest since last read": the audio thread
/// only raises them, the reader takes the value and puts 0 back.
pub struct EngineMeters {
    tracks: Box<[[AtomicU32; 2]]>,
    returns: [[AtomicU32; 2]; RETURNS],
    folders: [[AtomicU32; 2]; FOLDER_BUSES],
    master: [AtomicU32; 2],
    clipped: AtomicBool,
    /// dB, as the peaks: the most since the last read.
    master_reduction: AtomicU32,
    master_limited: AtomicBool,
    /// The test tone or the latency click sounded since the last read.
    aside: AtomicBool,
    load_permille: AtomicU32,
    last_frames: AtomicU32,
    callbacks: AtomicU64,
    late_callbacks: AtomicU64,
    xruns: AtomicU64,
    streams_lost: AtomicU64,
    other_errors: AtomicU64,
    record_overflows: AtomicU64,
    stream_missing: AtomicU64,
    stretches: AtomicU64,
    track_stretches: AtomicU64,
    crew_threads: AtomicU32,
    crew_batches: AtomicU64,
    crew_woken: AtomicU64,
    crew_waited_ns: AtomicU64,
    crew_late: AtomicU64,
    crew_backoffs: AtomicU64,
    crew_pause_s: AtomicU32,
    sample_rate: AtomicU32,
    out_delay_us: AtomicU32,
}

// The bit patterns of non-negative floats order the same way as the floats, so `fetch_max` on
// the bits is `max` on the values.
fn raise(cell: &AtomicU32, peak: f32) {
    if peak > 0.0 {
        cell.fetch_max(peak.to_bits(), Relaxed);
    }
}

fn take(cell: &AtomicU32) -> f32 {
    f32::from_bits(cell.swap(0, Relaxed))
}

impl EngineMeters {
    fn new(config: &EngineConfig) -> Self {
        EngineMeters {
            tracks: (0..=config.max_tracks)
                .map(|_| [AtomicU32::new(0), AtomicU32::new(0)])
                .collect(),
            returns: Default::default(),
            folders: Default::default(),
            master: [AtomicU32::new(0), AtomicU32::new(0)],
            clipped: AtomicBool::new(false),
            master_reduction: AtomicU32::new(0),
            master_limited: AtomicBool::new(false),
            aside: AtomicBool::new(false),
            load_permille: AtomicU32::new(0),
            last_frames: AtomicU32::new(0),
            callbacks: AtomicU64::new(0),
            late_callbacks: AtomicU64::new(0),
            xruns: AtomicU64::new(0),
            streams_lost: AtomicU64::new(0),
            other_errors: AtomicU64::new(0),
            record_overflows: AtomicU64::new(0),
            stream_missing: AtomicU64::new(0),
            stretches: AtomicU64::new(0),
            track_stretches: AtomicU64::new(0),
            crew_threads: AtomicU32::new(1),
            crew_batches: AtomicU64::new(0),
            crew_woken: AtomicU64::new(0),
            crew_waited_ns: AtomicU64::new(0),
            crew_late: AtomicU64::new(0),
            crew_backoffs: AtomicU64::new(0),
            crew_pause_s: AtomicU32::new(0),
            sample_rate: AtomicU32::new(config.sample_rate),
            out_delay_us: AtomicU32::new(0),
        }
    }

    /// What the PC says the last block takes from its callback to the DAC, in microseconds.
    pub fn out_delay_us(&self) -> u32 {
        self.out_delay_us.load(Relaxed)
    }

    /// Without the audition track, whose number this is.
    pub fn track_count(&self) -> usize {
        self.tracks.len() - 1
    }

    /// Left and right peak of a track since the last call (after its fader and pan).
    /// 1.0 = 0 dBFS.
    pub fn take_track_peak(&self, track: usize) -> [f32; 2] {
        self.tracks
            .get(track)
            .map_or([0.0; 2], |t| [take(&t[0]), take(&t[1])])
    }

    /// Left and right peak of a return (0 is A, up to [`RETURNS`]) since the last call, after its fader
    /// and pan.
    pub fn take_return_peak(&self, bus: usize) -> [f32; 2] {
        self.returns
            .get(bus)
            .map_or([0.0; 2], |r| [take(&r[0]), take(&r[1])])
    }

    /// Left and right peak of the bus of a folder since the last call, after its fader and
    /// pan.
    pub fn take_folder_peak(&self, folder: usize) -> [f32; 2] {
        self.folders
            .get(folder)
            .map_or([0.0; 2], |f| [take(&f[0]), take(&f[1])])
    }

    /// Left and right peak of what goes out since the last call, before the output clamp.
    pub fn take_master_peak(&self) -> [f32; 2] {
        [take(&self.master[0]), take(&self.master[1])]
    }

    /// Whether the master went over 1.0 since the last call.
    pub fn take_clipped(&self) -> bool {
        self.clipped.swap(false, Relaxed)
    }

    /// How far the master's limiters that are not passed by held the sound down since the
    /// last call, the most, in dB (0: not at all, or no such limiter;
    /// [`EngineMeters::master_limited`]).
    pub fn take_master_reduction(&self) -> f32 {
        take(&self.master_reduction)
    }

    /// Whether the master had a limiter that is not passed by in the last block.
    pub fn master_limited(&self) -> bool {
        self.master_limited.load(Relaxed)
    }

    /// Whether the test tone or the click of the latency measurement sounded since the last
    /// call: the master's peak then is not the song's alone.
    pub fn take_aside(&self) -> bool {
        self.aside.swap(false, Relaxed)
    }

    /// Time spent in the last block / length of that block, in thousandths.
    pub fn load_permille(&self) -> u32 {
        self.load_permille.load(Relaxed)
    }

    /// Frames in the last device block: the buffer size that is really running.
    pub fn last_frames(&self) -> u32 {
        self.last_frames.load(Relaxed)
    }

    pub fn callbacks(&self) -> u64 {
        self.callbacks.load(Relaxed)
    }

    /// Blocks that started more than 1.5 block lengths after the one before.
    pub fn late_callbacks(&self) -> u64 {
        self.late_callbacks.load(Relaxed)
    }

    /// Underruns and overruns PipeWire reported, over every stream of this engine.
    pub fn xruns(&self) -> u64 {
        self.xruns.load(Relaxed)
    }

    /// Streams that ended on their own: the output went away, the connection to the sound
    /// system broke, or the stream was invalidated. Counted once per stream.
    pub fn streams_lost(&self) -> u64 {
        self.streams_lost.load(Relaxed)
    }

    /// Errors that neither stop the stream nor are an xrun.
    pub fn other_errors(&self) -> u64 {
        self.other_errors.load(Relaxed)
    }

    pub fn sample_rate(&self) -> u32 {
        self.sample_rate.load(Relaxed)
    }

    /// [`Recorded`] items lost because nobody emptied the ring.
    pub fn record_overflows(&self) -> u64 {
        self.record_overflows.load(Relaxed)
    }

    /// Frames of vocal clips that were not in their ring when the song came to them (the
    /// read-ahead thread was late), over every track. They were silence. The silence a
    /// track starts with after a jump while the song plays is not counted.
    pub fn stream_missing(&self) -> u64 {
        self.stream_missing.load(Relaxed)
    }

    /// The stretches rendered since the engine was made: the parts of the pieces between
    /// two points that cut the song for every track.
    pub fn stretches(&self) -> u64 {
        self.stretches.load(Relaxed)
    }

    /// The stretches of the tracks rendered since the engine was made, over every track in
    /// use: a track is cut at the points of the song and at its own (its notes, its mute
    /// lane).
    pub fn track_stretches(&self) -> u64 {
        self.track_stretches.load(Relaxed)
    }

    /// The threads the tracks of the last block were rendered on: the audio thread and the
    /// workers told to take part. 1: the audio thread alone.
    pub fn crew_threads(&self) -> u32 {
        self.crew_threads.load(Relaxed)
    }

    /// The batches of tracks handed to the workers since the engine was made.
    pub fn crew_batches(&self) -> u64 {
        self.crew_batches.load(Relaxed)
    }

    /// The sleeping workers woken for a batch since the engine was made.
    pub fn crew_woken(&self) -> u64 {
        self.crew_woken.load(Relaxed)
    }

    /// How long the audio thread has waited in all for tracks a worker was still rendering
    /// when it had none left to take itself, in nanoseconds.
    pub fn crew_waited_ns(&self) -> u64 {
        self.crew_waited_ns.load(Relaxed)
    }

    /// The blocks in which that wait, without the time a worker slept for a plugin's answer
    /// in it, was over a tenth of the block.
    pub fn crew_late(&self) -> u64 {
        self.crew_late.load(Relaxed)
    }

    /// How often the engine went back to its audio thread alone for a while, after three
    /// late blocks within a second.
    pub fn crew_backoffs(&self) -> u64 {
        self.crew_backoffs.load(Relaxed)
    }

    /// For how long, in seconds, the latest of those went back to the audio thread alone; 0
    /// before the first.
    pub fn crew_pause_s(&self) -> u32 {
        self.crew_pause_s.load(Relaxed)
    }

    pub(crate) fn count_xrun(&self) {
        self.xruns.fetch_add(1, Relaxed);
    }

    pub(crate) fn count_stream_lost(&self) {
        self.streams_lost.fetch_add(1, Relaxed);
    }

    pub(crate) fn count_other_error(&self) {
        self.other_errors.fetch_add(1, Relaxed);
    }
}

/// How long an instrument that was replaced goes on sounding, fading out under the new one, so
/// that what it was sounding does not end in a click.
pub const FADE_S: f32 = 0.010;

const SUSTAIN: u8 = 64;
const MODULATION: u8 = 1;

/// What the keyboards hold on the play target ([`EngineCommand::AllNotesOff`] lets go of it).
#[derive(Default)]
struct Hand {
    /// The keys that sound by themselves, one bit a note: not those the arpeggio took.
    keys: u128,
    sustain: bool,
    modulation: bool,
    bend: bool,
}

impl Hand {
    fn saw(&mut self, event: InstrumentEvent) {
        match event {
            InstrumentEvent::NoteOn { note, velocity } if note <= 127 && velocity > 0 => {
                self.keys |= 1 << note;
            }
            InstrumentEvent::NoteOn { note, .. } | InstrumentEvent::NoteOff { note }
                if note <= 127 =>
            {
                self.keys &= !(1 << note);
            }
            InstrumentEvent::Control {
                controller: SUSTAIN,
                value,
            } => self.sustain = value > 0,
            InstrumentEvent::Control {
                controller: MODULATION,
                value,
            } => self.modulation = value > 0,
            InstrumentEvent::PitchBend { value } => self.bend = value != 0,
            _ => {}
        }
    }

    /// Tells `instrument` that everything held here is let go: the keys, and the pedal, the
    /// bend and the modulation back to rest.
    fn let_go(self, instrument: &mut dyn Instrument) {
        for note in (0..128u8).filter(|n| self.keys & (1 << n) != 0) {
            instrument.event(InstrumentEvent::NoteOff { note });
        }
        if self.bend {
            instrument.event(InstrumentEvent::PitchBend { value: 0 });
        }
        if self.modulation {
            let (controller, value) = (MODULATION, 0);
            instrument.event(InstrumentEvent::Control { controller, value });
        }
        if self.sustain {
            let (controller, value) = (SUSTAIN, 0);
            instrument.event(InstrumentEvent::Control { controller, value });
        }
    }
}

struct Track {
    instrument: Option<Box<dyn Instrument>>,
    /// The track's own instrument while another is tried out in its place.
    aside: Option<Box<dyn Instrument>>,
    /// Frames the one set aside still fades out for; at 0 it is reset and silent.
    aside_left: u32,
    /// The instrument that was here before, until it has faded out and the retired ring takes it.
    fading: Option<Box<dyn Instrument>>,
    fade_left: u32,
    strip: Strip,
    lane: Lane,
    /// The sequence is read this many frames ahead of the song, so that a track whose plugins
    /// delay the sound still reaches the master in time with the others (docs/architecture.md
    /// 20-8). The delays of the track's instrument and inserts, added up at every block.
    lookahead: u32,
    /// The lane, reading ahead, has gone round the loop and the song has not yet: it reads
    /// one loop's length behind where its lookahead alone would put it.
    ahead_wrapped: bool,
    /// [`Track::next_due`], kept while what it was worked out from stays the same.
    due: u64,
    due_key: Option<((usize, u32), u64, bool)>,
    auto: Option<Box<AutoSet>>,
    holds: [Option<AutoTarget>; HOLDS],
    /// [`EngineCommand::SetKnobs`].
    knobs: [f32; KNOBS],
    /// Fader and pan, or a send, went where automation took them, not where the hand put
    /// them.
    steered: bool,
    sends_steered: [bool; RETURNS],
    /// The frame, from the anchor, where the mute lane next changes (`u64::MAX`: never).
    mute_due: u64,
    /// Muted by its mute lane, or by the range of a recording, where the sequence is read
    /// ([`Track::mute_lane`]).
    auto_silent: bool,
    /// A vocal track: the input is heard here, and the instrument is not.
    voice: Option<VoiceState>,
    /// The vocal clips of the track.
    clips: ClipPlayer,
    /// 「アルペジオ」 of the track; it runs while the track is the play target.
    arp: Arp,
    /// What the voice goes through before it is heard (`SetVoiceEffects`); the
    /// vocal clips and the recording never do.
    voice_fx: Option<Box<dyn Effect>>,
    /// 1: what the track gives goes to the master and the returns; 0: only the keys hear it
    /// ([`EngineCommand::SetKeyOnlyTracks`]).
    heard: Ramp,
    /// The master or the bus of a folder ([`EngineCommand::SetTrackFolder`]).
    route: Route,
    /// [`EngineCommand::SetFrozen`].
    frozen: Frozen,
    /// How far the clips read ahead: as the sequence does, or by the delay of the bus alone
    /// while they are the baked sound (which has the delays of the track in it).
    clip_ahead: u32,
    /// The track's sound over the piece being rendered ([`Job::run`]).
    bufs: Bufs,
    /// What its job said of each of its stretches in the stretch of the song rendered last,
    /// for [`Merge::add`] ([`Cut::pack`]): the first `cut_count`. As many as a piece has
    /// frames, so that there is always room.
    cuts: Box<[u32]>,
    cut_count: usize,
    /// The first of its stretches was begun ahead of its job ([`Job::begin`]): where it ends
    /// in the piece, and what its effects are told.
    begun: Option<(usize, EffectContext)>,
    /// [`Track::step`] was done for the frame the next stretch begins on.
    stepped: bool,
    /// The stretch of the song ([`Engine::stretch`]) in which the track last gave its sound
    /// to the slots that hear it: its key buffer holds that stretch.
    key_stretch: u64,
}

// A track is worked on by one thread at a time, but not always by the same one.
const _: fn() = || {
    fn sent<T: Send>() {}
    sent::<Track>();
};

/// [`EngineCommand::SetFrozen`] of a track.
struct Frozen {
    /// The track was frozen since it was made: its clips are the baked sound, which never
    /// goes through the slots, heard or not.
    known: bool,
    on: bool,
    /// 0: the instrument and the slots are heard; 1: the baked sound is.
    level: Ramp,
}

impl Frozen {
    fn off() -> Frozen {
        Frozen {
            known: false,
            on: false,
            level: Ramp::at(0.0),
        }
    }

    /// The baked sound is heard, or about to be.
    fn baked(&self) -> bool {
        self.on || !self.level.silent()
    }

    /// Only the baked sound is heard: the instrument and the slots rest.
    fn full(&self) -> bool {
        self.on && self.level.steady() && self.level.now() == 1.0
    }
}

struct VoiceState {
    voice: Voice,
    /// 0 to 1, on its way to where `voice.on` and the input put it.
    gain: f32,
    /// The voice went through its effects since it was last silent.
    fx_ran: bool,
}

impl VoiceState {
    /// `live`: the input has frames for this block. `bus`: the input's channels over the
    /// stretch. `fx`: what the voice goes through before its gain, so that it comes and goes
    /// with its reverb.
    #[allow(clippy::too_many_arguments)]
    fn render(
        &mut self,
        left: &mut [f32],
        right: &mut [f32],
        bus: &[Box<[f32]>; MAX_INPUT_CHANNELS],
        from: usize,
        live: bool,
        ramp: u32,
        fx: Option<&mut (dyn Effect + 'static)>,
        ctx: &EffectContext,
    ) {
        let target = if self.voice.on && live { 1.0 } else { 0.0 };
        if self.gain == 0.0 && target == 0.0 {
            left.fill(0.0);
            right.fill(0.0);
            // What the effects still hold is not heard when the voice comes back.
            if let (true, Some(fx)) = (std::mem::take(&mut self.fx_ran), fx) {
                fx.reset();
            }
            return;
        }
        let step = 1.0 / ramp.max(1) as f32;
        let channel = |ch: u8| &bus[usize::from(ch).min(MAX_INPUT_CHANNELS - 1)][from..];
        let (in_l, in_r) = (channel(self.voice.left), channel(self.voice.right));
        if let Some(fx) = fx.filter(|_| !left.is_empty()) {
            let frames = left.len();
            left.copy_from_slice(&in_l[..frames]);
            right.copy_from_slice(&in_r[..frames]);
            fx.process(left, right, ctx);
            self.fx_ran = true;
            for (l, r) in left.iter_mut().zip(right.iter_mut()) {
                self.step_gain(target, step);
                *l *= self.gain;
                *r *= self.gain;
            }
            return;
        }
        for (i, (l, r)) in left.iter_mut().zip(right.iter_mut()).enumerate() {
            self.step_gain(target, step);
            *l = in_l[i] * self.gain;
            *r = in_r[i] * self.gain;
        }
    }

    #[inline]
    fn step_gain(&mut self, target: f32, step: f32) {
        self.gain = if target > self.gain {
            (self.gain + step).min(1.0)
        } else {
            (self.gain - step).max(target)
        };
    }
}

/// The song clock on the audio thread (docs/architecture.md 21-3).
///
/// The position is never added up block by block. It is `frames` whole frames after the
/// anchor, and the anchor is a place on the map: the tick is `map.tick_at(anchor_sec + frames /
/// sample rate)`, and the frame of a tick is `map.frame_of(tick, anchor_sec, …)`, both worked
/// out from the anchor in one go, so the answer is the same after ten minutes as after one bar.
/// A new anchor is set where playing starts, where the loop goes round, where the position is
/// moved, where the count-in ends, and when the map or the sample rate changes.
struct Transport {
    state: TransportState,
    map: Arc<TempoMap>,
    map_gen: u32,
    sample_rate: f64,
    /// The position at `frames == 0`, exactly.
    anchor_tick: f64,
    /// `anchor_tick` in the map's seconds.
    anchor_sec: f64,
    /// Frames rendered since the anchor.
    frames: u64,
    /// The latest tick the position is known to have reached: the anchor, or a tempo point or
    /// meter change it went over. What is told of tempo and meter at a frame is never from
    /// before it, even when the last bits of the f64 put the frame a hair before that tick.
    passed_tick: f64,
    /// Goes up whenever the frame of a tick, worked out before, may no longer hold.
    serial: u64,
    count_in: CountIn,
    looping: bool,
    loop_start: u64,
    loop_end: u64,
    /// The position has not passed `loop_end` since it last moved by a jump. A play that starts
    /// after the loop does not go round.
    before_loop_end: bool,
    /// The first frame at or past `loop_end`.
    loop_end_frame: u64,
    loop_start_sec: f64,
    metronome: bool,
    /// The metronome is quiet while playing (`EngineCommand::SetClick`).
    click_recording_only: bool,
    /// Next beat to click, and its frame.
    next_click: Beat,
    click_frame: u64,
    /// The next tempo point or meter change, and its frame (`u64::MAX` when there is none).
    cut_tick: Option<u64>,
    cut_frame: u64,
    record_from: u64,
    /// Ticks per beat of the meter at `record_from`.
    record_beat: u32,
    /// Ticks per click of the metronome there.
    record_click: u32,
    /// Where the current play or recording started; a stop that cannot be placed returns here.
    run_from: u64,
    muted: TrackSet,
    /// Mute and solo: never play their sequence.
    silent: TrackSet,
    /// The tracks whose baked sound is all that is heard ([`EngineCommand::SetFrozen`]):
    /// their sequences are not sent.
    frozen: TrackSet,
    /// `EngineCommand::RecordRange`, until the next recording starts and takes it.
    next_rec_range: Option<(f64, f64)>,
    /// The range of the recording going on: `muted` counts only inside it.
    rec_range: Option<(f64, f64)>,
    session: u32,
    lap: u32,
    /// [`Recorded::Recent`]: the run going on, and how often the loop went round in it.
    run: u32,
    run_lap: u32,
    /// After `RecordHere`: the session whose playing stretches, already sent to the DAC, still
    /// carry keys into this recording.
    punched: Option<u32>,
    /// [`EngineCommand::JumpAt`] that waits: `(at, to)`, and the run it was asked in.
    jump: Option<(u64, u64, u32)>,
    /// The first frame at or past the jump's `at`.
    jump_frame: u64,
}

/// The count-in is not on the map: it is a straight line at the tempo and meter of the place
/// the recording starts from, and its clicks are that meter's clicks, carried on backwards.
#[derive(Clone, Copy, Default)]
struct CountIn {
    ticks_per_s: f64,
    /// The first frame at or past `record_from`.
    end_frame: u64,
    /// The head of the bar `record_from` is in.
    bar_tick: i64,
    ticks_per_click: i64,
    clicks_per_bar: i64,
}

/// A position within a millionth of a tick of a whole tick is that tick: the last bits of the
/// f64 must not put a beat or a note that is due right now behind the position.
fn snap(tick: f64) -> f64 {
    let whole = tick.round();
    if (tick - whole).abs() < 1e-6 {
        whole
    } else {
        tick
    }
}

impl Track {
    fn empty() -> Track {
        Track {
            instrument: None,
            aside: None,
            aside_left: 0,
            fading: None,
            fade_left: 0,
            strip: Strip::new(),
            lane: Lane::default(),
            lookahead: 0,
            ahead_wrapped: false,
            due: u64::MAX,
            due_key: None,
            auto: None,
            holds: [None; HOLDS],
            knobs: KNOB_DEFAULTS,
            steered: false,
            sends_steered: [false; RETURNS],
            mute_due: u64::MAX,
            auto_silent: false,
            voice: None,
            clips: ClipPlayer::new(),
            arp: Arp::default(),
            voice_fx: None,
            heard: Ramp::at(1.0),
            route: Route::default(),
            frozen: Frozen::off(),
            clip_ahead: 0,
            bufs: Bufs::default(),
            cuts: Box::default(),
            cut_count: 0,
            begun: None,
            stepped: false,
            key_stretch: 0,
        }
    }

    /// A seat of an engine whose pieces are at most `max_frames` long.
    fn seat(max_frames: usize) -> Track {
        Track {
            bufs: Bufs::new(max_frames),
            cuts: vec![0; max_frames].into_boxed_slice(),
            ..Track::empty()
        }
    }

    /// The job's word for the stretch that ends at `to` of the piece.
    fn say(&mut self, to: usize, cut: Cut) {
        self.cuts[self.cut_count] = cut.pack(to);
        self.cut_count += 1;
    }

    /// What is due at the frame of `now` on the track, number `index`: its mute lane, then
    /// what its sequence has for that frame. Only while the song moves.
    fn step(&mut self, now: Now, index: usize) {
        self.mute_lane(now, index);
        if now.t.lane_plays(index, self.auto_silent) {
            self.play_due(now);
        }
    }

    /// Frames from the frame of `now` to the next one where [`Track::step`] has work, at
    /// most `limit` and at least 1: the next event of the sequence, the next change of the
    /// mute lane, the loop's end for a lane that reads ahead. Call it after `step`, which
    /// works out what the lane has next.
    fn frames_to_point(&self, now: Now, index: usize, limit: usize) -> usize {
        let t = now.t;
        let mut n = (limit as u64).min(self.mute_due.saturating_sub(now.frames));
        if t.lane_plays(index, self.auto_silent) {
            let at = now.frames + u64::from(self.lookahead);
            n = n.min(self.due.saturating_sub(at));
            // Where a lane that reads ahead goes round the loop by itself.
            if self.lookahead > 0 && !self.ahead_wrapped && t.loop_active() {
                n = n.min(t.loop_end_frame.saturating_sub(at));
            }
        }
        n.max(1) as usize
    }

    /// The track's own instrument (the one set aside while another is tried out) takes the
    /// knobs the hand put, each one that no lane plays now.
    fn apply_knobs(&mut self) {
        let own = match self.aside.as_deref_mut() {
            Some(own) => own,
            None => match self.instrument.as_deref_mut() {
                Some(own) => own,
                None => return,
            },
        };
        for (knob, &place) in self.knobs.iter().enumerate() {
            let knob = knob as u32;
            if !self
                .auto
                .as_deref()
                .is_some_and(|set| set.plays_instrument(knob))
            {
                own.set_knob(knob, place);
            }
        }
    }

    /// Another instrument is on the seat: it takes the hand's knobs, and the lanes of its
    /// parameters are sent again.
    fn instrument_changed(&mut self) {
        self.apply_knobs();
        if let Some(set) = self.auto.as_deref_mut() {
            set.resend_instrument();
        }
    }

    /// The frame, counted from the anchor, where the song comes to the lane's next event
    /// (`u64::MAX` when there is none). A lane that has gone round the loop ahead of the song
    /// counts on from the loop's end, as the song will.
    fn next_due(&mut self, t: &Transport) -> u64 {
        let key = (self.lane.place(), t.serial, self.ahead_wrapped);
        if self.due_key != Some(key) {
            self.due_key = Some(key);
            self.due = match self.lane.next_tick() {
                None => u64::MAX,
                Some(tick) if self.ahead_wrapped => t
                    .loop_end_frame
                    .saturating_add(t.map.frame_of(tick as f64, t.loop_start_sec, t.sample_rate)),
                Some(tick) => t.frame_of(tick as f64),
            };
        }
        self.due
    }

    /// Sends what the sequence has for the next frame.
    ///
    /// A lane that reads ahead comes to the loop's end before the song does. It goes round by
    /// itself there, so that the notes at the loop's start are sent early like any others, and
    /// the song's own jump later leaves it alone.
    fn play_due(&mut self, now: Now) {
        let t = now.t;
        let at = now.frames + u64::from(self.lookahead);
        if self.lookahead > 0 && !self.ahead_wrapped && t.loop_active() && at >= t.loop_end_frame {
            self.lane
                .fire_before(t.loop_end, self.instrument.as_deref_mut());
            self.lane.silence_at_loop(self.instrument.as_deref_mut());
            let start = t.loop_start;
            self.lane
                .seek(|tick| tick < start, self.instrument.as_deref_mut());
            self.ahead_wrapped = true;
        }
        while self.next_due(t) <= at {
            self.lane.fire_next(self.instrument.as_deref_mut());
        }
    }

    /// Puts the lane at the song's position and chases its controls.
    fn seek_lane(&mut self, now: Now) {
        let t = now.t;
        // At the song's position, not ahead of it: what lies inside the lookahead is sent
        // at once by the next `play_due` and sounds late, rather than not at all.
        self.ahead_wrapped = false;
        let instrument = self.instrument.as_deref_mut();
        if now.frames == 0 {
            let at = t.anchor_tick;
            self.lane.seek(|tick| (tick as f64) < at, instrument);
        } else {
            // By frames, as `play_due` sends them: an event due at this very frame is
            // still to come, whatever the last bits of the position say.
            self.lane
                .seek(|tick| t.frame_of(tick as f64) < now.frames, instrument);
        }
    }

    /// The mute lane of the track, number `index`, read where its sequence is read: muted, it
    /// lets go of what its sequence holds; let play, it picks up at the position. The range
    /// of a recording (`Transport::rec_range`) mutes a recorded track the same way while it
    /// is inside it.
    fn mute_lane(&mut self, now: Now, index: usize) {
        let t = now.t;
        let ahead = u64::from(self.lookahead);
        let (muted, due) = match self.auto.as_deref() {
            Some(set) => {
                let tick = now.tick_ahead(ahead);
                let due = (set.next_mute_change(tick))
                    .and_then(|change| now.frames_to(change as f64, ahead))
                    .map_or(u64::MAX, |frames| now.frames + frames);
                (set.mute_at(tick).unwrap_or(false), due)
            }
            None => (false, u64::MAX),
        };
        let ranged = (t.rec_range)
            .filter(|_| t.state == TransportState::Recording && t.muted.contains(index));
        let (muted, due) = match ranged {
            Some((start, end)) => {
                let tick = now.tick_ahead(ahead);
                let edge = [start, end].into_iter().find(|edge| tick < *edge);
                let edge_due = edge
                    .and_then(|edge| now.frames_to(edge, ahead))
                    .map_or(u64::MAX, |frames| now.frames + frames);
                (muted || (start..end).contains(&tick), due.min(edge_due))
            }
            None => (muted, due),
        };
        self.mute_due = due;
        if muted == self.auto_silent {
            return;
        }
        self.auto_silent = muted;
        if muted {
            self.lane.silence(self.instrument.as_deref_mut());
        } else if t.lane_plays(index, false) {
            self.seek_lane(now);
        }
    }

    /// The automation of a stretch of `frames` that comes before the instrument is asked for
    /// it: the points of its parameters. None while only the baked sound is heard: the
    /// instrument is not rendered then, and a plugin's would wait in its ring for the thaw.
    fn automate(&mut self, now: Now, frames: usize) {
        let Some(set) = self.auto.as_deref_mut() else {
            return;
        };
        // While another instrument is tried out in its place, the lanes of the track's
        // own are not its.
        if set.has_instrument()
            && self.aside.is_none()
            && !self.frozen.full()
            && let Some(instrument) = self.instrument.as_deref_mut()
        {
            set.instrument_points(&now, u64::from(self.lookahead), frames, instrument);
        }
    }

    /// The instruments of the track are told where the song is at the head of the stretch of
    /// `frames` that comes next, and the one that renders in another process starts on it now.
    /// `heard_us`: when the stretch reaches the ear through the master; an instrument outside
    /// meloet sends what it was given so that its sound comes with it.
    fn ask_at(&mut self, told: &PluginTransport, frames: usize, heard_us: f64, us_per_frame: f64) {
        for old in [&mut self.fading, &mut self.aside].into_iter().flatten() {
            old.told(told);
        }
        if let Some(instrument) = self.instrument.as_mut() {
            let ahead = self.lookahead.saturating_sub(instrument.latency());
            instrument.told(told);
            instrument.ask_at(frames, heard_us + f64::from(ahead) * us_per_frame);
        }
    }

    /// `old` was replaced: it fades out from here. One that was still fading goes back at once.
    fn fade_out(
        &mut self,
        old: Box<dyn Instrument>,
        frames: u32,
        retired: &mut Producer<Box<dyn Instrument>>,
    ) {
        if let Some(before) = self.fading.replace(old) {
            // Cannot fail: every command is taken only while three fit, and this is the only
            // producer.
            let _ = retired.push(before);
        }
        self.fade_left = frames;
    }

    /// Nothing sounds here and nothing is about to: a change to the strip need not be smooth.
    /// The other tracks the slots of this one, track `me` of `n`, hear.
    fn hears(&self, me: usize, n: usize) -> impl Iterator<Item = usize> + '_ {
        self.strip.keys().filter(move |&s| s < n && s != me)
    }

    /// As [`Track::empty`] made it, in all that the work of every stretch reads.
    fn is_pristine(&self) -> bool {
        self.is_empty()
            && self.voice_fx.is_none()
            && self.auto.is_none()
            && self.lane.is_empty()
            && self.route.to.is_none()
            && self.route.from.is_none()
            && self.mute_due == u64::MAX
            && self.lookahead == 0
            && !self.frozen.known
    }

    fn is_empty(&self) -> bool {
        self.instrument.is_none()
            && self.fading.is_none()
            && self.aside.is_none()
            && self.voice.is_none()
            && !(self.clips.is_active() && !self.frozen.known)
            && !self.frozen.baked()
    }

    /// Ends the fades without rendering them. Not on the audio thread while a stream runs.
    fn end_fades(&mut self, retired: &mut Producer<Box<dyn Instrument>>) {
        if self.aside_left > 0 {
            self.aside_left = 0;
            if let Some(own) = self.aside.as_mut() {
                own.reset();
            }
        }
        self.fade_left = 0;
        self.heard.snap();
        let level = if self.frozen.on { 1.0 } else { 0.0 };
        self.frozen.level = Ramp::at(level);
        if !retired.is_full()
            && let Some(old) = self.fading.take()
        {
            let _ = retired.push(old);
        }
    }
}

fn fade_frames(sample_rate: f32) -> u32 {
    ((FADE_S * sample_rate) as u32).max(1)
}

fn ramp_frames(sample_rate: f32) -> u32 {
    ((RAMP_S * sample_rate) as u32).max(1)
}

/// The song's seats below `high` and the audition seat (the last one), with their numbers.
fn in_use(tracks: &mut [Track], high: usize) -> impl Iterator<Item = (usize, &mut Track)> {
    let audition = tracks.len() - 1;
    let (song, last) = tracks.split_at_mut(audition);
    (song[..high].iter_mut().enumerate()).chain(last.iter_mut().map(move |t| (audition, t)))
}

/// The highest seat below `below` (the audition seat) that `command` names. Every command is
/// listed, so that a new one has to say which seats it touches.
fn seat_named(command: &EngineCommand, below: usize) -> Option<usize> {
    use EngineCommand as C;
    let highest = |seats: &[Option<usize>]| {
        seats
            .iter()
            .flatten()
            .filter(|&&s| s < below)
            .max()
            .copied()
    };
    let strip = |strip: &MixStrip| match strip {
        MixStrip::Track(track) => highest(&[Some(*track)]),
        MixStrip::Return(_) | MixStrip::Master | MixStrip::Folder(_) => None,
    };
    match command {
        C::SwapInstrument { track, .. }
        | C::SetSends { track, .. }
        | C::SetKnobs { track, .. }
        | C::SetPlayTarget { track }
        | C::TryInstrument { track, .. }
        | C::EndTrial { track, .. }
        | C::ClearTrack { track }
        | C::Audition { track, .. }
        | C::SwapSequence { track, .. }
        | C::GrowSequence { track, .. }
        | C::SetAutomation { track, .. }
        | C::HoldLane { track, .. }
        | C::SetVoice { track, .. }
        | C::SetStream { track, .. }
        | C::SetClips { track, .. }
        | C::SpliceClips { track }
        | C::SetArp { track, .. }
        | C::SetVoiceEffects { track, .. }
        | C::SetVoiceEffectParam { track, .. }
        | C::SetTrackFolder { track, .. }
        | C::SetFrozen { track, .. } => highest(&[Some(*track)]),
        C::SetStrip { strip: s, .. }
        | C::SetEffect { strip: s, .. }
        | C::SetBypass { strip: s, .. }
        | C::MoveEffect { strip: s, .. }
        | C::SetEffectParam { strip: s, .. } => strip(s),
        C::SetListenSlot { at, .. } => at.as_ref().and_then(|(s, _)| strip(s)),
        C::SetWatchSlot { at, .. } => at.as_ref().and_then(|(s, _)| strip(s)),
        C::MoveInstrument { from, to } => highest(&[Some(*from), Some(*to)]),
        C::SetKey { track, source, .. } => highest(&[Some(*track), *source]),
        C::SetSilentTracks { tracks } | C::SetKeyOnlyTracks { tracks } => tracks.last_below(below),
        C::Record { muted, .. } | C::RecordHere { muted } | C::SetRecordMuted { muted } => {
            muted.last_below(below)
        }
        C::SetKeyRoutes { routes } => (routes.also.iter().flatten())
            .map(|(t, _)| usize::from(*t))
            .filter(|s| *s < below)
            .max(),
        C::ClearPlayTarget
        | C::PlaySample { .. }
        | C::StopSample
        | C::TestTone
        | C::AllNotesOff
        | C::AuditionOff
        | C::SetTempoMap { .. }
        | C::SetMasterAutomation { .. }
        | C::HoldMasterLane { .. }
        | C::SetInput { .. }
        | C::Probe
        | C::SetLoop { .. }
        | C::SetMetronome { .. }
        | C::SetMonoListen { .. }
        | C::SetClick { .. }
        | C::Play { .. }
        | C::RecordRange { .. }
        | C::Stop { .. }
        | C::Locate { .. }
        | C::SetReference { .. }
        | C::ClearFolder { .. }
        | C::SetFolderOut { .. }
        | C::PlaySampleOnBeat { .. }
        | C::JumpAt { .. }
        | C::SetListenTrim { .. }
        | C::SetMidiClock { .. } => None,
    }
}

impl Transport {
    fn new(sample_rate: u32) -> Self {
        // 120.00 and 4/4 until the song's map arrives.
        let tempo = Tempo::from_centi(12_000).expect("120.00 is a tempo");
        let map = Arc::new(TempoMap::new(&Timeline::new(tempo, Meter::FOUR_FOUR)));
        let mut transport = Transport {
            state: TransportState::Stopped,
            map,
            map_gen: 0,
            sample_rate: f64::from(sample_rate),
            anchor_tick: 0.0,
            anchor_sec: 0.0,
            frames: 0,
            passed_tick: 0.0,
            serial: 0,
            count_in: CountIn::default(),
            looping: false,
            loop_start: 0,
            loop_end: 0,
            before_loop_end: false,
            loop_end_frame: 0,
            loop_start_sec: 0.0,
            metronome: false,
            click_recording_only: false,
            next_click: Beat {
                tick: 0,
                downbeat: true,
            },
            click_frame: 0,
            cut_tick: None,
            cut_frame: u64::MAX,
            record_from: 0,
            record_beat: TICKS_PER_QUARTER as u32,
            record_click: TICKS_PER_QUARTER as u32,
            run_from: 0,
            muted: TrackSet::default(),
            silent: TrackSet::default(),
            frozen: TrackSet::default(),
            next_rec_range: None,
            rec_range: None,
            session: 0,
            lap: 0,
            run: 0,
            run_lap: 0,
            punched: None,
            jump: None,
            jump_frame: u64::MAX,
        };
        transport.set_pos(0.0);
        transport
    }

    /// The transport where it stands.
    fn now(&self) -> Now<'_> {
        Now {
            t: self,
            frames: self.frames,
        }
    }

    /// The position of the next frame to render.
    fn tick(&self) -> f64 {
        self.now().tick()
    }

    /// Counting frames from the anchor, the first frame at `tick` or past it.
    fn frame_of(&self, tick: f64) -> u64 {
        if self.state == TransportState::CountIn {
            // The same guard as `TempoMap::frame_of`.
            let frames = (tick - self.anchor_tick) / self.count_in.ticks_per_s * self.sample_rate;
            (frames - 1e-6).ceil().max(0.0) as u64
        } else {
            self.map.frame_of(tick, self.anchor_sec, self.sample_rate)
        }
    }

    /// Ticks per second at `tick`.
    fn speed_at(&self, tick: f64) -> f64 {
        match self.state {
            TransportState::Stopped => 0.0,
            TransportState::CountIn => self.count_in.ticks_per_s,
            _ => self.map.tempo_at(tick) * TICKS_PER_S_PER_BPM,
        }
    }

    /// The map to read `segment` with, if it was rendered on this one.
    fn map_for(&self, segment: &Segment) -> Option<&TempoMap> {
        (segment.map_gen == self.map_gen).then_some(&*self.map)
    }

    /// A new anchor at `tick`. Set the state first: a count-in is laid out from here.
    fn set_pos(&mut self, tick: f64) {
        self.anchor_tick = tick;
        self.anchor_sec = self.map.seconds_at(tick);
        self.frames = 0;
        self.passed_tick = tick;
        self.before_loop_end = tick < self.loop_end as f64;
        self.aim_record_beat();
        if self.state == TransportState::CountIn {
            let at = self.map.meter_at(self.record_from);
            self.count_in = CountIn {
                ticks_per_s: self.map.tempo_at(self.record_from as f64) * TICKS_PER_S_PER_BPM,
                end_frame: 0,
                bar_tick: at.bar_tick as i64,
                ticks_per_click: at.meter.ticks_per_click() as i64,
                clicks_per_bar: i64::from(at.meter.clicks_per_bar()),
            };
            self.count_in.end_frame = self.frame_of(self.record_from as f64);
            let c = &self.count_in;
            let beats = ((tick - c.bar_tick as f64) / c.ticks_per_click as f64).ceil() as i64;
            self.next_click = Beat {
                tick: c.bar_tick + beats * c.ticks_per_click,
                downbeat: beats.rem_euclid(c.clicks_per_bar) == 0,
            };
            self.cut_tick = None;
        } else {
            self.next_click = self.map.next_click(tick);
            self.cut_tick = self.map.next_change(tick);
        }
        self.click_frame = self.frame_of(self.next_click.tick as f64);
        self.cut_frame = self
            .cut_tick
            .map_or(u64::MAX, |cut| self.frame_of(cut as f64));
        self.aim_loop();
    }

    fn aim_record_beat(&mut self) {
        let meter = self.map.meter_at(self.record_from).meter;
        self.record_beat = meter.ticks_per_beat() as u32;
        self.record_click = meter.ticks_per_click() as u32;
    }

    fn aim_loop(&mut self) {
        self.serial += 1;
        self.loop_start_sec = self.map.seconds_at(self.loop_start as f64);
        self.loop_end_frame = self.frame_of(self.loop_end as f64);
        self.jump_frame = match self.jump {
            Some((at, ..)) => self.frame_of(at as f64),
            None => u64::MAX,
        };
    }

    /// The jump that waits in the run going on, and its frame.
    fn jump_due(&self) -> Option<(u64, u64, u64)> {
        let (at, to, run) = self.jump?;
        (run == self.run && self.state == TransportState::Playing).then_some((
            at,
            to,
            self.jump_frame,
        ))
    }

    /// After the click of `next_click`: the beat after it.
    fn advance_click(&mut self) {
        if self.state == TransportState::CountIn {
            let c = &self.count_in;
            let tick = self.next_click.tick + c.ticks_per_click;
            let beats = (tick - c.bar_tick).div_euclid(c.ticks_per_click);
            self.next_click = Beat {
                tick,
                downbeat: beats.rem_euclid(c.clicks_per_bar) == 0,
            };
        } else {
            self.next_click = self.map.next_click((self.next_click.tick + 1) as f64);
        }
        self.click_frame = self.frame_of(self.next_click.tick as f64);
    }

    /// After the position went over `cut_tick`: the change after it.
    fn advance_cut(&mut self) {
        if let Some(cut) = self.cut_tick {
            self.passed_tick = self.passed_tick.max(cut as f64);
            self.cut_tick = self.map.next_change(cut as f64);
        }
        self.cut_frame = self
            .cut_tick
            .map_or(u64::MAX, |cut| self.frame_of(cut as f64));
    }

    fn loop_active(&self) -> bool {
        self.looping
            && self.loop_end > self.loop_start
            && self.before_loop_end
            && matches!(
                self.state,
                TransportState::Playing | TransportState::Recording
            )
    }

    /// The sequence of the track is sent to its instrument now. `auto_silent`: the track's
    /// (`Track::auto_silent`).
    fn lane_plays(&self, track: usize, auto_silent: bool) -> bool {
        !self.frozen.contains(track) && self.clips_play(track, auto_silent)
    }

    /// The clips of the track sound now: as its sequence would, frozen or not.
    fn clips_play(&self, track: usize, auto_silent: bool) -> bool {
        if self.silent.contains(track) || auto_silent {
            return false;
        }
        match self.state {
            TransportState::Playing => true,
            // With a range, the tracks inside it are `auto_silent`.
            TransportState::Recording => !self.muted.contains(track) || self.rec_range.is_some(),
            _ => false,
        }
    }

    /// The loop as the read-ahead thread is to lay it out for a play from the place of
    /// [`Transport::stream_place`].
    fn stream_loop(&self) -> Option<(u64, u64)> {
        let before_end = match self.state {
            TransportState::CountIn => self.record_from < self.loop_end,
            _ => self.before_loop_end,
        };
        (self.looping && self.loop_end > self.loop_start && before_end)
            .then_some((self.loop_start, self.loop_end))
    }

    /// Where the vocal clips are read from next. While counting in, that is where the
    /// recording will start: the rings are full when the count-in ends.
    fn stream_place(&self) -> StreamPlace {
        let (anchor_sec, frame) = match self.state {
            TransportState::CountIn => (self.map.seconds_at(self.record_from as f64), 0),
            _ => (self.anchor_sec, self.frames),
        };
        StreamPlace {
            map_gen: self.map_gen,
            anchor_sec,
            frame,
            loop_ticks: self.stream_loop(),
        }
    }

    fn click_audible(&self) -> bool {
        match self.state {
            TransportState::CountIn => true,
            TransportState::Playing => self.metronome && !self.click_recording_only,
            TransportState::Recording => self.metronome,
            TransportState::Stopped => false,
        }
    }
}

/// The transport seen from a frame of the stretch being rendered: all of the transport that
/// counts on from [`Transport::frames`] is asked of this, so that a track can be further into
/// the stretch than the transport says. Between two points where the song changes for every
/// track nothing of the transport but `frames` moves.
#[derive(Clone, Copy)]
struct Now<'a> {
    t: &'a Transport,
    /// As [`Transport::frames`], for the next frame to render here.
    frames: u64,
}

impl<'a> Now<'a> {
    /// `frames` further on, as the transport will stand once it has rendered them.
    fn after(self, frames: usize) -> Now<'a> {
        let moved = match self.t.state.is_moving() {
            true => frames as u64,
            false => 0,
        };
        Now {
            t: self.t,
            frames: self.frames + moved,
        }
    }

    /// The position of the next frame to render.
    fn tick(&self) -> f64 {
        let t = self.t;
        if self.frames == 0 {
            return t.anchor_tick;
        }
        let since = self.frames as f64 / t.sample_rate;
        if t.state == TransportState::CountIn {
            t.anchor_tick + since * t.count_in.ticks_per_s
        } else {
            t.map.tick_at(t.anchor_sec + since)
        }
    }

    /// [`Now::tick`] for what is told of the tempo and the meter there.
    fn head_tick(&self) -> f64 {
        self.tick().max(self.t.passed_tick)
    }

    /// What plugins and effects are told of the song, at the next frame.
    fn for_plugins(&self) -> PluginTransport {
        let t = self.t;
        let mut flags = 0;
        if matches!(t.state, TransportState::Playing | TransportState::Recording) {
            flags |= PluginTransport::PLAYING;
        }
        if t.state == TransportState::Recording {
            flags |= PluginTransport::RECORDING;
        }
        if t.loop_active() {
            flags |= PluginTransport::LOOPING;
        }
        let quarter = TICKS_PER_QUARTER as f64;
        let tick = self.head_tick();
        let (meter, bar, bar_tick, tempo_bpm, seconds) = if t.state == TransportState::CountIn {
            let c = &t.count_in;
            let at = t.map.meter_at(t.record_from);
            let per_bar = (c.ticks_per_click * c.clicks_per_bar) as f64;
            let bars = ((tick - c.bar_tick as f64) / per_bar).floor();
            let bar_tick = bars * per_bar;
            // Counted back from where the recording starts.
            let seconds = t.map.seconds_at(t.record_from as f64)
                - (t.record_from as f64 - tick) / c.ticks_per_s;
            (
                at.meter,
                (at.bar as f64 + bars).max(0.0) as u64,
                c.bar_tick as f64 + bar_tick,
                c.ticks_per_s / TICKS_PER_S_PER_BPM,
                seconds,
            )
        } else {
            let at = t.map.meter_at(tick.max(0.0) as u64);
            (
                at.meter,
                at.bar,
                at.bar_tick as f64,
                t.map.tempo_at(tick),
                t.anchor_sec + self.frames as f64 / t.sample_rate,
            )
        };
        PluginTransport {
            flags,
            meter_num: u16::from(meter.num()),
            meter_den: u16::from(meter.den()),
            tempo_bpm,
            position_quarters: tick / quarter,
            bar_start_quarters: bar_tick / quarter,
            loop_start_quarters: t.loop_start as f64 / quarter,
            loop_end_quarters: t.loop_end as f64 / quarter,
            position_frames: (seconds * t.sample_rate).round() as i64,
            bar,
        }
    }

    /// The song's place for a track that reads `lookahead` frames ahead; `None` while the
    /// song does not move.
    fn stream_now(&self, lookahead: u32) -> Option<StreamNow> {
        let t = self.t;
        matches!(t.state, TransportState::Playing | TransportState::Recording).then(|| StreamNow {
            at: self.frames + u64::from(lookahead),
            anchor_sec: t.anchor_sec,
            sample_rate: t.sample_rate,
            wrap: (t.loop_active()).then_some((t.loop_end_frame, t.loop_start_sec)),
        })
    }
}

impl AutoClock for Now<'_> {
    fn tick_ahead(&self, ahead: u64) -> f64 {
        let t = self.t;
        let at = self.frames + ahead;
        match t.state {
            TransportState::Stopped => self.tick(),
            TransportState::CountIn => {
                t.anchor_tick + at as f64 / t.sample_rate * t.count_in.ticks_per_s
            }
            _ if t.loop_active() && at >= t.loop_end_frame => {
                let past = (at - t.loop_end_frame) as f64 / t.sample_rate;
                t.map.tick_at(t.loop_start_sec + past)
            }
            _ => t.map.tick_at(t.anchor_sec + at as f64 / t.sample_rate),
        }
    }

    fn frames_to(&self, tick: f64, ahead: u64) -> Option<u64> {
        let t = self.t;
        let from = self.frames + ahead;
        let looped = t.loop_active();
        if !t.state.is_moving() || looped && from >= t.loop_end_frame {
            return None;
        }
        let frame = t.frame_of(tick);
        if looped && frame >= t.loop_end_frame {
            return None;
        }
        Some(frame.saturating_sub(from))
    }
}

/// Two soft notes, about -12 dBFS, 0.6 s.
struct TestTone {
    frame: usize,
    total: usize,
    phase: [f32; 2],
}

impl TestTone {
    const NOTES_HZ: [f32; 2] = [783.99, 1046.50];
    const SECOND_NOTE_S: f32 = 0.16;
    const LENGTH_S: f32 = 0.6;
    const LEVEL: f32 = 0.2;

    fn idle() -> Self {
        TestTone {
            frame: 0,
            total: 0,
            phase: [0.0; 2],
        }
    }

    fn start(&mut self, sample_rate: f32) {
        *self = TestTone {
            frame: 0,
            total: (Self::LENGTH_S * sample_rate) as usize,
            phase: [0.0; 2],
        };
    }

    fn sounding(&self) -> bool {
        self.frame < self.total
    }

    fn add(&mut self, left: &mut [f32], right: &mut [f32], sample_rate: f32) {
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            if self.frame >= self.total {
                return;
            }
            let t = self.frame as f32 / sample_rate;
            let mut s = 0.0;
            for (i, hz) in Self::NOTES_HZ.iter().enumerate() {
                let since = t - Self::SECOND_NOTE_S * i as f32;
                if since < 0.0 {
                    continue;
                }
                let env = (since / 0.005).min(1.0) * (-since / 0.16).exp();
                s += env * (TAU * self.phase[i]).sin();
                self.phase[i] = (self.phase[i] + hz / sample_rate).fract();
            }
            let tail = ((Self::LENGTH_S - t) / 0.04).clamp(0.0, 1.0);
            let s = s * tail * Self::LEVEL;
            *l += s;
            *r += s;
            self.frame += 1;
        }
    }
}

/// The click of the latency measurement: [`probe_wave`], once, on both sides.
struct Probe {
    wave: Box<[f32]>,
    /// The next sample of the wave; past its end when nothing sounds.
    at: usize,
    asked: bool,
}

impl Probe {
    /// `silent`: digital zero in place of the wave ([`Engine::silence_probe`]).
    fn new(sample_rate: u32, silent: bool) -> Probe {
        let mut wave = probe_wave(sample_rate).into_boxed_slice();
        if silent {
            wave.fill(0.0);
        }
        Probe {
            at: wave.len(),
            wave,
            asked: false,
        }
    }

    fn sounding(&self) -> bool {
        self.at < self.wave.len()
    }

    fn add(&mut self, left: &mut [f32], right: &mut [f32]) {
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            let Some(sample) = self.wave.get(self.at) else {
                return;
            };
            *l += sample;
            *r += sample;
            self.at += 1;
        }
    }
}

/// Everything [`Engine::new`] makes.
pub struct EngineParts {
    /// Goes to the audio thread (through [`crate::AudioOutput::open`]).
    pub engine: Engine,
    /// Stays with the control side.
    pub handle: EngineHandle,
    /// Goes to the MIDI thread.
    pub midi_in: MidiFeed,
}

/// The part the audio thread owns.
pub struct Engine {
    tracks: Box<[Track]>,
    /// The song's seats below this may hold something; those from it up to the audition seat
    /// were never named by a command and are as [`Track::empty`] makes them. What runs for
    /// every stretch goes over the seats below it and the audition seat only ([`in_use`]).
    high: usize,
    /// The sample seat ([`EngineCommand::PlaySample`]); only its instrument and its fade are used.
    sample: Track,
    /// What waits for the next beat to go on the sample seat
    /// ([`EngineCommand::PlaySampleOnBeat`]).
    sample_next: Option<Box<dyn Instrument>>,
    play_target: Option<usize>,
    key_routes: KeyRoutes,
    /// What the keyboards hold on the tracks of `key_routes.also`.
    also_hands: [Hand; MAX_ALSO_KEYS],
    /// The arpeggio of the play target.
    arp: ArpPlayer,
    commands: Consumer<EngineCommand>,
    retired: Producer<Box<dyn Instrument>>,
    retired_effects: Producer<Box<dyn Effect>>,
    retired_sequences: Producer<Box<Sequence>>,
    retired_maps: Producer<Arc<TempoMap>>,
    retired_autos: Producer<Box<AutoSet>>,
    retired_inputs: Producer<Box<InputFeed>>,
    retired_clips: Producer<Box<ClipTable>>,
    retired_streams: Producer<Box<StreamReader>>,
    /// What the read-ahead thread is told.
    wants: Producer<StreamWant>,
    /// The PC's input, while one is open.
    input: Option<Box<InputFeed>>,
    /// The input's channels over the piece being rendered.
    input_bus: [Box<[f32]>; MAX_INPUT_CHANNELS],
    input_live: bool,
    /// Frames rendered since the engine was made, and where the device block began.
    stream_frame: u64,
    block_frame: u64,
    probe: Probe,
    probe_silent: bool,
    probes: Producer<ProbeSent>,
    analysis: AnalysisTap,
    returns: [Strip; RETURNS],
    /// What the tracks send to each return, over the piece. Only the ones in `returns_fed`
    /// hold this piece's sound.
    return_sums: Box<[[Box<[f32]>; 2]]>,
    /// The returns some track has sent to in the piece being rendered.
    returns_fed: u8,
    /// The returns that were rendered in the last piece: they were sent to, or hold effects.
    returns_live: u8,
    /// The buses of folders, and what goes to them over the piece.
    buses: Box<[Strip]>,
    bus_sums: Box<[[Box<[f32]>; 2]]>,
    /// Where each bus goes, and the order they are rendered in.
    bus_routes: BusRoutes,
    /// The buses some track goes to, or fades out of, in the piece being rendered.
    buses_used: u32,
    /// The buses to be made new once no track goes to them or fades out of them any more
    /// ([`EngineCommand::ClearFolder`]): what fades out of a bus keeps the bus as it was.
    buses_to_clear: u32,
    /// Its fader and pan come before its slots (docs/architecture.md 19-11).
    master_strip: Strip,
    /// How many frames the master's inserts delay everything by in this block: the song
    /// reaches the ear that much after the DAC, and the metronome waits as long.
    ear: u32,
    master_auto: MasterAuto,
    midi: Consumer<MidiIn>,
    /// The keys of the PC keyboard ([`EngineHandle::typed_in`]), read with `midi` in time order.
    typed: Consumer<MidiIn>,
    latency: Producer<LatencyRecord>,
    recorded: Producer<Recorded>,
    clock: Arc<TransportClock>,
    transport: Transport,
    click: Click,
    /// What the next click is made of (`EngineCommand::SetClick`).
    click_sound: ClickSound,
    click_gain: f32,
    /// The stretch being rendered, and the frame of the device block where it began.
    segment: Segment,
    segment_from: usize,
    meters: Arc<EngineMeters>,
    /// What the audio thread renders tracks, buses, returns and the master with.
    scratch: Scratch,
    /// Left and right of the master, as the strips add up.
    sums: [Box<[f32]>; 2],
    /// Left and right of each track after its fader, over the stretch being rendered, for the
    /// slots that hear it ([`EngineCommand::SetKey`]).
    keys: Box<[[Box<[f32]>; 2]]>,
    /// What a slot hears of a track that gave nothing in the stretch.
    key_silence: Box<[f32]>,
    /// The tracks some slot hears.
    key_sources: TrackSet,
    /// The order the tracks are added to the sums in: each after the tracks its slots hear.
    order: Box<[usize]>,
    /// Where each track is in `order`.
    places: Box<[u16]>,
    /// 0 for a track whose slots hear no track before it in `order`, else one more than the
    /// highest of those it hears there: the jobs of one level need nothing of each other.
    levels: Box<[u16]>,
    /// The order the tracks' jobs run in: level after level, each in the order of `order`.
    job_order: Box<[usize]>,
    /// Room for [`Engine::order_tracks`] to count the levels in.
    level_counts: Box<[usize]>,
    /// The jobs run in `order` instead (a test's way to hear that the levels change nothing).
    jobs_in_order: bool,
    /// The metronome over the block. It joins the output after the master's meter is taken,
    /// so the meters show the song only, and the master's fader and limiter leave it alone.
    click_sum: Box<[f32]>,
    sample_rate: f32,
    max_frames: usize,
    plugin_block: Arc<PluginBlock>,
    tone: TestTone,
    /// The track and keys the last `Audition` sounded, until they are let go.
    audition: Option<(usize, Chord)>,
    hand: Hand,
    last_callback: Option<(Instant, f64)>,
    /// What goes out is cut to ±1.0 (0 dB), to spare ears and speakers.
    clamp_out: bool,
    mono: Mono,
    reference: Reference,
    /// What the compared slot needs; and the strip it is on.
    listen: ListenAid,
    listen_strip: Option<MixStrip>,
    /// [`EngineCommand::SetListenTrim`].
    listen_trim: Ramp,
    /// The strip of the watched slot.
    watch_strip: Option<MixStrip>,
    clock_out: ClockOut,
    /// A track that gives nothing in a stretch skips what would only multiply or add zeros,
    /// and the slots that silence would not change (docs/architecture.md 27-1). Off only in
    /// tests that compare.
    skip_silence: bool,
    /// The workers of [`EngineConfig::workers`], none when it is 0.
    crew: Option<Crew<Scratch>>,
    /// When they take part.
    sharing: Sharing,
    /// How many of them take part in the block being rendered (0: none), and what the
    /// tracks' work and the wait for workers came to in it so far.
    sharers: usize,
    block_work_ns: u64,
    block_waited_ns: u64,
    /// The part of that wait in which a worker slept for a plugin's answer.
    block_excused_ns: u64,
    /// The stretches of the song rendered, counted from 1 ([`Track::key_stretch`]).
    stretch: u64,
    /// Room for the jobs of one level, and for those of them that stay on the audio thread.
    batch: Box<[u16]>,
    pinned: [u16; 2],
}

impl Engine {
    #[allow(clippy::new_ret_no_self)]
    pub fn new(config: EngineConfig) -> EngineParts {
        let config = EngineConfig {
            sample_rate: config.sample_rate.max(1),
            max_frames: config.max_frames.max(1),
            max_tracks: config.max_tracks.clamp(1, MAX_TRACKS),
            workers: config.workers.min(MOST_WORKERS),
            worker_priority: config.worker_priority,
        };
        let meters = Arc::new(EngineMeters::new(&config));
        Engine::assemble(config, meters, Arc::new(PluginBlock::default()))
    }

    fn assemble(
        config: EngineConfig,
        meters: Arc<EngineMeters>,
        plugin_block: Arc<PluginBlock>,
    ) -> EngineParts {
        let (command_tx, command_rx) = RingBuffer::new(COMMAND_RING);
        // Every command retires at most three instruments, and commands wait while fewer than
        // three fit.
        let (retired_tx, retired_rx) = RingBuffer::new(config.max_tracks.max(16));
        // Room for every effect of every strip at once; commands wait while those of one
        // strip do not fit.
        let (effects_tx, effects_rx) =
            RingBuffer::new((config.max_tracks + 2 + RETURNS + FOLDER_BUSES) * 2 * INSERT_SLOTS);
        let (sequences_tx, sequences_rx) = RingBuffer::new(config.max_tracks.max(16));
        let (maps_tx, maps_rx) = RingBuffer::new(MAP_RING);
        let (autos_tx, autos_rx) = RingBuffer::new(config.max_tracks.max(16));
        let (inputs_tx, inputs_rx) = RingBuffer::new(INPUT_RING);
        // Every command retires at most two tables, and commands wait while fewer fit.
        let (clips_tx, clips_rx) = RingBuffer::new(config.max_tracks.max(16) * 2);
        let (streams_tx, streams_rx) = RingBuffer::new(config.max_tracks.max(16));
        // The tracks, and the reference.
        let (wants_tx, wants_rx) = want_ring((config.max_tracks + 2) * WANTS_PER_TRACK);
        let (probes_tx, probes_rx) = RingBuffer::new(PROBE_RING);
        let (recorded_tx, recorded_rx) = RingBuffer::new(RECORDED_RING);
        let clock = Arc::new(TransportClock::default());
        let (midi_tx, midi_rx) = RingBuffer::new(MIDI_RING);
        let (typed_tx, typed_rx) = RingBuffer::new(TYPED_RING);
        let (latency_tx, latency_rx) = RingBuffer::new(LATENCY_RING);
        let (clock_out_tx, clock_out_rx) = outside_ring();
        let (analysis_tap, compare_writer, watch_writer, analysis_reader) =
            analysis_ring(config.sample_rate);
        let buffer = || vec![0.0f32; config.max_frames].into_boxed_slice();
        let transport = Transport::new(config.sample_rate);
        let map = transport.map.clone();
        let engine = Engine {
            tracks: (0..=config.max_tracks)
                .map(|_| Track::seat(config.max_frames))
                .collect(),
            high: 0,
            sample: Track::seat(config.max_frames),
            sample_next: None,
            play_target: Some(0),
            key_routes: KeyRoutes::default(),
            also_hands: Default::default(),
            arp: ArpPlayer::new(),
            commands: command_rx,
            retired: retired_tx,
            retired_effects: effects_tx,
            retired_sequences: sequences_tx,
            retired_maps: maps_tx,
            retired_autos: autos_tx,
            retired_inputs: inputs_tx,
            retired_clips: clips_tx,
            retired_streams: streams_tx,
            wants: wants_tx,
            input: None,
            input_bus: std::array::from_fn(|_| buffer()),
            input_live: false,
            stream_frame: 0,
            block_frame: 0,
            probe: Probe::new(config.sample_rate, false),
            probe_silent: false,
            probes: probes_tx,
            analysis: analysis_tap,
            returns: std::array::from_fn(|_| Strip::new()),
            return_sums: (0..RETURNS).map(|_| [buffer(), buffer()]).collect(),
            returns_fed: 0,
            returns_live: 0,
            buses: (0..FOLDER_BUSES).map(|_| Strip::new()).collect(),
            bus_sums: (0..FOLDER_BUSES).map(|_| [buffer(), buffer()]).collect(),
            bus_routes: BusRoutes::new(),
            buses_used: 0,
            buses_to_clear: 0,
            master_strip: Strip::new(),
            ear: 0,
            master_auto: MasterAuto::new(config.max_frames),
            midi: midi_rx,
            typed: typed_rx,
            latency: latency_tx,
            recorded: recorded_tx,
            clock: clock.clone(),
            transport,
            click: Click::idle(),
            click_sound: ClickSound::default(),
            click_gain: 1.0,
            segment: Segment::default(),
            segment_from: 0,
            meters: meters.clone(),
            scratch: Scratch::new(config.max_frames),
            sums: std::array::from_fn(|_| buffer()),
            keys: (0..=config.max_tracks)
                .map(|_| [buffer(), buffer()])
                .collect(),
            key_silence: buffer(),
            key_sources: TrackSet::default(),
            order: (0..=config.max_tracks).collect(),
            places: (0..=config.max_tracks).map(|i| i as u16).collect(),
            levels: vec![0; config.max_tracks + 1].into_boxed_slice(),
            job_order: (0..=config.max_tracks).collect(),
            level_counts: vec![0; config.max_tracks + 2].into_boxed_slice(),
            jobs_in_order: false,
            click_sum: buffer(),
            sample_rate: config.sample_rate as f32,
            max_frames: config.max_frames,
            plugin_block: plugin_block.clone(),
            tone: TestTone::idle(),
            audition: None,
            hand: Hand::default(),
            last_callback: None,
            clamp_out: true,
            mono: Mono::default(),
            reference: Reference::new(config.max_frames, config.sample_rate),
            listen: ListenAid::new(compare_writer, watch_writer),
            listen_strip: None,
            listen_trim: Ramp::at(1.0),
            watch_strip: None,
            clock_out: ClockOut::new(clock_out_tx),
            skip_silence: true,
            crew: (config.workers > 0).then(|| {
                let max_frames = config.max_frames;
                let scratch = || Scratch::new(max_frames);
                let mut crew = Crew::new(config.workers, config.worker_priority, scratch);
                crew.excuse(plugin_block.asleep().clone());
                crew
            }),
            sharing: Sharing::new(),
            sharers: 0,
            block_work_ns: 0,
            block_waited_ns: 0,
            block_excused_ns: 0,
            stretch: 0,
            batch: vec![0; config.max_tracks + 1].into_boxed_slice(),
            pinned: [0; 2],
        };
        let handle = EngineHandle {
            commands: command_tx,
            waiting: VecDeque::new(),
            retired: retired_rx,
            retired_effects: effects_rx,
            retired_sequences: sequences_rx,
            retired_maps: maps_rx,
            retired_autos: autos_rx,
            retired_inputs: inputs_rx,
            retired_clips: clips_rx,
            retired_streams: streams_rx,
            wants: Some(wants_rx),
            probes: probes_rx,
            analysis: Some(analysis_reader),
            map,
            map_gen: 0,
            last_map_gen: 0,
            latency: latency_rx,
            recorded: recorded_rx,
            typed: typed_tx,
            clock,
            meters,
            max_frames: config.max_frames,
            plugin_block,
            clock_out: Some(clock_out_rx),
            workers: config.workers,
            worker_priority: config.worker_priority,
        };
        EngineParts {
            engine,
            handle,
            midi_in: midi_tx,
        }
    }

    pub fn sample_rate(&self) -> u32 {
        self.sample_rate as u32
    }

    pub fn max_frames(&self) -> usize {
        self.max_frames
    }

    pub fn meters(&self) -> &Arc<EngineMeters> {
        &self.meters
    }

    /// How many frames the master's inserts delay everything by. The tracks are already
    /// lined up with one another (their look-ahead); this is what is left at the head of
    /// what comes out, and what an export cuts off there.
    pub fn master_latency(&self) -> u32 {
        self.master_strip.latency()
    }

    /// For tests: every song seat no command has named is still as new, and so may be left
    /// out of the work of every stretch.
    #[doc(hidden)]
    pub fn unnamed_seats_are_empty(&self) -> bool {
        let audition = self.tracks.len() - 1;
        self.tracks[self.high..audition]
            .iter()
            .all(Track::is_pristine)
    }

    /// For tests that compare: every track and slot runs through silence as well.
    #[doc(hidden)]
    pub fn run_silence(&mut self) {
        self.skip_silence = false;
    }

    /// The workers take part in every block, however little there is to do: for an engine
    /// that is not heard while it renders (an export), where a block is as long as its work
    /// takes, and for tests that compare. Without workers nothing changes.
    pub fn crew_always(&mut self) {
        self.sharing.always();
    }

    /// The workers that can take part now ([`crate::crew::Crew::fit`]).
    pub fn crew_fit(&self) -> usize {
        self.crew.as_ref().map_or(0, |crew| crew.fit())
    }

    /// For tests: the threads of the crew spin or yield for random times at every step of
    /// handing out the jobs (0 stops it). Only with the `dev-hooks` feature; without it
    /// nothing happens.
    #[doc(hidden)]
    pub fn crew_jitter(&mut self, seed: u64) {
        #[cfg(feature = "dev-hooks")]
        if let Some(crew) = self.crew.as_mut() {
            crew.set_jitter(seed);
        }
        #[cfg(not(feature = "dev-hooks"))]
        let _ = seed;
    }

    /// For tests on a real output, where nothing may be heard: the click of the latency
    /// measurement is digital zero from now on. It is still sent and told ([`ProbeSent`]), so
    /// the measurement runs its whole way and finds nothing.
    #[doc(hidden)]
    pub fn silence_probe(&mut self) {
        self.probe_silent = true;
        self.probe.wave.fill(0.0);
    }

    /// For tests that compare: the tracks' jobs run in the order the tracks are added to the
    /// sums in, not level after level.
    #[doc(hidden)]
    pub fn run_jobs_in_order(&mut self) {
        self.jobs_in_order = true;
    }

    /// What goes out is no longer cut to ±1.0: for an export, which counts the places over
    /// 0 dB and keeps them in a 32 bit float file. Not numbers still come out as silence.
    pub fn keep_overs(&mut self) {
        self.clamp_out = false;
    }

    /// Get ready for a (new) stream. Call outside the audio thread, while no stream is running
    /// this engine. Every instrument and effect is prepared again, so all notes and tails stop,
    /// and the transport stops where it was (without a [`Recorded::Stopped`]: the caller knows the stream ended).
    pub fn prepare(&mut self, sample_rate: u32) {
        self.sample_rate = sample_rate.max(1) as f32;
        self.meters.sample_rate.store(sample_rate.max(1), Relaxed);
        self.analysis.set_sample_rate(sample_rate.max(1));
        self.listen.delay.forget(fade_frames(self.sample_rate));
        for track in self.tracks.iter_mut() {
            for instrument in track.instrument.iter_mut().chain(track.aside.iter_mut()) {
                instrument.prepare(self.sample_rate, self.max_frames);
            }
            track.aside_left = 0;
            track.fade_left = 0;
            track.lane.forget();
            if let Some(set) = track.auto.as_deref_mut() {
                set.forget();
            }
            track.clips.rest();
        }
        if let Some(set) = self.master_auto.set.as_deref_mut() {
            set.forget();
        }
        self.reference.prepare(sample_rate.max(1));
        self.sample.fade_left = 0;
        // What is still here when the ring is full is dropped, which is allowed on this thread.
        for track in self.tracks.iter_mut().chain([&mut self.sample]) {
            if let Some(old) = track.fading.take() {
                let _ = self.retired.push(old);
            }
        }
        if let Some(old) = self.sample.instrument.take() {
            let _ = self.retired.push(old);
        }
        if let Some(old) = self.sample_next.take() {
            let _ = self.retired.push(old);
        }
        let (rate, max_frames) = (self.sample_rate, self.max_frames);
        for strip in (self.tracks.iter_mut().map(|t| &mut t.strip))
            .chain(&mut self.returns)
            .chain(self.buses.iter_mut())
            .chain([&mut self.master_strip])
        {
            strip.prepare(rate, max_frames, &mut self.retired_effects);
        }
        for fx in self
            .tracks
            .iter_mut()
            .filter_map(|t| t.voice_fx.as_deref_mut())
        {
            fx.prepare(rate, max_frames);
        }
        for track in self.tracks.iter_mut() {
            track.route.left = 0;
        }
        self.bus_routes.end_fades();
        let t = &mut self.transport;
        let tick = snap(t.tick()).floor().max(0.0);
        t.sample_rate = f64::from(sample_rate.max(1));
        if t.state.is_moving() {
            let run = t.run;
            t.run = run.wrapping_add(1);
            t.run_lap = 0;
            let ended = Recorded::RecentEnd {
                run,
                t_us: monotonic_us(),
                at: None,
            };
            if self.recorded.push(ended).is_err() {
                self.meters.record_overflows.fetch_add(1, Relaxed);
            }
        }
        let t = &mut self.transport;
        t.state = TransportState::Stopped;
        t.set_pos(tick);
        t.silent = TrackSet::default();
        for track in self.tracks.iter_mut() {
            track.auto_silent = false;
        }
        self.set_key_only(TrackSet::default(), 0);
        self.tone = TestTone::idle();
        self.probe = Probe::new(sample_rate.max(1), self.probe_silent);
        self.audition = None;
        self.arp_reset();
        self.hand = Hand::default();
        self.also_hands = Default::default();
        self.click = Click::idle();
        self.last_callback = None;
    }

    /// Takes in the commands that wait, without rendering anything. Call outside the audio
    /// thread, while no stream is running this engine: instruments and the play target then
    /// change without a stream. It stops early while the retired rings are full; empty them
    /// ([`EngineHandle::drop_retired`]) and call again.
    pub fn settle(&mut self) {
        self.arp_reset();
        self.hand = Hand::default();
        self.also_hands = Default::default();
        self.read_commands(BlockTiming::default());
        for track in self.tracks.iter_mut().chain([&mut self.sample]) {
            track.end_fades(&mut self.retired);
        }
        for strip in (self.tracks.iter_mut().map(|t| &mut t.strip))
            .chain(&mut self.returns)
            .chain(self.buses.iter_mut())
            .chain([&mut self.master_strip])
        {
            strip.end_fades(&mut self.retired_effects);
        }
        for track in self.tracks.iter_mut() {
            track.route.left = 0;
        }
        self.bus_routes.end_fades();
        self.aim_streams();
    }

    /// The vocal clips of every track fade out, and the read-ahead thread starts again
    /// from the place the song is at when the next block begins.
    fn streams_jump(&mut self) {
        for track in self.tracks.iter_mut() {
            track.clips.jump(false);
        }
        self.reference.clips.jump(false);
    }

    fn aim_streams(&mut self) {
        let place = self.transport.stream_place();
        for (i, track) in in_use(&mut self.tracks, self.high) {
            track.clips.aim(i, track.clip_ahead, place, &mut self.wants);
        }
        (self.reference.clips).aim(REFERENCE_SEAT, 0, place, &mut self.wants);
    }

    /// The strip, and whether a change to it is to be smooth.
    fn strip(&mut self, strip: MixStrip) -> Option<(&mut Strip, bool)> {
        match strip {
            MixStrip::Track(track) => {
                let track = self.tracks.get_mut(track)?;
                let smooth = !track.is_empty();
                Some((&mut track.strip, smooth))
            }
            // A return that is not rendered takes values at once, as a bus does.
            MixStrip::Return(bus) => {
                let live = self.returns_live & (1u8 << bus.min(7)) != 0;
                Some((self.returns.get_mut(bus)?, live))
            }
            MixStrip::Master => Some((&mut self.master_strip, true)),
            // A bus no track goes to is not rendered: it takes values at once.
            MixStrip::Folder(bus) => {
                self.clear_bus_now(bus);
                let used = self.buses_used & (1u32 << bus.min(31)) != 0;
                Some((self.buses.get_mut(bus)?, used))
            }
        }
    }

    /// One device block. `out` is interleaved stereo and is overwritten.
    pub fn process(&mut self, out: &mut [f32], timing: BlockTiming) {
        let _audio_block = rt::enter();
        let began = Instant::now();
        let frames = out.len() / 2;
        let block_s = frames as f64 / f64::from(self.sample_rate);

        if let Some((previous, previous_block_s)) = self.last_callback
            && began.duration_since(previous).as_secs_f64() > previous_block_s * 1.5
        {
            self.meters.late_callbacks.fetch_add(1, Relaxed);
        }
        // A callback with no frames is no block: the next one is due after the last real one.
        if frames > 0 {
            self.last_callback = Some((began, block_s));
        }
        self.meters.callbacks.fetch_add(1, Relaxed);
        self.meters.last_frames.store(frames as u32, Relaxed);
        let out_delay = timing.playback_us.saturating_sub(timing.callback_us);
        (self.meters.out_delay_us).store(out_delay.min(u64::from(u32::MAX)) as u32, Relaxed);
        // Plugins in other processes are waited for until this far into the block, all of
        // them together.
        let wait_ns = (block_s * PLUGIN_WAIT_SHARE * 1e9) as u64;
        self.plugin_block
            .set_deadline(meloet_os::clock::monotonic_ns().saturating_add(wait_ns));

        self.block_frame = self.stream_frame;
        self.read_commands(timing);
        if std::mem::take(&mut self.probe.asked) {
            self.probe.at = 0;
            let _ = self.probes.push(ProbeSent {
                frame: self.block_frame,
            });
        }
        let voices = (in_use(&mut self.tracks, self.high))
            .filter_map(|(_, t)| t.voice.as_ref())
            .any(|v| v.voice.on || v.gain > 0.0);
        self.input_live = match self.input.as_deref_mut() {
            Some(feed) => feed.begin(frames, voices),
            None => false,
        };
        let buses = &self.buses;
        let bus_delays = self.bus_routes.delays(|b| buses[b].latency());
        for (i, track) in in_use(&mut self.tracks, self.high) {
            let instrument = track.instrument.as_ref().map_or(0, |i| i.latency());
            let bus = (track.route.to)
                .and_then(|b| bus_delays.get(b))
                .map_or(0, |delay| *delay);
            track.lookahead = instrument
                .saturating_add(track.strip.latency())
                .saturating_add(bus);
            track.clip_ahead = track.lookahead;
            if track.frozen.known {
                track.clip_ahead = bus;
            }
            let full = track.frozen.full();
            if full {
                // The mute lane is read where the baked sound is.
                track.lookahead = bus;
            }
            if full && !self.transport.frozen.contains(i) {
                self.transport.frozen.insert(i);
                track.lane.silence(track.instrument.as_deref_mut());
            }
        }
        let ear = self.master_strip.latency();
        if ear != self.ear {
            self.click
                .delay_waiting(i64::from(ear) - i64::from(self.ear));
            self.ear = ear;
        }
        self.aim_streams();
        self.read_midi(timing, u64::MAX);
        self.open_segment(0, timing);
        let fit = self.crew_fit();
        self.sharers = (self.sharing).workers(self.block_frame, block_s * 1e9, fit);
        (self.block_work_ns, self.block_waited_ns) = (0, 0);
        self.block_excused_ns = 0;
        let mut offset = 0;
        for piece in out.chunks_mut(self.max_frames * 2) {
            self.render(piece, offset, timing);
            offset += piece.len() / 2;
        }
        self.close_segment(frames);
        self.stream_frame += frames as u64;
        let done = self.sharing.done(
            self.block_frame,
            frames,
            f64::from(self.sample_rate),
            self.block_work_ns,
            self.block_waited_ns - self.block_excused_ns,
        );
        let meters = &self.meters;
        (meters.crew_threads).store(1 + self.sharers as u32, Relaxed);
        if self.block_waited_ns > 0 {
            (meters.crew_waited_ns).fetch_add(self.block_waited_ns, Relaxed);
        }
        if done.late {
            meters.crew_late.fetch_add(1, Relaxed);
        }
        if done.backed_off {
            (meters.crew_pause_s).store(self.sharing.last_pause_s(), Relaxed);
            meters.crew_backoffs.fetch_add(1, Relaxed);
        }

        if block_s > 0.0 {
            let load = began.elapsed().as_secs_f64() / block_s * 1000.0;
            self.meters
                .load_permille
                .store(load.min(f64::from(u16::MAX)) as u32, Relaxed);
        }
    }

    fn read_commands(&mut self, timing: BlockTiming) {
        // Stop while a retired ring is full: an instrument, an effect or a sequence must never
        // be dropped here.
        let fade = fade_frames(self.sample_rate);
        let ramp = ramp_frames(self.sample_rate);
        // The effects of two strips at most come back for one command (`SetFolderOut`).
        while self.retired.slots() >= 3
            && self.retired_effects.slots() >= 4 * INSERT_SLOTS
            && !self.retired_sequences.is_full()
            && !self.retired_maps.is_full()
            && !self.retired_autos.is_full()
            && !self.retired_inputs.is_full()
            && self.retired_clips.slots() >= 2
            && !self.retired_streams.is_full()
        {
            let Ok(command) = self.commands.pop() else {
                break;
            };
            if let Some(seat) = seat_named(&command, self.tracks.len() - 1) {
                self.high = self.high.max(seat + 1);
            }
            match command {
                EngineCommand::SwapInstrument { track, instrument } => {
                    match self.tracks.get_mut(track) {
                        Some(slot) => {
                            slot.lane.forget();
                            if let Some(old) = slot.instrument.replace(instrument) {
                                slot.fade_out(old, fade, &mut self.retired);
                            }
                            slot.instrument_changed();
                        }
                        None => {
                            // Cannot fail: checked above, and this is the only producer.
                            let _ = self.retired.push(instrument);
                        }
                    }
                    if self.lane_plays(track) {
                        self.seek_lane(track);
                    }
                }
                EngineCommand::SwapSequence { track, sequence } => {
                    let old = match self.tracks.get_mut(track) {
                        Some(slot) => {
                            slot.lane.silence(slot.instrument.as_deref_mut());
                            slot.lane.replace_sequence(Some(sequence))
                        }
                        None => Some(sequence),
                    };
                    if let Some(old) = old {
                        let _ = self.retired_sequences.push(old);
                    }
                    if self.lane_plays(track) {
                        self.seek_lane(track);
                    }
                }
                EngineCommand::GrowSequence { track, sequence } => {
                    let old = match self.tracks.get_mut(track) {
                        Some(slot) => slot.lane.replace_sequence(Some(sequence)),
                        None => Some(sequence),
                    };
                    if let Some(old) = old {
                        let _ = self.retired_sequences.push(old);
                    }
                    if self.lane_plays(track) {
                        self.seek_lane_past_sent(track);
                    }
                }
                EngineCommand::SetStrip { strip, gain, pan } => {
                    if let Some((strip, smooth)) = self.strip(strip) {
                        strip.set_level(gain, pan, if smooth { ramp } else { 0 });
                    }
                }
                EngineCommand::SetSends { track, sends, pre } => {
                    if let Some((strip, smooth)) = self.strip(MixStrip::Track(track)) {
                        strip.set_sends(sends, pre, if smooth { ramp } else { 0 });
                    }
                }
                EngineCommand::SetEffect {
                    strip,
                    slot,
                    effect,
                } => {
                    let retired = &mut self.retired_effects;
                    let place = match strip {
                        MixStrip::Track(track) => self.tracks.get_mut(track).map(|t| {
                            let smooth = !t.is_empty();
                            (&mut t.strip, smooth)
                        }),
                        MixStrip::Return(bus) => {
                            let live = self.returns_live & (1u8 << bus.min(7)) != 0;
                            self.returns.get_mut(bus).map(|s| (s, live))
                        }
                        MixStrip::Master => Some((&mut self.master_strip, true)),
                        MixStrip::Folder(bus) => {
                            if bus < FOLDER_BUSES && self.buses_to_clear & (1 << bus) != 0 {
                                self.buses_to_clear &= !(1 << bus);
                                self.buses[bus].clear(retired);
                                self.bus_routes.reset(bus);
                            }
                            let used = self.buses_used & (1u32 << bus.min(31)) != 0;
                            self.buses.get_mut(bus).map(|s| (s, used))
                        }
                    };
                    match place {
                        Some((strip, smooth)) => {
                            strip.set_effect(slot, effect, if smooth { fade } else { 0 }, retired);
                        }
                        None => {
                            if let Some(effect) = effect {
                                // Cannot fail: checked above, and this is the only producer.
                                let _ = retired.push(effect);
                            }
                        }
                    }
                }
                EngineCommand::SetBypass {
                    strip,
                    slot,
                    bypassed,
                } => {
                    if let Some((strip, smooth)) = self.strip(strip) {
                        strip.set_bypass(slot, bypassed, if smooth { fade } else { 0 });
                    }
                }
                EngineCommand::SetListenSlot {
                    at,
                    out,
                    heard,
                    passed,
                    serial,
                } => {
                    let listen = SlotListen { out, heard, passed };
                    let ramp = ramp_frames(self.sample_rate);
                    let named = at.map(|(strip, _)| strip);
                    if let Some(before) = self.listen_strip.filter(|s| Some(*s) != named)
                        && let Some((strip, smooth)) = self.strip(before)
                    {
                        let (fade, ramp) = if smooth { (fade, ramp) } else { (0, 0) };
                        strip.set_listen(None, listen, fade, ramp);
                    }
                    self.listen_strip = None;
                    // The frames of what is compared now come after the number.
                    self.listen.tap.set_serial(serial);
                    if let Some((named, slot)) = at
                        && let Some((strip, smooth)) = self.strip(named)
                    {
                        let (fade, ramp) = if smooth { (fade, ramp) } else { (0, 0) };
                        if strip.set_listen(Some(slot), listen, fade, ramp) {
                            // The whole fade even for a strip that is silent now: the blend
                            // comes later, when it may sound.
                            self.listen.delay.forget(fade_frames(self.sample_rate));
                        }
                        self.listen_strip = Some(named);
                    }
                }
                EngineCommand::SetWatchSlot { at, serial } => {
                    let named = at.map(|(strip, _)| strip);
                    if let Some(before) = self.watch_strip.filter(|s| Some(*s) != named)
                        && let Some((strip, _)) = self.strip(before)
                    {
                        strip.set_watch(None);
                    }
                    self.watch_strip = None;
                    // The frames of what is watched now come after the number.
                    self.listen.watch.set_serial(serial);
                    if let Some((named, slot)) = at
                        && let Some((strip, _)) = self.strip(named)
                    {
                        strip.set_watch(Some(slot));
                        self.watch_strip = Some(named);
                    }
                }
                EngineCommand::SetMidiClock { on } => self.clock_out.set(on),
                EngineCommand::MoveEffect { strip, from, to } => {
                    if let MixStrip::Track(track) = strip
                        && from < INSERT_SLOTS
                        && to < INSERT_SLOTS
                        && let Some(set) = self.tracks.get_mut(track).and_then(|t| t.auto.as_mut())
                    {
                        set.move_slot(from, to);
                    }
                    if let Some((strip, smooth)) = self.strip(strip) {
                        strip.move_effect(from, to, if smooth { fade } else { 0 });
                    }
                }
                EngineCommand::SetAutomation { track, mut set } => {
                    let old = match self.tracks.get_mut(track) {
                        Some(slot) => {
                            if let Some(new) = set.as_deref_mut() {
                                new.follow(slot.auto.as_deref(), &slot.holds);
                            }
                            let old = std::mem::replace(&mut slot.auto, set);
                            slot.apply_knobs();
                            old
                        }
                        None => set,
                    };
                    if let Some(old) = old {
                        // Cannot fail: checked above, and this is the only producer.
                        let _ = self.retired_autos.push(old);
                    }
                }
                EngineCommand::HoldLane { track, target, on } => {
                    let Some(slot) = self.tracks.get_mut(track) else {
                        continue;
                    };
                    let place = slot.holds.iter().position(|h| *h == Some(target));
                    match (place, on) {
                        (None, true) => {
                            if let Some(free) = slot.holds.iter_mut().find(|h| h.is_none()) {
                                *free = Some(target);
                            }
                        }
                        (Some(at), false) => slot.holds[at] = None,
                        _ => {}
                    }
                    if let Some(set) = slot.auto.as_deref_mut() {
                        set.hold(target, on);
                    }
                    if matches!(target, AutoTarget::Instrument { .. }) {
                        slot.apply_knobs();
                    }
                }
                EngineCommand::SetKnobs { track, knobs } => {
                    let Some(slot) = self.tracks.get_mut(track) else {
                        continue;
                    };
                    for (kept, place) in slot.knobs.iter_mut().zip(knobs) {
                        if let Some(place) = knob_place(place) {
                            *kept = place;
                        }
                    }
                    slot.apply_knobs();
                }
                EngineCommand::SetMasterAutomation { mut set } => {
                    let master = &mut self.master_auto;
                    if let Some(new) = set.as_deref_mut() {
                        new.follow(master.set.as_deref(), &master.holds());
                    }
                    if let Some(old) = std::mem::replace(&mut master.set, set) {
                        // Cannot fail: checked above, and this is the only producer.
                        let _ = self.retired_autos.push(old);
                    }
                }
                EngineCommand::HoldMasterLane { on } => {
                    let master = &mut self.master_auto;
                    master.held = on;
                    if let Some(set) = master.set.as_deref_mut() {
                        set.hold(AutoTarget::Volume, on);
                    }
                }
                EngineCommand::SetEffectParam {
                    strip,
                    slot,
                    param,
                    value,
                } => {
                    if let Some((strip, _)) = self.strip(strip) {
                        strip.set_param(slot, param, value);
                    }
                }
                EngineCommand::SetPlayTarget { track } => {
                    if track < self.tracks.len() {
                        self.set_play_target(Some(track));
                    }
                }
                EngineCommand::ClearPlayTarget => self.set_play_target(None),
                EngineCommand::SetKeyRoutes { routes } => self.set_key_routes(routes, timing),
                EngineCommand::TryInstrument { track, instrument } => {
                    match self.tracks.get_mut(track) {
                        Some(slot) => {
                            slot.lane.forget();
                            let old = slot.instrument.replace(instrument);
                            if slot.aside.is_none() {
                                slot.aside_left = if old.is_some() { fade } else { 0 };
                                slot.aside = old;
                            } else if let Some(old) = old {
                                slot.fade_out(old, fade, &mut self.retired);
                            }
                        }
                        None => {
                            let _ = self.retired.push(instrument);
                        }
                    }
                    self.replay_lane(track);
                }
                EngineCommand::EndTrial { track, keep } => {
                    let Some(slot) = self.tracks.get_mut(track) else {
                        continue;
                    };
                    let Some(mut own) = slot.aside.take() else {
                        continue;
                    };
                    if slot.aside_left > 0 {
                        slot.aside_left = 0;
                        own.reset();
                    }
                    if keep {
                        let _ = self.retired.push(own);
                        slot.instrument_changed();
                    } else {
                        slot.lane.forget();
                        if let Some(tried) = slot.instrument.replace(own) {
                            slot.fade_out(tried, fade, &mut self.retired);
                        }
                        slot.instrument_changed();
                        self.replay_lane(track);
                    }
                }
                EngineCommand::MoveInstrument { from, to } => {
                    if from == to || from >= self.tracks.len() || to >= self.tracks.len() {
                        continue;
                    }
                    self.audition_off();
                    let moved = self.tracks[from].instrument.take();
                    self.tracks[from].lane.forget();
                    let slot = &mut self.tracks[to];
                    slot.lane.forget();
                    if let Some(old) = std::mem::replace(&mut slot.instrument, moved) {
                        let _ = self.retired.push(old);
                    }
                    slot.instrument_changed();
                    if self.play_target == Some(from) {
                        self.play_target = Some(to);
                        self.arp_forget();
                    }
                    self.replay_lane(to);
                }
                EngineCommand::ClearTrack { track } => {
                    let Some(slot) = self.tracks.get_mut(track) else {
                        continue;
                    };
                    slot.lane.forget();
                    slot.strip.clear(&mut self.retired_effects);
                    slot.aside_left = 0;
                    slot.fade_left = 0;
                    slot.holds = [None; HOLDS];
                    slot.knobs = KNOB_DEFAULTS;
                    slot.steered = false;
                    slot.sends_steered = [false; RETURNS];
                    slot.mute_due = u64::MAX;
                    slot.voice = None;
                    if let Some(old) = slot.voice_fx.take() {
                        let _ = self.retired_effects.push(old);
                    }
                    slot.arp = Arp::default();
                    slot.heard = Ramp::at(1.0);
                    slot.route = Route::default();
                    slot.frozen = Frozen::off();
                    self.transport.frozen.remove(track);
                    if let Some(old) = slot.clips.clear(&mut self.retired_clips) {
                        let _ = self.retired_streams.push(old);
                    }
                    slot.auto_silent = false;
                    if let Some(old) = slot.auto.take() {
                        let _ = self.retired_autos.push(old);
                    }
                    let all = [
                        slot.instrument.take(),
                        slot.aside.take(),
                        slot.fading.take(),
                    ];
                    for old in all.into_iter().flatten() {
                        let _ = self.retired.push(old);
                    }
                    if let Some(old) = slot.lane.replace_sequence(None) {
                        let _ = self.retired_sequences.push(old);
                    }
                    if self.audition.is_some_and(|(t, _)| t == track) {
                        self.audition = None;
                    }
                    if self.play_target == Some(track) {
                        self.arp_forget();
                    }
                    for (hand, route) in self.also_hands.iter_mut().zip(self.key_routes.also) {
                        if route.is_some_and(|(t, _)| usize::from(t) == track) {
                            *hand = Hand::default();
                        }
                    }
                    self.order_tracks();
                }
                EngineCommand::PlaySample { instrument } => {
                    if let Some(waiting) = self.sample_next.take() {
                        let _ = self.retired.push(waiting);
                    }
                    if let Some(old) = self.sample.instrument.replace(instrument) {
                        self.sample.fade_out(old, fade, &mut self.retired);
                    }
                }
                EngineCommand::StopSample => {
                    if let Some(waiting) = self.sample_next.take() {
                        let _ = self.retired.push(waiting);
                    }
                    if let Some(old) = self.sample.instrument.take() {
                        self.sample.fade_out(old, fade, &mut self.retired);
                    }
                }
                EngineCommand::PlaySampleOnBeat { instrument } => {
                    if let Some(waiting) = self.sample_next.replace(instrument) {
                        let _ = self.retired.push(waiting);
                    }
                    if !self.transport.state.is_moving() {
                        self.sample_on_beat(fade);
                    }
                }
                EngineCommand::TestTone => self.tone.start(self.sample_rate),
                EngineCommand::AllNotesOff => self.keyboards_let_go(timing),
                EngineCommand::Audition {
                    track,
                    keys,
                    velocity,
                } => {
                    self.audition_off();
                    if let Some(instrument) = self
                        .tracks
                        .get_mut(track)
                        .and_then(|t| t.instrument.as_mut())
                    {
                        for &note in keys.keys() {
                            instrument.event(InstrumentEvent::NoteOn { note, velocity });
                        }
                        self.audition = Some((track, keys));
                    }
                }
                EngineCommand::AuditionOff => self.audition_off(),
                EngineCommand::SetSilentTracks { tracks } => self.set_silent(tracks),
                EngineCommand::SetTempoMap { map, map_gen } => {
                    let t = &mut self.transport;
                    // The tick goes on from where it is; only the frames after it change.
                    let tick = snap(t.tick());
                    // A beat due at this very frame may lie a part of a frame behind the
                    // position, where the new map no longer looks for it.
                    let due =
                        (t.state.is_moving() && t.click_frame <= t.frames).then_some(t.next_click);
                    let old = std::mem::replace(&mut t.map, map);
                    t.map_gen = map_gen;
                    t.set_pos(tick);
                    for track in self.tracks.iter_mut() {
                        track.clips.jump(false);
                    }
                    self.reference.clips.jump(false);
                    let missed = due.filter(|beat| t.next_click.tick != beat.tick);
                    if let Some(beat) = missed
                        && t.click_audible()
                    {
                        let (sound, gain) = (self.click_sound, self.click_gain);
                        let delay = self.ear as usize;
                        (self.click).start_after(
                            delay,
                            beat.downbeat,
                            self.sample_rate,
                            sound,
                            gain,
                        );
                    }
                    // Cannot fail: checked above, and this is the only producer.
                    let _ = self.retired_maps.push(old);
                    if missed.is_some() {
                        self.sample_on_beat(fade);
                    }
                }
                EngineCommand::SetInput { feed } => {
                    if let Some(old) = std::mem::replace(&mut self.input, feed) {
                        old.stop();
                        let _ = self.retired_inputs.push(old);
                    }
                }
                EngineCommand::SetVoice { track, voice } => {
                    if let Some(slot) = self.tracks.get_mut(track) {
                        let (gain, fx_ran) = match &slot.voice {
                            Some(before) => (before.gain, before.fx_ran),
                            None => {
                                // Nothing it held from a voice before is heard in this one.
                                if let Some(fx) = slot.voice_fx.as_deref_mut() {
                                    fx.reset();
                                }
                                (0.0, false)
                            }
                        };
                        slot.voice = voice.map(|voice| VoiceState {
                            voice,
                            gain,
                            fx_ran,
                        });
                    }
                }
                EngineCommand::SetStream { track, reader } => {
                    let old = match self.tracks.get_mut(track) {
                        _ if track == REFERENCE_SEAT => self.reference.clips.set_reader(reader),
                        Some(slot) => slot.clips.set_reader(reader),
                        None => reader,
                    };
                    if let Some(old) = old {
                        // Cannot fail: checked above, and this is the only producer.
                        let _ = self.retired_streams.push(old);
                    }
                }
                EngineCommand::SetClips {
                    track,
                    table,
                    refeed,
                } => match self.tracks.get_mut(track) {
                    _ if track == REFERENCE_SEAT => {
                        let clips = &mut self.reference.clips;
                        clips.set_table(table, refeed, ramp, &mut self.retired_clips);
                    }
                    Some(slot) => {
                        (slot.clips).set_table(table, refeed, ramp, &mut self.retired_clips);
                    }
                    None => {
                        if let Some(table) = table {
                            let _ = self.retired_clips.push(table);
                        }
                    }
                },
                EngineCommand::SpliceClips { track } => {
                    if track == REFERENCE_SEAT {
                        self.reference.clips.splice();
                    } else if let Some(slot) = self.tracks.get_mut(track) {
                        slot.clips.splice();
                    }
                }
                EngineCommand::Probe => self.probe.asked = true,
                EngineCommand::SetLoop { start, end, on } => {
                    let t = &self.transport;
                    if t.state == TransportState::Playing
                        && (t.looping, t.loop_start, t.loop_end) != (on, start, end)
                    {
                        self.end_run(timing.callback_us, timing);
                    }
                    let t = &mut self.transport;
                    let turned = t.stream_loop();
                    t.looping = on;
                    t.loop_start = start;
                    t.loop_end = end;
                    t.aim_loop();
                    t.before_loop_end = t.loop_end_frame > t.frames
                        || (t.frames == 0 && t.anchor_tick < end as f64);
                    if t.stream_loop() != turned {
                        self.streams_jump();
                    }
                    // A lane that went round the old loop ahead of the song is put back.
                    for track in 0..self.tracks.len() {
                        if self.tracks[track].ahead_wrapped {
                            let slot = &mut self.tracks[track];
                            slot.lane.silence(slot.instrument.as_deref_mut());
                            slot.ahead_wrapped = false;
                            if self.lane_plays(track) {
                                self.seek_lane(track);
                            }
                        }
                    }
                }
                EngineCommand::SetMetronome { on } => {
                    self.transport.metronome = on;
                    if !self.transport.click_audible() {
                        self.click.drop_waiting();
                    }
                }
                EngineCommand::SetMonoListen { on } => {
                    self.mono.target = if on { 1.0 } else { 0.0 }
                }
                EngineCommand::SetReference { on, gain } => self.reference.set(on, gain, ramp),
                EngineCommand::SetClick {
                    sound,
                    gain,
                    recording_only,
                } => {
                    self.click_sound = sound;
                    self.click_gain = gain;
                    self.transport.click_recording_only = recording_only;
                    if !self.transport.click_audible() {
                        self.click.drop_waiting();
                    }
                }
                EngineCommand::Play { from } => {
                    self.end_recording(timing);
                    self.end_run(timing.callback_us, timing);
                    self.silence_lanes();
                    self.transport.state = TransportState::Playing;
                    self.transport.run_from = from;
                    self.transport.set_pos(from as f64);
                    self.streams_jump();
                    self.seek_lanes();
                }
                EngineCommand::Record {
                    from,
                    count_in_beats,
                    muted,
                } => {
                    self.end_recording(timing);
                    self.end_run(timing.callback_us, timing);
                    self.silence_lanes();
                    let t = &mut self.transport;
                    t.session = t.session.wrapping_add(1);
                    t.punched = None;
                    t.lap = 0;
                    t.record_from = from;
                    t.run_from = from;
                    t.muted = muted;
                    t.rec_range = t.next_rec_range.take();
                    let frame = self.block_frame;
                    self.push_recorded(Recorded::Started {
                        from,
                        count_in_beats,
                        frame,
                    });
                    let t = &mut self.transport;
                    if count_in_beats == 0 {
                        t.state = TransportState::Recording;
                        t.set_pos(from as f64);
                        self.seek_lanes();
                        let tick = from as f64;
                        self.push_recorded(Recorded::Rolling { frame, tick });
                    } else {
                        t.state = TransportState::CountIn;
                        let click = t.map.meter_at(from).meter.ticks_per_click();
                        t.set_pos(from as f64 - (u64::from(count_in_beats) * click) as f64);
                    }
                    self.streams_jump();
                }
                EngineCommand::RecordHere { muted } => self.record_here(muted, timing),
                EngineCommand::SetRecordMuted { muted } => self.set_record_muted(muted),
                EngineCommand::RecordRange { start, end } => {
                    self.transport.next_rec_range = Some((start as f64, end as f64));
                }
                EngineCommand::Stop { t_us } => self.stop(t_us, timing),
                EngineCommand::Locate { tick } => {
                    self.end_recording(timing);
                    if self.transport.state.is_moving() {
                        self.end_run(timing.callback_us, timing);
                    }
                    let t = &mut self.transport;
                    t.run_from = tick;
                    t.set_pos(tick as f64);
                    let moving = t.state.is_moving();
                    self.streams_jump();
                    if moving {
                        self.silence_lanes();
                        self.seek_lanes();
                    }
                }
                EngineCommand::SetListenTrim { gain } => {
                    let gain = if gain.is_finite() { gain.max(0.0) } else { 1.0 };
                    self.listen_trim.set(gain, ramp);
                }
                EngineCommand::JumpAt { at, to } => {
                    let t = &mut self.transport;
                    let ahead = t.state == TransportState::Playing && t.tick() < at as f64;
                    t.jump = ahead.then_some((at, to, t.run));
                    t.jump_frame = match ahead {
                        true => t.frame_of(at as f64),
                        false => u64::MAX,
                    };
                }
                EngineCommand::SetArp { track, arp } => self.set_arp(track, arp, timing),
                EngineCommand::SetVoiceEffects { track, effects } => {
                    let old = match self.tracks.get_mut(track) {
                        Some(slot) => std::mem::replace(&mut slot.voice_fx, effects),
                        None => effects,
                    };
                    if let Some(old) = old {
                        // Cannot fail: checked above, and this is the only producer.
                        let _ = self.retired_effects.push(old);
                    }
                }
                EngineCommand::SetVoiceEffectParam {
                    track,
                    index,
                    value,
                } => {
                    let slot = self.tracks.get_mut(track);
                    if let Some(fx) = slot.and_then(|t| t.voice_fx.as_deref_mut()) {
                        fx.set_param(index, value);
                    }
                }
                EngineCommand::SetKey {
                    track,
                    slot,
                    source,
                } => {
                    if let Some(t) = self.tracks.get_mut(track) {
                        t.strip.set_key(slot, source.filter(|&s| s != track));
                        self.order_tracks();
                    }
                }
                EngineCommand::SetKeyOnlyTracks { tracks } => self.set_key_only(tracks, ramp),
                EngineCommand::SetTrackFolder { track, folder } => {
                    let folder = folder.filter(|&b| b < FOLDER_BUSES);
                    if let Some(bus) = folder {
                        self.clear_bus_now(bus);
                    }
                    if let Some(slot) = self.tracks.get_mut(track) {
                        let frames = if slot.is_empty() { 0 } else { fade };
                        slot.route.set(folder, frames);
                    }
                }
                EngineCommand::ClearFolder { folder } if folder < FOLDER_BUSES => {
                    let fed = self.tracks.iter().fold(0, |used, t| used | t.route.buses());
                    if self.bus_routes.used(fed) & (1 << folder) != 0 {
                        self.buses_to_clear |= 1 << folder;
                    } else {
                        self.buses_to_clear &= !(1 << folder);
                        self.buses[folder].clear(&mut self.retired_effects);
                        self.bus_routes.reset(folder);
                    }
                }
                EngineCommand::ClearFolder { .. } => {}
                EngineCommand::SetFolderOut { folder, to } => {
                    for bus in [Some(folder), to].into_iter().flatten() {
                        self.clear_bus_now(bus);
                    }
                    // A bus further on that waits to be made new goes to the master once
                    // it is: it counts as going there already, as the core has it.
                    let mut at = to;
                    for _ in 0..FOLDER_BUSES {
                        let Some(bus) = at.filter(|b| *b < FOLDER_BUSES) else {
                            break;
                        };
                        if self.buses_to_clear & (1 << bus) != 0 {
                            self.bus_routes.reset(bus);
                        }
                        at = self.bus_routes.route_mut(bus).to;
                    }
                    let sounds = self.buses_used & (1u32 << folder.min(31)) != 0;
                    (self.bus_routes).set(folder, to, if sounds { fade } else { 0 });
                }
                EngineCommand::SetFrozen { track, on } => {
                    // The audition seat and the sample have no baked sound.
                    let audition = self.tracks.len() - 1;
                    let Some(slot) = self.tracks[..audition].get_mut(track) else {
                        continue;
                    };
                    if on && !slot.frozen.baked() {
                        // The ring was not read meanwhile: from the place the song is at.
                        slot.clips.jump(true);
                    }
                    slot.frozen.known = true;
                    slot.frozen.on = on;
                    if on {
                        continue;
                    }
                    slot.frozen.level.set(0.0, fade);
                    if self.transport.frozen.contains(track) {
                        self.transport.frozen.remove(track);
                        // Nothing it was sent while it rested is held when it sounds again.
                        if let Some(instrument) = slot.instrument.as_mut() {
                            instrument.reset();
                        }
                        if self.lane_plays(track) {
                            self.seek_lane(track);
                        }
                    }
                }
            }
        }
    }

    /// A bus waiting to be made new is, before something else is put on it
    /// ([`EngineCommand::ClearFolder`]). Only while commands are read: the ring has room.
    fn clear_bus_now(&mut self, bus: usize) {
        if bus < FOLDER_BUSES && self.buses_to_clear & (1 << bus) != 0 {
            self.buses_to_clear &= !(1 << bus);
            self.buses[bus].clear(&mut self.retired_effects);
            self.bus_routes.reset(bus);
        }
    }

    /// Puts every track after the tracks its slots hear, the others staying in their order
    /// ([`EngineCommand::SetKey`]).
    fn order_tracks(&mut self) {
        let n = self.tracks.len();
        self.key_sources = TrackSet::default();
        for (i, track) in self.tracks.iter().enumerate() {
            track.hears(i, n).for_each(|s| self.key_sources.insert(s));
        }
        let mut placed = TrackSet::default();
        let mut k = 0;
        loop {
            let before = k;
            for (i, track) in self.tracks.iter().enumerate() {
                if !placed.contains(i) && track.hears(i, n).all(|s| placed.contains(s)) {
                    self.order[k] = i;
                    k += 1;
                    placed.insert(i);
                }
            }
            if k == before {
                break;
            }
        }
        // A loop: the tracks in it come last, in their own order.
        for i in 0..n {
            if !placed.contains(i) {
                self.order[k] = i;
                k += 1;
            }
        }
        for (place, &i) in self.order.iter().enumerate() {
            self.places[i] = place as u16;
        }
        // In `order` a track comes after every track before it that it hears, so their
        // levels are known. One it hears that comes after it (a loop) is heard as silence
        // and does not count.
        self.level_counts.fill(0);
        for &i in self.order.iter() {
            let before = (self.tracks[i].hears(i, n)).filter(|&s| self.places[s] < self.places[i]);
            let level = before.map(|s| self.levels[s] + 1).max().unwrap_or(0);
            self.levels[i] = level;
            self.level_counts[usize::from(level) + 1] += 1;
        }
        for level in 1..self.level_counts.len() {
            self.level_counts[level] += self.level_counts[level - 1];
        }
        for &i in self.order.iter() {
            let at = &mut self.level_counts[usize::from(self.levels[i])];
            self.job_order[*at] = i;
            *at += 1;
        }
    }

    fn set_key_only(&mut self, tracks: TrackSet, ramp: u32) {
        for (i, track) in self.tracks.iter_mut().enumerate() {
            let heard = if tracks.contains(i) { 0.0 } else { 1.0 };
            let frames = if track.is_empty() { 0 } else { ramp };
            track.heard.set(heard, frames);
        }
    }

    /// [`EngineCommand::AllNotesOff`].
    fn keyboards_let_go(&mut self, timing: BlockTiming) {
        self.target_let_go(timing);
        for i in 0..MAX_ALSO_KEYS {
            self.also_let_go(i);
        }
    }

    /// What the keyboards hold on the play target is let go, and its arpeggio ends.
    fn target_let_go(&mut self, timing: BlockTiming) {
        self.arp_all_off(timing);
        let hand = std::mem::take(&mut self.hand);
        if let Some(instrument) = self
            .play_target
            .and_then(|t| self.tracks[t].instrument.as_mut())
        {
            hand.let_go(instrument.as_mut());
        }
    }

    /// What the keyboards hold on the track of `key_routes.also[i]` is let go.
    fn also_let_go(&mut self, i: usize) {
        let hand = std::mem::take(&mut self.also_hands[i]);
        if let Some(instrument) = self.key_routes.also[i]
            .and_then(|(t, _)| self.tracks.get_mut(usize::from(t)))
            .and_then(|t| t.instrument.as_mut())
        {
            hand.let_go(instrument.as_mut());
        }
    }

    /// [`EngineCommand::SetKeyRoutes`]. A key held on a track whose keyboard changes would
    /// never get its release: it is let go now.
    fn set_key_routes(&mut self, routes: KeyRoutes, timing: BlockTiming) {
        if routes.target_from != self.key_routes.target_from {
            self.target_let_go(timing);
        }
        for i in 0..MAX_ALSO_KEYS {
            if routes.also[i] != self.key_routes.also[i] {
                self.also_let_go(i);
            }
        }
        self.key_routes = routes;
    }

    fn set_play_target(&mut self, target: Option<usize>) {
        if target == self.play_target {
            return;
        }
        self.hand = Hand::default();
        if let Some(instrument) = self
            .play_target
            .and_then(|t| self.tracks[t].instrument.as_mut())
        {
            instrument.event(InstrumentEvent::AllNotesOff);
        }
        self.play_target = target;
        self.arp_forget();
    }

    /// After a track got another instrument: its sequence picks up at the position.
    fn replay_lane(&mut self, track: usize) {
        if self.lane_plays(track) {
            self.seek_lane(track);
        }
    }

    fn audition_off(&mut self) {
        if let Some((track, keys)) = self.audition.take()
            && let Some(instrument) = self.tracks[track].instrument.as_mut()
        {
            for &note in keys.keys() {
                instrument.event(InstrumentEvent::NoteOff { note });
            }
        }
    }

    fn set_silent(&mut self, tracks: TrackSet) {
        let before = self.transport.silent;
        self.transport.silent = tracks;
        for i in 0..self.tracks.len() {
            match (before.contains(i), tracks.contains(i)) {
                (false, true) => {
                    let slot = &mut self.tracks[i];
                    slot.lane.silence(slot.instrument.as_deref_mut());
                }
                (true, false) if self.lane_plays(i) => self.seek_lane(i),
                _ => {}
            }
        }
    }

    /// Takes in the keyboard first: keys played before `t_us` still belong to the recording.
    fn stop(&mut self, t_us: u64, timing: BlockTiming) {
        self.read_midi(timing, t_us);
        let t = &self.transport;
        let heard_then = self
            .clock
            .segment_at(t_us as f64)
            .filter(|s| s.session == t.session)
            .map(|s| (s.state, heard(&s, t_us as f64, t.map_for(&s))));
        if matches!(t.state, TransportState::CountIn | TransportState::Recording) {
            let (tick, lap) = match heard_then {
                Some((TransportState::CountIn | TransportState::Recording, h)) => (h.tick, h.lap),
                _ => (t.record_from as f64, 0),
            };
            let frame = self.block_frame;
            self.push_recorded(Recorded::Stopped {
                t_us,
                tick,
                lap,
                frame,
            });
        }
        let to = match heard_then {
            Some((TransportState::Playing | TransportState::Recording, h)) => {
                h.tick.floor().max(0.0)
            }
            _ => self.transport.run_from as f64,
        };
        if self.transport.state.is_moving() {
            self.end_run(t_us, timing);
        }
        self.silence_lanes();
        self.transport.state = TransportState::Stopped;
        self.transport.set_pos(to);
        self.streams_jump();
        self.sample_on_beat(fade_frames(self.sample_rate));
    }

    fn record_here(&mut self, muted: TrackSet, timing: BlockTiming) {
        let now = timing.callback_us as f64;
        let t = &self.transport;
        if t.state != TransportState::Playing {
            self.transport.next_rec_range = None;
            let t = &self.transport;
            let from = t.tick().max(0.0).floor() as u64;
            let frame = self.block_frame;
            self.push_recorded(Recorded::Started {
                from,
                count_in_beats: 0,
                frame,
            });
            self.push_recorded(Recorded::Stopped {
                t_us: timing.callback_us,
                tick: from as f64,
                lap: 0,
                frame,
            });
            return;
        }
        let heard_tick = self
            .clock
            .segment_at(now)
            .filter(|s| s.session == t.session && s.state == TransportState::Playing)
            .map_or(t.run_from as f64, |s| heard(&s, now, t.map_for(&s)).tick);
        let from = heard_tick.max(0.0).floor() as u64;
        self.end_run(timing.callback_us, timing);
        let t = &mut self.transport;
        t.punched = Some(t.session);
        t.session = t.session.wrapping_add(1);
        t.lap = 0;
        t.record_from = from;
        t.aim_record_beat();
        t.run_from = from;
        t.muted = muted;
        t.rec_range = t.next_rec_range.take();
        t.state = TransportState::Recording;
        let (frame, tick) = (self.block_frame, t.tick());
        // With a range, `mute_lanes` quiets the tracks that are inside it.
        let ranged = t.rec_range.is_some();
        self.push_recorded(Recorded::Started {
            from,
            count_in_beats: 0,
            frame,
        });
        self.push_recorded(Recorded::Rolling { frame, tick });
        for (i, slot) in self.tracks.iter_mut().enumerate() {
            if muted.contains(i) && !ranged {
                slot.lane.silence(slot.instrument.as_deref_mut());
            }
        }
    }

    /// A command that starts something else while recording first ends the recording, as if
    /// stopped at the start of this block.
    fn end_recording(&mut self, timing: BlockTiming) {
        if matches!(
            self.transport.state,
            TransportState::CountIn | TransportState::Recording
        ) {
            self.stop(timing.callback_us, timing);
        }
    }

    /// The run of the transport ends at `t_us` and the next begins
    /// ([`Recorded::RecentEnd`]). Call before the state or the position changes.
    fn end_run(&mut self, t_us: u64, timing: BlockTiming) {
        let run = self.transport.run;
        let at = match self.transport.state {
            TransportState::Stopped => Some(None),
            TransportState::Playing => Some(Some(self.run_place(t_us, timing))),
            // What is played in these is the recording's.
            TransportState::CountIn | TransportState::Recording => None,
        };
        if let Some(at) = at {
            self.push_recorded(Recorded::RecentEnd { run, t_us, at });
        }
        let t = &mut self.transport;
        t.run = run.wrapping_add(1);
        t.run_lap = 0;
    }

    /// Where the listener was at `t_us` in the run going on, which plays. Before the run's
    /// first frame reaches the DAC, the place is counted back from the frames about to be
    /// rendered: a key played in that gap comes just before where the run starts.
    fn run_place(&self, t_us: u64, timing: BlockTiming) -> RecentAt {
        let t = &self.transport;
        let segment = self
            .clock
            .segment_at(t_us as f64)
            .filter(|s| s.run == t.run)
            .unwrap_or_else(|| self.segment_now(0, timing));
        RecentAt {
            tick: heard(&segment, t_us as f64, t.map_for(&segment)).tick,
            lap: segment.run_lap,
        }
    }

    fn push_recorded(&mut self, item: Recorded) {
        if self.recorded.push(item).is_err() {
            self.meters.record_overflows.fetch_add(1, Relaxed);
        }
    }

    fn silence_lanes(&mut self) {
        for track in self.tracks.iter_mut() {
            track.lane.silence(track.instrument.as_deref_mut());
            track.ahead_wrapped = false;
        }
    }

    /// Puts each playing lane at the transport position and chases its controls.
    fn seek_lanes(&mut self) {
        for i in 0..self.tracks.len() {
            if self.lane_plays(i) {
                self.seek_lane(i);
            }
        }
    }

    fn seek_lane(&mut self, track: usize) {
        let now = self.transport.now();
        if let Some(slot) = self.tracks.get_mut(track) {
            slot.seek_lane(now);
        }
    }

    /// [`Transport::lane_plays`] of the track.
    fn lane_plays(&self, track: usize) -> bool {
        let auto_silent = self.tracks.get(track).is_some_and(|t| t.auto_silent);
        self.transport.lane_plays(track, auto_silent)
    }

    /// As [`Engine::seek_lane`], but past every event the lane has sent already, those inside
    /// its lookahead and those of the loop's start when it went round ahead: the new sequence
    /// has them too.
    fn seek_lane_past_sent(&mut self, track: usize) {
        let t = &self.transport;
        let Some(slot) = self.tracks.get_mut(track) else {
            return;
        };
        let instrument = slot.instrument.as_deref_mut();
        if t.frames == 0 {
            let at = t.anchor_tick;
            slot.lane.seek(|tick| (tick as f64) < at, instrument);
            return;
        }
        let sent = t.frames + u64::from(slot.lookahead);
        if slot.ahead_wrapped {
            let start = t.loop_start;
            slot.lane.seek(
                |tick| {
                    tick < start
                        || t.loop_end_frame.saturating_add(t.map.frame_of(
                            tick as f64,
                            t.loop_start_sec,
                            t.sample_rate,
                        )) < sent
                },
                instrument,
            );
        } else {
            slot.lane
                .seek(|tick| t.frame_of(tick as f64) < sent, instrument);
        }
    }

    fn set_record_muted(&mut self, muted: TrackSet) {
        let before = self.transport.muted;
        self.transport.muted = muted;
        if self.transport.state != TransportState::Recording {
            return;
        }
        for i in 0..self.tracks.len() {
            match (before.contains(i), muted.contains(i)) {
                (false, true) => {
                    let slot = &mut self.tracks[i];
                    slot.lane.silence(slot.instrument.as_deref_mut());
                }
                (true, false) if self.lane_plays(i) => self.seek_lane(i),
                _ => {}
            }
        }
    }

    /// Keys played after `record_until` sound but are not recorded. The MIDI thread's keys and
    /// the PC keyboard's come in the order they were played; the earlier of the two heads first.
    fn read_midi(&mut self, timing: BlockTiming, record_until: u64) {
        loop {
            let typed_first = match (self.midi.peek(), self.typed.peek()) {
                (Ok(midi), Ok(typed)) => typed.t_us < midi.t_us,
                (Err(_), Ok(_)) => true,
                (_, Err(_)) => false,
            };
            if typed_first {
                let Ok(midi) = self.typed.pop() else { break };
                self.key_in(midi, timing, record_until);
                continue;
            }
            let Ok(midi) = self.midi.pop() else { break };
            // Only the MIDI keyboard's: the PC keyboard's time comes from the screen, and this
            // is the key-to-sound latency the settings show.
            if matches!(midi.event, InstrumentEvent::NoteOn { velocity, .. } if velocity > 0) {
                // Every event starts at frame 0 of this block, so `playback_us` is its first sample.
                let _ = self.latency.push(LatencyRecord {
                    key_us: midi.t_us,
                    callback_us: timing.callback_us,
                    playback_us: timing.playback_us,
                });
            }
            self.key_in(midi, timing, record_until);
        }
    }

    /// One event of a keyboard: it sounds on the tracks that take that keyboard
    /// ([`KeyRoutes`]) and is written down as played there.
    fn key_in(&mut self, midi: MidiIn, timing: BlockTiming, record_until: u64) {
        let routes = self.key_routes;
        let mut on = 0u16;
        if midi.source != 0 {
            for (i, route) in routes.also.iter().enumerate() {
                let Some((track, from)) = *route else {
                    continue;
                };
                if from != 0 && from != midi.source {
                    continue;
                }
                self.also_hands[i].saw(midi.event);
                if let Some(instrument) =
                    (self.tracks.get_mut(usize::from(track))).and_then(|t| t.instrument.as_mut())
                {
                    instrument.played(midi.event);
                }
                on |= ROUTE_TARGET << (i + 1);
            }
        }
        let target =
            midi.source == 0 || routes.target_from == 0 || routes.target_from == midi.source;
        if target && !self.arp_key(midi, timing) {
            self.hand.saw(midi.event);
            if let Some(instrument) = self
                .play_target
                .and_then(|t| self.tracks[t].instrument.as_mut())
            {
                instrument.played(midi.event);
            }
            on |= ROUTE_TARGET;
        }
        if on != 0 {
            self.stamp_played(midi, timing, record_until, on);
        }
    }

    /// Writes down an event that sounded at `midi.t_us` on the tracks of `routes` (as in
    /// [`Recorded::Event`]): for the recording going on, or else, when the play target is
    /// one of them, as what can be kept afterwards. Whatever plays notes there by hand comes
    /// through here.
    fn stamp_played(&mut self, midi: MidiIn, timing: BlockTiming, record_until: u64, routes: u16) {
        if midi.t_us <= record_until {
            self.stamp(midi, routes);
        }
        if routes & ROUTE_TARGET == 0 {
            return;
        }
        // Played after the stop that is being taken: in the run that stop begins.
        let after_stop = midi.t_us > record_until && self.transport.state.is_moving();
        self.stamp_recent(midi, timing, after_stop);
    }

    /// Sends a keyboard event that no recording takes, with the position the person heard
    /// when they played it while the song plays ([`Recorded::Recent`]).
    fn stamp_recent(&mut self, midi: MidiIn, timing: BlockTiming, after_stop: bool) {
        let t = &self.transport;
        let (run, at) = match t.state {
            _ if after_stop => (t.run.wrapping_add(1), None),
            TransportState::Stopped => (t.run, None),
            TransportState::Playing => (t.run, Some(self.run_place(midi.t_us, timing))),
            TransportState::CountIn | TransportState::Recording => return,
        };
        if self.recorded.slots() <= RECORDED_HEADROOM {
            self.meters.record_overflows.fetch_add(1, Relaxed);
            return;
        }
        self.push_recorded(Recorded::Recent {
            event: midi.event,
            t_us: midi.t_us,
            run,
            at,
        });
    }

    /// Sends a keyboard event to the recording with the position the person heard when they
    /// played it. Keys from the count-in are kept only within half a beat of the start.
    fn stamp(&mut self, midi: MidiIn, routes: u16) {
        let t = &self.transport;
        if !matches!(t.state, TransportState::CountIn | TransportState::Recording) {
            return;
        }
        let Some(segment) = self.clock.segment_at(midi.t_us as f64) else {
            return;
        };
        let punched =
            t.punched == Some(segment.session) && segment.state == TransportState::Playing;
        if segment.session != t.session && !punched {
            return;
        }
        let h = heard(&segment, midi.t_us as f64, t.map_for(&segment));
        let near_start = h.tick >= t.record_from as f64 - f64::from(t.record_beat) / 2.0;
        let wanted = match h.state {
            TransportState::Recording => true,
            TransportState::CountIn => near_start,
            TransportState::Playing => punched && near_start,
            TransportState::Stopped => false,
        };
        if wanted {
            self.push_recorded(Recorded::Event {
                event: midi.event,
                t_us: midi.t_us,
                tick: h.tick,
                lap: if punched { 0 } else { h.lap },
                routes,
            });
        }
    }

    /// The MIDI clock of the stretch of `frames` that starts now, heard at `heard_us`.
    fn clock_stretch(&mut self, heard_us: f64, us_per_frame: f64, frames: usize) {
        let t = &self.transport;
        let moving = matches!(t.state, TransportState::Playing | TransportState::Recording);
        let n = frames as u64;
        let tick = t.tick();
        let end_tick = match moving {
            true => (t.map).tick_at(t.anchor_sec + (t.frames + n) as f64 / t.sample_rate),
            false => tick,
        };
        let stretch = Stretch {
            moving,
            tick,
            end_tick,
            start_us: heard_us,
            us_per_frame,
        };
        // A clock a hair behind the position (the last bits of the f64) goes at the start.
        let frame_of = |at: u64| {
            let frame = t.frame_of(at as f64).saturating_sub(t.frames);
            (frame < n).then_some(frame)
        };
        self.clock_out.stretch(&stretch, frame_of);
    }

    fn dac_us(&self, frame: usize, timing: BlockTiming) -> f64 {
        timing.playback_us as f64 + frame as f64 * 1e6 / f64::from(self.sample_rate)
    }

    fn open_segment(&mut self, frame: usize, timing: BlockTiming) {
        self.segment = self.segment_now(frame, timing);
        self.segment_from = frame;
    }

    /// The stretch that starts at `frame` of this block, where the transport is now.
    fn segment_now(&self, frame: usize, timing: BlockTiming) -> Segment {
        let t = &self.transport;
        let tick = t.tick();
        Segment {
            start_us: self.dac_us(frame, timing),
            frame0: self.block_frame + frame as u64,
            frames: 0,
            sample_rate: self.sample_rate as u32,
            tick,
            ticks_per_frame: t.speed_at(tick) / t.sample_rate,
            sec0: t.anchor_sec + t.frames as f64 / t.sample_rate,
            map_gen: t.map_gen,
            ear: self.ear,
            until_us: None,
            state: t.state,
            session: t.session,
            lap: t.lap,
            record_from: t.record_from as i64,
            ticks_per_beat: t.record_click,
            run: t.run,
            run_lap: t.run_lap,
        }
    }

    fn close_segment(&mut self, frame: usize) {
        if frame > self.segment_from {
            self.segment.frames = (frame - self.segment_from) as u32;
            self.clock.push(&self.segment);
        }
    }

    /// What changes the song for every track at the next frame: the jumps (end of count-in,
    /// a jump that waits, loop end), the metronome's beat, the tempo point or meter change.
    /// What is due on one track only is its job's ([`Track::step`]). `frame` counts from the
    /// start of the device block.
    fn step_at(&mut self, frame: usize, timing: BlockTiming) {
        if !self.transport.state.is_moving() {
            return;
        }
        let t = &mut self.transport;
        if t.state == TransportState::CountIn && t.frames >= t.count_in.end_frame {
            self.close_segment(frame);
            let t = &mut self.transport;
            t.state = TransportState::Recording;
            t.set_pos(t.record_from as f64);
            let tick = t.record_from as f64;
            self.seek_lanes();
            self.push_recorded(Recorded::Rolling {
                frame: self.block_frame + frame as u64,
                tick,
            });
            self.open_segment(frame, timing);
        }
        let t = &mut self.transport;
        if let Some((at, to, due)) = t.jump_due()
            && t.frames >= due
        {
            self.close_segment(frame);
            let t_us = self.dac_us(frame, timing).round() as u64;
            let t = &mut self.transport;
            let (run, lap) = (t.run, t.run_lap);
            t.jump = None;
            t.run = run.wrapping_add(1);
            t.run_lap = 0;
            t.run_from = to;
            t.set_pos(to as f64);
            let at = Some(RecentAt {
                tick: at as f64,
                lap,
            });
            self.push_recorded(Recorded::RecentEnd { run, t_us, at });
            self.streams_jump();
            self.silence_lanes();
            self.seek_lanes();
            self.open_segment(frame, timing);
        }
        let t = &mut self.transport;
        if t.loop_active() && t.frames >= t.loop_end_frame {
            // A jump that waited past the loop's end would be behind the song now.
            t.jump = None;
            t.jump_frame = u64::MAX;
            self.close_segment(frame);
            // The lanes that read ahead went round already.
            let went_round: TrackSet = (self.tracks.iter().enumerate())
                .filter(|(_, track)| track.ahead_wrapped)
                .map(|(i, _)| i)
                .collect();
            for track in self.tracks.iter_mut().filter(|t| !t.ahead_wrapped) {
                track.lane.silence_at_loop(track.instrument.as_deref_mut());
            }
            let t = &mut self.transport;
            t.set_pos(t.loop_start as f64);
            if t.state == TransportState::Playing {
                t.run_lap += 1;
            }
            if t.state == TransportState::Recording {
                t.lap += 1;
                let lap = t.lap;
                let t_us = self.dac_us(frame, timing).round() as u64;
                let frame = self.block_frame + frame as u64;
                self.push_recorded(Recorded::LapChanged { lap, t_us, frame });
            }
            for i in 0..self.tracks.len() {
                if went_round.contains(i) {
                    self.tracks[i].ahead_wrapped = false;
                } else if self.lane_plays(i) {
                    self.seek_lane(i);
                }
            }
            self.open_segment(frame, timing);
        }

        let t = &mut self.transport;
        let beat = t.click_frame <= t.frames;
        if beat {
            if t.click_audible() {
                let (sound, gain, delay) = (self.click_sound, self.click_gain, self.ear as usize);
                let downbeat = t.next_click.downbeat;
                (self.click).start_after(delay, downbeat, self.sample_rate, sound, gain);
            }
            t.advance_click();
        }
        if t.cut_frame <= t.frames {
            t.advance_cut();
        }
        if beat {
            self.sample_on_beat(fade_frames(self.sample_rate));
        }
    }

    /// What waits for a beat goes on the sample seat, from the first frame of this stretch.
    /// With no room on the retired ring for what still fades out there, it waits for the
    /// next beat instead.
    fn sample_on_beat(&mut self, fade: u32) {
        if self.sample_next.is_none() || self.sample.fading.is_some() && self.retired.is_full() {
            return;
        }
        if let Some(next) = self.sample_next.take()
            && let Some(old) = self.sample.instrument.replace(next)
        {
            self.sample.fade_out(old, fade, &mut self.retired);
        }
    }

    /// Frames from the next frame to the next one where [`Engine::step_at`] has work, at most
    /// `limit` and at least 1: the points that cut the song for every track.
    fn frames_to_next_point(&self, limit: usize) -> usize {
        let t = &self.transport;
        if !t.state.is_moving() {
            return limit;
        }
        let mut n = (limit as u64)
            .min(t.click_frame.saturating_sub(t.frames))
            .min(t.cut_frame.saturating_sub(t.frames));
        if t.state == TransportState::CountIn {
            n = n.min(t.count_in.end_frame.saturating_sub(t.frames));
        }
        let looped = t.loop_active();
        if looped {
            n = n.min(t.loop_end_frame.saturating_sub(t.frames));
        }
        if let Some((.., due)) = t.jump_due() {
            n = n.min(due.saturating_sub(t.frames));
        }
        n.max(1) as usize
    }

    /// Renders at most `max_frames` frames. `offset` is the frame of the device block where
    /// this piece begins.
    fn render(&mut self, out: &mut [f32], offset: usize, timing: BlockTiming) {
        let frames = out.len() / 2;
        if frames == 0 {
            return;
        }
        for sum in &mut self.sums {
            sum[..frames].fill(0.0);
        }
        let fed =
            in_use(&mut self.tracks, self.high).fold(0, |used, (_, t)| used | t.route.buses());
        self.buses_used = self.bus_routes.used(fed);
        // The ring has room for the effects of a strip, or the bus waits for the next piece.
        let mut done = self.buses_to_clear & !self.buses_used;
        while done != 0 && self.retired_effects.slots() >= 2 * INSERT_SLOTS {
            let b = done.trailing_zeros() as usize;
            done &= !(1 << b);
            self.buses_to_clear &= !(1 << b);
            self.buses[b].clear(&mut self.retired_effects);
            self.bus_routes.reset(b);
        }
        self.returns_fed = 0;
        for (b, [l, r]) in self.bus_sums.iter_mut().enumerate() {
            if self.buses_used & (1 << b) != 0 {
                l[..frames].fill(0.0);
                r[..frames].fill(0.0);
            }
        }
        self.click_sum[..frames].fill(0.0);
        if let Some(feed) = self.input.as_deref_mut() {
            feed.take(frames, &mut self.input_bus);
        }
        let fade = fade_frames(self.sample_rate);
        // The returns and the master are not cut into stretches: they hear the tempo, and their
        // plugins are told the transport, at the first frame of the piece.
        let mut piece_ctx = None;
        self.master_auto.count = 0;

        let mut from = 0;
        while from < frames {
            self.step_at(offset + from, timing);
            let audition = self.tracks.len() - 1;
            // The sequence of the track the arpeggio plays on comes before the arpeggio's
            // own notes, as its job would send it at this frame.
            if !self.arp_idle()
                && self.transport.state.is_moving()
                && let Some(target) = self.play_target
                && (target < self.high || target == audition)
            {
                let track = &mut self.tracks[target];
                track.step(self.transport.now(), target);
                track.stepped = true;
            }
            self.arp_at(offset + from, timing);
            let arp_left = self.arp_frames_left(offset + from).max(1);
            let next_point = self.frames_to_next_point(frames - from) as u64;
            let to = from + next_point.min(arp_left) as usize;
            let ctx = context(self.transport.now());
            piece_ctx.get_or_insert(ctx);
            self.master_auto.mark(self.transport.now(), from, to);
            if self.clock_out.busy() {
                // When the song of this stretch reaches the ear through the master.
                let us_per_frame = 1e6 / f64::from(self.sample_rate);
                let heard_us =
                    self.dac_us(offset + from, timing) + f64::from(self.ear) * us_per_frame;
                self.clock_stretch(heard_us, us_per_frame, to - from);
            }
            let ramp = ramp_frames(self.sample_rate);
            self.stretch += 1;
            let sharers = match self.jobs_in_order {
                true => 0,
                false => self.sharers,
            };
            let work_ns = AtomicU64::new(0);
            let facts = Facts {
                fade_frames: fade,
                ramp_frames: ramp,
                clock: self.transport.now(),
                input: &self.input_bus,
                input_live: self.input_live && self.input.is_some(),
                missing: &self.meters.stream_missing,
                ctx,
                span: (from, to),
                playback_us: timing.playback_us as f64,
                offset,
                sample_rate: self.sample_rate,
                ear: self.ear,
                tracks: Seats::new(&mut self.tracks),
                keys: KeyBufs::new(&mut self.keys),
                stretch: self.stretch,
                key_sources: &self.key_sources,
                key_silence: &self.key_silence,
                places: &self.places,
                levels: &self.levels,
                skip_silence: self.skip_silence,
                meters: &self.meters,
                // The one strip that is compared and the one that is watched write to rings
                // only one strip of the engine may write to.
                listen: ListenSeat::new(&mut self.listen),
                listens: [self.listen_strip, self.watch_strip],
                // Shared out, the work is the sum of what each thread says of its jobs.
                work_ns: (sharers > 0).then_some(&work_ns),
            };
            let high = self.high;
            // Every instrument that renders in another process starts on its first stretch
            // now, so that all of them work at the same time while the jobs run.
            for i in (0..high).chain([audition]) {
                // SAFETY: no job runs now, and nothing else holds a track.
                let track = unsafe { facts.tracks.get_mut(i) };
                facts.job(&mut self.scratch).begin(track, i, true);
            }
            (facts.job(&mut self.scratch)).begin(&mut self.sample, usize::MAX, false);
            let began = monotonic_ns();
            let jobs = match self.jobs_in_order {
                true => &self.order,
                false => &self.job_order,
            };
            let deadline_ns = self.plugin_block.deadline_ns();
            let mut next = 0;
            while next < jobs.len() {
                // The jobs of one level, which need nothing of each other.
                let level = self.levels[jobs[next]];
                let (mut count, mut pins) = (0, 0);
                while next < jobs.len() && self.levels[jobs[next]] == level {
                    let i = jobs[next];
                    next += 1;
                    if i >= high && i != audition {
                        continue;
                    }
                    if facts.listens(i) {
                        self.pinned[pins] = i as u16;
                        pins += 1;
                    } else {
                        self.batch[count] = i as u16;
                        count += 1;
                    }
                    if self.jobs_in_order {
                        break;
                    }
                }
                let (batch, pinned) = (&self.batch[..count], &self.pinned[..pins]);
                match self.crew.as_mut() {
                    Some(crew) if sharers > 0 && count > 0 && count + pins > 1 => {
                        // The audio thread takes jobs too: one worker less than jobs, unless
                        // it has its own to do first.
                        let wake = sharers.min(count - usize::from(pins == 0));
                        let work = |i: usize, scratch: &mut Scratch| facts.work(i, scratch);
                        let own = &mut self.scratch;
                        let ran = crew.run(batch, pinned, wake, own, deadline_ns, &work);
                        self.block_waited_ns += ran.waited_ns;
                        self.block_excused_ns += ran.excused_ns;
                        self.meters.crew_batches.fetch_add(1, Relaxed);
                        if ran.woken > 0 {
                            (self.meters.crew_woken).fetch_add(ran.woken as u64, Relaxed);
                        }
                    }
                    _ => {
                        for &i in pinned.iter().chain(batch) {
                            facts.work(usize::from(i), &mut self.scratch);
                        }
                    }
                }
            }
            self.block_work_ns += match facts.work_ns {
                Some(work_ns) => work_ns.load(Relaxed),
                None => monotonic_ns() - began,
            };
            (facts.job(&mut self.scratch)).run(&mut self.sample, None, usize::MAX, false, None);
            let now = self.transport.now().stream_now(0);
            let mut stream = StreamCtx {
                buf: &mut self.scratch.stream,
                now: None,
                fade,
                ramp,
            };
            self.reference.render(from, to, now, &mut stream);
            let [master_l, master_r] = &mut self.sums;
            let mut merge = Merge {
                retired: &mut self.retired,
                retired_effects: &mut self.retired_effects,
                retired_clips: &mut self.retired_clips,
                wants: &mut self.wants,
                fade_frames: fade,
                ramp_frames: ramp,
                clock: self.transport.now(),
                ticks: &mut self.scratch.ticks,
                master_l: &mut master_l[..frames],
                master_r: &mut master_r[..frames],
                returns: Sent {
                    sums: &mut self.return_sums,
                    fed: &mut self.returns_fed,
                    piece: frames,
                },
                buses: &mut self.bus_sums,
                span: from..to,
                cuts: 0,
            };
            for &i in self.order.iter() {
                if i < self.high || i == audition {
                    merge.add(&mut self.tracks[i]);
                }
            }
            self.meters.stretches.fetch_add(1, Relaxed);
            (self.meters.track_stretches).fetch_add(merge.cuts, Relaxed);
            merge.add(&mut self.sample);
            (self.reference.clips).give_back(&mut self.retired_clips, &mut self.wants);
            self.click.add(&mut self.click_sum[from..to]);
            if self.transport.state.is_moving() {
                self.transport.frames += (to - from) as u64;
            }
            from = to;
        }
        let Some(ctx) = piece_ctx else {
            return;
        };

        let [master_l, master_r] = &mut self.sums;
        let (master_l, master_r) = (&mut master_l[..frames], &mut master_r[..frames]);
        let [out_l, out_r, spare_l, spare_r, dry_l, dry_r] = &mut self.scratch.bufs;
        // Each bus after the buses that go to it: what it was given is whole by now.
        for b in self.bus_routes.order() {
            let b = usize::from(b);
            if self.buses_used & (1 << b) == 0 {
                self.bus_routes.route_mut(b).left = 0;
                continue;
            }
            let strip = &mut self.buses[b];
            let [left, right] = &mut self.bus_sums[b];
            let mut io = Io {
                left: &mut left[..frames],
                right: &mut right[..frames],
                spare_l,
                spare_r,
                dry_l,
                dry_r,
                ctx,
                fade_frames: fade,
                keys: Keys::NONE,
                listen: Some(&mut self.listen),
            };
            strip.inserts(&mut io, None, false);
            strip.give_back(&mut self.retired_effects);
            let (peak, finite) = strip.level(io.left, io.right, false);
            if !finite {
                continue;
            }
            let meter = &self.meters.folders[b];
            raise(&meter[0], peak[0]);
            raise(&meter[1], peak[1]);
            let route = self.bus_routes.route_mut(b);
            if route.to.is_none() && route.left == 0 {
                for i in 0..frames {
                    master_l[i] += io.left[i];
                    master_r[i] += io.right[i];
                }
                continue;
            }
            // Into another bus, which is rendered later: taken out of the sums first, as the
            // sound goes back into them.
            let (out_l, out_r) = (&mut out_l[..frames], &mut out_r[..frames]);
            out_l.copy_from_slice(io.left);
            out_r.copy_from_slice(io.right);
            let targets = Targets {
                master: [&mut *master_l, &mut *master_r],
                buses: &mut self.bus_sums,
                span: 0..frames,
                fade,
            };
            targets.route(route, out_l, out_r);
        }
        let mut live = 0u8;
        for (b, ((strip, [left, right]), meter)) in (self.returns.iter_mut())
            .zip(self.return_sums.iter_mut())
            .zip(&self.meters.returns)
            .enumerate()
        {
            // A return nothing was sent to has no sound of this piece; it still runs while
            // it holds effects, for their tails.
            if self.returns_fed & (1 << b) == 0 {
                if !strip.holds_effects() {
                    strip.rest();
                    continue;
                }
                left[..frames].fill(0.0);
                right[..frames].fill(0.0);
            }
            live |= 1 << b;
            let mut io = Io {
                left: &mut left[..frames],
                right: &mut right[..frames],
                spare_l,
                spare_r,
                dry_l,
                dry_r,
                ctx,
                fade_frames: fade,
                keys: Keys::NONE,
                listen: Some(&mut self.listen),
            };
            strip.inserts(&mut io, None, false);
            strip.give_back(&mut self.retired_effects);
            let (peak, finite) = strip.level(io.left, io.right, false);
            if !finite {
                continue;
            }
            raise(&meter[0], peak[0]);
            raise(&meter[1], peak[1]);
            for i in 0..frames {
                master_l[i] += io.left[i];
                master_r[i] += io.right[i];
            }
        }

        self.returns_live = live;

        let ramp = ramp_frames(self.sample_rate);
        (self.master_auto).level(&mut self.master_strip, master_l, master_r, ramp);
        let mut io = Io {
            left: master_l,
            right: master_r,
            spare_l,
            spare_r,
            dry_l,
            dry_r,
            ctx,
            fade_frames: fade,
            keys: Keys::NONE,
            listen: Some(&mut self.listen),
        };
        self.master_strip.inserts(&mut io, None, false);
        self.master_strip.give_back(&mut self.retired_effects);
        let limited = self.master_strip.limiting_db();
        if let Some(db) = limited {
            raise(&self.meters.master_reduction, db);
        }
        self.meters.master_limited.store(limited.is_some(), Relaxed);
        trim(&mut self.listen_trim, io.left, io.right);
        let mono_step = 1.0 / ramp_frames(self.sample_rate) as f32;
        let song_plays = self.transport.state == TransportState::Playing;
        let reference =
            (self.reference).finish(frames, self.ear, (self.mono, mono_step), fade, song_plays);
        self.mono.mix(io.left, io.right, mono_step);
        let playing = matches!(
            self.transport.state,
            TransportState::Playing | TransportState::Recording
        );
        self.analysis.write(io.left, io.right, playing);
        if reference.written {
            let (left, right) = (&self.reference.left, &self.reference.right);
            self.analysis
                .write_reference(&left[..frames], &right[..frames]);
        }
        if self.tone.sounding() || self.probe.sounding() {
            self.meters.aside.store(true, Relaxed);
        }

        let mut peak = [0.0f32; 2];
        if reference.heard {
            // The test tone and the latency click join after the song and the reference are
            // blended, so they sound whichever is heard; the meter still has them, as below.
            let (aside_l, aside_r) = (&mut io.spare_l[..frames], &mut io.spare_r[..frames]);
            aside_l.fill(0.0);
            aside_r.fill(0.0);
            self.tone.add(aside_l, aside_r, self.sample_rate);
            self.probe.add(aside_l, aside_r);
            for (i, frame) in out.as_chunks_mut::<2>().0.iter_mut().enumerate() {
                let (l, r) = (io.left[i], io.right[i]);
                let (l, r) = if l.is_finite() && r.is_finite() {
                    (l, r)
                } else {
                    (0.0, 0.0)
                };
                let (tone_l, tone_r) = (aside_l[i], aside_r[i]);
                peak = [
                    peak[0].max((l + tone_l).abs()),
                    peak[1].max((r + tone_r).abs()),
                ];
                let x = self.reference.next_mix(fade);
                let (ref_l, ref_r) = (self.reference.left[i], self.reference.right[i]);
                let click = self.click_sum[i];
                frame[0] = l + (ref_l - l) * x + tone_l + click;
                frame[1] = r + (ref_r - r) * x + tone_r + click;
                if self.clamp_out {
                    frame[0] = frame[0].clamp(-1.0, 1.0);
                    frame[1] = frame[1].clamp(-1.0, 1.0);
                }
            }
        } else {
            // After the master's strip: the test tone tells whether the output sounds,
            // whatever the song's mixer does.
            self.tone.add(io.left, io.right, self.sample_rate);
            self.probe.add(io.left, io.right);
            for ((frame, (l, r)), click) in out
                .as_chunks_mut::<2>()
                .0
                .iter_mut()
                .zip(io.left.iter().zip(io.right.iter()))
                .zip(&self.click_sum[..frames])
            {
                // What is not a number never reaches the output.
                let (l, r) = if l.is_finite() && r.is_finite() {
                    (*l, *r)
                } else {
                    (0.0, 0.0)
                };
                peak = [peak[0].max(l.abs()), peak[1].max(r.abs())];
                frame[0] = l + click;
                frame[1] = r + click;
                if self.clamp_out {
                    frame[0] = frame[0].clamp(-1.0, 1.0);
                    frame[1] = frame[1].clamp(-1.0, 1.0);
                }
            }
        }
        raise(&self.meters.master[0], peak[0]);
        raise(&self.meters.master[1], peak[1]);
        if peak[0] > 1.0 || peak[1] > 1.0 {
            self.meters.clipped.store(true, Relaxed);
        }
    }
}

/// The lane of the master's fader. The master's strip is not cut into
/// stretches, so the ticks its lane is read at are kept from each stretch of the piece
/// ([`MasterAuto::mark`]) until the strip comes ([`MasterAuto::level`]): the same steps, the
/// same line and the same slope as a track's fader ([`Job::level`]).
struct MasterAuto {
    set: Option<Box<AutoSet>>,
    /// A person has hold of the fader ([`EngineCommand::HoldMasterLane`]), whatever sets come.
    held: bool,
    /// The lane had the fader in the last piece: without it, the fader goes back to the
    /// hand's value.
    steered: bool,
    /// For each step of the piece being rendered: the frame after its last, and the tick at
    /// its last frame.
    steps: Box<[(u32, f64)]>,
    count: usize,
}

impl MasterAuto {
    fn new(max_frames: usize) -> MasterAuto {
        MasterAuto {
            set: None,
            held: false,
            steered: false,
            // A stretch is a frame at least, and a step is no longer than a stretch.
            steps: vec![(0, 0.0); max_frames.max(1)].into_boxed_slice(),
            count: 0,
        }
    }

    fn holds(&self) -> [Option<AutoTarget>; 1] {
        [self.held.then_some(AutoTarget::Volume)]
    }

    /// Notes where the steps of the stretch `from..to` of the piece end, before the
    /// transport moves over it.
    fn mark(&mut self, clock: Now, from: usize, to: usize) {
        if !self.set.as_deref().is_some_and(|set| set.has_level()) {
            return;
        }
        let mut at = from;
        while at < to {
            let end = (at + MIX_STEP).min(to);
            let step = (end as u32, clock.tick_ahead((end - from) as u64 - 1));
            match self.steps.get_mut(self.count) {
                Some(slot) => {
                    *slot = step;
                    self.count += 1;
                }
                // No room (it cannot be): the last step reaches to here.
                None => self.steps[self.count - 1] = step,
            }
            at = end;
        }
    }

    /// The master's fader and pan over the piece, where the hand put them or where the lane
    /// takes the fader.
    fn level(&mut self, strip: &mut Strip, left: &mut [f32], right: &mut [f32], ramp: u32) {
        let steps = &self.steps[..self.count];
        let lane = (self.set.as_deref_mut()).filter(|set| set.has_level() && !steps.is_empty());
        let Some(set) = lane else {
            if std::mem::take(&mut self.steered) {
                let (gain, pan) = strip.hand();
                strip.steer_level(gain, pan, ramp);
            }
            strip.level(left, right, false);
            return;
        };
        self.steered = true;
        let mut from = 0;
        for &(to, tick) in steps {
            let to = (to as usize).min(left.len());
            if to <= from {
                continue;
            }
            let frames = to - from;
            let (gain, pan) = set.level(tick, frames, ramp as f32, strip.hand());
            strip.steer_level(gain, pan, frames as u32);
            strip.level(&mut left[from..to], &mut right[from..to], false);
            from = to;
        }
        if from < left.len() {
            strip.level(&mut left[from..], &mut right[from..], false);
        }
    }
}

/// The listen-only gain on what comes out of the master's inserts.
fn trim(gain: &mut Ramp, left: &mut [f32], right: &mut [f32]) {
    if gain.steady() && gain.now() == 1.0 {
        return;
    }
    for (l, r) in left.iter_mut().zip(right.iter_mut()) {
        let g = gain.next();
        *l *= g;
        *r *= g;
    }
}

/// 「モノで聞く」: how far the master's left and right are mixed into one (0: not at all, 1:
/// the same on both sides), on its way to `target`.
#[derive(Default, Clone, Copy)]
struct Mono {
    amount: f32,
    target: f32,
}

impl Mono {
    /// `step`: how far `amount` moves in a frame.
    fn mix(&mut self, left: &mut [f32], right: &mut [f32], step: f32) {
        if self.amount == 0.0 && self.target == 0.0 {
            return;
        }
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            if self.amount != self.target {
                self.amount = if self.amount < self.target {
                    (self.amount + step).min(self.target)
                } else {
                    (self.amount - step).max(self.target)
                };
            }
            let half = 0.5 * self.amount;
            let (a, b) = (*l, *r);
            *l = a + half * (b - a);
            *r = b + half * (a - b);
        }
    }
}

/// What one thread renders tracks with.
struct Scratch {
    /// Left and right of the bus, return or master being rendered; of what fades out on a
    /// track or a strip (an instrument, a slot before its effect changed) or is its baked
    /// sound; of the sound that goes past a slot.
    bufs: [Box<[f32]>; 6],
    /// The frames of a track's ring over the stretch being rendered, interleaved.
    stream: Box<[f32]>,
    /// The ticks where the steps of the fader's lanes end, in the stretch being rendered
    /// ([`Engine::automate`]).
    ticks: Box<[f64]>,
}

impl Scratch {
    fn new(max_frames: usize) -> Scratch {
        Scratch {
            bufs: std::array::from_fn(|_| vec![0.0f32; max_frames].into_boxed_slice()),
            stream: vec![0.0f32; max_frames * STREAM_CHANNELS].into_boxed_slice(),
            ticks: vec![0.0; max_frames.div_ceil(MIX_STEP) + 1].into_boxed_slice(),
        }
    }
}

/// A track's sound over the piece being rendered, where its job leaves it for the merge: the
/// sums are added to in the order of the tracks, whatever order the jobs ran in.
#[derive(Default)]
struct Bufs {
    /// After the fader, the pan and `Track::heard`.
    out: [Box<[f32]>; 2],
    /// Before the fader, for the sends taken there, where [`Cut::Sound`] says so.
    pre: [Box<[f32]>; 2],
}

impl Bufs {
    fn new(max_frames: usize) -> Bufs {
        let buffer = || vec![0.0f32; max_frames].into_boxed_slice();
        Bufs {
            out: [buffer(), buffer()],
            pre: [buffer(), buffer()],
        }
    }
}

/// Left and right over `span`.
fn sides<'a>(bufs: &'a [Box<[f32]>; 2], span: &std::ops::Range<usize>) -> [&'a [f32]; 2] {
    let [left, right] = bufs;
    [&left[span.clone()], &right[span.clone()]]
}

/// What a job says of a stretch of its track ([`Job::run`]), for [`Merge::add`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Cut {
    /// Nothing is on the track and nothing fades out on it: its strip did not run.
    Absent,
    /// Something it gave is not a number: it is left out of the sums, and so are the tracks
    /// that hear it.
    NotFinite,
    /// Only the slots that hear it get its sound ([`EngineCommand::SetKeyOnlyTracks`]).
    Unheard,
    /// `Bufs::out` holds the stretch. `quiet`: every sample is 0.0. `pre`: `Bufs::pre` holds
    /// it too.
    Sound { quiet: bool, pre: bool },
}

impl Cut {
    const KIND: u32 = 24;
    const QUIET: u32 = 1 << 26;
    const PRE: u32 = 1 << 27;

    /// With the frame of the piece the stretch ends on, in one word (`Track::cuts`).
    fn pack(self, to: usize) -> u32 {
        debug_assert!(to < 1 << Cut::KIND);
        let kind = match self {
            Cut::Absent => 0,
            Cut::NotFinite => 1,
            Cut::Unheard => 2,
            Cut::Sound { quiet, pre } => {
                3 | if quiet { Cut::QUIET >> Cut::KIND } else { 0 }
                    | if pre { Cut::PRE >> Cut::KIND } else { 0 }
            }
        };
        to as u32 | kind << Cut::KIND
    }

    fn unpack(word: u32) -> (usize, Cut) {
        let cut = match word >> Cut::KIND & 3 {
            0 => Cut::Absent,
            1 => Cut::NotFinite,
            2 => Cut::Unheard,
            _ => Cut::Sound {
                quiet: word & Cut::QUIET != 0,
                pre: word & Cut::PRE != 0,
            },
        };
        ((word & ((1 << Cut::KIND) - 1)) as usize, cut)
    }
}

/// What the effects are told of the song at the frame of `now`.
fn context(now: Now) -> EffectContext {
    let told = now.for_plugins();
    EffectContext {
        tempo_bpm: told.tempo_bpm as f32,
        transport: told,
    }
}

/// Where each [`MIX_STEP`] of a stretch of `frames` from the frame of `now` ends, for the
/// lanes of a fader or a send.
fn mix_ticks(ticks: &mut [f64], now: Now, frames: usize) {
    for (k, tick) in (ticks.iter_mut())
        .take(frames.div_ceil(MIX_STEP))
        .enumerate()
    {
        *tick = now.tick_ahead(((k + 1) * MIX_STEP).min(frames) as u64 - 1);
    }
}

/// The tracks of the engine, for the jobs of a stretch of the song: each job works on its
/// own track, on whatever thread, and no reference to the tracks as a whole is held meanwhile.
#[derive(Clone, Copy)]
struct Seats<'a> {
    tracks: *mut Track,
    len: usize,
    held: std::marker::PhantomData<&'a mut [Track]>,
}

// SAFETY: a `Track` is `Send`; whoever calls `get_mut` or `key_stretch` answers for no two
// threads reaching the same track at once.
unsafe impl Send for Seats<'_> {}
// SAFETY: as above.
unsafe impl Sync for Seats<'_> {}

impl<'a> Seats<'a> {
    fn new(tracks: &'a mut [Track]) -> Seats<'a> {
        Seats {
            tracks: tracks.as_mut_ptr(),
            len: tracks.len(),
            held: std::marker::PhantomData,
        }
    }

    /// # Safety
    ///
    /// `index` is below the number of tracks, and nothing else reads or writes that track
    /// while the reference lives.
    unsafe fn get_mut(&self, index: usize) -> &'a mut Track {
        debug_assert!(index < self.len);
        // SAFETY: inside the slice `new` was given, which is borrowed for `'a`; the caller
        // answers for the track being reached by nobody else.
        unsafe { &mut *self.tracks.add(index) }
    }

    /// [`Track::key_stretch`] of track `index`; 0 for a track there is not.
    ///
    /// # Safety
    ///
    /// Nothing writes that track now.
    unsafe fn key_stretch(&self, index: usize) -> u64 {
        if index >= self.len {
            return 0;
        }
        // SAFETY: inside the slice; a read of one field, which nobody writes now.
        unsafe { (*self.tracks.add(index)).key_stretch }
    }
}

/// The key buffers of the tracks ([`Engine::keys`]), reached one track at a time as
/// [`Seats`] are.
#[derive(Clone, Copy)]
struct KeyBufs<'a> {
    bufs: *mut [Box<[f32]>; 2],
    len: usize,
    held: std::marker::PhantomData<&'a mut [[Box<[f32]>; 2]]>,
}

// SAFETY: buffers of numbers; whoever calls `get` or `get_mut` answers for no thread writing
// a buffer another one reaches.
unsafe impl Send for KeyBufs<'_> {}
// SAFETY: as above.
unsafe impl Sync for KeyBufs<'_> {}

impl<'a> KeyBufs<'a> {
    fn new(bufs: &'a mut [[Box<[f32]>; 2]]) -> KeyBufs<'a> {
        KeyBufs {
            bufs: bufs.as_mut_ptr(),
            len: bufs.len(),
            held: std::marker::PhantomData,
        }
    }

    /// # Safety
    ///
    /// Nothing writes the buffers of track `index` while the reference lives.
    unsafe fn get(&self, index: usize) -> Option<&'a [Box<[f32]>; 2]> {
        // SAFETY: inside the slice `new` was given; the caller answers for the rest.
        (index < self.len).then(|| unsafe { &*self.bufs.add(index) })
    }

    /// # Safety
    ///
    /// Nothing else reads or writes the buffers of track `index` while the reference lives.
    unsafe fn get_mut(&self, index: usize) -> Option<&'a mut [Box<[f32]>; 2]> {
        // SAFETY: as `get`.
        (index < self.len).then(|| unsafe { &mut *self.bufs.add(index) })
    }
}

/// The rings for listening, for the jobs of the strips that write to them.
#[derive(Clone, Copy)]
struct ListenSeat<'a> {
    aid: *mut ListenAid,
    held: std::marker::PhantomData<&'a mut ListenAid>,
}

// SAFETY: only the audio thread calls `get`, for the jobs that stay on it.
unsafe impl Send for ListenSeat<'_> {}
// SAFETY: as above.
unsafe impl Sync for ListenSeat<'_> {}

impl<'a> ListenSeat<'a> {
    fn new(aid: &'a mut ListenAid) -> ListenSeat<'a> {
        ListenSeat {
            aid,
            held: std::marker::PhantomData,
        }
    }

    /// # Safety
    ///
    /// On the audio thread, with no other reference from here alive.
    unsafe fn get(&self) -> &'a mut ListenAid {
        // SAFETY: the `ListenAid` `new` was given, borrowed for `'a`; the caller answers for
        // this being the only reference.
        unsafe { &mut *self.aid }
    }
}

/// What the jobs of a stretch of the song share, on whatever thread they run. Nothing of it
/// changes while they run, but what each job reaches through `tracks` and `keys`.
///
/// What makes that sound: a job writes only its own track, its own track's key buffers and
/// the scratch of the thread it runs on. It reads the key buffers and the `key_stretch` of a
/// track only if that track is of a lower level, whose jobs have all ended before the jobs of
/// this level begin ([`Engine::levels`]). The audio thread reaches no track and no key buffer
/// from the first batch of the stretch to the end of the last, except as a job.
#[derive(Clone, Copy)]
struct Facts<'a> {
    fade_frames: u32,
    ramp_frames: u32,
    clock: Now<'a>,
    input: &'a [Box<[f32]>; MAX_INPUT_CHANNELS],
    input_live: bool,
    missing: &'a AtomicU64,
    ctx: EffectContext,
    span: (usize, usize),
    playback_us: f64,
    offset: usize,
    sample_rate: f32,
    ear: u32,
    tracks: Seats<'a>,
    keys: KeyBufs<'a>,
    stretch: u64,
    key_sources: &'a TrackSet,
    key_silence: &'a [f32],
    places: &'a [u16],
    levels: &'a [u16],
    skip_silence: bool,
    meters: &'a EngineMeters,
    listen: ListenSeat<'a>,
    /// The strips that write to the rings for listening: their jobs stay on the audio
    /// thread.
    listens: [Option<MixStrip>; 2],
    /// Where each job adds how long it took, when the work is shared out.
    work_ns: Option<&'a AtomicU64>,
}

impl<'a> Facts<'a> {
    /// The job of a track of this stretch on the thread `scratch` belongs to.
    fn job<'s>(&self, scratch: &'s mut Scratch) -> Job<'s>
    where
        'a: 's,
    {
        Job {
            bufs: &mut scratch.bufs,
            fade_frames: self.fade_frames,
            ramp_frames: self.ramp_frames,
            clock: self.clock,
            ticks: &mut scratch.ticks,
            input: self.input,
            input_live: self.input_live,
            stream: StreamCtx {
                buf: &mut scratch.stream,
                now: None,
                fade: self.fade_frames,
                ramp: self.ramp_frames,
            },
            missing: self.missing,
            ctx: self.ctx,
            span: self.span.0..self.span.1,
            playback_us: self.playback_us,
            offset: self.offset,
            sample_rate: self.sample_rate,
            ear: self.ear,
            keys: self.keys,
            tracks: self.tracks,
            stretch: self.stretch,
            key_sources: self.key_sources,
            key_silence: self.key_silence,
            places: self.places,
            levels: self.levels,
            skip_silence: self.skip_silence,
        }
    }

    /// The strip of track `index` writes to a ring for listening.
    fn listens(&self, index: usize) -> bool {
        self.listens.contains(&Some(MixStrip::Track(index)))
    }

    /// The job of track `index`, with the scratch of the thread this runs on. Each track of
    /// a batch once, and a track that [`Facts::listens`] on the audio thread only.
    fn work(&self, index: usize, scratch: &mut Scratch) {
        let began = self.work_ns.map(|_| monotonic_ns());
        // SAFETY: a track is in one batch at a time and is handed out once in it, so this
        // is the only thread on the track; the audio thread stays away from the tracks while
        // jobs run.
        let track = unsafe { self.tracks.get_mut(index) };
        // SAFETY: the tracks that listen are kept on the audio thread, one after another.
        let listen = (self.listens(index)).then(|| unsafe { self.listen.get() });
        let meter = self.meters.tracks.get(index);
        self.job(scratch).run(track, meter, index, true, listen);
        if let (Some(work_ns), Some(began)) = (self.work_ns, began) {
            work_ns.fetch_add(monotonic_ns() - began, Relaxed);
        }
    }
}

/// One stretch of the song in the piece (between two points that cut it for every track),
/// and what it takes to render a track over it into the track's own buffers. The track is
/// cut into its own stretches inside it, at its notes and its mute lane. A job writes to its track, to this scratch and to the keys of its track, and
/// to no ring: what it has for a ring stays on the track until [`Merge::add`].
struct Job<'a> {
    bufs: &'a mut [Box<[f32]>; 6],
    fade_frames: u32,
    /// [`RAMP_S`] in frames: how long a fader's lane takes to go the whole way.
    ramp_frames: u32,
    /// The transport at the head of the stretch.
    clock: Now<'a>,
    /// Room for where each [`MIX_STEP`] of a track's stretch ends ([`mix_ticks`]).
    ticks: &'a mut [f64],
    /// The input's channels over the piece.
    input: &'a [Box<[f32]>; MAX_INPUT_CHANNELS],
    input_live: bool,
    stream: StreamCtx<'a>,
    missing: &'a AtomicU64,
    /// What the effects are told at the head of the stretch.
    ctx: EffectContext,
    /// The stretch, in the piece.
    span: std::ops::Range<usize>,
    /// When the device block reaches the DAC, the frame of it the piece begins on, and what
    /// the master holds the song back by: for when a frame is heard ([`Job::heard_us`]).
    playback_us: f64,
    offset: usize,
    sample_rate: f32,
    ear: u32,
    /// Each track after its fader over the piece, for the slots that hear it
    /// ([`EngineCommand::SetKey`]). A track that has given its sound in this stretch of the
    /// song says so ([`Track::key_stretch`] is `stretch`): its buffer holds the whole stretch
    /// once its job is done, zeros where it was silent.
    keys: KeyBufs<'a>,
    tracks: Seats<'a>,
    stretch: u64,
    key_sources: &'a TrackSet,
    key_silence: &'a [f32],
    /// [`Engine::places`] and [`Engine::levels`]: a slot hears only a track that comes
    /// before its own, whose job is of a lower level and has ended.
    places: &'a [u16],
    levels: &'a [u16],
    /// [`Engine::skip_silence`].
    skip_silence: bool,
}

/// One stretch of the master, and what it takes to add the tracks to it once their jobs are
/// done: always on the audio thread, in the order of the tracks.
struct Merge<'a> {
    retired: &'a mut Producer<Box<dyn Instrument>>,
    retired_effects: &'a mut Producer<Box<dyn Effect>>,
    retired_clips: &'a mut Producer<Box<ClipTable>>,
    wants: &'a mut Producer<StreamWant>,
    fade_frames: u32,
    ramp_frames: u32,
    /// The transport at the head of the stretch.
    clock: Now<'a>,
    /// Room for where each [`MIX_STEP`] of a track's stretch ends, for the lanes of its sends.
    ticks: &'a mut [f64],
    /// The master, the returns and the buses of the folders over the piece; the stretch is
    /// `span` of it.
    master_l: &'a mut [f32],
    master_r: &'a mut [f32],
    returns: Sent<'a>,
    buses: &'a mut [[Box<[f32]>; 2]],
    span: std::ops::Range<usize>,
    /// The stretches of tracks added so far.
    cuts: u64,
}

/// Every sample is 0.0 or -0.0.
fn silent(samples: &[f32]) -> bool {
    samples.iter().fold(0, |bits, x| bits | x.to_bits() << 1) == 0
}

impl Job<'_> {
    /// When frame `at` of the piece reaches the ear through the master (CLOCK_MONOTONIC µs),
    /// and the µs of a frame.
    fn heard_us(&self, at: usize) -> (f64, f64) {
        let rate = f64::from(self.sample_rate);
        let us_per_frame = 1e6 / rate;
        let dac_us = self.playback_us + (self.offset + at) as f64 * 1e6 / rate;
        (dac_us + f64::from(self.ear) * us_per_frame, us_per_frame)
    }

    /// The head of the stretch of `track` that begins at frame `at` of the piece: what is
    /// due there on the track, how far its stretch goes (to its next point, or to the end
    /// of the song's stretch), the automation of its instrument, and the word to its
    /// instruments. Returns where the stretch ends and what its effects are told. `lane`:
    /// the seat has a sequence and a mute lane (the sample seat has none).
    fn head(
        &mut self,
        track: &mut Track,
        index: usize,
        lane: bool,
        at: usize,
    ) -> (usize, EffectContext) {
        let now = self.clock.after(at - self.span.start);
        let mut frames = self.span.end - at;
        if lane && now.t.state.is_moving() {
            if !std::mem::take(&mut track.stepped) {
                track.step(now, index);
            }
            frames = track.frames_to_point(now, index, frames);
        }
        let ctx = match at == self.span.start {
            true => self.ctx,
            false => context(now),
        };
        track.automate(now, frames);
        let (heard_us, us_per_frame) = self.heard_us(at);
        track.ask_at(&ctx.transport, frames, heard_us, us_per_frame);
        (at + frames, ctx)
    }

    /// Before the jobs of the stretch run: a track whose instrument renders in another
    /// process is taken to the head of its first stretch, so that the instrument works
    /// while other tracks are rendered. Its job goes on from there.
    fn begin(&mut self, track: &mut Track, index: usize, lane: bool) {
        if (track.instrument.as_ref()).is_some_and(|instrument| instrument.asks_ahead()) {
            track.begun = Some(self.head(track, index, lane, self.span.start));
        }
    }

    /// Renders `track` over the stretch of the song, cut into the track's own stretches:
    /// each with what fades out on it, through its strip up to its meter, and what is to be
    /// said of it for [`Merge::add`]. `index`: the track's number, for what its sequence and
    /// clips may do now. `listen`: for the strip that is compared or watched, and no other.
    fn run(
        &mut self,
        track: &mut Track,
        meter: Option<&[AtomicU32; 2]>,
        index: usize,
        lane: bool,
        mut listen: Option<&mut ListenAid>,
    ) {
        // Out of the track while the track is worked on; an empty box is not allocated.
        let mut bufs = std::mem::take(&mut track.bufs);
        track.cut_count = 0;
        let mut begun = track.begun.take();
        let mut at = self.span.start;
        while at < self.span.end {
            let (to, ctx) = match begun.take() {
                Some(head) => head,
                None => self.head(track, index, lane, at),
            };
            let listen = listen.as_deref_mut();
            let cut = self.render(track, &mut bufs, meter, index, listen, at..to, ctx);
            // The slots that hear the track hear the whole stretch of the song: zeros where
            // it gave nothing, once it has given something (see also in `render`).
            if matches!(cut, Cut::Absent | Cut::NotFinite)
                && track.key_stretch == self.stretch
                // SAFETY: the buffers of the job's own track, which no other job writes and
                // none of this level reads.
                && let Some([key_l, key_r]) = (unsafe { self.keys.get_mut(index) })
            {
                key_l[at..to].fill(0.0);
                key_r[at..to].fill(0.0);
            }
            track.say(to, cut);
            at = to;
        }
        track.bufs = bufs;
    }

    /// One stretch of the track, `span` of the piece.
    #[allow(clippy::too_many_arguments)]
    fn render(
        &mut self,
        track: &mut Track,
        bufs: &mut Bufs,
        meter: Option<&[AtomicU32; 2]>,
        index: usize,
        listen: Option<&mut ListenAid>,
        span: std::ops::Range<usize>,
        ctx: EffectContext,
    ) -> Cut {
        let frames = span.len();
        let clock = self.clock.after(span.start - self.span.start);
        let [_, _, old_l, old_r, dry_l, dry_r] = &mut *self.bufs;
        let Bufs {
            out: [left, right],
            pre: [pre_l, pre_r],
        } = bufs;
        let (left, right) = (&mut left[span.clone()], &mut right[span.clone()]);
        let aside_fading = track.aside_left > 0;
        let fading = track.fade_left > 0 || aside_fading;
        let baked = track.frozen.baked();
        let full = track.frozen.full();
        match (track.voice.as_mut(), track.instrument.as_mut()) {
            (Some(voice), _) => voice.render(
                left,
                right,
                self.input,
                span.start,
                self.input_live,
                self.ramp_frames,
                track.voice_fx.as_deref_mut(),
                &ctx,
            ),
            (None, Some(instrument)) if !full => {
                if self.skip_silence && instrument.resting() {
                    instrument.rest(frames);
                    left.fill(0.0);
                    right.fill(0.0);
                } else {
                    instrument.render(left, right);
                }
            }
            (None, None)
                if !(fading || baked || track.clips.is_active() && !track.frozen.known) =>
            {
                return Cut::Absent;
            }
            (None, _) => {
                left.fill(0.0);
                right.fill(0.0);
            }
        }
        for (old, frames_left) in [
            (&mut track.fading, &mut track.fade_left),
            (&mut track.aside, &mut track.aside_left),
        ] {
            let (Some(old), true) = (old.as_mut(), *frames_left > 0) else {
                *frames_left = 0;
                continue;
            };
            let n = frames.min(*frames_left as usize);
            let (old_l, old_r) = (&mut old_l[..n], &mut old_r[..n]);
            old.render(old_l, old_r);
            for i in 0..n {
                let level = (*frames_left - i as u32) as f32 / self.fade_frames as f32;
                left[i] += old_l[i] * level;
                right[i] += old_r[i] * level;
            }
            *frames_left -= n as u32;
        }
        if aside_fading && track.aside_left == 0 {
            // Silent from here on, and it comes back with nothing held.
            if let Some(own) = track.aside.as_mut() {
                own.reset();
            }
        }
        if track.clips.is_active() && !track.frozen.known {
            self.stream.now = clock.stream_now(track.clip_ahead);
            let plays = clock.t.clips_play(index, track.auto_silent);
            let missing = track.clips.render(left, right, plays, &mut self.stream);
            if missing > 0 {
                self.missing.fetch_add(u64::from(missing), Relaxed);
            }
        }
        if full {
            // The slots rest; an effect taken out of one meanwhile still comes back.
            track.strip.slots_rest();
        }
        // Nothing sounds on the track in this stretch: what would only multiply or add zeros
        // is left out, and so is a slot that silence would not change.
        let quiet = self.skip_silence && !baked && silent(left) && silent(right);

        // A slot hears a track that has given its sound in this stretch of the song and comes
        // before this one in the order of the tracks; any other is silence to it.
        let mut heard = [(usize::MAX, [self.key_silence; 2]); INSERT_SLOTS];
        let mut hears = 0;
        if let (Some(&me), Some(&level)) = (self.places.get(index), self.levels.get(index)) {
            for source in track.strip.keys() {
                let before = self.places.get(source).is_some_and(|place| *place < me)
                    && self.levels.get(source).is_some_and(|below| *below < level);
                if !before || heard[..hears].iter().any(|(known, _)| *known == source) {
                    continue;
                }
                // SAFETY: the job of a track of a lower level ended before the jobs of this
                // level began, and nothing writes that track or its key buffers until this
                // stretch of the song is done.
                let given = unsafe { self.tracks.key_stretch(source) } == self.stretch;
                // SAFETY: as above.
                if let (true, Some([left, right])) = (given, unsafe { self.keys.get(source) }) {
                    heard[hears] = (source, [&left[..], &right[..]]);
                    hears += 1;
                }
            }
        }
        let mut io = Io {
            left: &mut *left,
            right: &mut *right,
            spare_l: old_l,
            spare_r: old_r,
            dry_l,
            dry_r,
            ctx,
            fade_frames: self.fade_frames,
            keys: Keys {
                heard: &heard[..hears],
                silence: self.key_silence,
                from: span.start,
            },
            listen,
        };
        let auto = (track.auto.as_deref_mut()).map(|set| SlotAuto { set, clock: &clock });
        let quiet = if full {
            quiet
        } else {
            track.strip.inserts(&mut io, auto, quiet)
        };
        if baked {
            // The baked sound stands for the instrument and the slots.
            let (baked_l, baked_r) = (&mut old_l[..frames], &mut old_r[..frames]);
            baked_l.fill(0.0);
            baked_r.fill(0.0);
            self.stream.now = clock.stream_now(track.clip_ahead);
            let moving = self.stream.now.is_some();
            let mut ready = false;
            if track.clips.is_active() {
                // At its full level over the whole stretch.
                ready = track.clips.ready(moving);
                let plays = clock.t.clips_play(index, track.auto_silent);
                let missing = (track.clips).render(baked_l, baked_r, plays, &mut self.stream);
                if missing > 0 {
                    self.missing.fetch_add(u64::from(missing), Relaxed);
                }
                ready &= track.clips.ready(moving);
            }
            let level = &mut track.frozen.level;
            // Not before the audio is there: until then the track sounds as it did.
            if track.frozen.on && ready && level.target() != 1.0 {
                level.set(1.0, self.fade_frames);
            }
            if level.steady() && level.now() == 1.0 {
                left.copy_from_slice(baked_l);
                right.copy_from_slice(baked_r);
            } else {
                for i in 0..frames {
                    let f = level.next();
                    left[i] += (baked_l[i] - left[i]) * f;
                    right[i] += (baked_r[i] - right[i]) * f;
                }
            }
        }
        // The sound before the fader, for the sends taken there.
        let pre = track.strip.wants_pre();
        let (pre_l, pre_r) = (&mut pre_l[span.clone()], &mut pre_r[span.clone()]);
        if pre {
            pre_l.copy_from_slice(left);
            pre_r.copy_from_slice(right);
        }
        if (track.auto.as_deref()).is_some_and(|set| set.has_level()) {
            mix_ticks(self.ticks, clock, frames);
        }
        let (mut peak, finite) =
            Job::level(track, left, right, self.ticks, self.ramp_frames, quiet);
        // An instrument that gives something that is not a number is left out of the sums:
        // one track must not take the master and the returns with it, nor the tracks that
        // hear it.
        if !finite {
            return Cut::NotFinite;
        }
        // A track that gave nothing is heard by the slots as silence.
        if self.key_sources.contains(index)
            // SAFETY: the buffers of the job's own track, which no other job writes and none
            // of this level reads.
            && let Some([key_l, key_r]) = (unsafe { self.keys.get_mut(index) })
        {
            let given = track.key_stretch == self.stretch;
            if quiet {
                if given {
                    key_l[span.clone()].fill(0.0);
                    key_r[span.clone()].fill(0.0);
                }
            } else {
                if !given {
                    // What came before in this stretch of the song was silence.
                    key_l[self.span.start..span.start].fill(0.0);
                    key_r[self.span.start..span.start].fill(0.0);
                    track.key_stretch = self.stretch;
                }
                key_l[span.clone()].copy_from_slice(left);
                key_r[span.clone()].copy_from_slice(right);
            }
        }
        if !track.heard.steady() {
            peak = [0.0; 2];
            for i in 0..frames {
                let heard = track.heard.next();
                left[i] *= heard;
                right[i] *= heard;
                if pre {
                    pre_l[i] *= heard;
                    pre_r[i] *= heard;
                }
                peak = [peak[0].max(left[i].abs()), peak[1].max(right[i].abs())];
            }
        } else if track.heard.silent() {
            return Cut::Unheard;
        }
        if let Some(meter) = meter {
            raise(&meter[0], peak[0]);
            raise(&meter[1], peak[1]);
        }
        Cut::Sound { quiet, pre }
    }

    /// Fader and pan, where the hand put them or where the track's lanes take them.
    fn level(
        track: &mut Track,
        left: &mut [f32],
        right: &mut [f32],
        ticks: &[f64],
        ramp: u32,
        quiet: bool,
    ) -> ([f32; 2], bool) {
        let Some(set) = track.auto.as_deref_mut().filter(|set| set.has_level()) else {
            if std::mem::take(&mut track.steered) {
                let (gain, pan) = track.strip.hand();
                track.strip.steer_level(gain, pan, ramp);
            }
            return track.strip.level(left, right, quiet);
        };
        track.steered = true;
        let mut peak = [0.0f32; 2];
        let mut finite = true;
        for ((l, r), tick) in (left.chunks_mut(MIX_STEP))
            .zip(right.chunks_mut(MIX_STEP))
            .zip(ticks)
        {
            let (gain, pan) = set.level(*tick, l.len(), ramp as f32, track.strip.hand());
            track.strip.steer_level(gain, pan, l.len() as u32);
            let (p, f) = track.strip.level(l, r, quiet);
            peak = [peak[0].max(p[0]), peak[1].max(p[1])];
            finite &= f;
        }
        (peak, finite)
    }
}

impl Merge<'_> {
    /// Adds what the job of `track` left over the stretch of the song to the master or the
    /// bus the track goes to and to the returns it sends to, and hands to the rings what the
    /// job could not: the instrument, the effects and the clip table that have faded out,
    /// and what the clips want of the read-ahead thread.
    fn add(&mut self, track: &mut Track) {
        retire_faded(track, self.retired);
        track.strip.give_back(self.retired_effects);
        track.clips.give_back(self.retired_clips, self.wants);
        let bufs = std::mem::take(&mut track.bufs);
        let mut at = self.span.start;
        for k in 0..track.cut_count {
            let (to, cut) = Cut::unpack(track.cuts[k]);
            self.cut(track, &bufs, at..to, cut);
            at = to;
        }
        self.cuts += track.cut_count as u64;
        track.bufs = bufs;
    }

    /// One stretch of the track, `span` of the piece, of which its job said `cut`.
    fn cut(&mut self, track: &mut Track, bufs: &Bufs, span: std::ops::Range<usize>, cut: Cut) {
        let (quiet, pre) = match cut {
            Cut::NotFinite => return,
            Cut::Absent | Cut::Unheard => {
                track.route.left = 0;
                return;
            }
            Cut::Sound { quiet, pre } => (quiet, pre),
        };
        let frames = span.len();
        let [left, right] = sides(&bufs.out, &span);
        let targets = Targets {
            master: [
                &mut self.master_l[span.clone()],
                &mut self.master_r[span.clone()],
            ],
            buses: &mut *self.buses,
            span: span.clone(),
            fade: self.fade_frames,
        };
        if quiet {
            track.route.left = track.route.left.saturating_sub(frames as u32);
        } else {
            targets.route(&mut track.route, left, right);
        }
        if (track.auto.as_deref()).is_some_and(|set| (0..RETURNS).any(|bus| set.has_send(bus))) {
            let now = self.clock.after(span.start - self.span.start);
            mix_ticks(self.ticks, now, frames);
        }
        let sound = Sound {
            post: [left, right],
            pre: pre.then(|| sides(&bufs.pre, &span)),
            span,
            quiet,
        };
        for bus in 0..RETURNS {
            Merge::send(
                track,
                bus,
                &sound,
                &mut self.returns,
                self.ticks,
                self.ramp_frames,
            );
        }
    }

    /// What the track sends to return `bus`, as [`Job::level`] does it.
    fn send(
        track: &mut Track,
        bus: usize,
        sound: &Sound<'_>,
        returns: &mut Sent<'_>,
        ticks: &[f64],
        ramp: u32,
    ) {
        let frames = sound.post[0].len();
        let Some(set) = track.auto.as_deref_mut().filter(|set| set.has_send(bus)) else {
            if std::mem::take(&mut track.sends_steered[bus]) {
                let hand = track.strip.hand_send(bus);
                track.strip.steer_send(bus, hand, ramp);
            }
            if track.strip.sends_to(bus) {
                let into = returns.open(bus, sound.span.clone());
                if !(sound.quiet && track.strip.send_steady(bus)) {
                    track.strip.send(bus, sound.post, sound.pre, into);
                }
            } else {
                track.strip.send_rests(bus);
            }
            return;
        };
        track.sends_steered[bus] = true;
        for (k, tick) in ticks.iter().enumerate() {
            let from = k * MIX_STEP;
            if from >= frames {
                break;
            }
            let to = (from + MIX_STEP).min(frames);
            let hand = track.strip.hand_send(bus);
            let gain = set.send(bus, *tick, to - from, ramp as f32, hand);
            track.strip.steer_send(bus, gain, (to - from) as u32);
            if !track.strip.sends_to(bus) {
                track.strip.send_rests(bus);
                continue;
            }
            let at = sound.span.start;
            let into = returns.open(bus, at + from..at + to);
            let post = sound.post.map(|side| &side[from..to]);
            let pre = sound.pre.map(|pre| pre.map(|side| &side[from..to]));
            track.strip.send(bus, post, pre, into);
        }
    }
}

/// A track's sound over a stretch, for its sends: after its fader and pan, and before them
/// when some send is taken there.
struct Sound<'a> {
    post: [&'a [f32]; 2],
    pre: Option<[&'a [f32]; 2]>,
    /// The stretch, in the piece.
    span: std::ops::Range<usize>,
    /// Every sample is 0.0.
    quiet: bool,
}

/// What the tracks send to the returns over a piece.
struct Sent<'a> {
    sums: &'a mut [[Box<[f32]>; 2]],
    /// The returns that hold sound of this piece; the others hold what an earlier one left.
    fed: &'a mut u8,
    /// The frames of the piece.
    piece: usize,
}

impl Sent<'_> {
    /// The frames `span` of return `bus` to add to; a return nothing went to yet in this
    /// piece is silent first.
    fn open(&mut self, bus: usize, span: std::ops::Range<usize>) -> [&mut [f32]; 2] {
        let [l, r] = &mut self.sums[bus];
        if *self.fed & (1 << bus) == 0 {
            *self.fed |= 1 << bus;
            l[..self.piece].fill(0.0);
            r[..self.piece].fill(0.0);
        }
        [&mut l[span.clone()], &mut r[span]]
    }
}

/// Where a track's sound can go in a stretch: the master's sum, or a folder's bus.
struct Targets<'a> {
    master: [&'a mut [f32]; 2],
    buses: &'a mut [[Box<[f32]>; 2]],
    /// The stretch, in the piece the buses hold.
    span: std::ops::Range<usize>,
    fade: u32,
}

impl Targets<'_> {
    /// Adds the track's sound to where it goes, and while its way changes, the part that
    /// fades out to where it went before.
    fn route(mut self, route: &mut Route, left: &[f32], right: &[f32]) {
        let frames = left.len();
        if route.left == 0 {
            let [to_l, to_r] = self.target(route.to);
            for i in 0..frames {
                to_l[i] += left[i];
                to_r[i] += right[i];
            }
            return;
        }
        let fade = self.fade.max(1) as f32;
        let n = frames.min(route.left as usize);
        let left_now = route.left;
        let old = |i: usize| {
            if i < n {
                (left_now - i as u32) as f32 / fade
            } else {
                0.0
            }
        };
        let [from_l, from_r] = self.target(route.from);
        for i in 0..n {
            from_l[i] += left[i] * old(i);
            from_r[i] += right[i] * old(i);
        }
        let [to_l, to_r] = self.target(route.to);
        for i in 0..frames {
            let new = 1.0 - old(i);
            to_l[i] += left[i] * new;
            to_r[i] += right[i] * new;
        }
        route.left -= n as u32;
    }

    fn target(&mut self, to: Option<usize>) -> [&mut [f32]; 2] {
        match to.and_then(|b| self.buses.get_mut(b)) {
            Some([l, r]) => [&mut l[self.span.clone()], &mut r[self.span.clone()]],
            None => {
                let [l, r] = &mut self.master;
                [&mut **l, &mut **r]
            }
        }
    }
}

/// An instrument that has faded out waits on its track for room in the ring.
fn retire_faded(track: &mut Track, retired: &mut Producer<Box<dyn Instrument>>) {
    if track.fade_left == 0
        && !retired.is_full()
        && let Some(old) = track.fading.take()
    {
        let _ = retired.push(old);
    }
}

/// The part the control side (core) owns.
pub struct EngineHandle {
    commands: Producer<EngineCommand>,
    /// The commands of [`EngineHandle::queue`] the ring had no room for, oldest first. While
    /// any waits, nothing goes into the ring ahead of it.
    waiting: VecDeque<EngineCommand>,
    retired: Consumer<Box<dyn Instrument>>,
    retired_effects: Consumer<Box<dyn Effect>>,
    retired_sequences: Consumer<Box<Sequence>>,
    retired_maps: Consumer<Arc<TempoMap>>,
    retired_autos: Consumer<Box<AutoSet>>,
    retired_inputs: Consumer<Box<InputFeed>>,
    retired_clips: Consumer<Box<ClipTable>>,
    retired_streams: Consumer<Box<StreamReader>>,
    wants: Option<Consumer<StreamWant>>,
    probes: Consumer<ProbeSent>,
    analysis: Option<AnalysisReader>,
    /// The map last sent to the engine, and its number.
    map: Arc<TempoMap>,
    map_gen: u32,
    /// The last number given out, also by the handle this one took the place of.
    last_map_gen: u32,
    latency: Consumer<LatencyRecord>,
    recorded: Consumer<Recorded>,
    typed: Producer<MidiIn>,
    clock: Arc<TransportClock>,
    meters: Arc<EngineMeters>,
    max_frames: usize,
    plugin_block: Arc<PluginBlock>,
    clock_out: Option<OutsideReader>,
    /// [`EngineConfig::workers`] and [`EngineConfig::worker_priority`], for
    /// [`EngineHandle::rebuild`].
    workers: usize,
    worker_priority: CrewPriority,
}

// A command that does not fit is given back whole, to be sent again. Boxing the large ones (a
// `TrackSet` of every seat) would leave the audio thread a box to free.
#[allow(clippy::result_large_err)]
impl EngineHandle {
    /// Gives the command back if the ring is full, or if commands of
    /// [`EngineHandle::queue`] still wait for room: it must not act before them.
    pub fn send(&mut self, command: EngineCommand) -> Result<(), EngineCommand> {
        if self.flush() > 0 {
            return Err(command);
        }
        self.commands
            .push(command)
            .map_err(|rtrb::PushError::Full(command)| command)
    }

    /// Sends a command that must not be lost: when the ring is full it waits here, on the
    /// control side, and goes in with [`EngineHandle::flush`], after everything sent before
    /// it and before everything sent after it. This never waits for the audio thread.
    pub fn queue(&mut self, command: EngineCommand) {
        if let Err(command) = self.send(command) {
            self.waiting.push_back(command);
        }
    }

    /// Moves the commands that wait into the ring, as many as fit. Returns how many still
    /// wait. Call it now and then while any does; every send does too.
    pub fn flush(&mut self) -> usize {
        while let Some(command) = self.waiting.pop_front() {
            if let Err(rtrb::PushError::Full(command)) = self.commands.push(command) {
                self.waiting.push_front(command);
                return self.waiting.len();
            }
        }
        // What a song of every track left behind is not kept for the rest of the run.
        self.waiting.shrink_to(COMMAND_RING);
        0
    }

    /// How many commands wait for room in the ring.
    pub fn waiting(&self) -> usize {
        self.waiting.len()
    }

    /// The ring of the PC keyboard: its keys are played as the MIDI thread's are, and
    /// read with them in the order of their `t_us`, which must not go back. Only the thread
    /// that owns this handle pushes into it; [`EngineHandle::rebuild`] makes a new one.
    pub fn typed_in(&mut self) -> &mut MidiFeed {
        &mut self.typed
    }

    /// Prepares `instrument` here (this may allocate) and sends it to `track`.
    pub fn swap_instrument(
        &mut self,
        track: usize,
        mut instrument: Box<dyn Instrument>,
    ) -> Result<(), EngineCommand> {
        instrument.prepare(self.meters.sample_rate() as f32, self.max_frames);
        self.send(EngineCommand::SwapInstrument { track, instrument })
    }

    /// Prepares `instrument` here (this may allocate) and sends it to `track` for a trial
    /// ([`EngineCommand::TryInstrument`]).
    pub fn try_instrument(
        &mut self,
        track: usize,
        mut instrument: Box<dyn Instrument>,
    ) -> Result<(), EngineCommand> {
        instrument.prepare(self.meters.sample_rate() as f32, self.max_frames);
        self.send(EngineCommand::TryInstrument { track, instrument })
    }

    /// Prepares `instrument` here (this may allocate) and puts it on the sample seat
    /// ([`EngineCommand::PlaySample`]).
    pub fn play_sample(
        &mut self,
        mut instrument: Box<dyn Instrument>,
    ) -> Result<(), EngineCommand> {
        instrument.prepare(self.meters.sample_rate() as f32, self.max_frames);
        self.send(EngineCommand::PlaySample { instrument })
    }

    /// Prepares `instrument` here (this may allocate) and puts it on the sample seat at the
    /// next beat while the transport moves, else at once
    /// ([`EngineCommand::PlaySampleOnBeat`]).
    pub fn play_sample_on_beat(
        &mut self,
        mut instrument: Box<dyn Instrument>,
    ) -> Result<(), EngineCommand> {
        instrument.prepare(self.meters.sample_rate() as f32, self.max_frames);
        self.send(EngineCommand::PlaySampleOnBeat { instrument })
    }

    /// Prepares `effect` here (this may allocate) and puts it into an insert slot
    /// ([`EngineCommand::SetEffect`]); `None` empties the slot. Give the effect its parameter
    /// values first: they then apply from its first frame.
    pub fn set_effect(
        &mut self,
        strip: MixStrip,
        slot: usize,
        mut effect: Option<Box<dyn Effect>>,
    ) -> Result<(), EngineCommand> {
        if let Some(effect) = effect.as_mut() {
            effect.prepare(self.meters.sample_rate() as f32, self.max_frames);
        }
        self.send(EngineCommand::SetEffect {
            strip,
            slot,
            effect,
        })
    }

    /// What the voice of the vocal track on `track` goes through before it is heard,
    /// prepared here for the stream's rate; the one before comes back through
    /// [`EngineHandle::take_retired_effect`].
    pub fn set_voice_effects(
        &mut self,
        track: usize,
        mut effects: Option<Box<dyn Effect>>,
    ) -> Result<(), EngineCommand> {
        if let Some(effects) = effects.as_mut() {
            effects.prepare(self.meters.sample_rate() as f32, self.max_frames);
        }
        self.send(EngineCommand::SetVoiceEffects { track, effects })
    }

    /// The number of the audition track, the one after the tracks.
    pub fn audition_track(&self) -> usize {
        self.meters.track_count()
    }

    /// Sends `sequence` to `track`. The old one comes back through [`EngineHandle::drop_retired`]
    /// or [`EngineHandle::take_retired_sequence`].
    pub fn swap_sequence(&mut self, track: usize, sequence: Sequence) -> Result<(), EngineCommand> {
        self.send(EngineCommand::SwapSequence {
            track,
            sequence: Box::new(sequence),
        })
    }

    /// As [`EngineHandle::swap_sequence`], for a `sequence` that has every event of the one
    /// there and more ([`EngineCommand::GrowSequence`]).
    pub fn grow_sequence(&mut self, track: usize, sequence: Sequence) -> Result<(), EngineCommand> {
        self.send(EngineCommand::GrowSequence {
            track,
            sequence: Box::new(sequence),
        })
    }

    pub fn take_retired_sequence(&mut self) -> Option<Box<Sequence>> {
        self.retired_sequences.pop().ok()
    }

    /// Sends the lanes of `track` that play from now on ([`EngineCommand::SetAutomation`]);
    /// none: no lane plays. The set is made here (this allocates).
    pub fn set_automation(
        &mut self,
        track: usize,
        lanes: Vec<crate::AutoLane>,
    ) -> Result<(), EngineCommand> {
        let set = (!lanes.is_empty()).then(|| Box::new(AutoSet::new(lanes)));
        self.send(EngineCommand::SetAutomation { track, set })
    }

    /// Sends the lane of the master's fader that plays from now on
    /// ([`EngineCommand::SetMasterAutomation`]): `lanes` holds it (`AutoTarget::Volume`), or
    /// nothing when none plays. The set is made here (this allocates); the old one comes
    /// back with the tracks' ([`EngineHandle::take_retired_automation`]).
    pub fn set_master_automation(
        &mut self,
        lanes: Vec<crate::AutoLane>,
    ) -> Result<(), EngineCommand> {
        let set = (!lanes.is_empty()).then(|| Box::new(AutoSet::new(lanes)));
        self.send(EngineCommand::SetMasterAutomation { set })
    }

    pub fn take_retired_automation(&mut self) -> Option<Box<AutoSet>> {
        self.retired_autos.pop().ok()
    }

    /// Sends the song's tempo map ([`EngineCommand::SetTempoMap`]) and gives it the next
    /// number. A reader of the clock on another thread needs the same map and number
    /// ([`TransportClock::heard_at`]); [`EngineHandle::tempo_map`] has them.
    pub fn set_tempo_map(&mut self, map: Arc<TempoMap>) -> Result<(), EngineCommand> {
        let map_gen = self.last_map_gen.wrapping_add(1).max(1);
        self.send(EngineCommand::SetTempoMap {
            map: map.clone(),
            map_gen,
        })?;
        self.map = map;
        self.map_gen = map_gen;
        self.last_map_gen = map_gen;
        Ok(())
    }

    /// As [`EngineHandle::set_tempo_map`], sent with [`EngineHandle::queue`]: the map is the
    /// one last sent from now on, also while its command still waits.
    pub fn queue_tempo_map(&mut self, map: Arc<TempoMap>) {
        let map_gen = self.last_map_gen.wrapping_add(1).max(1);
        self.queue(EngineCommand::SetTempoMap {
            map: map.clone(),
            map_gen,
        });
        self.map = map;
        self.map_gen = map_gen;
        self.last_map_gen = map_gen;
    }

    /// The map last sent, and its number. A new engine starts with 120.00 in 4/4 as number 0.
    pub fn tempo_map(&self) -> (&Arc<TempoMap>, u32) {
        (&self.map, self.map_gen)
    }

    /// [`TransportClock::heard_at`] with the map last sent.
    pub fn heard_at(&self, t_us: u64) -> Option<HeardPosition> {
        self.clock.heard_at(t_us, &self.map, self.map_gen)
    }

    pub fn heard_now(&self) -> Option<HeardPosition> {
        self.heard_at(monotonic_us())
    }

    /// The next instrument the audio thread is done with. Dropping it is the caller's job.
    pub fn take_retired(&mut self) -> Option<Box<dyn Instrument>> {
        self.retired.pop().ok()
    }

    /// The next effect the audio thread is done with. Dropping it is the caller's job.
    pub fn take_retired_effect(&mut self) -> Option<Box<dyn Effect>> {
        self.retired_effects.pop().ok()
    }

    /// Drops every retired instrument, effect and sequence on this thread. Call it now and then (it is
    /// what lets further commands through once a retired ring has filled). Returns how many.
    pub fn drop_retired(&mut self) -> usize {
        let mut count = 0;
        while self.take_retired().is_some() {
            count += 1;
        }
        while self.take_retired_effect().is_some() {
            count += 1;
        }
        while self.take_retired_sequence().is_some() {
            count += 1;
        }
        while self.retired_maps.pop().is_ok() {
            count += 1;
        }
        while self.take_retired_automation().is_some() {
            count += 1;
        }
        while self.retired_inputs.pop().is_ok() {
            count += 1;
        }
        while self.retired_clips.pop().is_ok() {
            count += 1;
        }
        while self.retired_streams.pop().is_ok() {
            count += 1;
        }
        count
    }

    /// The ring of a vocal track that the read-ahead thread fills ([`crate::stream_ring`]),
    /// or none ([`EngineCommand::SetStream`]).
    pub fn set_stream(
        &mut self,
        track: usize,
        reader: Option<StreamReader>,
    ) -> Result<(), EngineCommand> {
        self.send(EngineCommand::SetStream {
            track,
            reader: reader.map(Box::new),
        })
    }

    /// The clips of a vocal track ([`EngineCommand::SetClips`]); `None`: it has none.
    pub fn set_clips(
        &mut self,
        track: usize,
        table: Option<ClipTable>,
        refeed: bool,
    ) -> Result<(), EngineCommand> {
        self.send(EngineCommand::SetClips {
            track,
            table: table.map(Box::new),
            refeed,
        })
    }

    /// [`EngineCommand::SpliceClips`].
    pub fn splice_clips(&mut self, track: usize) -> Result<(), EngineCommand> {
        self.send(EngineCommand::SpliceClips { track })
    }

    /// What the engine tells the read-ahead thread: there is one ring for the life of the
    /// engine, so this gives it once, and once more after [`EngineHandle::rebuild`].
    pub fn take_stream_wants(&mut self) -> Option<Consumer<StreamWant>> {
        self.wants.take()
    }

    /// The master's sound for an analysis thread ([`crate::AnalysisReader`]): once for the
    /// life of the engine, and once more after [`EngineHandle::rebuild`]. The engine writes
    /// into the ring only from now on, while the reader is not dropped.
    pub fn take_analysis(&mut self) -> Option<AnalysisReader> {
        self.analysis.take().map(AnalysisReader::start)
    }

    /// The PC's input for the voices of the vocal tracks, or none. The feed before comes
    /// back on a retired ring ([`EngineHandle::drop_retired`]). An engine made anew
    /// ([`EngineHandle::rebuild`]) has none.
    pub fn set_input(&mut self, feed: Option<InputFeed>) -> Result<(), EngineCommand> {
        self.send(EngineCommand::SetInput {
            feed: feed.map(Box::new),
        })
    }

    /// The clicks of the latency measurement that left the engine.
    pub fn pop_probe(&mut self) -> Option<ProbeSent> {
        self.probes.pop().ok()
    }

    pub fn pop_recorded(&mut self) -> Option<Recorded> {
        self.recorded.pop().ok()
    }

    /// The heard song position, readable from any thread without waiting. After
    /// [`EngineHandle::rebuild`] this is a new clock.
    pub fn clock(&self) -> &Arc<TransportClock> {
        &self.clock
    }

    /// A new, empty engine in place of one that was lost (a stream that never gave it back).
    /// This handle is rewired to it; the meters stay the same `Arc`. Every track starts without
    /// an instrument, every strip is a new one, and track 0 is the play target. The returned producer
    /// replaces the old one, whose ring nobody reads any more.
    pub fn rebuild(&mut self) -> (Engine, MidiFeed) {
        let config = EngineConfig {
            sample_rate: self.meters.sample_rate(),
            max_frames: self.max_frames,
            max_tracks: self.meters.track_count(),
            workers: self.workers,
            worker_priority: self.worker_priority,
        };
        let mut parts = Engine::assemble(config, self.meters.clone(), self.plugin_block.clone());
        // The new engine has map 0 again, but the numbers given out go on: a reader that
        // still holds a map from before must not take it for the new engine's.
        parts.handle.last_map_gen = self.last_map_gen;
        *self = parts.handle;
        (parts.engine, parts.midi_in)
    }

    /// What every [`crate::PluginSlot`] of this engine is made with. The same `Arc` after
    /// [`EngineHandle::rebuild`], so the slots made before it still read the right block.
    pub fn plugin_block(&self) -> &Arc<PluginBlock> {
        &self.plugin_block
    }

    /// The ring the MIDI clock goes into (`EngineCommand::SetMidiClock`): once for each
    /// engine; [`EngineHandle::rebuild`] makes a new one.
    pub fn take_clock_out(&mut self) -> Option<OutsideReader> {
        self.clock_out.take()
    }

    pub fn pop_latency(&mut self) -> Option<LatencyRecord> {
        self.latency.pop().ok()
    }

    pub fn meters(&self) -> &Arc<EngineMeters> {
        &self.meters
    }
}
