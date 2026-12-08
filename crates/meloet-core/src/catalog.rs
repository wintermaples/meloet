//! 「あとから入れたもの」 as the rules know it: the SF2 files that were added, the scanned
//! plugins merged into the rows of the shelf, the format each row uses, and the stars.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::Arc;

use meloet_model::{InstrumentGroup, InstrumentRef, Kept, PluginRef, Sf2Ref, SfzRef};
use meloet_plugin::scan::{BundleRecord, EditorKind};
use meloet_plugin::{
    EffectCategory, HostKind, InstrumentCategory, MergeKey, PluginFormat as Format, PluginInfo,
    PluginKey, PluginKind, PluginRole, ScanCache,
};
use meloet_protocol::{
    EffectRef, LibraryView, PluginEffectCategory, PluginFormat, PluginFormatView,
    PluginInstrumentCategory, PluginKindView, PluginRowView, PluginWindowKind, SFZ_SKIPPED_SHOWN,
    Sf2FileView, Sf2PresetView, SfzView, SoundRef,
};
use meloet_soundfiles::sf2store::{Sf2Info, Sf2Preset};
use meloet_soundfiles::sfzstore::SfzInfo;

use crate::added::family;
use crate::settings::ShelfSettings;

/// One format of a row.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Entry {
    format: Format,
    key: String,
    name: String,
    vendor: String,
    /// In the row's role.
    kind: PluginKind,
    bundle: PathBuf,
    /// What the bundle was scanned in.
    host: HostKind,
    /// meloet can open its window.
    window: bool,
    window_kind: PluginWindowKind,
}

/// One plugin in every format it was found in, VST3 before LV2, in one of the two lists. A
/// plugin of both lists is a row in each.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Row {
    name: String,
    vendor: String,
    role: PluginRole,
    /// Never `Both`.
    kind: PluginKind,
    entries: Vec<Entry>,
}

impl Row {
    fn has(&self, key: &str) -> bool {
        self.entries.iter().any(|e| e.key == key)
    }

    fn is(&self, role: PluginRole, key: &str) -> bool {
        self.role == role && self.has(key)
    }

    /// The format the row uses: the one the person chose, else one the song uses already,
    /// else the first whose window meloet opens, else the first (VST3 before LV2).
    fn used(&self, chosen: &[String], song: &[&str]) -> &Entry {
        let of = |key: &str| self.entries.iter().find(|e| e.key == key);
        (chosen.iter().find_map(|key| of(key)))
            .or_else(|| song.iter().find_map(|key| of(key)))
            .or_else(|| self.entries.iter().find(|e| e.window))
            .unwrap_or(&self.entries[0])
    }
}

/// A plugin of the shelf by one of its keys, as a song takes it in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Found {
    pub plugin: Arc<PluginRef>,
    /// The group whose phrase ▶ plays (spec 3 Y14); `Synth` for an effect.
    pub phrase: InstrumentGroup,
}

#[derive(Debug, Default)]
pub(crate) struct Catalog {
    sf2: Vec<Sf2Info>,
    opened_sf2: Option<String>,
    sfz: Vec<SfzInfo>,
    opened_sfz: Option<String>,
    rows: Vec<Row>,
    shelf: ShelfSettings,
}

fn format_view(format: Format) -> PluginFormat {
    match format {
        Format::Vst3 => PluginFormat::Vst3,
        Format::Lv2 => PluginFormat::Lv2,
    }
}

/// Of a row, whose kind is never `Both`; one would show as its instrument kind.
fn kind_view(kind: PluginKind) -> PluginKindView {
    use EffectCategory as E;
    use InstrumentCategory as I;
    use PluginEffectCategory as PE;
    use PluginInstrumentCategory as PI;
    match kind {
        PluginKind::Instrument(c) | PluginKind::Both { instrument: c, .. } => {
            PluginKindView::Instrument(match c {
                I::Synth => PI::Synth,
                I::Sampler => PI::Sampler,
                I::Drum => PI::Drum,
                I::Keys => PI::Keys,
                I::Other => PI::Other,
            })
        }
        PluginKind::Effect(c) => PluginKindView::Effect(match c {
            E::Eq => PE::Eq,
            E::Dynamics => PE::Dynamics,
            E::Reverb => PE::Reverb,
            E::Delay => PE::Delay,
            E::Modulation => PE::Modulation,
            E::Distortion => PE::Distortion,
            E::Filter => PE::Filter,
            E::Pitch => PE::Pitch,
            E::Spatial => PE::Spatial,
            E::Analysis => PE::Analysis,
            E::Other => PE::Other,
        }),
    }
}

fn is_other(kind: PluginKind) -> bool {
    matches!(
        kind,
        PluginKind::Instrument(InstrumentCategory::Other)
            | PluginKind::Effect(EffectCategory::Other)
    )
}

/// What meloet does with a plugin's window, as the scan found it. One the scan did not load
/// (`Unknown`) is taken as one that opens.
pub(crate) fn window_kind(editor: EditorKind) -> PluginWindowKind {
    match editor {
        EditorKind::X11 | EditorKind::Unknown => PluginWindowKind::Opens,
        EditorKind::Unsupported => PluginWindowKind::NotYet,
        EditorKind::None => PluginWindowKind::None,
    }
}

/// What a loaded plugin says of its window; nothing when it does not know (a VST3 plugin
/// finds it only when its window opens), and then the scan's word stands.
pub(crate) fn loaded_window_kind(editor: EditorKind) -> Option<PluginWindowKind> {
    (editor != EditorKind::Unknown).then(|| window_kind(editor))
}

fn entry(bundle: &BundleRecord, info: &PluginInfo, kind: PluginKind) -> Entry {
    let window_kind = window_kind(info.editor);
    Entry {
        format: info.key.format(),
        key: info.key.to_string(),
        name: info.name.clone(),
        vendor: info.vendor.clone(),
        kind,
        bundle: bundle.path.clone(),
        host: bundle.host,
        window: window_kind == PluginWindowKind::Opens,
        window_kind,
    }
}

impl Catalog {
    pub fn new(shelf: ShelfSettings) -> Catalog {
        Catalog {
            shelf,
            ..Catalog::default()
        }
    }

    pub fn settings(&self) -> &ShelfSettings {
        &self.shelf
    }

    pub fn set_settings(&mut self, shelf: ShelfSettings) {
        self.shelf = shelf;
    }

    // ---- SF2 ----

    /// The files that were there at the start.
    pub fn set_sf2(&mut self, files: Vec<Sf2Info>) {
        self.sf2 = files;
        self.sf2.sort_by(|a, b| a.file.cmp(&b.file));
    }

    /// A file was added, in place of one of the same name: its heading is the unfolded one.
    pub fn sf2_added(&mut self, info: Sf2Info) {
        self.opened_sf2 = Some(info.file.clone());
        self.sf2.retain(|f| f.file != info.file);
        self.sf2.push(info);
        self.sf2.sort_by(|a, b| a.file.cmp(&b.file));
    }

    pub fn sf2_preset(&self, file: &str, bank: u16, program: u8) -> Option<(&Sf2Info, &Sf2Preset)> {
        let info = self.sf2.iter().find(|f| f.file == file)?;
        Some((info, info.preset(bank, program)?))
    }

    /// The preset does not read: it leaves the shelf.
    pub fn sf2_unreadable(&mut self, file: &str, bank: u16, program: u8) {
        for f in self.sf2.iter_mut().filter(|f| f.file == file) {
            f.presets.retain(|p| (p.bank, p.program) != (bank, program));
        }
    }

    /// The names of the added files, in the order of the shelf.
    pub fn sf2_files(&self) -> impl Iterator<Item = &str> {
        self.sf2.iter().map(|f| f.file.as_str())
    }

    /// The file was removed: it leaves the shelf and the stars. Returns whether the stars
    /// changed.
    pub fn sf2_removed(&mut self, file: &str) -> bool {
        self.sf2.retain(|f| f.file != file);
        self.opened_sf2.take_if(|f| f == file);
        let stars = &mut self.shelf.favorite_sounds;
        let before = stars.len();
        stars.retain(|s| !matches!(s, SoundRef::Sf2 { file: f, .. } if f == file));
        stars.len() != before
    }

    // ---- SFZ ----

    pub fn set_sfz(&mut self, files: Vec<SfzInfo>) {
        self.sfz = files;
        self.sfz.sort_by(|a, b| a.file.cmp(&b.file));
    }

    /// A file was added, in place of one of the same name: the heading 「SFZ」 is unfolded.
    pub fn sfz_added(&mut self, info: SfzInfo) {
        self.opened_sfz = Some(info.file.clone());
        self.sfz.retain(|f| f.file != info.file);
        self.sfz.push(info);
        self.sfz.sort_by(|a, b| a.file.cmp(&b.file));
    }

    pub fn sfz(&self, file: &str) -> Option<&SfzInfo> {
        self.sfz.iter().find(|f| f.file == file)
    }

    /// Its samples do not read: it leaves the shelf.
    pub fn sfz_unreadable(&mut self, file: &str) {
        self.sfz.retain(|f| f.file != file);
    }

    /// The names of the added SFZ files, in the order of the shelf.
    pub fn sfz_files(&self) -> impl Iterator<Item = &str> {
        self.sfz.iter().map(|f| f.file.as_str())
    }

    /// The file was removed: as [`Catalog::sf2_removed`].
    pub fn sfz_removed(&mut self, file: &str) -> bool {
        self.sfz.retain(|f| f.file != file);
        self.opened_sfz.take_if(|f| f == file);
        let stars = &mut self.shelf.favorite_sounds;
        let before = stars.len();
        stars.retain(|s| !matches!(s, SoundRef::Sfz { file: f } if f == file));
        stars.len() != before
    }

    // ---- plugins ----

    /// Takes in what the scan knows now: the rows are made anew. A plugin found for this OS
    /// and for Windows (under Wine) with the same key is this OS's only.
    pub fn set_plugins(&mut self, cache: &ScanCache) {
        let native: BTreeSet<&PluginKey> = (cache.plugins())
            .filter(|(bundle, _)| bundle.host.is_native())
            .map(|(_, info)| &info.key)
            .collect();
        let mut merged: BTreeMap<MergeKey, Vec<Entry>> = BTreeMap::new();
        for (bundle, info) in cache.plugins() {
            if !bundle.host.is_native() && native.contains(&info.key) {
                continue;
            }
            for role in PluginRole::ALL {
                let Some(kind) = info.kind.as_role(role) else {
                    continue;
                };
                let entries = merged
                    .entry(MergeKey::new(role, &info.name, &info.vendor))
                    .or_default();
                // The same plugin found in two places is one.
                if !entries.iter().any(|e| e.key == info.key.to_string()) {
                    entries.push(entry(bundle, info, kind));
                }
            }
        }
        let place = |format: Format| Format::PREFERENCE.iter().position(|f| *f == format);
        self.rows = merged
            .into_iter()
            .map(|(merge, mut entries)| {
                entries.sort_by(|a, b| (place(a.format), &a.key).cmp(&(place(b.format), &b.key)));
                let first = &entries[0];
                // Of the kinds the formats say, the first that says something
                // (spec 7 A-16).
                let kind = (entries.iter().map(|e| e.kind))
                    .find(|k| !is_other(*k))
                    .unwrap_or(first.kind);
                Row {
                    name: first.name.clone(),
                    vendor: first.vendor.clone(),
                    role: merge.role,
                    kind,
                    entries,
                }
            })
            .collect();
        self.rows.sort_by(|a, b| {
            (a.name.to_lowercase(), a.vendor.to_lowercase())
                .cmp(&(b.name.to_lowercase(), b.vendor.to_lowercase()))
                .then_with(|| a.entries[0].key.cmp(&b.entries[0].key))
        });
    }

    fn row_of(&self, role: PluginRole, key: &str) -> Option<&Row> {
        self.rows.iter().find(|row| row.is(role, key))
    }

    /// Every plugin by its exact key, with the bundle it is loaded from, what the scan says
    /// of its window and what it sounds in.
    pub fn bundles(&self) -> crate::exporting::KnownPlugins {
        let mut seen = BTreeSet::new();
        (self.rows.iter())
            .flat_map(|row| &row.entries)
            .filter(|e| seen.insert(e.key.as_str()))
            .map(|e| {
                let key = Arc::from(e.key.as_str());
                (key, e.bundle.clone(), e.window_kind, e.host)
            })
            .collect()
    }

    /// The plugin of `key` among the plugins of `role`, as it is put into a song from the
    /// shelf.
    pub fn plugin(&self, key: &str, role: PluginRole) -> Option<Found> {
        let row = self.row_of(role, key)?;
        let e = row.entries.iter().find(|e| e.key == key)?;
        let path = e.bundle.to_string_lossy();
        Some(Found {
            plugin: Arc::new(PluginRef::new(&e.key, &e.name, &e.vendor, &path)),
            phrase: match row.kind {
                PluginKind::Instrument(InstrumentCategory::Drum) => InstrumentGroup::Drums,
                PluginKind::Instrument(InstrumentCategory::Keys) => InstrumentGroup::PianoKeys,
                _ => InstrumentGroup::Synth,
            },
        })
    }

    /// A sound of 「あとから入れたもの」 as a track takes it; `None` when the shelf does not
    /// have it, or it is no instrument. A sound of the song's audio is the song's, not the
    /// catalog's.
    pub fn instrument(&self, sound: &SoundRef) -> Option<(InstrumentRef, InstrumentGroup)> {
        match sound {
            SoundRef::Builtin { .. } | SoundRef::Sampler { .. } | SoundRef::Outside { .. } => None,
            SoundRef::Sf2 {
                file,
                bank,
                program,
            } => {
                let (info, preset) = self.sf2_preset(file, *bank, *program)?;
                let made = InstrumentRef::Sf2(Arc::new(Sf2Ref {
                    file: info.file.as_str().into(),
                    sha256: info.sha256.as_str().into(),
                    bank: preset.bank,
                    program: preset.program,
                    name: preset.name.as_str().into(),
                    kept: Kept::NONE,
                }));
                let group = made.group();
                Some((made, group))
            }
            SoundRef::Plugin { key } => {
                let found = self.plugin(key, PluginRole::Instrument)?;
                Some((InstrumentRef::Plugin(found.plugin), found.phrase))
            }
            SoundRef::Sfz { file } => {
                let info = self.sfz(file)?;
                let made = InstrumentRef::Sfz(Arc::new(SfzRef {
                    file: info.file.as_str().into(),
                    sha256: info.sha256.as_str().into(),
                    name: info.name.as_str().into(),
                    kit: info.kit,
                    kept: Kept::NONE,
                }));
                let group = made.group();
                Some((made, group))
            }
        }
    }

    /// `UsePluginFormat`, in every row that has the key: a plugin of both lists uses the same
    /// format in each. Returns whether the setting changed.
    pub fn use_format(&mut self, key: &str) -> bool {
        let rows: Vec<&Row> = self.rows.iter().filter(|row| row.has(key)).collect();
        let chosen = &mut self.shelf.plugin_formats;
        if rows.is_empty() || chosen.iter().any(|k| k == key) {
            return false;
        }
        chosen.retain(|k| !rows.iter().any(|row| row.has(k)));
        chosen.push(key.to_owned());
        true
    }

    // ---- stars ----

    /// `ToggleFavoriteSound` for an SF2 preset or a plugin. A plugin is starred as a row,
    /// whatever format the row uses. Returns whether the stars changed: what the shelf does
    /// not have gets none.
    pub fn toggle_sound(&mut self, sound: SoundRef) -> bool {
        let there = self.instrument(&sound).is_some();
        let stars = &mut self.shelf.favorite_sounds;
        let before = stars.len();
        match &sound {
            SoundRef::Plugin { key } => {
                let row = (self.rows.iter()).find(|row| row.is(PluginRole::Instrument, key));
                stars.retain(|s| match s {
                    SoundRef::Plugin { key: k } => k != key && !row.is_some_and(|r| r.has(k)),
                    _ => true,
                });
            }
            other => stars.retain(|s| s != other),
        }
        if stars.len() == before && there {
            stars.push(sound);
        }
        stars.len() != before
    }

    /// `ToggleFavoriteEffect`. Returns whether the stars changed.
    pub fn toggle_effect(&mut self, effect: EffectRef) -> bool {
        let there = match &effect {
            EffectRef::Builtin { .. } => true,
            EffectRef::Plugin { key } => self.plugin(key, PluginRole::Effect).is_some(),
        };
        let stars = &mut self.shelf.favorite_effects;
        let before = stars.len();
        match &effect {
            EffectRef::Plugin { key } => {
                let row = (self.rows.iter()).find(|row| row.is(PluginRole::Effect, key));
                stars.retain(|s| match s {
                    EffectRef::Plugin { key: k } => k != key && !row.is_some_and(|r| r.has(k)),
                    EffectRef::Builtin { .. } => true,
                });
            }
            other => stars.retain(|s| s != other),
        }
        if stars.len() == before && there {
            stars.push(effect);
        }
        stars.len() != before
    }

    /// The key the row of `key` among the plugins of `role` uses now; `key` itself when no
    /// row has it.
    fn shown_key(&self, role: PluginRole, key: &str, song: &[&str]) -> String {
        self.row_of(role, key).map_or_else(
            || key.to_owned(),
            |row| row.used(&self.shelf.plugin_formats, song).key.clone(),
        )
    }

    /// The starred SF2 presets and plugins, a plugin by the key its row uses now.
    pub fn favorite_sounds(&self, song: &[&str]) -> Vec<SoundRef> {
        (self.shelf.favorite_sounds.iter())
            .map(|s| match s {
                SoundRef::Plugin { key } => SoundRef::Plugin {
                    key: self.shown_key(PluginRole::Instrument, key, song),
                },
                other => other.clone(),
            })
            .collect()
    }

    pub fn favorite_effects(&self, song: &[&str]) -> Vec<EffectRef> {
        (self.shelf.favorite_effects.iter())
            .map(|e| match e {
                EffectRef::Plugin { key } => EffectRef::Plugin {
                    key: self.shown_key(PluginRole::Effect, key, song),
                },
                other => other.clone(),
            })
            .collect()
    }

    /// `song`: the keys of the plugins the song holds.
    pub fn view(&self, song: &[&str], pack_missing: bool) -> LibraryView {
        LibraryView {
            sf2: (self.sf2.iter())
                .map(|f| Sf2FileView {
                    file: f.file.clone(),
                    presets: (f.presets.iter())
                        .map(|p| Sf2PresetView {
                            bank: p.bank,
                            program: p.program,
                            name: p.name.clone(),
                            family: family(p.family()),
                        })
                        .collect(),
                })
                .collect(),
            plugins: (self.rows.iter())
                .map(|row| PluginRowView {
                    name: row.name.clone(),
                    vendor: row.vendor.clone(),
                    kind: kind_view(row.kind),
                    key: row.used(&self.shelf.plugin_formats, song).key.clone(),
                    formats: (row.entries.iter())
                        .map(|e| PluginFormatView {
                            format: format_view(e.format),
                            key: e.key.clone(),
                        })
                        .collect(),
                })
                .collect(),
            opened_sf2: self.opened_sf2.clone(),
            pack_missing,
            favorites: Default::default(),
            templates: Default::default(),
            sfz: self.sfz.iter().map(sfz_view).collect(),
            opened_sfz: self.opened_sfz.clone(),
            macros: Default::default(),
        }
    }
}

fn sfz_view(f: &SfzInfo) -> SfzView {
    SfzView {
        file: f.file.clone(),
        name: f.name.clone(),
        kit: f.kit,
        regions: f.regions,
        left_out: f.left_out,
        skipped: (f.skipped.iter())
            .take(SFZ_SKIPPED_SHOWN as usize)
            .map(|(name, _)| name.clone())
            .collect(),
        skipped_kinds: f.skipped.len() as u32,
        bytes: f.bytes,
    }
}

#[cfg(test)]
pub(crate) mod tests;
