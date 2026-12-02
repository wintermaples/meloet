//! What each key of a track's sound is, for the AI link: meloet's own kits by the rows of the
//! drum piano roll, an SF2 preset by the samples its zones play, a plugin by what it says of
//! its keys (LV2 midnam, kept as `play::plugs::keys` has it), and, for something that looks
//! like a drum kit and says nothing, the usual General MIDI layout as a guess.
//!
//! The rules answer from the song, the catalog and what plugins said; the core thread then
//! adds what the samples in memory tell ([`heard`]); the SF2 file is read off the core thread
//! ([`read_sf2`]). Each of these steps leaves a whole answer.

use std::sync::Arc;

use meloet_model::drums::DrumPiece;
use meloet_model::{
    BuiltinInstrument, GmFamily, InstrumentGroup, InstrumentRef, PluginPlace, Sf2Ref,
};
use meloet_plugin::wire::KeyName;
use meloet_sound::sampler::SampleBank;
use meloet_sound::sf2::Sf2File;

use super::Play;
use crate::ai::{AiAnswer, AiKey, AiKeyMap, AiKeyNote, AiKeySource, AiRefusal};
use crate::catalog::Catalog;
use crate::instruments::{Samples, sampled};
use crate::sf2store::Sf2Store;
use crate::sounds::Library;

/// The names of the rows of meloet's own kits as the drum piano roll shows them
/// (`ui/src/text/ja.ts`, `drum.*`), by the model's id of the drum.
const KIT_NAMES: [(&str, &str); DrumPiece::COUNT] = [
    ("crash", "クラッシュ"),
    ("ride", "ライド"),
    ("openHiHat", "オープンハイハット"),
    ("pedalHiHat", "ペダルハイハット"),
    ("closedHiHat", "クローズハイハット"),
    ("highTom", "ハイタム"),
    ("midTom", "ミッドタム 2"),
    ("lowTom", "ロータム"),
    ("clap", "クラップ"),
    ("snare", "スネア"),
    ("sideStick", "サイドスティック"),
    ("kick", "キック"),
];

/// The first key General MIDI puts a drum on.
const GM_FIRST: u8 = 35;
/// The names the drum piano roll shows for the keys of an SF2 kit, General MIDI's, from
/// [`GM_FIRST`] on (`ui/src/text/ja.ts`, `gmDrum.*`).
const GM_NAMES: [&str; 47] = [
    "キック 2",
    "キック",
    "サイドスティック",
    "スネア",
    "クラップ",
    "スネア 2",
    "フロアタム 2",
    "クローズハイハット",
    "フロアタム",
    "ペダルハイハット",
    "ロータム",
    "オープンハイハット",
    "ミッドタム 2",
    "ミッドタム",
    "クラッシュ",
    "ハイタム",
    "ライド",
    "チャイナ",
    "ライドのベル",
    "タンバリン",
    "スプラッシュ",
    "カウベル",
    "クラッシュ 2",
    "ビブラスラップ",
    "ライド 2",
    "ボンゴ（高）",
    "ボンゴ（低）",
    "コンガ（高 ・ ミュート）",
    "コンガ（高）",
    "コンガ（低）",
    "ティンバレス（高）",
    "ティンバレス（低）",
    "アゴゴ（高）",
    "アゴゴ（低）",
    "カバサ",
    "マラカス",
    "ホイッスル（短）",
    "ホイッスル（長）",
    "ギロ（短）",
    "ギロ（長）",
    "クラベス",
    "ウッドブロック（高）",
    "ウッドブロック（低）",
    "クイーカ（ミュート）",
    "クイーカ",
    "トライアングル（ミュート）",
    "トライアングル",
];

fn gm_name(key: u8) -> Option<&'static str> {
    GM_NAMES
        .get(usize::from(key.checked_sub(GM_FIRST)?))
        .copied()
}

fn kit_name(piece: DrumPiece) -> &'static str {
    (KIT_NAMES.iter())
        .find(|(id, _)| *id == piece.id())
        .map_or(piece.id(), |(_, name)| name)
}

/// The first and the last of keys that are in order.
fn range_of(keys: &[u8]) -> Option<(u8, u8)> {
    Some((*keys.first()?, *keys.last()?))
}

fn map_of(sound: InstrumentRef, kit: bool) -> AiKeyMap {
    AiKeyMap {
        sound,
        kit,
        source: AiKeySource::None,
        certain: true,
        keys: Vec::new(),
        range: None,
        notes: Vec::new(),
        sf2_path: None,
    }
}

/// A key named by General MIDI's layout, if it names it.
fn guessed(key: u8, sounds: Option<bool>) -> AiKey {
    let name = gm_name(key);
    AiKey {
        key,
        name: name.map(str::to_owned),
        id: None,
        sounds,
        source: match name {
            Some(_) => AiKeySource::GeneralMidiGuess,
            None => AiKeySource::None,
        },
    }
}

/// General MIDI's drum names on the keys that sound, or on every key it names.
fn guess(map: &mut AiKeyMap, sounding: Option<&[u8]>) {
    map.keys = match sounding {
        Some(keys) => keys.iter().map(|&key| guessed(key, Some(true))).collect(),
        None => (GM_FIRST..GM_FIRST + GM_NAMES.len() as u8)
            .map(|key| guessed(key, None))
            .collect(),
    };
    map.source = AiKeySource::GeneralMidiGuess;
    map.certain = false;
}

impl Play {
    /// What each key of the sound of track `track` (a number from 1) is.
    pub(crate) fn ai_key_names(
        &self,
        track: u32,
        catalog: &Catalog,
    ) -> Result<AiKeyMap, AiRefusal> {
        let t = (track.checked_sub(1))
            .and_then(|i| self.doc().tracks.get(i as usize))
            .ok_or(AiRefusal::NoSuchTrack(track))?;
        if t.kind.is_vocal() {
            return Err(AiRefusal::NotKeys);
        }
        let (id, sound) = (t.id, t.instrument.clone());
        let map = match &sound {
            InstrumentRef::Builtin(b) => self.builtin_keys(*b),
            InstrumentRef::Sf2(preset) => sf2_keys(preset, catalog),
            InstrumentRef::Plugin(plugin) => {
                self.key_plugin_sounds(PluginPlace::Instrument(id))?;
                let drums = (catalog.plugin(&plugin.key, meloet_plugin::PluginRole::Instrument))
                    .is_some_and(|found| found.phrase == InstrumentGroup::Drums);
                let names = self.instrument_key_names(id);
                plugin_keys(sound.clone(), names.as_deref().unwrap_or_default(), drums)
            }
            InstrumentRef::Sampler(sampler) => sampler_keys(sampler),
            InstrumentRef::Sfz(sfz) => sfz_keys(sfz, catalog),
            // An outside device names no key to meloet.
            InstrumentRef::Outside(_) => map_of(sound.clone(), false),
        };
        Ok(map)
    }

    /// Whether the plugin at `place` is loaded and sounds.
    fn key_plugin_sounds(&self, place: PluginPlace) -> Result<(), AiRefusal> {
        self.doc().plugin(place).ok_or(AiRefusal::NoSuchPlugin)?;
        (self.plugin_tickets().iter().any(|(p, _)| *p == place))
            .then_some(())
            .ok_or(AiRefusal::PluginNotLoaded)
    }

    fn builtin_keys(&self, b: BuiltinInstrument) -> AiKeyMap {
        let kit = b.group() == InstrumentGroup::Drums;
        let mut map = map_of(InstrumentRef::Builtin(b), kit);
        let computed = !sampled(b);
        if !computed && !self.sounds.installed.contains(&b) {
            map.notes.push(AiKeyNote::NotInstalled);
        } else if !computed && !self.sounds.loaded.contains(&b) {
            map.notes.push(AiKeyNote::NotRead);
        }
        if kit {
            let mut pieces = DrumPiece::ROWS;
            pieces.sort_by_key(|p| p.note());
            map.keys = (pieces.iter())
                .map(|&piece| AiKey {
                    key: piece.note(),
                    name: Some(kit_name(piece).to_owned()),
                    id: Some(piece.id()),
                    sounds: computed.then_some(true),
                    source: AiKeySource::Builtin,
                })
                .collect();
            map.source = AiKeySource::Builtin;
            if computed {
                map.range = range_of(&pieces.map(DrumPiece::note));
            }
        } else if computed {
            map.range = Some((0, 127));
        }
        map
    }
}

/// A sound of the song's audio: every key, or a slice on each key from C1 up, unnamed
/// (round 14, E4).
fn sampler_keys(sampler: &Arc<meloet_model::SamplerRef>) -> AiKeyMap {
    let rows = sampler.drum_rows();
    let mut map = map_of(InstrumentRef::Sampler(sampler.clone()), rows.is_some());
    match rows {
        Some(mut keys) => {
            keys.sort_unstable();
            map.range = range_of(&keys);
            map.keys = (keys.into_iter())
                .map(|key| AiKey {
                    key,
                    name: None,
                    id: None,
                    sounds: Some(true),
                    source: AiKeySource::None,
                })
                .collect();
        }
        None => map.range = Some((0, 127)),
    }
    map
}

fn sf2_keys(preset: &Arc<Sf2Ref>, catalog: &Catalog) -> AiKeyMap {
    let kit = preset.family() == GmFamily::DrumKit;
    let mut map = map_of(InstrumentRef::Sf2(preset.clone()), kit);
    match catalog.sf2_preset(&preset.file, preset.bank, preset.program) {
        None => {
            map.notes.push(AiKeyNote::Sf2Missing);
            if kit {
                guess(&mut map, None);
            }
        }
        // Until the file is read, the keys its zones are on (which the catalog has for
        // kits) are named after General MIDI.
        Some((_, listed)) if kit => {
            guess(&mut map, Some(&listed.keys));
            map.range = range_of(&listed.keys);
        }
        Some(_) => {}
    }
    map
}

/// An SFZ file (round 14, X6): a kit's keys named after General MIDI, as an SF2 kit's before
/// its file is read; the range of its regions.
fn sfz_keys(sfz: &Arc<meloet_model::SfzRef>, catalog: &Catalog) -> AiKeyMap {
    let mut map = map_of(InstrumentRef::Sfz(sfz.clone()), sfz.kit);
    let keys = catalog.sfz(&sfz.file).map(|info| info.keys.clone());
    if sfz.kit {
        guess(&mut map, keys.as_deref());
    }
    if let Some(keys) = &keys {
        map.range = range_of(keys);
    }
    map
}

/// A plugin that names keys (`names`, as `plugs::keys::cleaned` leaves them) is taken as a
/// kit (its keys are different sounds); one that names none is a kit when it was scanned as a
/// drum instrument, and is then guessed.
fn plugin_keys(sound: InstrumentRef, names: &[KeyName], drums: bool) -> AiKeyMap {
    let mut map = map_of(sound, drums || !names.is_empty());
    if !names.is_empty() {
        map.keys = (names.iter())
            .map(|n| AiKey {
                key: n.key,
                name: Some(n.name.clone()),
                id: None,
                sounds: None,
                source: AiKeySource::Lv2Midnam,
            })
            .collect();
        map.source = AiKeySource::Lv2Midnam;
    } else if drums {
        guess(&mut map, None);
    }
    map
}

/// On the core thread, after the rules answered: the keys the samples in memory sound on,
/// and where the SF2 file is whose zones name the keys. Other answers pass as they are.
pub(crate) fn heard(answer: AiAnswer, sounds: &Library, sf2: &Sf2Store) -> AiAnswer {
    let AiAnswer::KeyNames(mut map) = answer else {
        return answer;
    };
    match &map.sound {
        InstrumentRef::Builtin(b) => {
            if let Samples::Ready(bank) = sounds.samples(*b) {
                sounding(&mut map, &bank);
            }
        }
        InstrumentRef::Sf2(preset) => map.sf2_path = sf2.path_of(&preset.file),
        InstrumentRef::Plugin(_)
        | InstrumentRef::Sampler(_)
        | InstrumentRef::Sfz(_)
        | InstrumentRef::Outside(_) => {}
    }
    AiAnswer::KeyNames(map)
}

/// What a bank sounds on: its range, and for a kit which of its keys sound.
fn sounding(map: &mut AiKeyMap, bank: &SampleBank) {
    let keys = bank.keys();
    map.range = range_of(&keys);
    if !map.kit {
        return;
    }
    for key in &mut map.keys {
        key.sounds = Some(keys.contains(&key.key));
    }
    for &key in &keys {
        if !map.keys.iter().any(|k| k.key == key) {
            map.keys.push(AiKey {
                key,
                name: None,
                id: None,
                sounds: Some(true),
                source: AiKeySource::None,
            });
        }
    }
    map.keys.sort_by_key(|k| k.key);
}

/// Off the core thread (it reads a file): the zones of the SF2 preset of `map` from its file.
/// A kit's keys get the names of the samples they play, in place of the guess; an instrument
/// gets the keys it plays. When the file cannot be read now, the map stays with a note.
pub fn read_sf2(map: &mut AiKeyMap) {
    let (Some(path), InstrumentRef::Sf2(preset)) = (map.sf2_path.take(), &map.sound) else {
        return;
    };
    let zones = Sf2File::open(&path)
        .and_then(|file| file.key_names(preset.bank, u16::from(preset.program)));
    let Ok(zones) = zones else {
        map.notes.push(AiKeyNote::Sf2Unreadable);
        return;
    };
    map.range = range_of(&zones.iter().map(|(key, _)| *key).collect::<Vec<u8>>());
    if !map.kit {
        return;
    }
    map.keys = (zones.into_iter())
        .map(|(key, name)| match name {
            Some(name) => AiKey {
                key,
                name: Some(name),
                id: None,
                sounds: Some(true),
                source: AiKeySource::Sf2SampleName,
            },
            None => guessed(key, Some(true)),
        })
        .collect();
    let has = |source| map.keys.iter().any(|k| k.source == source);
    let (named, guessed) = (
        has(AiKeySource::Sf2SampleName),
        has(AiKeySource::GeneralMidiGuess),
    );
    map.source = match (named, guessed) {
        (true, _) => AiKeySource::Sf2SampleName,
        (false, true) => AiKeySource::GeneralMidiGuess,
        (false, false) => AiKeySource::None,
    };
    map.certain = !guessed;
    if named {
        map.notes.push(AiKeyNote::SampleNames);
    }
}

#[cfg(test)]
mod tests;
