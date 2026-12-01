//! Vocal tracks and the audio they hold (docs/architecture.md 22-10). Names and numbers only:
//! the samples are in files this crate never opens.

use std::sync::Arc;

use crate::roll::ScaleMode;
use crate::song::TakeId;
use crate::tempo_map::TempoPoint;
use crate::time::Tempo;

/// The two kinds of track (spec 3, 23-A). A keys track holds clips of notes and sounds with
/// its instrument; a vocal track holds clips of audio and records from an input.
///
/// A vocal track has no instrument: `Track::instrument` of one is the sine wave, which
/// nothing reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TrackKind {
    Keys,
    Vocal { input: VocalInput },
}

impl TrackKind {
    pub fn is_vocal(self) -> bool {
        matches!(self, TrackKind::Vocal { .. })
    }

    pub fn input(self) -> Option<VocalInput> {
        match self {
            TrackKind::Keys => None,
            TrackKind::Vocal { input } => Some(input),
        }
    }
}

/// The name a new vocal track gets ("歌", then "歌 2"; spec 3, 23-A). Part of the song, as
/// the names of keys tracks are.
pub fn vocal_track_name(language: crate::Language) -> &'static str {
    language.pick("歌", "Vocal")
}

/// Which channels of the input a vocal track records (spec 3 「歌のトラックの見出し」):
/// 「入口 1 ・ モノ」, 「入口 2 ・ モノ」, 「入口 1 ・ 2 ・ ステレオ」. Whether the PC has an
/// input with those channels is not the song's to know.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum VocalInput {
    #[default]
    Mono1,
    Mono2,
    Stereo12,
}

impl VocalInput {
    pub const ALL: [VocalInput; 3] = [VocalInput::Mono1, VocalInput::Mono2, VocalInput::Stereo12];

    /// The channels of the input it takes, from 0, left first.
    pub fn channels(self) -> &'static [u8] {
        match self {
            VocalInput::Mono1 => &[0],
            VocalInput::Mono2 => &[1],
            VocalInput::Stereo12 => &[0, 1],
        }
    }

    /// Whether an input with `count` channels has all of them.
    pub fn fits(self, count: u16) -> bool {
        self.channels().iter().all(|&c| u16::from(c) < count)
    }
}

/// A number of the song's audio table. From `Doc::next_id`, never given twice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct AudioId(pub u32);

/// One audio file of the song. Never changed once made, and neither is the file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioSource {
    pub id: AudioId,
    /// Given by meloet: the key of what is kept beside the file (peaks, stretched audio).
    pub uid: [u8; 16],
    /// The file's name inside the song's audio folder.
    pub file: String,
    pub frames: u64,
    pub sample_rate: u32,
    /// 1 or 2.
    pub channels: u8,
    /// The bits of a sample as the file has them (16, 24, 32), for 「48000 Hz ・ 24 ビット」.
    /// `None`: the file's kind has no such number (mp3, ogg).
    pub bits: Option<u8>,
    /// Of a file brought in, to tell whether a file found later holds the same audio.
    pub sha256: Option<[u8; 32]>,
}

/// The tempo the audio was played or sung at: the tempo points from the take's tick 0 on.
/// Recorded audio keeps the song's map as it was; a file brought in has one tempo, if any.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceTempo {
    pub tempo: Tempo,
    pub head_ramp: bool,
    /// Ticks from the take's tick 0, in order.
    pub points: Vec<TempoPoint>,
}

/// A take of a vocal clip. Never changed once made, as a keys take.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioTake {
    pub id: TakeId,
    pub source: Arc<AudioSource>,
    /// The frame of the file that sounds at the take's tick 0 (docs/architecture.md 22-6).
    pub first_frame: u64,
    /// How many frames from there.
    pub frames: u64,
    /// `None`: the audio has no tempo (a file brought in, 「—」).
    pub sync: Option<SourceTempo>,
    /// 「音程を直す」 (round 13, V5): the notes of the voice moved or made flat by hand, in
    /// the order of `from`, none over another ([`fixes_are_valid`]). Changing them gives the
    /// clip a take with a new id over the same audio (`audio::fix::fix_pitch`). The file
    /// stays as it is: the sound with the fixes is made from it.
    pub fixes: Vec<BlobFix>,
    /// The warp markers (round 14, E3): which frame of the file sounds where, in the order
    /// of `src` ([`warp::warp_is_valid`]); empty for audio that is not warped. Changing
    /// them gives the clip a take with a new id over the same audio, as the fixes do.
    pub warp: Vec<WarpMarker>,
}

/// One warp marker of a vocal take (round 14, E3), in frames of the take's file at the
/// file's own rate: the audio of frame `src` sounds at the moment frame `at` would sound
/// with no warp. Between two markers the audio is stretched evenly, and outside the first
/// and the last it runs at its own speed (`warp::WarpMap`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct WarpMarker {
    pub src: u64,
    pub at: u64,
}

/// One note of the voice moved or made flat by hand (round 13, V5): the frames `from..to` of
/// the take's file, at the file's own rate. The range is the one the note had when it was
/// first touched; it says by itself what is moved, whatever is found in the audio later.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BlobFix {
    pub from: u64,
    pub to: u64,
    /// How far the note is moved, in cents: −`CENTS_MAX`..=`CENTS_MAX`.
    pub cents: i16,
    /// 「揺れを平らに」 in percent, 0..=100.
    pub flatten: u8,
}

impl BlobFix {
    /// An octave up or down.
    pub const CENTS_MAX: i16 = 1200;
    pub const FLATTEN_MAX: u8 = 100;

    /// A fix that changes nothing is not kept.
    pub fn is_valid(&self) -> bool {
        self.from < self.to
            && self.cents.abs() <= Self::CENTS_MAX
            && self.flatten <= Self::FLATTEN_MAX
            && (self.cents != 0 || self.flatten != 0)
    }
}

/// Whether `fixes` may be the fixes of a take: each valid, in order, none over another.
pub fn fixes_are_valid(fixes: &[BlobFix]) -> bool {
    fixes.iter().all(BlobFix::is_valid) && fixes.windows(2).all(|w| w[0].to <= w[1].from)
}

/// A vocal clip's volume: −60.00 to +12.00 dB in steps of 0.01 (spec 3 「クリップの音量」).
/// Not the mixer's `Gain`, which ends at +6 and has −∞.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub struct ClipGain(i16);

impl ClipGain {
    pub const UNITY: ClipGain = ClipGain(0);
    pub const MIN_DB: f64 = -60.0;
    pub const MAX_DB: f64 = 12.0;

    /// The nearest step inside the range; `None` for a value that is not a number.
    pub fn from_db(db: f64) -> Option<ClipGain> {
        (!db.is_nan())
            .then(|| ClipGain((db.clamp(Self::MIN_DB, Self::MAX_DB) * 100.0).round() as i16))
    }

    /// `None` outside the range.
    pub fn from_centi(centi: i32) -> Option<ClipGain> {
        (-6000..=1200)
            .contains(&centi)
            .then_some(ClipGain(centi as i16))
    }

    pub fn centi(self) -> i32 {
        i32::from(self.0)
    }

    pub fn db(self) -> f64 {
        f64::from(self.0) / 100.0
    }
}

/// What only a vocal clip has. Changing any of it is one step; the file stays as it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AudioShape {
    /// Ticks from the clip's start, and before its end.
    pub fade_in: u64,
    pub fade_out: u64,
    pub gain: ClipGain,
    /// 「曲のテンポについていく」: on for recorded audio, off for a file brought in.
    pub follow: bool,
    /// −12..=12.
    pub semitones: i8,
    /// −50..=50.
    pub cents: i8,
    /// 「声の感じを保つ」.
    pub keep_formant: bool,
    /// 「音程を寄せる」 (round 12, M7). `None`: strength 0, the audio as it is.
    pub tune: Option<Tune>,
    /// 「作り方」 of 「音程を寄せる」 and 「音程を直す」 (round 13, user:2026-11-29).
    pub method: PitchMethod,
}

impl AudioShape {
    pub const SEMITONES_MAX: i8 = 12;
    pub const CENTS_MAX: i8 = 50;

    /// Of a clip just recorded.
    pub const RECORDED: AudioShape = AudioShape {
        fade_in: 0,
        fade_out: 0,
        gain: ClipGain::UNITY,
        follow: true,
        semitones: 0,
        cents: 0,
        keep_formant: true,
        tune: None,
        method: PitchMethod::Psola,
    };

    pub fn is_valid(&self) -> bool {
        self.semitones.abs() <= Self::SEMITONES_MAX
            && self.cents.abs() <= Self::CENTS_MAX
            && self.tune.is_none_or(|t| t.is_valid())
    }
}

/// 「作り方」 of the pitch of a vocal clip (round 13, user:2026-11-29): what makes its
/// 「音程を寄せる」 and 「音程を直す」 (docs/architecture.md 26-16).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum PitchMethod {
    /// 「声向き（PSOLA）」: the voice's own engine, where it can be used (a clip that plays its
    /// file at the file's own speed); the stretcher elsewhere.
    #[default]
    Psola,
    /// 「なめらか（Stretch）」: always the stretcher.
    Stretch,
}

/// 「音程を寄せる」 of a vocal clip (round 12, M7): the sung pitch is brought toward the
/// nearest note of the scale the clip took when the strength left 0, by `strength` percent.
/// Changing the song's scale later does not change it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tune {
    /// 0..=11 is C..B.
    pub root: u8,
    pub mode: ScaleMode,
    /// 1..=`TUNE_STRENGTH_MAX` percent.
    pub strength: u8,
}

impl Tune {
    pub fn is_valid(&self) -> bool {
        self.root <= 11 && (1..=TUNE_STRENGTH_MAX).contains(&self.strength)
    }
}

/// The strength of 「音程を寄せる」 at its end, in percent.
pub const TUNE_STRENGTH_MAX: u8 = 100;

/// A part of a vocal clip of 「いいとこ取り」 (round 12, A8): from `from` (ticks from the
/// clip's start) to the next piece's `from` (to the clip's end for the last), take `take`
/// (its place in the clip's takes) sounds. The takes do not change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CompPiece {
    pub from: u64,
    pub take: usize,
}

pub mod bounce;
pub mod clips;
pub mod comp;
pub mod fade;
pub mod fix;
pub mod follow;
pub mod harmony;
pub mod join;
pub mod level;
pub mod record;
pub mod reverse;
pub mod stretch;
pub mod timing;
pub mod warp;

#[cfg(test)]
mod clip_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn input_channels() {
        assert!(VocalInput::Mono1.fits(1));
        assert!(!VocalInput::Mono2.fits(1));
        assert!(!VocalInput::Stereo12.fits(1));
        assert!(VocalInput::ALL.iter().all(|i| i.fits(2)));
        assert!(!VocalInput::Mono1.fits(0));
        assert_eq!(VocalInput::default(), VocalInput::Mono1);
    }

    #[test]
    fn clip_gain_range() {
        assert_eq!(ClipGain::from_db(-3.0).map(ClipGain::centi), Some(-300));
        assert_eq!(ClipGain::from_db(40.0).map(ClipGain::db), Some(12.0));
        assert_eq!(ClipGain::from_db(-90.0).map(ClipGain::db), Some(-60.0));
        assert_eq!(ClipGain::from_db(f64::NAN), None);
        assert_eq!(ClipGain::from_centi(1201), None);
        assert_eq!(ClipGain::from_centi(-6000).map(ClipGain::db), Some(-60.0));
        assert_eq!(ClipGain::default(), ClipGain::UNITY);
    }

    #[test]
    fn shape_range() {
        assert!(AudioShape::RECORDED.is_valid());
        assert!(
            !AudioShape {
                semitones: 13,
                ..AudioShape::RECORDED
            }
            .is_valid()
        );
        assert!(
            !AudioShape {
                cents: -51,
                ..AudioShape::RECORDED
            }
            .is_valid()
        );
    }
}
