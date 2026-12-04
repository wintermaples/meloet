//! SF2 presets and plugins of the song as the screen names them, and which of them this PC
//! does not have.

use std::path::Path;

use meloet_model::{BuiltinInstrument, Doc, Insert, Inserts, InstrumentRef, PluginRef};
use meloet_plugin::PluginKey;
use meloet_protocol::{
    EffectKind, EffectRef, GmFamily, INSERT_SLOTS, InsertEffectView, InsertView, LibraryView,
    MissingView, PluginFormat, PluginRole, PluginState, PluginView, SamplerFormView,
    SamplerKeysView, SamplerLayout, SamplerView, SlotsView, SoundName, SoundRef, SoundView,
    StandIn,
};

use crate::convert::effect_kind;
use crate::instruments;
use crate::plugins::shown_path;

/// The sound of meloet an instrument is made as. An SF2 preset and a plugin have none of
/// their own here: they sound as the sine wave.
#[cfg(test)]
pub(crate) fn builtin_or_sine(instrument: &InstrumentRef) -> BuiltinInstrument {
    match instrument {
        InstrumentRef::Builtin(b) => *b,
        InstrumentRef::Plugin(_)
        | InstrumentRef::Sf2(_)
        | InstrumentRef::Sampler(_)
        | InstrumentRef::Sfz(_)
        | InstrumentRef::Outside(_) => BuiltinInstrument::Sine,
    }
}

pub(crate) fn family(family: meloet_model::GmFamily) -> GmFamily {
    use meloet_model::GmFamily as M;
    match family {
        M::Piano => GmFamily::Piano,
        M::Mallet => GmFamily::Mallet,
        M::Organ => GmFamily::Organ,
        M::Guitar => GmFamily::Guitar,
        M::Bass => GmFamily::Bass,
        M::Strings => GmFamily::Strings,
        M::Ensemble => GmFamily::Ensemble,
        M::Brass => GmFamily::Brass,
        M::Reed => GmFamily::Reed,
        M::Pipe => GmFamily::Pipe,
        M::SynthLead => GmFamily::SynthLead,
        M::SynthPad => GmFamily::SynthPad,
        M::SynthEffects => GmFamily::SynthEffects,
        M::Ethnic => GmFamily::Ethnic,
        M::Percussive => GmFamily::Percussive,
        M::SoundEffects => GmFamily::SoundEffects,
        M::DrumKit => GmFamily::DrumKit,
    }
}

/// `None` for a key of a format this meloet does not read.
pub(crate) fn format_of(key: &str) -> Option<PluginFormat> {
    let key: PluginKey = key.parse().ok()?;
    Some(match key.format() {
        meloet_plugin::PluginFormat::Vst3 => PluginFormat::Vst3,
        meloet_plugin::PluginFormat::Lv2 => PluginFormat::Lv2,
    })
}

pub(crate) fn plugin_view(plugin: &PluginRef, state: PluginState) -> PluginView {
    PluginView {
        key: plugin.key.to_string(),
        name: plugin.name.to_string(),
        format: format_of(&plugin.key),
        state,
    }
}

/// `plugin`: how the plugin is, when the instrument is one. `ports`: the ports of the PC's
/// MIDI there are now, for an outside device.
pub(crate) fn sound_view(
    instrument: &InstrumentRef,
    plugin: PluginState,
    ports: &[meloet_midi::OutPort],
) -> SoundView {
    match instrument {
        InstrumentRef::Builtin(b) => SoundView::Builtin {
            instrument: instruments::kind_of(*b),
        },
        InstrumentRef::Plugin(p) => SoundView::Plugin(plugin_view(p, plugin)),
        InstrumentRef::Sf2(s) => SoundView::Sf2 {
            file: s.file.to_string(),
            bank: s.bank,
            program: s.program,
            name: s.name.to_string(),
            family: family(s.family()),
        },
        InstrumentRef::Sampler(s) => SoundView::Sampler(sampler_view(s)),
        InstrumentRef::Sfz(s) => SoundView::Sfz {
            file: s.file.to_string(),
            name: s.name.to_string(),
            kit: s.kit,
        },
        InstrumentRef::Outside(o) => SoundView::Outside(outside_view(o, ports)),
    }
}

/// An outside device as the screen has it: the port's name while it is there.
pub(crate) fn outside_view(
    o: &meloet_model::OutsideRef,
    ports: &[meloet_midi::OutPort],
) -> meloet_protocol::OutsideView {
    let port = ports.iter().find(|p| *p.id == *o.port);
    meloet_protocol::OutsideView {
        port: o.port.to_string(),
        name: port.map_or_else(|| o.name.to_string(), |p| p.name.clone()),
        channel: o.channel,
        early_ms: o.early_ms,
        connected: port.is_some(),
    }
}

/// A sound of the song's audio as the screen has it.
pub(crate) fn sampler_view(s: &meloet_model::SamplerRef) -> SamplerView {
    use meloet_model::{SamplerForm, SliceBy};
    SamplerView {
        id: s.id.0,
        name: s.name.to_string(),
        audio: s.audio.id.0,
        frames: s.frames,
        sample_rate: s.audio.sample_rate,
        channels: s.audio.channels,
        form: match &s.form {
            SamplerForm::Keys(k) => SamplerFormView::Keys(SamplerKeysView {
                start: k.start,
                end: k.end,
                looped: k.looped.map(|(a, b)| [a, b]),
                root: k.root,
                attack_ms: k.attack_ms,
                decay_ms: k.decay_ms,
                sustain: k.sustain,
                release_ms: k.release_ms,
            }),
            SamplerForm::Slices(c) => SamplerFormView::Slices {
                by: match c.by {
                    SliceBy::Onsets => SamplerLayout::Onsets,
                    SliceBy::Beats => SamplerLayout::Beats,
                },
                cuts: c.cuts.to_vec(),
            },
        },
    }
}

pub(crate) fn sound_ref(instrument: &InstrumentRef) -> SoundRef {
    match instrument {
        InstrumentRef::Builtin(b) => SoundRef::Builtin {
            instrument: instruments::kind_of(*b),
        },
        InstrumentRef::Plugin(p) => SoundRef::Plugin {
            key: p.key.to_string(),
        },
        InstrumentRef::Sf2(s) => SoundRef::Sf2 {
            file: s.file.to_string(),
            bank: s.bank,
            program: s.program,
        },
        InstrumentRef::Sampler(s) => SoundRef::Sampler { id: s.id.0 },
        InstrumentRef::Sfz(s) => SoundRef::Sfz {
            file: s.file.to_string(),
        },
        InstrumentRef::Outside(o) => SoundRef::Outside {
            port: o.port.to_string(),
        },
    }
}

pub(crate) fn sound_name(instrument: &InstrumentRef) -> SoundName {
    match instrument {
        InstrumentRef::Builtin(b) => SoundName::Builtin {
            instrument: instruments::kind_of(*b),
        },
        InstrumentRef::Plugin(p) => SoundName::Plugin {
            name: p.name.to_string(),
        },
        InstrumentRef::Sf2(s) => SoundName::Sf2 {
            name: s.name.to_string(),
            file: s.file.to_string(),
        },
        InstrumentRef::Sampler(s) => SoundName::Sampler {
            name: s.name.to_string(),
        },
        InstrumentRef::Sfz(s) => SoundName::Sfz {
            name: s.name.to_string(),
            file: s.file.to_string(),
        },
        InstrumentRef::Outside(o) => SoundName::Outside {
            name: o.name.to_string(),
        },
    }
}

pub(crate) fn effect_ref(kind: EffectKind) -> EffectRef {
    EffectRef::Builtin { effect: kind }
}

/// `plugin`: how the plugin of a slot is, by the number of the slot.
pub(crate) fn slots_view(inserts: &Inserts, plugin: impl Fn(usize) -> PluginState) -> SlotsView {
    let mut view: SlotsView = [const { None }; INSERT_SLOTS];
    for (slot, (to, from)) in view.iter_mut().zip(inserts).enumerate() {
        *to = from.as_ref().map(|i| insert_view(i, plugin(slot)));
    }
    view
}

fn insert_view(insert: &Insert, plugin: PluginState) -> InsertView {
    let effect = match (insert.kind(), insert.plugin_ref()) {
        (Some(kind), _) => InsertEffectView::Builtin {
            effect: effect_kind(kind),
        },
        (None, Some(p)) => InsertEffectView::Plugin(plugin_view(p, plugin)),
        (None, None) => unreachable!("an insert is an effect of meloet or a plugin"),
    };
    InsertView {
        id: insert.id.0,
        effect,
        bypassed: insert.bypassed,
        key: insert.key.map(|k| k.0),
    }
}

/// The exact key of every plugin the song holds, instruments and effects.
pub(crate) fn plugin_keys(doc: &Doc) -> Vec<&str> {
    fn of(inserts: &Inserts) -> impl Iterator<Item = &str> {
        (inserts.iter().flatten())
            .filter_map(Insert::plugin_ref)
            .map(|p| &*p.key)
    }
    let mut keys = Vec::new();
    for t in &doc.tracks {
        if let InstrumentRef::Plugin(p) = &t.instrument {
            keys.push(&*p.key);
        }
        keys.extend(of(&t.channel.inserts));
    }
    for r in &doc.returns {
        keys.extend(of(&r.channel.inserts));
    }
    for f in &doc.folders {
        keys.extend(of(&f.channel.inserts));
    }
    keys.extend(of(&doc.master.inserts));
    keys
}

fn has_sf2(library: &LibraryView, file: &str, bank: u16, program: u8) -> bool {
    library.sf2.iter().any(|f| {
        f.file == file && (f.presets.iter()).any(|p| p.bank == bank && p.program == program)
    })
}

fn has_plugin(library: &LibraryView, key: &str) -> bool {
    (library.plugins.iter()).any(|row| row.formats.iter().any(|f| f.key == key))
}

/// Why a track with `instrument` sounds as the sine wave, as far as the library tells:
/// its SF2 file or its preset is not there, or its plugin is not. `sounds`: the sounds of
/// meloet that can sound on this PC.
pub(crate) fn stand_in(
    instrument: &InstrumentRef,
    library: &LibraryView,
    sounds: &[BuiltinInstrument],
) -> Option<StandIn> {
    match instrument {
        InstrumentRef::Builtin(b) => (!sounds.contains(b)).then_some(StandIn::PackMissing),
        InstrumentRef::Sf2(s) => {
            (!has_sf2(library, &s.file, s.bank, s.program)).then_some(StandIn::Sf2Missing)
        }
        InstrumentRef::Plugin(p) => {
            (!has_plugin(library, &p.key)).then_some(StandIn::PluginMissing)
        }
        // A file of the song that is not found is told of with the song's audio files; a
        // device that is not plugged in, on the track's own name.
        InstrumentRef::Sampler(_) | InstrumentRef::Outside(_) => None,
        InstrumentRef::Sfz(s) => {
            let there = library.sfz.iter().any(|f| *f.file == *s.file);
            (!there).then_some(StandIn::SfzMissing)
        }
    }
}

/// What the song uses and the library does not have: SF2 files by their names first, in the
/// order of the tracks, then plugins, instruments before the effects of the same track, the
/// returns, the folders and the master, then SFZ files. Each once. An SF2 file that is there but lacks a
/// preset the song uses is not one of these: the file is found.
pub(crate) fn missing(doc: &Doc, library: &LibraryView, home: Option<&Path>) -> Vec<MissingView> {
    let mut files: Vec<(String, u32)> = Vec::new();
    let mut sfz: Vec<(String, u32)> = Vec::new();
    let mut plugins: Vec<MissingView> = Vec::new();
    let mut plugin = |p: &PluginRef, role: PluginRole| {
        let known =
            |m: &MissingView| matches!(m, MissingView::Plugin { key, .. } if *key == *p.key);
        if has_plugin(library, &p.key) || plugins.iter().any(known) {
            return;
        }
        plugins.push(MissingView::Plugin {
            key: p.key.to_string(),
            name: p.name.to_string(),
            vendor: p.vendor.to_string(),
            format: format_of(&p.key),
            role,
            shown_path: (!p.path.is_empty()).then(|| shown_path(Path::new(&*p.path), home)),
        });
    };
    let effects = |inserts: &Inserts, plugin: &mut dyn FnMut(&PluginRef, PluginRole)| {
        for p in inserts.iter().flatten().filter_map(Insert::plugin_ref) {
            plugin(p, PluginRole::Effect);
        }
    };
    for t in &doc.tracks {
        match &t.instrument {
            InstrumentRef::Builtin(_) | InstrumentRef::Sampler(_) | InstrumentRef::Outside(_) => {}
            InstrumentRef::Plugin(p) => plugin(p, PluginRole::Instrument),
            InstrumentRef::Sf2(s) if library.sf2.iter().any(|f| *f.file == *s.file) => {}
            InstrumentRef::Sf2(s) => match files.iter_mut().find(|(file, _)| *file == *s.file) {
                Some((_, tracks)) => *tracks += 1,
                None => files.push((s.file.to_string(), 1)),
            },
            InstrumentRef::Sfz(s) if library.sfz.iter().any(|f| *f.file == *s.file) => {}
            InstrumentRef::Sfz(s) => match sfz.iter_mut().find(|(file, _)| *file == *s.file) {
                Some((_, tracks)) => *tracks += 1,
                None => sfz.push((s.file.to_string(), 1)),
            },
        }
        effects(&t.channel.inserts, &mut plugin);
    }
    for r in &doc.returns {
        effects(&r.channel.inserts, &mut plugin);
    }
    for f in &doc.folders {
        effects(&f.channel.inserts, &mut plugin);
    }
    effects(&doc.master.inserts, &mut plugin);
    (files.into_iter())
        .map(|(file, tracks)| MissingView::Sf2 { file, tracks })
        .chain(plugins)
        .chain(
            sfz.into_iter()
                .map(|(file, tracks)| MissingView::Sfz { file, tracks }),
        )
        .collect()
}

#[cfg(test)]
mod tests;
