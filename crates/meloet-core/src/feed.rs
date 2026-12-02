//! What the rules tell an engine: [`EngineOp`] and the places it names, the mixer as an
//! engine was given it (`mixbook`), and the pieces of an op that become the same engine
//! command for the playing engine (`service.rs`, `Audio::op`) and the export's
//! (`export/render.rs`, `ExportEngine::tell`).

use std::sync::Arc;

use meloet_engine::{EngineCommand, InstrumentEvent, SequenceEvent, TrackSet};
use meloet_model::effects::EffectKind;
use meloet_model::playback::{PlayEvent, PlayKind};
use meloet_model::{
    AutoTarget, Bus, ControlValue, Curve, Gain, Insert, InstrumentGroup, InstrumentRef, MonitorFx,
    Pan, Sends, Timeline, VocalInput,
};
use meloet_plugin::PluginRole;

use crate::settings::ClickSettings;

pub(crate) mod mixbook;

/// Commands to the engine. The core thread turns them into `EngineCommand`s. A track is named
/// by its seat ([`Play::track_seats`](crate::play::Play::track_seats)), not by its place in
/// the song.
#[derive(Debug, Clone, PartialEq)]
pub enum EngineOp {
    Play {
        from: u64,
    },
    Record {
        from: u64,
        count_in_beats: u32,
        /// The seats that are recorded to: they do not play their sequence and their
        /// clips while recording.
        muted: TrackSet,
    },
    /// While playing: record from where the engine is, without a jump.
    RecordHere {
        muted: TrackSet,
    },
    Stop {
        t_us: u64,
    },
    Locate {
        tick: u64,
    },
    /// The song's tempo and meter, for the engine's tempo map.
    Timeline {
        timeline: Arc<Timeline>,
    },
    Loop {
        start: u64,
        end: u64,
        on: bool,
    },
    Metronome {
        on: bool,
    },
    /// How the metronome sounds from its next click on, and whether it is quiet while
    /// playing.
    Click {
        settings: ClickSettings,
    },
    /// The events of the track on this seat.
    Sequence {
        track: usize,
        events: Vec<PlayEvent>,
    },
    /// As `Sequence`, for events that have every event the seat has and more (a pass of
    /// 「重ねる」): what sounds goes on.
    GrowSequence {
        track: usize,
        events: Vec<PlayEvent>,
    },
    /// While recording: the seats that do not play their sequence from now on, in place of
    /// the `muted` of `Record` or `RecordHere`.
    RecordMuted {
        muted: TrackSet,
    },
    /// 「パンチ」, sent before the `Record` or `RecordHere` it is for: the `muted` seats are
    /// quiet only inside `[start, end)`.
    RecordRange {
        start: u64,
        end: u64,
    },
    /// Sounds keys on this seat, and stops the keys it sounded before.
    Audition {
        track: usize,
        keys: Vec<u8>,
        velocity: u8,
    },
    AuditionOff,
    /// The seats of the tracks whose clips do not play (mute and solo).
    SilentTracks {
        tracks: Vec<usize>,
    },
    // The ones below reach the engine without a stream too: it keeps its instruments and its
    // play target from one stream to the next.
    /// A new instrument of this kind on the seat, in place of what is there.
    Instrument {
        seat: usize,
        instrument: InstrumentRef,
    },
    /// A new instrument on the seat for a trial; the seat's own is set aside, or the one
    /// tried before is put away.
    TryInstrument {
        seat: usize,
        instrument: InstrumentRef,
    },
    /// `keep`: the instrument tried is the seat's own now. Else the one set aside is back.
    EndTrial {
        seat: usize,
        keep: bool,
    },
    /// The instrument of `from` goes to the empty seat `to` as it sounds.
    MoveInstrument {
        from: usize,
        to: usize,
    },
    /// The seat's track is gone: no instrument and no events are left on it.
    ClearSeat {
        seat: usize,
    },
    /// The seat the keys play; `None` in a song with no tracks.
    PlayTarget {
        seat: Option<usize>,
    },
    /// The keyboard the play target takes (`None`: every keyboard), and the
    /// other seats that sound keyboards, each with the one it takes; at most
    /// `MAX_ALSO_KEYS`. Keyboards are named by `meloet_midi::Keyboard::id`.
    KeyRoutes {
        target_from: Option<String>,
        also: Vec<(usize, Option<String>)>,
    },
    /// 「アルペジオ」 of the track on the seat.
    Arp {
        seat: usize,
        arp: meloet_model::Arp,
    },
    /// The fader and the pan of a strip. A muted return has the gain −∞.
    Strip {
        strip: StripSeat,
        gain: Gain,
        pan: Pan,
    },
    /// What the track on the seat sends to each return, and which of the sends are taken
    /// before its fader.
    Sends {
        seat: usize,
        sends: Sends,
        pre: meloet_model::SendsPre,
    },
    /// A new effect with these values in the insert slot, in place of what is there; `None`
    /// empties the slot.
    Insert {
        strip: StripSeat,
        slot: usize,
        insert: Option<Insert>,
    },
    /// A parameter of the effect in the slot.
    Param {
        strip: StripSeat,
        slot: usize,
        param: u32,
        value: f32,
    },
    /// The knobs of the sound of the track on the seat, as the song has them
    /// with what is being dragged on top. Kept by the engine for the seat, whatever
    /// instrument comes on it.
    Knobs {
        seat: usize,
        knobs: meloet_model::SoundKnobs,
    },
    /// 「とばす」: the sound passes the slot by, or goes through it again. The mark is the
    /// slot's; what is put into the slot later comes in with it.
    Bypass {
        strip: StripSeat,
        slot: usize,
        bypassed: bool,
    },
    /// The slot `from` goes to `to` with what it holds, as it sounds, and the slots between
    /// move by one.
    MoveInsert {
        strip: StripSeat,
        from: usize,
        to: usize,
    },
    /// The plugin loaded under `ticket` goes into the engine at `spot`, in place of what is
    /// there (the silent instrument, the empty slot, or the plugin as it was before it was
    /// loaded again).
    Plug {
        ticket: u64,
        spot: Spot,
    },
    /// The plugin loaded under `ticket` plays the sample phrase of `group` on the engine's
    /// sample seat. For an open stream only.
    PlugSample {
        ticket: u64,
        group: InstrumentGroup,
    },
    // The two below are for an open stream only, as the ones at the top.
    /// The sample phrase of this instrument's group, played with it on the engine's sample
    /// seat from its start. A sample that is playing fades out under it.
    PlaySample {
        instrument: InstrumentRef,
    },
    /// As `PlaySample`, with the notes of a drum pattern at the song's tempo in place of
    /// the phrase of its group.
    PlayPattern {
        instrument: InstrumentRef,
        hits: meloet_sound::phrases::Hits,
    },
    StopSample,
    /// For an open stream only, as `Sequence`. The lanes of the track on the seat that play
    /// from now on, in place of the ones before (`play/autosync.rs`).
    Automation {
        seat: usize,
        lanes: Vec<SeatLane>,
    },
    /// A person has hold of what a lane of the track on the seat moves, or let go of it.
    HoldLane {
        seat: usize,
        target: AutoTarget,
        on: bool,
    },
    /// As `Automation`, the lane of the master's fader (none: it plays nothing).
    MasterAutomation {
        lanes: Vec<SeatLane>,
    },
    /// As `HoldLane`, the master's fader.
    HoldMasterLane {
        on: bool,
    },
    /// For the engine at any time, as `Instrument`: the track on the seat is a vocal track
    /// and sounds the input (`None`: it is not one any more).
    Voice {
        seat: usize,
        voice: Option<VoiceSpec>,
    },
    /// The vocal clips of the track on the seat, as the song has them (none: it has none).
    /// Kept by the core's audio side, which makes the engine's table and the read-ahead
    /// thread's clips of them for the stream that runs (`play/audiosync.rs`).
    Clips {
        seat: usize,
        clips: Vec<Arc<meloet_model::song::Clip>>,
    },
    /// The song's audio table, for the place that opens the files
    /// (`audiofiles::AudioStore::set_sources`). Comes before the `Clips` that use it.
    AudioSources {
        sources: Arc<Vec<Arc<meloet_model::AudioSource>>>,
    },
    /// 「何の音で下げるか」: the effect in insert `slot` of the track on `seat` hears the sound
    /// of the track on seat `source` after its fader, or its own (`None`). The mark is the
    /// slot's, as 「とばす」 is.
    Key {
        seat: usize,
        slot: usize,
        source: Option<usize>,
    },
    /// The seats only the keys hear: solo silences them, and a track that is heard listens
    /// to them (`play/mix.rs`).
    KeyOnly {
        tracks: Vec<usize>,
    },
    /// Where the sound of the track on `seat` goes after its strip: the bus `folder` of a
    /// folder, or the master (`None`).
    TrackFolder {
        seat: usize,
        folder: Option<usize>,
    },
    /// The folder of bus `folder` is gone: the bus is a new one again.
    ClearFolder {
        folder: usize,
    },
    /// The insert slot heard in and out in turn (`None`: none is), as
    /// `meloet_engine::EngineCommand::SetListenSlot`: `out` heard passed by with its delay
    /// kept, `heard` and `passed` the listen-only gains of its two sounds, `serial` the number
    /// its sound in and out is measured under. Only for listening (`play/listen.rs`).
    ListenSlot {
        at: Option<(StripSeat, usize)>,
        out: bool,
        heard: Gain,
        passed: Gain,
        serial: u32,
    },
    /// Where the bus `folder` goes after its strip: the bus `to` of another folder, or the
    /// master (`None`).
    FolderOut {
        folder: usize,
        to: Option<usize>,
    },
    /// For the engine at any time, as `Voice`: the clips of the track on the seat are its
    /// baked sound, heard in place of its instrument and its inserts while `on`
    /// (`meloet_engine::EngineCommand::SetFrozen`). Comes before the `Clips` of a baked sound.
    Frozen {
        seat: usize,
        on: bool,
    },
    /// While playing: at `at` the song goes on from `to`
    /// (`meloet_engine::EngineCommand::JumpAt`).
    JumpAt {
        at: u64,
        to: u64,
    },
    /// The insert slot whose sound goes to the watch ring (`None`: none), as
    /// `meloet_engine::EngineCommand::SetWatchSlot`, under `serial` (0 with none). Only for
    /// listening (`play/eq.rs`).
    WatchSlot {
        at: Option<(StripSeat, usize)>,
        serial: u32,
    },
    /// The listen-only gain after the master's inserts, as
    /// `meloet_engine::EngineCommand::SetListenTrim` (`play/listen.rs`).
    ListenTrim {
        gain: Gain,
    },
}

/// A strip of the engine's mixer. A track is named by its seat.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum StripSeat {
    Track(usize),
    Return(Bus),
    Master,
    /// The engine's bus of a folder (`Play::folder_seats`).
    Folder(usize),
}

/// A place in the engine a plugin can be in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Spot {
    /// The seat's own instrument. The audition seat is one of these.
    Seat(usize),
    /// The instrument tried on the seat, over its own.
    Trial(usize),
    Insert(StripSeat, usize),
    /// The seat of the shelf's sample (▶).
    Sample,
}

impl Spot {
    /// What a plugin is loaded as here, whatever the scan says it is.
    pub fn role(self) -> PluginRole {
        match self {
            Spot::Seat(_) | Spot::Trial(_) | Spot::Sample => PluginRole::Instrument,
            Spot::Insert(..) => PluginRole::Effect,
        }
    }
}

/// One lane of a track as the engine plays it.
#[derive(Debug, Clone, PartialEq)]
pub struct SeatLane {
    pub target: AutoTarget,
    /// The value stays at the point before until the next one.
    pub step: bool,
    /// Tick and place (0..=1), ticks rising.
    pub points: Vec<(u64, f32)>,
    /// How the line leaves each point (docs/architecture.md 27-4): one for each point, or
    /// none at all when every line is straight.
    pub curves: Vec<Curve>,
    /// For a parameter of an insert: the slot it is in now.
    pub slot: usize,
    /// For a parameter of an insert that comes with meloet: its kind, whose table gives the
    /// values. `None` for a plugin.
    pub effect: Option<EffectKind>,
}

/// What a vocal track sounds in the engine (`EngineOp::Voice`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VoiceSpec {
    pub input: VocalInput,
    /// The ● and the monitor are on, and the input has the channels.
    pub on: bool,
    /// What the voice goes through before it is heard.
    pub fx: MonitorFx,
}

pub(crate) fn click_command(settings: ClickSettings) -> EngineCommand {
    use meloet_protocol::{ClickSound, ClickWhen};
    EngineCommand::SetClick {
        sound: match settings.sound {
            ClickSound::Beep => meloet_engine::ClickSound::Beep,
            ClickSound::Tick => meloet_engine::ClickSound::Tick,
            ClickSound::Cowbell => meloet_engine::ClickSound::Cowbell,
        },
        gain: 10f32.powf(settings.volume_db / 20.0),
        recording_only: settings.when == ClickWhen::RecordingOnly,
    }
}

/// The lanes of a track as the engine takes them.
pub(crate) fn auto_lanes(lanes: Vec<SeatLane>) -> Vec<meloet_engine::AutoLane> {
    (lanes.into_iter())
        .map(|lane| meloet_engine::AutoLane {
            target: lane.target,
            step: lane.step,
            points: lane.points,
            curves: lane.curves,
            slot: lane.slot,
            effect: lane.effect,
        })
        .collect()
}

pub(crate) fn sequence_event(e: PlayEvent) -> SequenceEvent {
    SequenceEvent {
        tick: e.tick,
        event: match e.kind {
            PlayKind::NoteOn { key, velocity } => InstrumentEvent::NoteOn {
                note: key,
                velocity,
            },
            PlayKind::NoteOff { key } => InstrumentEvent::NoteOff { note: key },
            PlayKind::Control(ControlValue::Cc { number, value }) => InstrumentEvent::Control {
                controller: number,
                value,
            },
            PlayKind::Control(ControlValue::PitchBend(value)) => {
                InstrumentEvent::PitchBend { value }
            }
        },
    }
}
