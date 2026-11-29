//! 「声の音 ▾」 of a vocal track (round 13, V3): a preset puts a chain of built-in effects into
//! the inserts, before the person's own, and 「強さ」 scales how much the chain does. The inserts
//! a preset put carry a mark (`Insert::voice`), so that another preset replaces only them.
//!
//! 「強さ」 0–100 % goes to an amount ([`amount`]): 0 at 0 %, 1 at 60 % (the chain as written),
//! 1.5 at 100 %. A parameter that says how much an effect does moves from the value that does
//! nothing ([`neutral`]) by the amount; the others (frequencies, widths, times, the reverb's
//! room) stay as written. Above 60 % the compressor's 「持ち上げ」 gives back what the stronger
//! compression takes off a loud word ([`LOUD_WORD_DB`]), so that turning 「強さ」 up does not make
//! the voice quieter.

use std::sync::Arc;

use crate::TrackId;
use crate::automation::{AutoTarget, drop_orphan_lanes};
use crate::edit::{Edit, EditError, Ids, track_index};
use crate::effects::{EffectKind, compressor, de_esser, delay, eq4, gate, reverb, saturation};
use crate::history::StepKind;
use crate::mixer::{INSERT_SLOTS, Insert, InsertId, Inserts};
use crate::song::{Doc, Track};

/// The presets of 「声の音 ▾」, in the order of the menu after 「なし」.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum VoicePreset {
    /// 「くっきり」.
    Clear,
    /// 「やさしく」.
    Gentle,
    /// 「ラジオ」.
    Radio,
    /// 「広いホール」.
    Hall,
    /// 「ラップ」.
    Rap,
}

/// What a vocal track has chosen. `None` on the track is 「なし」.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VoiceChoice {
    pub preset: VoicePreset,
    /// 「強さ」, 0..=[`STRENGTH_MAX`] percent.
    pub strength: u8,
}

/// 「強さ」 when a preset is chosen while none was.
pub const STRENGTH_DEFAULT: u8 = 60;
pub const STRENGTH_MAX: u8 = 100;

/// The most effects a chain has, so that one insert of the person's own always fits beside it.
pub const CHAIN_MAX: usize = INSERT_SLOTS - 1;

/// The level of a loud sung word in a home recording, in dBFS: the compressor's 「持ち上げ」
/// gives back what a stronger compression takes off there.
pub const LOUD_WORD_DB: f32 = -12.0;

/// One effect of a chain, with every parameter as written (at [`STRENGTH_DEFAULT`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VoiceLink {
    pub kind: EffectKind,
    /// A parameter's name (`ParamSpec::name`) and its value in the parameter's own unit.
    pub values: &'static [(&'static str, f32)],
}

impl VoicePreset {
    pub const ALL: [VoicePreset; 5] = [
        VoicePreset::Clear,
        VoicePreset::Gentle,
        VoicePreset::Radio,
        VoicePreset::Hall,
        VoicePreset::Rap,
    ];

    /// The name in the song file.
    pub fn name(self) -> &'static str {
        match self {
            VoicePreset::Clear => "clear",
            VoicePreset::Gentle => "gentle",
            VoicePreset::Radio => "radio",
            VoicePreset::Hall => "hall",
            VoicePreset::Rap => "rap",
        }
    }

    pub fn from_name(name: &str) -> Option<VoicePreset> {
        Self::ALL.into_iter().find(|p| p.name() == name)
    }

    /// The chain, first effect first. Each kind once.
    pub fn chain(self) -> &'static [VoiceLink] {
        match self {
            VoicePreset::Clear => &CLEAR,
            VoicePreset::Gentle => &GENTLE,
            VoicePreset::Radio => &RADIO,
            VoicePreset::Hall => &HALL,
            VoicePreset::Rap => &RAP,
        }
    }
}

/// How far the chain goes at `strength`: `strength / 60` up to 60 %, then half as fast, so
/// 100 % is 1.5 times what is written.
pub fn amount(strength: u8) -> f32 {
    let s = f32::from(strength.min(STRENGTH_MAX));
    let at = f32::from(STRENGTH_DEFAULT);
    if s <= at {
        s / at
    } else {
        1.0 + (s - at) / (2.0 * (f32::from(STRENGTH_MAX) - at))
    }
}

/// The value at which a parameter of `kind` does nothing, for those 「強さ」 scales; `None` for
/// one that stays as written.
pub fn neutral(kind: EffectKind, param: u32) -> Option<f32> {
    match (kind, param) {
        (
            EffectKind::Eq4,
            eq4::LOW_GAIN | eq4::LOW_MID_GAIN | eq4::HIGH_MID_GAIN | eq4::HIGH_GAIN,
        ) => Some(0.0),
        (EffectKind::Compressor, compressor::THRESHOLD | compressor::MAKEUP) => Some(0.0),
        (EffectKind::Compressor, compressor::RATIO) => Some(1.0),
        (EffectKind::DeEsser, de_esser::REDUCTION) => Some(0.0),
        (EffectKind::Gate, gate::RANGE) => Some(0.0),
        (EffectKind::Saturation, saturation::DRIVE | saturation::MIX | saturation::OUTPUT) => {
            Some(0.0)
        }
        (EffectKind::Reverb, reverb::MIX) => Some(0.0),
        (EffectKind::Delay, delay::MIX) => Some(0.0),
        _ => None,
    }
}

/// What a compressor at `threshold` and `ratio` takes off a word at [`LOUD_WORD_DB`], in dB.
fn taken_off(threshold: f32, ratio: f32) -> f32 {
    (LOUD_WORD_DB - threshold).max(0.0) * (1.0 - 1.0 / ratio.max(1.0))
}

impl VoiceLink {
    /// Every parameter as written, in the order of the effect's table. One the link does not
    /// name has its default.
    pub fn written(&self) -> Vec<f32> {
        (self.kind.params().iter())
            .map(|p| {
                (self.values.iter())
                    .find(|(name, _)| *name == p.name)
                    .map_or(p.default, |&(_, v)| p.clamp(v))
            })
            .collect()
    }

    /// Every parameter at `strength`, in the order of the effect's table.
    pub fn values_at(&self, strength: u8) -> Vec<f32> {
        let written = self.written();
        let a = amount(strength);
        if a == 1.0 {
            return written;
        }
        let specs = self.kind.params();
        let mut values: Vec<f32> = (0u32..)
            .zip(&written)
            .map(|(at, &w)| match neutral(self.kind, at) {
                Some(n) => specs[at as usize].clamp(n + (w - n) * a),
                None => w,
            })
            .collect();
        if self.kind == EffectKind::Compressor {
            let at = |i: u32| i as usize;
            let off = taken_off(
                values[at(compressor::THRESHOLD)],
                values[at(compressor::RATIO)],
            );
            let off_written = taken_off(
                written[at(compressor::THRESHOLD)],
                written[at(compressor::RATIO)],
            );
            let makeup = off + a.min(1.0) * (written[at(compressor::MAKEUP)] - off_written);
            values[at(compressor::MAKEUP)] = specs[at(compressor::MAKEUP)].clamp(makeup);
        }
        values
    }
}

/// Values that are the same once written to a song file and read back.
fn same_value(a: f32, b: f32) -> bool {
    (a - b).abs() <= 1e-6 * a.abs().max(b.abs()).max(1.0)
}

/// The inserts a voice preset put, with their slots.
fn marked(inserts: &Inserts) -> impl Iterator<Item = (usize, &Insert)> {
    (inserts.iter().enumerate())
        .filter_map(|(at, slot)| slot.as_ref().filter(|i| i.voice).map(|i| (at, i)))
}

/// The insert of the chain's `link` among those a preset put: the one of its kind.
fn link_of<'a>(inserts: &'a Inserts, link: &VoiceLink) -> Option<(usize, &'a Insert)> {
    marked(inserts).find(|(_, i)| i.kind() == Some(link.kind))
}

/// The track has a preset chosen and its inserts are not as the preset puts them at the
/// track's 「強さ」: a parameter was changed by hand, or one of them is gone or replaced
/// (「くっきり（変えてあります）」). Their order and 「とばす」 do not count, nor a parameter a
/// lane moves (what sounds is the lane's, and 「強さ」 leaves it).
pub fn changed(track: &Track) -> bool {
    let Some(choice) = track.voice else {
        return false;
    };
    let inserts = &track.channel.inserts;
    let chain = choice.preset.chain();
    if marked(inserts).count() != chain.len() {
        return true;
    }
    chain.iter().any(|link| match link_of(inserts, link) {
        Some((_, insert)) => {
            let want = link.values_at(choice.strength);
            (0u32..)
                .zip(insert.values().iter().zip(&want))
                .any(|(param, (&a, &b))| !same_value(a, b) && !lane_moves(track, insert, param))
        }
        None => true,
    })
}

fn lane_moves(track: &Track, insert: &Insert, param: u32) -> bool {
    let target = AutoTarget::Insert {
        insert: insert.id,
        param,
    };
    track.lane(target).is_some_and(|l| l.moves())
}

/// A value 「強さ」 sets on one of the chain's inserts.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StrengthMove {
    pub slot: usize,
    pub kind: EffectKind,
    pub param: u32,
    pub value: f32,
}

/// What 「強さ」 at `strength` sets on the inserts of the track's preset: every parameter
/// that changes and still has the value the chain gave it at the track's 「強さ」. One changed
/// by hand stays, and so does one a lane moves (not resting). Empty with no preset chosen.
pub fn strength_moves(track: &Track, strength: u8) -> Vec<StrengthMove> {
    let Some(choice) = track.voice else {
        return Vec::new();
    };
    let strength = strength.min(STRENGTH_MAX);
    let inserts = &track.channel.inserts;
    let mut moves = Vec::new();
    for link in choice.preset.chain() {
        let Some((slot, insert)) = link_of(inserts, link) else {
            continue;
        };
        let (was, now) = (link.values_at(choice.strength), link.values_at(strength));
        for (param, ((&have, &was), &now)) in
            (0u32..).zip(insert.values().iter().zip(&was).zip(&now))
        {
            if same_value(have, was) && have != now && !lane_moves(track, insert, param) {
                moves.push(StrengthMove {
                    slot,
                    kind: link.kind,
                    param,
                    value: now,
                });
            }
        }
    }
    moves
}

/// The vocal track `track`, to be changed.
fn vocal(doc: &Doc, track: TrackId) -> Result<(usize, Track), EditError> {
    let ti = track_index(doc, track)?;
    let t = &doc.tracks[ti];
    if !t.kind.is_vocal() {
        return Err(EditError::WrongKind);
    }
    Ok((ti, Track::clone(t)))
}

/// 「強さ」 to `strength` (0..=[`STRENGTH_MAX`]), with the values of [`strength_moves`]. One
/// step 「声の音の強さを変える」. `Unchanged` when the strength is that already;
/// `NoSuchInsert` with no preset chosen; `WrongKind` for a keys track.
pub fn set_voice_strength(doc: &Doc, track: TrackId, strength: u8) -> Result<Edit, EditError> {
    let (ti, mut t) = vocal(doc, track)?;
    let strength = strength.min(STRENGTH_MAX);
    let choice = t.voice.ok_or(EditError::NoSuchInsert)?;
    if choice.strength == strength {
        return Err(EditError::Unchanged);
    }
    for m in strength_moves(&t, strength) {
        if let Some(insert) = t.channel.inserts[m.slot].as_mut() {
            insert.set(m.param, m.value);
        }
    }
    t.voice = Some(VoiceChoice { strength, ..choice });
    let mut new = doc.clone();
    new.tracks[ti] = Arc::new(t);
    Ok(Edit {
        doc: new,
        step: StepKind::SetVoiceStrength { track },
    })
}

/// The inserts with the chain in the first slots and the person's own after it, in their
/// order: each stays in its slot when the chain leaves it free, else it goes to the first free
/// slot after the one before it. `None` when they do not fit.
fn placed(inserts: &Inserts, chain: Vec<Insert>) -> Option<Inserts> {
    let own: Vec<(usize, &Insert)> = (inserts.iter().enumerate())
        .filter_map(|(at, slot)| slot.as_ref().filter(|i| !i.voice).map(|i| (at, i)))
        .collect();
    let first = chain.len();
    if first + own.len() > INSERT_SLOTS {
        return None;
    }
    let mut out = Inserts::default();
    for (at, insert) in chain.into_iter().enumerate() {
        out[at] = Some(insert);
    }
    // The k-th of them lands at most at max(its slot, first + k), inside the strip.
    let mut next = first;
    for (at, insert) in own {
        let slot = at.max(next);
        out[slot] = Some(insert.clone());
        next = slot + 1;
    }
    Some(out)
}

/// The same effects with the same values, marks and 「とばす」 in the same slots, whatever
/// their ids.
fn same_but_ids(a: &Inserts, b: &Inserts) -> bool {
    a.iter().zip(b).all(|(a, b)| match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => {
            (a.kind(), a.plugin_ref(), a.bypassed, a.voice)
                == (b.kind(), b.plugin_ref(), b.bypassed, b.voice)
                && a.values().len() == b.values().len()
                && (a.values().iter().zip(b.values())).all(|(&x, &y)| same_value(x, y))
        }
        _ => false,
    })
}

/// 「声の音を選ぶ」: the inserts a voice preset put go; with `preset`, its chain at the track's
/// 「強さ」 ([`STRENGTH_DEFAULT`] when none was chosen) goes into the first slots, the person's
/// inserts after it ([`placed`]); with `None` (「なし」) the person's stay where they are. The
/// chain's inserts are new (new ids: lanes of the ones before go with them). One step.
/// `SlotTaken` when the chain and the person's inserts do not fit; `Unchanged` when the inserts
/// and the choice are so already; `WrongKind` for a keys track.
pub fn set_voice_preset(
    doc: &Doc,
    track: TrackId,
    preset: Option<VoicePreset>,
) -> Result<Edit, EditError> {
    let (ti, mut t) = vocal(doc, track)?;
    let mut ids = Ids(doc.next_id);
    let choice = preset.map(|preset| VoiceChoice {
        preset,
        strength: t.voice.map_or(STRENGTH_DEFAULT, |c| c.strength),
    });
    let inserts = match choice {
        Some(choice) => {
            let mut chain = Vec::new();
            for link in choice.preset.chain() {
                let mut insert = Insert::new(InsertId(ids.next()?), link.kind);
                for (param, value) in (0u32..).zip(link.values_at(choice.strength)) {
                    insert.set(param, value);
                }
                insert.voice = true;
                chain.push(insert);
            }
            placed(&t.channel.inserts, chain).ok_or(EditError::SlotTaken)?
        }
        None => t
            .channel
            .inserts
            .clone()
            .map(|slot| slot.filter(|i| !i.voice)),
    };
    if choice == t.voice && same_but_ids(&inserts, &t.channel.inserts) {
        return Err(EditError::Unchanged);
    }
    t.channel.inserts = inserts;
    t.voice = choice;
    drop_orphan_lanes(&mut t);
    let mut new = doc.clone();
    new.tracks[ti] = Arc::new(t);
    new.next_id = ids.0;
    Ok(Edit {
        doc: new,
        step: StepKind::SetVoicePreset { track },
    })
}

const fn link(kind: EffectKind, values: &'static [(&'static str, f32)]) -> VoiceLink {
    VoiceLink { kind, values }
}

// The chains, for a voice sung into a home microphone (peaks about −12 to −6 dBFS, the room's
// noise near −55 dBFS, often too close to the microphone).

/// 「くっきり」: words in front and clear, dry. The low shelf takes off rumble and the boom of
/// singing close; a cut at 300 Hz takes off the boxy room; 4 kHz brings words forward and the
/// top shelf adds air. 3 : 1 holds the words level; the de-esser after the lifts catches the
/// sharper "s".
const CLEAR: [VoiceLink; 3] = [
    link(
        EffectKind::Eq4,
        &[
            ("lowFreq", 120.0),
            ("lowGain", -6.0),
            ("lowMidFreq", 300.0),
            ("lowMidGain", -2.5),
            ("lowMidWidth", 1.4),
            ("highMidFreq", 4000.0),
            ("highMidGain", 3.0),
            ("highMidWidth", 1.2),
            ("highFreq", 10000.0),
            ("highGain", 2.5),
        ],
    ),
    link(
        EffectKind::Compressor,
        &[
            ("threshold", -20.0),
            ("ratio", 3.0),
            ("attack", 6.0),
            ("release", 90.0),
            ("makeup", 4.0),
        ],
    ),
    link(
        EffectKind::DeEsser,
        &[
            ("frequency", 6500.0),
            ("threshold", -30.0),
            ("reduction", 6.0),
        ],
    ),
];

/// 「やさしく」: soft and warm. A light low cut keeps the body; 3.5 kHz down takes the edge
/// off; a slow 2 : 1 is hardly heard; a warm room with a dark top wraps the voice.
const GENTLE: [VoiceLink; 3] = [
    link(
        EffectKind::Eq4,
        &[
            ("lowFreq", 100.0),
            ("lowGain", -3.0),
            ("lowMidFreq", 250.0),
            ("lowMidGain", -1.0),
            ("lowMidWidth", 1.2),
            ("highMidFreq", 3500.0),
            ("highMidGain", -2.0),
            ("highMidWidth", 1.5),
            ("highFreq", 9000.0),
            ("highGain", 1.0),
        ],
    ),
    link(
        EffectKind::Compressor,
        &[
            ("threshold", -24.0),
            ("ratio", 2.0),
            ("attack", 20.0),
            ("release", 180.0),
            ("makeup", 3.0),
        ],
    ),
    link(
        EffectKind::Reverb,
        &[
            ("decay", 1.8),
            ("size", 55.0),
            ("preDelay", 25.0),
            ("highCut", 5000.0),
            ("lowCut", 200.0),
            ("width", 100.0),
            ("mix", 20.0),
        ],
    ),
];

/// 「ラジオ」: a voice out of a small speaker. A firm compressor first, so the saturation bites
/// evenly; then the EQ keeps only about 450 Hz to 4 kHz with a lift around 1–2 kHz, and takes
/// the saturation's new highs away with the rest.
const RADIO: [VoiceLink; 3] = [
    link(
        EffectKind::Compressor,
        &[
            ("threshold", -26.0),
            ("ratio", 6.0),
            ("attack", 3.0),
            ("release", 60.0),
            ("makeup", 8.0),
        ],
    ),
    link(
        EffectKind::Saturation,
        &[
            ("drive", 12.0),
            ("tone", 6000.0),
            ("mix", 80.0),
            ("output", 0.0),
        ],
    ),
    link(
        EffectKind::Eq4,
        &[
            ("lowFreq", 450.0),
            ("lowGain", -12.0),
            ("lowMidFreq", 1000.0),
            ("lowMidGain", 3.0),
            ("lowMidWidth", 1.5),
            ("highMidFreq", 2200.0),
            ("highMidGain", 3.0),
            ("highMidWidth", 1.0),
            ("highFreq", 4000.0),
            ("highGain", -12.0),
        ],
    ),
];

/// 「広いホール」: a big hall behind a clear voice. The EQ and a gentle 2.5 : 1 as for a ballad;
/// the hall's 45 ms before it answers keeps the words in front; its low cut keeps mud out of
/// the tail and its dark top keeps the "s" out of it.
const HALL: [VoiceLink; 3] = [
    link(
        EffectKind::Eq4,
        &[
            ("lowFreq", 120.0),
            ("lowGain", -5.0),
            ("lowMidFreq", 350.0),
            ("lowMidGain", -2.0),
            ("lowMidWidth", 1.4),
            ("highMidFreq", 3500.0),
            ("highMidGain", 2.0),
            ("highMidWidth", 1.4),
            ("highFreq", 10000.0),
            ("highGain", 2.0),
        ],
    ),
    link(
        EffectKind::Compressor,
        &[
            ("threshold", -22.0),
            ("ratio", 2.5),
            ("attack", 10.0),
            ("release", 120.0),
            ("makeup", 3.5),
        ],
    ),
    link(
        EffectKind::Reverb,
        &[
            ("decay", 3.2),
            ("size", 90.0),
            ("preDelay", 45.0),
            ("highCut", 5500.0),
            ("lowCut", 220.0),
            ("width", 100.0),
            ("mix", 28.0),
        ],
    ),
];

/// 「ラップ」: tight, dry and in front. The gate brings the room and breaths between lines down
/// by 20 dB only, so words are not cut; a deeper low cut keeps the voice off the beat's bass;
/// 3 kHz for the words; a fast 4.5 : 1 puts every word at one level.
const RAP: [VoiceLink; 3] = [
    link(
        EffectKind::Gate,
        &[("threshold", -48.0), ("range", -20.0), ("release", 80.0)],
    ),
    link(
        EffectKind::Eq4,
        &[
            ("lowFreq", 150.0),
            ("lowGain", -6.0),
            ("lowMidFreq", 350.0),
            ("lowMidGain", -3.0),
            ("lowMidWidth", 1.2),
            ("highMidFreq", 3000.0),
            ("highMidGain", 3.5),
            ("highMidWidth", 1.0),
            ("highFreq", 9000.0),
            ("highGain", 1.5),
        ],
    ),
    link(
        EffectKind::Compressor,
        &[
            ("threshold", -22.0),
            ("ratio", 4.5),
            ("attack", 3.0),
            ("release", 60.0),
            ("makeup", 6.0),
        ],
    ),
];

#[cfg(test)]
mod tests;
