//! Telemetry binary, version 7, little-endian. The layout table is docs/architecture.md 3-3;
//! this file is the one place that fixes it. `ui/src/bridge/telemetry.ts` reads it.

use std::fmt;

use crate::TransportState;

pub const TELEMETRY_KIND: u8 = 1;
pub const TELEMETRY_VERSION: u8 = 7;
pub const TELEMETRY_HEADER_LEN: usize = 124;
/// The value of `lufs_short`, `lufs_integrated` and `true_peak` when there is none.
pub const TELEMETRY_NO_VALUE: i16 = i16::MIN;
/// The bars of `Telemetry::spectrum`, low to high.
pub const SPECTRUM_BANDS: usize = 24;
/// One mic meter: the track's id, the peak left and right, the flags, the tuner's note and
/// cents, and how long ago the voice of that pitch was sung.
pub const TELEMETRY_MIC_LEN: usize = 16;
/// `Telemetry::input_level`: the peak (f32), its flags, then three zero bytes.
pub const TELEMETRY_INPUT_LEVEL_LEN: usize = 8;

const MIC_FLAG_CLIPPED: u8 = 1 << 0;
const MIC_FLAG_STEREO: u8 = 1 << 1;
const MIC_FLAG_PITCH: u8 = 1 << 2;

const INPUT_FLAG_CLIPPED: u8 = 1 << 0;

const FLAG_RUNNING: u8 = 1 << 0;
const FLAG_MASTER_CLIPPED: u8 = 1 << 1;
const FLAG_POSITION: u8 = 1 << 2;
const FLAG_REFERENCE: u8 = 1 << 3;
const FLAG_EQ_SPECTRUM: u8 = 1 << 4;
const FLAG_INPUT_LEVEL: u8 = 1 << 5;

/// What the listener hears at the send time. The screen goes on from it with `ticks_per_us`
/// until the next message: `tick + (now_us - sent_us) * ticks_per_us`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct TransportReading {
    /// Song position in ticks, with the fraction. Negative during a count-in from near 0.
    pub tick: f64,
    /// 0 while stopped.
    pub ticks_per_us: f64,
    pub state: TransportState,
    /// Clicks of the metronome still to come before recording starts, the one sounding
    /// included; 0 outside a count-in.
    pub count_in_beats_left: u16,
    /// Pass of the loop while recording, 0 for the first.
    pub lap: u32,
}

impl TransportState {
    fn to_u8(self) -> u8 {
        match self {
            TransportState::Stopped => 0,
            TransportState::CountIn => 1,
            TransportState::Playing => 2,
            TransportState::Recording => 3,
        }
    }

    fn from_u8(v: u8) -> Option<TransportState> {
        Some(match v {
            0 => TransportState::Stopped,
            1 => TransportState::CountIn,
            2 => TransportState::Playing,
            3 => TransportState::Recording,
            _ => return None,
        })
    }
}

/// The input of one vocal track (spec 3, 31-C): what comes in, before the track's fader.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct MicMeter {
    /// `TrackView::id`.
    pub track: u32,
    /// Left, right, as `Telemetry::master_peak`. A mono input has the same value in both.
    pub peak: [f32; 2],
    /// The input reached 0 dB since the last send (the right end of the meter and the dB
    /// reading turn `color.rec`). How long it stays lit is the screen's, as for the master.
    pub clipped: bool,
    /// The track records two channels (「入口 1 ・ 2 ・ ステレオ」).
    pub stereo: bool,
    /// What the tuner hears on this track's input. Only on the track the input
    /// meter shows, while 「チューナー」 is on (`WorkspaceView::tuner`) or while
    /// the piano roll is open and the song plays or records; and a pitch is found.
    pub pitch: Option<MicPitch>,
    /// How long before this message the voice of `pitch` was sung, against the song as it was
    /// heard then, in ms (`None`: not known; the byte after the cents, 255). The point is
    /// drawn at `position.tick − pitch_ago_ms × 1000 × position.ticks_per_us`.
    pub pitch_ago_ms: Option<u8>,
}

/// The byte of `MicMeter::pitch_ago_ms` when it is not known.
const PITCH_AGO_UNKNOWN: u8 = u8::MAX;

/// 「いまの大きさ」 of the sound settings (spec 2, F-Settings): how loud the chosen input is,
/// whatever track it goes to.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct InputLevel {
    /// The loudest of the input's channels, the largest value since the last send, as
    /// `Telemetry::master_peak`.
    pub peak: f32,
    /// One of the channels reached 0 dB since the last send.
    pub clipped: bool,
}

/// The nearest note and how far from it, as the tuner shows it (「A4 +12」).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MicPitch {
    /// MIDI note number (69 is A4).
    pub note: u8,
    /// −50..=50.
    pub cents: i8,
}

impl MicPitch {
    /// `note`: a MIDI note number with its fraction. `None` outside 0..=127.
    pub fn of_note(note: f64) -> Option<MicPitch> {
        let nearest = note.round();
        if !(0.0..=127.0).contains(&nearest) {
            return None;
        }
        Some(MicPitch {
            note: nearest as u8,
            cents: ((note - nearest) * 100.0).round().clamp(-50.0, 50.0) as i8,
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Telemetry {
    pub seq: u32,
    /// CLOCK_MONOTONIC, nanoseconds, when Rust sent this.
    pub sent_ns: u64,
    /// Held keys 0..=63, bit n = note n.
    pub keys_low: u64,
    /// Held keys 64..=127, bit n = note 64 + n.
    pub keys_high: u64,
    /// 0 = none yet.
    pub last_velocity: u8,
    pub sustain: u8,
    pub modulation: u8,
    pub running: bool,
    pub master_clipped: bool,
    pub pitch_bend: i16,
    pub load_permille: u16,
    /// Left, right. Largest value since the last send; 1.0 = 0 dBFS.
    pub master_peak: [f32; 2],
    /// `None` before the audio has played anything.
    pub transport: Option<TransportReading>,
    /// Return A, then return B: left, right, as `master_peak`.
    pub return_peaks: [[f32; 2]; 2],
    pub track_peaks: Vec<[f32; 2]>,
    /// The vocal tracks whose input is metered now (selected, or with the ● on), in the
    /// order of the tracks. Empty while the input is not open.
    pub mics: Vec<MicMeter>,
    /// How far the master's limiter holds the sound down, in 0.1 dB (25.5 dB at most),
    /// the most since the last send. 0 when it does not, or there is no limiter.
    pub master_reduction: u8,
    /// The master's sound from low to high, 40 Hz to 16 kHz in 24 bands, each −72..0 dB
    /// as 0..=255, falling 30 dB a second. All 0 when silent.
    pub spectrum: [u8; SPECTRUM_BANDS],
    /// 「いまの大きさ」: LUFS of the last 3 s, in 0.01 LU. `TELEMETRY_NO_VALUE` when there
    /// is none (silence, nothing measured yet).
    pub lufs_short: i16,
    /// 「曲ぜんたい」: LUFS since the play started, in 0.01 LU, or `TELEMETRY_NO_VALUE`.
    pub lufs_integrated: i16,
    /// 「トゥルーピーク」: the highest since the play started, in 0.01 dBTP, or
    /// `TELEMETRY_NO_VALUE`.
    pub true_peak: i16,
    /// The reference as it is heard, as `spectrum`, while the 「参考曲」 toggle is on and the
    /// bars are shown; `None` otherwise. Its 24 bytes come last, after the folder peaks, and a
    /// flag says they are there.
    pub reference_spectrum: Option<[u8; SPECTRUM_BANDS]>,
    /// The bus of each folder, after its fader and pan, in the order of
    /// `SongView::folders`; left, right, as `master_peak`.
    pub folder_peaks: Vec<[f32; 2]>,
    /// The returns after B, C first, up to the last one the song has (a letter with no
    /// return in between reads 0); left, right, as `return_peaks`. At most six. Their count
    /// is the byte after `master_reduction`, and they come after the folder peaks.
    pub more_return_peaks: Vec<[f32; 2]>,
    /// The sound that comes out of the built-in EQ the parameters panel shows, low to high:
    /// `EQ_SPECTRUM_BANDS` bands from `EQ_SPECTRUM_LOWEST_HZ` to `EQ_SPECTRUM_HIGHEST_HZ`, as
    /// `spectrum` (−72..0 dB as 0..=255, falling 30 dB a second), while the panel shows one
    /// and its 「スペクトル」 is on; `None` otherwise. Its bytes come last, after the
    /// reference's, and flag bit 4 says they are there.
    pub eq_spectrum: Option<[u8; crate::EQ_SPECTRUM_BANDS]>,
    /// The chosen input's level while the sound settings dialog is open and the input is
    /// open; `None` otherwise. Its `TELEMETRY_INPUT_LEVEL_LEN` bytes come last, after the
    /// EQ's bars, and flag bit 5 says they are there.
    pub input_level: Option<InputLevel>,
}

impl Default for Telemetry {
    fn default() -> Self {
        Telemetry {
            seq: 0,
            sent_ns: 0,
            keys_low: 0,
            keys_high: 0,
            last_velocity: 0,
            sustain: 0,
            modulation: 0,
            running: false,
            master_clipped: false,
            pitch_bend: 0,
            load_permille: 0,
            master_peak: [0.0; 2],
            transport: None,
            return_peaks: [[0.0; 2]; 2],
            track_peaks: Vec::new(),
            mics: Vec::new(),
            master_reduction: 0,
            spectrum: [0; SPECTRUM_BANDS],
            lufs_short: TELEMETRY_NO_VALUE,
            lufs_integrated: TELEMETRY_NO_VALUE,
            true_peak: TELEMETRY_NO_VALUE,
            reference_spectrum: None,
            folder_peaks: Vec::new(),
            more_return_peaks: Vec::new(),
            eq_spectrum: None,
            input_level: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TelemetryError {
    TooShort {
        len: usize,
    },
    WrongKind(u8),
    WrongVersion(u8),
    WrongTransportState(u8),
    /// The length does not match the track and mic counts in the header.
    WrongLength {
        len: usize,
        expected: usize,
    },
}

impl fmt::Display for TelemetryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooShort { len } => {
                write!(f, "telemetry is {len} bytes, shorter than the header")
            }
            Self::WrongKind(k) => write!(f, "telemetry kind {k}, expected {TELEMETRY_KIND}"),
            Self::WrongVersion(v) => {
                write!(f, "telemetry version {v}, expected {TELEMETRY_VERSION}")
            }
            Self::WrongTransportState(v) => write!(f, "telemetry transport state {v}"),
            Self::WrongLength { len, expected } => {
                write!(f, "telemetry is {len} bytes, expected {expected}")
            }
        }
    }
}

impl std::error::Error for TelemetryError {}

impl Telemetry {
    pub fn encoded_len(&self) -> usize {
        TELEMETRY_HEADER_LEN
            + 8 * self.track_peaks.len()
            + TELEMETRY_MIC_LEN * self.mics.len()
            + 8 * self.folder_peaks.len()
            + 8 * self.more_return_peaks.len()
            + self.reference_spectrum.map_or(0, |_| SPECTRUM_BANDS)
            + self.eq_spectrum.map_or(0, |_| crate::EQ_SPECTRUM_BANDS)
            + self.input_level.map_or(0, |_| TELEMETRY_INPUT_LEVEL_LEN)
    }

    /// Clears `out` and writes the message into it. The caller keeps one Vec and reuses it.
    ///
    /// # Panics
    /// When there are more than `u16::MAX` tracks.
    pub fn encode_into(&self, out: &mut Vec<u8>) {
        let n = u16::try_from(self.track_peaks.len()).expect("track count fits in u16");
        let m = u16::try_from(self.mics.len()).expect("mic count fits in u16");
        let f = u16::try_from(self.folder_peaks.len()).expect("folder count fits in u16");
        let r = u8::try_from(self.more_return_peaks.len()).expect("return count fits in u8");
        out.clear();
        out.reserve(self.encoded_len());
        out.push(TELEMETRY_KIND);
        out.push(TELEMETRY_VERSION);
        out.extend_from_slice(&n.to_le_bytes());
        out.extend_from_slice(&self.seq.to_le_bytes());
        out.extend_from_slice(&self.sent_ns.to_le_bytes());
        out.extend_from_slice(&self.keys_low.to_le_bytes());
        out.extend_from_slice(&self.keys_high.to_le_bytes());
        out.push(self.last_velocity);
        out.push(self.sustain);
        out.push(self.modulation);
        let mut flags = 0;
        if self.running {
            flags |= FLAG_RUNNING;
        }
        if self.master_clipped {
            flags |= FLAG_MASTER_CLIPPED;
        }
        if self.transport.is_some() {
            flags |= FLAG_POSITION;
        }
        if self.reference_spectrum.is_some() {
            flags |= FLAG_REFERENCE;
        }
        if self.eq_spectrum.is_some() {
            flags |= FLAG_EQ_SPECTRUM;
        }
        if self.input_level.is_some() {
            flags |= FLAG_INPUT_LEVEL;
        }
        out.push(flags);
        out.extend_from_slice(&self.pitch_bend.to_le_bytes());
        out.extend_from_slice(&self.load_permille.to_le_bytes());
        for v in self.master_peak {
            out.extend_from_slice(&v.to_le_bytes());
        }
        let t = self.transport.unwrap_or_default();
        out.extend_from_slice(&t.tick.to_le_bytes());
        out.extend_from_slice(&t.ticks_per_us.to_le_bytes());
        out.push(t.state.to_u8());
        out.push(0);
        out.extend_from_slice(&t.count_in_beats_left.to_le_bytes());
        out.extend_from_slice(&t.lap.to_le_bytes());
        for pair in &self.return_peaks {
            for v in pair {
                out.extend_from_slice(&v.to_le_bytes());
            }
        }
        out.extend_from_slice(&m.to_le_bytes());
        out.extend_from_slice(&f.to_le_bytes());
        out.extend_from_slice(&self.lufs_short.to_le_bytes());
        out.extend_from_slice(&self.lufs_integrated.to_le_bytes());
        out.extend_from_slice(&self.true_peak.to_le_bytes());
        out.push(self.master_reduction);
        out.push(r);
        out.extend_from_slice(&self.spectrum);
        for pair in &self.track_peaks {
            for v in pair {
                out.extend_from_slice(&v.to_le_bytes());
            }
        }
        for mic in &self.mics {
            out.extend_from_slice(&mic.track.to_le_bytes());
            for v in mic.peak {
                out.extend_from_slice(&v.to_le_bytes());
            }
            let mut flags = 0;
            if mic.clipped {
                flags |= MIC_FLAG_CLIPPED;
            }
            if mic.stereo {
                flags |= MIC_FLAG_STEREO;
            }
            if mic.pitch.is_some() {
                flags |= MIC_FLAG_PITCH;
            }
            let pitch = mic.pitch.unwrap_or_default();
            let ago = mic
                .pitch_ago_ms
                .map_or(PITCH_AGO_UNKNOWN, |ms| ms.min(PITCH_AGO_UNKNOWN - 1));
            out.extend_from_slice(&[flags, pitch.note, pitch.cents.to_le_bytes()[0], ago]);
        }
        // After the header, in this order: the track peaks, the mic meters, the folder peaks
        // (their count at byte 90), the peaks of the returns after B (their count at byte
        // 99), the reference's bars (when flag bit 3 is set), the bars of the EQ's sound (when
        // flag bit 4 is set), and last the input's level (when flag bit 5 is set).
        for pair in self.folder_peaks.iter().chain(&self.more_return_peaks) {
            for v in pair {
                out.extend_from_slice(&v.to_le_bytes());
            }
        }
        if let Some(bars) = &self.reference_spectrum {
            out.extend_from_slice(bars);
        }
        if let Some(bars) = &self.eq_spectrum {
            out.extend_from_slice(bars);
        }
        if let Some(level) = self.input_level {
            out.extend_from_slice(&level.peak.to_le_bytes());
            let flags = if level.clipped { INPUT_FLAG_CLIPPED } else { 0 };
            out.extend_from_slice(&[flags, 0, 0, 0]);
        }
    }

    pub fn decode(bytes: &[u8]) -> Result<Telemetry, TelemetryError> {
        if bytes.len() < TELEMETRY_HEADER_LEN {
            return Err(TelemetryError::TooShort { len: bytes.len() });
        }
        if bytes[0] != TELEMETRY_KIND {
            return Err(TelemetryError::WrongKind(bytes[0]));
        }
        if bytes[1] != TELEMETRY_VERSION {
            return Err(TelemetryError::WrongVersion(bytes[1]));
        }
        let n = usize::from(u16::from_le_bytes(at(bytes, 2)));
        let m = usize::from(u16::from_le_bytes(at(bytes, 88)));
        let f = usize::from(u16::from_le_bytes(at(bytes, 90)));
        let flags = bytes[35];
        let r = usize::from(bytes[99]);
        let folders_at = TELEMETRY_HEADER_LEN + 8 * n + TELEMETRY_MIC_LEN * m;
        let returns_at = folders_at + 8 * f;
        let tail = returns_at + 8 * r;
        let reference = flags & FLAG_REFERENCE != 0;
        let eq_at = tail + if reference { SPECTRUM_BANDS } else { 0 };
        let eq = flags & FLAG_EQ_SPECTRUM != 0;
        let input_at = eq_at + if eq { crate::EQ_SPECTRUM_BANDS } else { 0 };
        let input = flags & FLAG_INPUT_LEVEL != 0;
        let expected = input_at + if input { TELEMETRY_INPUT_LEVEL_LEN } else { 0 };
        if bytes.len() != expected {
            return Err(TelemetryError::WrongLength {
                len: bytes.len(),
                expected,
            });
        }
        let state = TransportState::from_u8(bytes[64])
            .ok_or(TelemetryError::WrongTransportState(bytes[64]))?;
        let pair = |pos: usize| {
            [
                f32::from_le_bytes(at(bytes, pos)),
                f32::from_le_bytes(at(bytes, pos + 4)),
            ]
        };
        Ok(Telemetry {
            seq: u32::from_le_bytes(at(bytes, 4)),
            sent_ns: u64::from_le_bytes(at(bytes, 8)),
            keys_low: u64::from_le_bytes(at(bytes, 16)),
            keys_high: u64::from_le_bytes(at(bytes, 24)),
            last_velocity: bytes[32],
            sustain: bytes[33],
            modulation: bytes[34],
            running: flags & FLAG_RUNNING != 0,
            master_clipped: flags & FLAG_MASTER_CLIPPED != 0,
            pitch_bend: i16::from_le_bytes(at(bytes, 36)),
            load_permille: u16::from_le_bytes(at(bytes, 38)),
            master_peak: pair(40),
            transport: (flags & FLAG_POSITION != 0).then(|| TransportReading {
                tick: f64::from_le_bytes(at(bytes, 48)),
                ticks_per_us: f64::from_le_bytes(at(bytes, 56)),
                state,
                count_in_beats_left: u16::from_le_bytes(at(bytes, 66)),
                lap: u32::from_le_bytes(at(bytes, 68)),
            }),
            return_peaks: [pair(72), pair(80)],
            track_peaks: (0..n).map(|i| pair(TELEMETRY_HEADER_LEN + 8 * i)).collect(),
            mics: (0..m)
                .map(|i| {
                    let pos = TELEMETRY_HEADER_LEN + 8 * n + TELEMETRY_MIC_LEN * i;
                    let flags = bytes[pos + 12];
                    MicMeter {
                        track: u32::from_le_bytes(at(bytes, pos)),
                        peak: pair(pos + 4),
                        clipped: flags & MIC_FLAG_CLIPPED != 0,
                        stereo: flags & MIC_FLAG_STEREO != 0,
                        pitch: (flags & MIC_FLAG_PITCH != 0).then(|| MicPitch {
                            note: bytes[pos + 13],
                            cents: i8::from_le_bytes([bytes[pos + 14]]),
                        }),
                        pitch_ago_ms: Some(bytes[pos + 15]).filter(|&b| b != PITCH_AGO_UNKNOWN),
                    }
                })
                .collect(),
            lufs_short: i16::from_le_bytes(at(bytes, 92)),
            lufs_integrated: i16::from_le_bytes(at(bytes, 94)),
            true_peak: i16::from_le_bytes(at(bytes, 96)),
            master_reduction: bytes[98],
            spectrum: at(bytes, 100),
            reference_spectrum: reference.then(|| at(bytes, tail)),
            folder_peaks: (0..f).map(|i| pair(folders_at + 8 * i)).collect(),
            more_return_peaks: (0..r).map(|i| pair(returns_at + 8 * i)).collect(),
            eq_spectrum: eq.then(|| at(bytes, eq_at)),
            input_level: input.then(|| InputLevel {
                peak: f32::from_le_bytes(at(bytes, input_at)),
                clipped: bytes[input_at + 4] & INPUT_FLAG_CLIPPED != 0,
            }),
        })
    }

    /// True when everything but the sequence number and the send time is the same.
    /// The sender skips a message that would repeat the previous one.
    pub fn same_readings(&self, other: &Telemetry) -> bool {
        self.keys_low == other.keys_low
            && self.keys_high == other.keys_high
            && self.last_velocity == other.last_velocity
            && self.sustain == other.sustain
            && self.modulation == other.modulation
            && self.running == other.running
            && self.master_clipped == other.master_clipped
            && self.pitch_bend == other.pitch_bend
            && self.load_permille == other.load_permille
            && self.master_peak == other.master_peak
            && self.transport == other.transport
            && self.return_peaks == other.return_peaks
            && self.track_peaks == other.track_peaks
            && self.mics == other.mics
            && self.master_reduction == other.master_reduction
            && self.spectrum == other.spectrum
            && self.lufs_short == other.lufs_short
            && self.lufs_integrated == other.lufs_integrated
            && self.true_peak == other.true_peak
            && self.reference_spectrum == other.reference_spectrum
            && self.folder_peaks == other.folder_peaks
            && self.more_return_peaks == other.more_return_peaks
            && self.eq_spectrum == other.eq_spectrum
            && self.input_level == other.input_level
    }
}

fn at<const N: usize>(bytes: &[u8], pos: usize) -> [u8; N] {
    bytes[pos..pos + N].try_into().expect("length checked")
}
