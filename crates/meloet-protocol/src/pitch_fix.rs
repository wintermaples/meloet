//! Fixing a sung pitch note by note (spec 3).
//!
//! When the piano roll shows a vocal clip, `PianoRollView::voice` names its shown take; once
//! the pitch of the take's audio is found (`VoiceState::Ready`) the screen fetches the
//! [`VoicePitch`] binary with the `voice_pitch` invoke. A take never changes, and fixing a
//! note gives the clip a take with a new id (`AudioCommand::FixPitch`), so the screen keeps the
//! binary by the take's id, as it keeps the notes of a keys take.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::PitchMethod;

/// The furthest a note of the voice is moved, in cents (an octave).
pub const FIX_CENTS_MAX: i16 = 1200;
/// What one row of a drag moves a note by, and what it moves by with Shift.
pub const FIX_STEP_CENTS: i16 = 100;
pub const FIX_FINE_CENTS: i16 = 1;

/// `PianoRollView::voice`: the piano roll shows a vocal clip.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct VoiceView {
    /// `ClipView::id`.
    pub clip: u32,
    /// The shown take (`ClipView::take_id`): what `voice_pitch` and `AudioCommand::FixPitch` take.
    pub take: u32,
    pub state: VoiceState,
    /// 「作り方」 as the clip has it (`AudioCommand::SetPitchMethod`).
    pub method: PitchMethod,
    /// The voice's own engine can make the pitch of the clip as it is now: it plays its file at
    /// the file's own speed, and, moved as a whole, keeps 「声の感じを保つ」 on. `false`:
    /// 「声向き（PSOLA）」 is disabled, and the stretcher makes it whatever `method` says.
    pub psola: bool,
    /// 「主旋律」, the track the chosen blobs are aligned to
    /// (`AudioCommand::SetVoiceLead`); `None` for none.
    pub lead: Option<crate::VoiceLeadView>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum VoiceState {
    /// The pitch is being looked for: nothing to fetch yet.
    Listening,
    /// `voice_pitch(take)` answers.
    Ready,
    /// The audio cannot be read (the file is missing or still being read in).
    Unreadable,
}

/// What `AudioCommand::FixPitch` does to the named blobs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum PitchFix {
    /// A drag up or down with Shift: `cents` is added to each blob's move (a step is
    /// `FIX_FINE_CENTS`), and the result is put into −`FIX_CENTS_MAX`..=`FIX_CENTS_MAX`.
    Move { cents: i32 },
    /// A drag up or down by `semitones` rows: each blob's pitch as it sounds (as for
    /// `ToScale`) is first put on the nearest key, the lower one when two are as near, then
    /// moved by `semitones`; each blob's move is put into −`FIX_CENTS_MAX`..=`FIX_CENTS_MAX`.
    /// A blob with no pitch found in it stays as it is.
    ToKey { semitones: i32 },
    /// 「揺れを平らに」: 0..=100 percent, put into that range.
    Flatten { percent: u8 },
    /// 「スケールに寄せる」: each blob's move becomes the one that brings its pitch (as it
    /// sounds with the clip's semitones and cents) to the nearest note of the song's scale
    /// (`PianoRollView::scale`), the lower one when two are as near.
    ToScale,
}

// ---- The voice of a take, binary ----

pub const VOICE_KIND: u8 = 5;
pub const VOICE_VERSION: u8 = 1;
pub const VOICE_HEADER_LEN: usize = 32;
pub const VOICE_BLOB_LEN: usize = 24;

/// One note of the voice. Frames are of the take's file at the file's own rate
/// (`AudioClipView::sample_rate`), counted from the file's start.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VoiceBlob {
    /// The frames `from..to`. `from` names the blob in `AudioCommand::FixPitch`.
    pub from: u64,
    pub to: u64,
    /// The mean pitch as it was sung: a MIDI note number with its fraction. NaN for a fixed
    /// range in which no pitch is found.
    pub note: f32,
    /// How far the blob is moved, −`FIX_CENTS_MAX`..=`FIX_CENTS_MAX`.
    pub cents: i16,
    /// 「揺れを平らに」, 0..=100.
    pub flatten: u8,
}

/// The pitch of a take's audio and its blobs, version 1, little-endian: the reply of the
/// `voice_pitch` invoke. `ui/src/bridge/voice.ts` reads it.
///
/// | at | what |
/// |---|---|
/// | 0 | `VOICE_KIND` (u8) |
/// | 1 | `VOICE_VERSION` (u8) |
/// | 2 | 0 (u16) |
/// | 4 | the take's id (u32) |
/// | 8 | how many blobs (u32) |
/// | 12 | how many points (u32) |
/// | 16 | the file frame of point 0 (f64) |
/// | 24 | file frames from one point to the next (f64) |
/// | 32 | the blobs, `VOICE_BLOB_LEN` each: `from` (f64), `to` (f64), `note` (f32), `cents` (i16), `flatten` (u8), 0 (u8) |
/// | … | the points: the measured pitch (f32, a MIDI note number with its fraction; NaN where no voice sounds) |
#[derive(Debug, Clone, PartialEq, Default)]
pub struct VoicePitch {
    pub take: u32,
    pub first: f64,
    pub hop: f64,
    /// In the order of `from`, none over another.
    pub blobs: Vec<VoiceBlob>,
    pub notes: Vec<f32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VoiceError {
    TooShort {
        len: usize,
    },
    WrongKind(u8),
    WrongVersion(u8),
    /// The length does not match the counts in the header.
    WrongLength {
        len: usize,
        expected: usize,
    },
}

impl fmt::Display for VoiceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooShort { len } => write!(f, "voice is {len} bytes, shorter than the header"),
            Self::WrongKind(k) => write!(f, "voice kind {k}, expected {VOICE_KIND}"),
            Self::WrongVersion(v) => write!(f, "voice version {v}, expected {VOICE_VERSION}"),
            Self::WrongLength { len, expected } => {
                write!(f, "voice is {len} bytes, the header says {expected}")
            }
        }
    }
}

impl std::error::Error for VoiceError {}

impl VoicePitch {
    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(
            VOICE_HEADER_LEN + VOICE_BLOB_LEN * self.blobs.len() + 4 * self.notes.len(),
        );
        out.extend_from_slice(&[VOICE_KIND, VOICE_VERSION, 0, 0]);
        out.extend_from_slice(&self.take.to_le_bytes());
        out.extend_from_slice(&(self.blobs.len() as u32).to_le_bytes());
        out.extend_from_slice(&(self.notes.len() as u32).to_le_bytes());
        out.extend_from_slice(&self.first.to_le_bytes());
        out.extend_from_slice(&self.hop.to_le_bytes());
        for b in &self.blobs {
            out.extend_from_slice(&(b.from as f64).to_le_bytes());
            out.extend_from_slice(&(b.to as f64).to_le_bytes());
            out.extend_from_slice(&b.note.to_le_bytes());
            out.extend_from_slice(&b.cents.to_le_bytes());
            out.extend_from_slice(&[b.flatten, 0]);
        }
        for n in &self.notes {
            out.extend_from_slice(&n.to_le_bytes());
        }
        out
    }

    pub fn decode(bytes: &[u8]) -> Result<VoicePitch, VoiceError> {
        if bytes.len() < VOICE_HEADER_LEN {
            return Err(VoiceError::TooShort { len: bytes.len() });
        }
        if bytes[0] != VOICE_KIND {
            return Err(VoiceError::WrongKind(bytes[0]));
        }
        if bytes[1] != VOICE_VERSION {
            return Err(VoiceError::WrongVersion(bytes[1]));
        }
        let u32_at = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().expect("4"));
        let f64_at = |at: usize| f64::from_le_bytes(bytes[at..at + 8].try_into().expect("8"));
        let (n, m) = (u32_at(8) as usize, u32_at(12) as usize);
        let expected = VOICE_HEADER_LEN + VOICE_BLOB_LEN * n + 4 * m;
        if bytes.len() != expected {
            return Err(VoiceError::WrongLength {
                len: bytes.len(),
                expected,
            });
        }
        let blobs = (0..n)
            .map(|i| {
                let at = VOICE_HEADER_LEN + VOICE_BLOB_LEN * i;
                VoiceBlob {
                    from: f64_at(at) as u64,
                    to: f64_at(at + 8) as u64,
                    note: f32::from_le_bytes(bytes[at + 16..at + 20].try_into().expect("4")),
                    cents: i16::from_le_bytes(bytes[at + 20..at + 22].try_into().expect("2")),
                    flatten: bytes[at + 22],
                }
            })
            .collect();
        let points = VOICE_HEADER_LEN + VOICE_BLOB_LEN * n;
        let notes = (0..m)
            .map(|i| {
                let at = points + 4 * i;
                f32::from_le_bytes(bytes[at..at + 4].try_into().expect("4"))
            })
            .collect();
        Ok(VoicePitch {
            take: u32_at(4),
            first: f64_at(16),
            hop: f64_at(24),
            blobs,
            notes,
        })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::{AudioCommand, Command, StepName};

    #[test]
    fn the_command_and_the_view() {
        let command = Command::Audio(AudioCommand::FixPitch {
            clip: 7,
            take: 41,
            blobs: vec![4800, 96_000],
            change: PitchFix::Move { cents: -100 },
        });
        assert_eq!(
            serde_json::to_value(&command).unwrap(),
            json!({"type": "fixPitch", "clip": 7, "take": 41, "blobs": [4800, 96000],
                   "change": {"kind": "move", "cents": -100}})
        );
        assert_eq!(
            serde_json::to_value(PitchFix::Flatten { percent: 60 }).unwrap(),
            json!({"kind": "flatten", "percent": 60})
        );
        assert_eq!(
            serde_json::to_value(PitchFix::ToScale).unwrap(),
            json!({"kind": "toScale"})
        );
        assert_eq!(
            serde_json::to_value(PitchFix::ToKey { semitones: -2 }).unwrap(),
            json!({"kind": "toKey", "semitones": -2})
        );
        let view = VoiceView {
            clip: 7,
            take: 41,
            state: VoiceState::Listening,
            method: PitchMethod::Stretch,
            psola: true,
            lead: None,
        };
        assert_eq!(
            serde_json::to_value(view).unwrap(),
            json!({"clip": 7, "take": 41, "state": "listening", "method": "stretch", "psola": true,
                   "lead": null})
        );
        assert_eq!(
            serde_json::to_value(StepName::FixPitch).unwrap(),
            json!({"kind": "fixPitch"})
        );
        assert_eq!(FIX_CENTS_MAX, meloet_model::BlobFix::CENTS_MAX);
    }

    #[test]
    fn the_binary_goes_both_ways() {
        let voice = VoicePitch {
            take: 41,
            first: 12_000.0,
            hop: 441.0,
            blobs: vec![
                VoiceBlob {
                    from: 12_000,
                    to: 40_000,
                    note: 59.7,
                    cents: -100,
                    flatten: 60,
                },
                VoiceBlob {
                    from: 40_000,
                    to: 5_000_000_000,
                    note: f32::NAN,
                    cents: 1200,
                    flatten: 0,
                },
            ],
            notes: vec![59.7, f32::NAN, 60.25],
        };
        let bytes = voice.encode();
        assert_eq!(bytes.len(), VOICE_HEADER_LEN + 2 * VOICE_BLOB_LEN + 12);
        assert_eq!(&bytes[..8], &[VOICE_KIND, VOICE_VERSION, 0, 0, 41, 0, 0, 0]);
        let back = VoicePitch::decode(&bytes).unwrap();
        assert_eq!(back.blobs[0], voice.blobs[0]);
        assert_eq!(back.blobs[1].to, 5_000_000_000);
        assert!(back.blobs[1].note.is_nan() && back.notes[1].is_nan());
        assert_eq!((back.take, back.first, back.hop), (41, 12_000.0, 441.0));
        assert_eq!((back.notes[0], back.notes[2]), (59.7, 60.25));

        assert_eq!(
            VoicePitch::decode(&bytes[..10]),
            Err(VoiceError::TooShort { len: 10 })
        );
        assert_eq!(
            VoicePitch::decode(&bytes[..bytes.len() - 1]).unwrap_err(),
            VoiceError::WrongLength {
                len: bytes.len() - 1,
                expected: bytes.len()
            }
        );
        let mut wrong = bytes.clone();
        wrong[0] = 2;
        assert_eq!(VoicePitch::decode(&wrong), Err(VoiceError::WrongKind(2)));
        wrong[0] = VOICE_KIND;
        wrong[1] = 9;
        assert_eq!(VoicePitch::decode(&wrong), Err(VoiceError::WrongVersion(9)));
        assert_eq!(VoicePitch::default().encode().len(), VOICE_HEADER_LEN);
    }

    /// Writes `ui/src/bridge/generated/r13v5.ts`: the numbers of fixing a sung pitch.
    #[test]
    fn export_voice_numbers() {
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../ui/src/bridge/generated");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("r13v5.ts"),
            format!(
                "// Written by `cargo test -p meloet-protocol`. Do not edit this file manually.\n\n\
                 /** The voice binary (the reply of `voice_pitch`). */\n\
                 export const VOICE_KIND = {VOICE_KIND};\n\
                 export const VOICE_VERSION = {VOICE_VERSION};\n\
                 export const VOICE_HEADER_LEN = {VOICE_HEADER_LEN};\n\
                 export const VOICE_BLOB_LEN = {VOICE_BLOB_LEN};\n\
                 /** 「音程を直す」: the furthest move, a row of a drag, a step with Shift, in cents. */\n\
                 export const FIX_CENTS_MAX = {FIX_CENTS_MAX};\n\
                 export const FIX_STEP_CENTS = {FIX_STEP_CENTS};\n\
                 export const FIX_FINE_CENTS = {FIX_FINE_CENTS};\n",
            ),
        )
        .unwrap();
    }
}
