//! What a scan found, and the file it is remembered in (docs/architecture.md 20-4).
//!
//! A bundle (a `.vst3` or `.lv2` directory) is scanned by one child process, one plugin after
//! another. Its record is kept with the bundle's stamp, and the bundle is scanned again only
//! when the stamp changed. A plugin that stopped the scan is kept in the record too, with the
//! reason, and is skipped until the person asks for it again or the stamp changes; the other
//! plugins of the bundle go on the shelf.

use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde::{Deserialize, Serialize};

use crate::category::PluginKind;
use crate::hostkind::HostKind;
use crate::key::{PluginFormat, PluginKey};

/// One plugin of a bundle, as the shelf needs it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginInfo {
    pub key: PluginKey,
    /// As the plugin says it; never changed here.
    pub name: String,
    pub vendor: String,
    pub version: String,
    pub kind: PluginKind,
    pub editor: EditorKind,
    /// Channels of the main audio input and output. An instrument has 0 inputs. Both 0 when
    /// `editor` is [`EditorKind::Unknown`]: not read.
    pub audio_inputs: u32,
    pub audio_outputs: u32,
}

/// The plugin's own window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EditorKind {
    /// Opens inside an X11 window (VST3 `X11EmbedWindowID`, LV2 `ui:X11UI`).
    X11,
    /// Has a window of a type meloet does not open (Gtk, Qt, an external window).
    Unsupported,
    /// Has no window: the parameter list is all there is.
    None,
    /// Not known: the scan took the plugin from what its bundle says of it (VST3's
    /// `moduleinfo.json`) without loading it, or a loaded VST3 plugin with a controller,
    /// whose view is made only when its window opens.
    Unknown,
}

/// Spec 3 (Y13), the three reasons the dialog 「スキャンで止まったプラグイン」 gives.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum StopReason {
    /// 「読みこむと止まりました」: the scanning process died.
    Crashed,
    /// 「30 秒たっても終わりませんでした」.
    TimedOut,
    /// 「作りがこわれています」: the process answered that the plugin, or the bundle, cannot be
    /// read.
    Broken,
}

/// A scan of one bundle gives up after this long.
pub const SCAN_TIMEOUT_S: u64 = 30;

/// A plugin, or a whole bundle, that a scan stopped at.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoppedEntry {
    /// The plugin's id in its bundle (`PluginKey::id`); `None` is the whole bundle.
    pub id: Option<String>,
    /// What the dialog shows; see [`stopped_name`].
    pub name: String,
    pub reason: StopReason,
}

/// The name a stopped plugin is listed by: what the child said while reading it (`Probing`),
/// else the name a scan before this one read for the same id, else the bundle's file name.
pub fn stopped_name(
    bundle: &Path,
    id: Option<&str>,
    probing: Option<&str>,
    before: Option<&BundleRecord>,
) -> String {
    let earlier = || {
        let id = id?;
        let before = before?;
        before
            .plugins
            .iter()
            .find(|p| p.key.id() == id)
            .map(|p| p.name.clone())
            .or_else(|| {
                before
                    .stopped
                    .iter()
                    .find(|s| s.id.as_deref() == Some(id))
                    .map(|s| s.name.clone())
            })
    };
    probing
        .filter(|n| !n.is_empty())
        .map(str::to_owned)
        .or_else(earlier)
        .unwrap_or_else(|| file_stem(bundle))
}

fn file_stem(bundle: &Path) -> String {
    bundle
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// What tells a changed bundle from an unchanged one: the newest change time of any file in
/// it, and the sizes of its files added up.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BundleStamp {
    /// Nanoseconds since the Unix epoch.
    pub modified_ns: u64,
    pub size: u64,
}

/// A bundle is never this deep; anything deeper is not looked at.
const STAMP_DEPTH: u32 = 8;

impl BundleStamp {
    /// Reads the bundle's files. A bundle that is a link is read where it points; links in
    /// it are not followed. What inside it cannot be read is left out, so that the stamp
    /// stays the same while it stays unreadable; only a bundle that cannot be read itself is
    /// an error.
    pub fn read(bundle: &Path) -> std::io::Result<BundleStamp> {
        let mut stamp = BundleStamp {
            modified_ns: 0,
            size: 0,
        };
        stamp.add(std::fs::metadata(bundle)?, bundle, STAMP_DEPTH);
        Ok(stamp)
    }

    fn add(&mut self, meta: std::fs::Metadata, path: &Path, depth: u32) {
        let modified = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_nanos().min(u128::from(u64::MAX)) as u64);
        self.modified_ns = self.modified_ns.max(modified);
        if meta.is_dir() {
            if depth == 0 {
                return;
            }
            let Ok(entries) = std::fs::read_dir(path) else {
                return;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                if let Ok(meta) = std::fs::symlink_metadata(&path) {
                    self.add(meta, &path, depth - 1);
                }
            }
        } else {
            self.size = self.size.saturating_add(meta.len());
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BundleRecord {
    pub path: PathBuf,
    pub format: PluginFormat,
    pub stamp: BundleStamp,
    /// What went on the shelf. May be empty: a bundle with nothing meloet can use.
    pub plugins: Vec<PluginInfo>,
    pub stopped: Vec<StoppedEntry>,
    /// What it was scanned in, and what its plugins sound in. Left out of the file when
    /// native, so a record of a scan before Wine reads as native.
    #[serde(default, skip_serializing_if = "HostKind::is_native")]
    pub host: HostKind,
}

impl BundleRecord {
    /// The bundle's file name without `.vst3` or `.lv2`: the name of a stopped plugin when
    /// nothing better is known.
    pub fn file_name(&self) -> String {
        file_stem(&self.path)
    }
}

/// A cache of another version is thrown away and every bundle is scanned again. 2: the host
/// reads VST3 and LV2 (version 1 came from a host that could not, and marked them broken).
/// 3: a plugin may be both an instrument and an effect (`PluginKind::Both`).
pub const SCAN_CACHE_VERSION: u32 = 3;
const SCAN_FILE: &str = "scan.json";

/// Everything the last scans found, and what stopped them.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ScanCache {
    pub bundles: Vec<BundleRecord>,
}

#[derive(Serialize, Deserialize)]
struct OnDisk {
    version: u32,
    bundles: Vec<BundleRecord>,
}

impl ScanCache {
    pub fn get(&self, bundle: &Path) -> Option<&BundleRecord> {
        self.bundles.iter().find(|b| b.path == bundle)
    }

    /// Puts the record in place of the one for the same path.
    pub fn put(&mut self, record: BundleRecord) {
        match self.bundles.iter_mut().find(|b| b.path == record.path) {
            Some(old) => *old = record,
            None => self.bundles.push(record),
        }
    }

    pub fn remove(&mut self, bundle: &Path) -> Option<BundleRecord> {
        let at = self.bundles.iter().position(|b| b.path == bundle)?;
        Some(self.bundles.remove(at))
    }

    pub fn plugins(&self) -> impl Iterator<Item = (&BundleRecord, &PluginInfo)> {
        self.bundles
            .iter()
            .flat_map(|b| b.plugins.iter().map(move |p| (b, p)))
    }

    pub fn stopped(&self) -> impl Iterator<Item = (&BundleRecord, &StoppedEntry)> {
        self.bundles
            .iter()
            .flat_map(|b| b.stopped.iter().map(move |s| (b, s)))
    }

    /// Whether a scan was ever written to `dir`. Without one, the scan at start is the first:
    /// it shows its count.
    pub fn is_saved(dir: &Path) -> bool {
        dir.join(SCAN_FILE).exists()
    }

    /// A missing, unreadable or broken file, or one of another version, is an empty cache:
    /// everything is scanned again.
    pub fn load(dir: &Path) -> ScanCache {
        let Ok(text) = std::fs::read_to_string(dir.join(SCAN_FILE)) else {
            return ScanCache::default();
        };
        match serde_json::from_str::<OnDisk>(&text) {
            Ok(disk) if disk.version == SCAN_CACHE_VERSION => ScanCache {
                bundles: disk.bundles,
            },
            _ => ScanCache::default(),
        }
    }

    /// Writes the file whole ([`meloet_os::fs::write_whole`]). A bundle whose path JSON cannot
    /// hold (not UTF-8) is left out of it, and scanned again the next time.
    pub fn save(&self, dir: &Path) -> std::io::Result<()> {
        let bundles = self.bundles.iter().filter(|b| b.path.to_str().is_some());
        let disk = OnDisk {
            version: SCAN_CACHE_VERSION,
            bundles: bundles.cloned().collect(),
        };
        let text = serde_json::to_string(&disk).map_err(std::io::Error::other)?;
        std::fs::create_dir_all(dir)?;
        meloet_os::fs::write_whole(&dir.join(SCAN_FILE), text.as_bytes())
    }
}

/// Where the scan file lives: `plugins` in meloet's cache folder.
pub fn cache_dir() -> Option<PathBuf> {
    Some(meloet_os::dirs::cache_dir()?.join("plugins"))
}

pub use crate::os::places::default_places;

/// The format of a bundle, by the ending of its name.
pub fn bundle_format(path: &Path) -> Option<PluginFormat> {
    match path.extension()?.to_str()? {
        "vst3" => Some(PluginFormat::Vst3),
        "lv2" => Some(PluginFormat::Lv2),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::category::{EffectCategory, InstrumentCategory};

    use meloet_testkit::temp_dir;

    fn surge() -> PluginInfo {
        PluginInfo {
            key: "lv2:https://surge-synthesizer.github.io/lv2/surge-xt"
                .parse()
                .unwrap(),
            name: "Surge XT".into(),
            vendor: "Surge Synth Team".into(),
            version: "1.3.4".into(),
            kind: PluginKind::Instrument(InstrumentCategory::Other),
            editor: EditorKind::X11,
            audio_inputs: 0,
            audio_outputs: 2,
        }
    }

    fn sample() -> ScanCache {
        let zam = PluginInfo {
            key: "vst3:647370206B31732020202020756E7363".parse().unwrap(),
            name: "ZamComp".into(),
            vendor: "Damien Zammit".into(),
            version: "4.2".into(),
            kind: PluginKind::Effect(EffectCategory::Dynamics),
            editor: EditorKind::None,
            audio_inputs: 1,
            audio_outputs: 1,
        };
        let stamp = BundleStamp {
            modified_ns: 1_763_500_000_000_000_000,
            size: 4096,
        };
        ScanCache {
            bundles: vec![
                BundleRecord {
                    path: "/usr/lib/lv2/Surge XT.lv2".into(),
                    format: PluginFormat::Lv2,
                    stamp,
                    plugins: vec![surge()],
                    stopped: vec![],
                    host: HostKind::Native,
                },
                BundleRecord {
                    path: "/usr/lib/vst3/ZamComp.vst3".into(),
                    format: PluginFormat::Vst3,
                    stamp,
                    plugins: vec![zam],
                    stopped: vec![],
                    host: HostKind::Native,
                },
                BundleRecord {
                    path: "/home/me/.vst3/OldChorus.vst3".into(),
                    format: PluginFormat::Vst3,
                    stamp,
                    plugins: vec![],
                    stopped: vec![StoppedEntry {
                        id: None,
                        name: "OldChorus".into(),
                        reason: StopReason::TimedOut,
                    }],
                    host: HostKind::Native,
                },
                BundleRecord {
                    path: "/usr/lib/lv2/lsp-plugins.lv2".into(),
                    format: PluginFormat::Lv2,
                    stamp,
                    plugins: vec![lsp("comp")],
                    stopped: vec![StoppedEntry {
                        id: Some("http://lsp-plug.in/plugins/lv2/gate".into()),
                        name: "LSP Gate".into(),
                        reason: StopReason::Crashed,
                    }],
                    host: HostKind::Native,
                },
                BundleRecord {
                    path: "/usr/lib/vst3/Pianoteq 9.vst3".into(),
                    format: PluginFormat::Vst3,
                    stamp,
                    plugins: vec![pianoteq()],
                    stopped: vec![],
                    host: HostKind::Native,
                },
            ],
        }
    }

    fn pianoteq() -> PluginInfo {
        PluginInfo {
            key: "vst3:565354507439717069616E6F74657120".parse().unwrap(),
            name: "Pianoteq 9".into(),
            vendor: "Modartt".into(),
            version: "9.3.1".into(),
            kind: PluginKind::Both {
                instrument: InstrumentCategory::Other,
                effect: EffectCategory::Other,
            },
            editor: EditorKind::X11,
            audio_inputs: 1,
            audio_outputs: 2,
        }
    }

    fn lsp(what: &str) -> PluginInfo {
        PluginInfo {
            key: PluginKey::lv2(&format!("http://lsp-plug.in/plugins/lv2/{what}")).unwrap(),
            name: format!("LSP {what}"),
            vendor: "LSP".into(),
            version: "1.2".into(),
            kind: PluginKind::Effect(EffectCategory::Dynamics),
            editor: EditorKind::X11,
            audio_inputs: 2,
            audio_outputs: 2,
        }
    }

    #[test]
    fn cache_round_trips_through_its_file() {
        let dir = temp_dir("cache");
        assert_eq!(ScanCache::load(&dir), ScanCache::default());
        let cache = sample();
        cache.save(&dir).unwrap();
        assert_eq!(ScanCache::load(&dir), cache);
        assert!(std::fs::read_dir(&dir).unwrap().flatten().all(|e| {
            meloet_os::fs::is_left_new_file(&e.file_name().to_string_lossy()).is_none()
        }));
        assert_eq!(cache.plugins().count(), 4);
        let stopped: Vec<_> = cache.stopped().collect();
        assert_eq!(stopped.len(), 2);
        assert_eq!(stopped[0].0.file_name(), "OldChorus");
        assert_eq!(stopped[0].1.reason, StopReason::TimedOut);
        assert_eq!(stopped[1].0.file_name(), "lsp-plugins");
        assert_eq!(stopped[1].1.name, "LSP Gate");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_bundle_whose_name_is_not_utf8_is_left_out_of_the_file_and_the_rest_is_saved() {
        use std::os::unix::ffi::OsStrExt;
        let dir = temp_dir("cache-not-utf8");
        let mut cache = sample();
        let odd = std::ffi::OsStr::from_bytes(b"/home/me/.lv2/Odd\xff.lv2");
        cache.put(BundleRecord {
            path: odd.into(),
            ..cache.bundles[0].clone()
        });
        cache.save(&dir).unwrap();
        assert_eq!(ScanCache::load(&dir), sample());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn record_json_shape() {
        let cache = sample();
        let json = serde_json::to_value(&cache.bundles[2]).unwrap();
        assert_eq!(
            json,
            serde_json::json!({
                "path": "/home/me/.vst3/OldChorus.vst3",
                "format": "vst3",
                "stamp": { "modifiedNs": 1_763_500_000_000_000_000u64, "size": 4096 },
                "plugins": [],
                "stopped": [{ "id": null, "name": "OldChorus", "reason": "timedOut" }],
            })
        );
        let json = serde_json::to_value(&cache.bundles[3]).unwrap();
        assert_eq!(
            json["stopped"],
            serde_json::json!([{
                "id": "http://lsp-plug.in/plugins/lv2/gate",
                "name": "LSP Gate",
                "reason": "crashed",
            }])
        );
        assert_eq!(
            json["plugins"][0]["key"],
            "lv2:http://lsp-plug.in/plugins/lv2/comp"
        );
        let back: BundleRecord = serde_json::from_value(json).unwrap();
        assert_eq!(back, cache.bundles[3]);
        let json = serde_json::to_value(surge()).unwrap();
        assert_eq!(
            json,
            serde_json::json!({
                "key": "lv2:https://surge-synthesizer.github.io/lv2/surge-xt",
                "name": "Surge XT",
                "vendor": "Surge Synth Team",
                "version": "1.3.4",
                "kind": { "role": "instrument", "category": "other" },
                "editor": "x11",
                "audioInputs": 0,
                "audioOutputs": 2,
            })
        );
        let json = serde_json::to_value(&cache.bundles[4]).unwrap();
        assert_eq!(
            json["plugins"][0]["kind"],
            serde_json::json!({
                "role": "both",
                "category": { "instrument": "other", "effect": "other" },
            })
        );
        let back: BundleRecord = serde_json::from_value(json).unwrap();
        assert_eq!(back, cache.bundles[4]);
        let described = PluginInfo {
            editor: EditorKind::Unknown,
            audio_inputs: 0,
            audio_outputs: 0,
            ..pianoteq()
        };
        let json = serde_json::to_value(&described).unwrap();
        assert_eq!(json["editor"], "unknown");
        assert_eq!(
            serde_json::from_value::<PluginInfo>(json).unwrap(),
            described
        );
    }

    #[test]
    fn a_broken_file_or_another_version_is_an_empty_cache() {
        let dir = temp_dir("broken");
        std::fs::write(dir.join("scan.json"), "{ not json").unwrap();
        assert_eq!(ScanCache::load(&dir), ScanCache::default());
        std::fs::write(dir.join("scan.json"), r#"{"version":999,"bundles":[]}"#).unwrap();
        assert_eq!(ScanCache::load(&dir), ScanCache::default());
        // A scan from before plugins could be both: Pianoteq was an effect only.
        let old = r#"{"version":2,"bundles":[{"path":"/x.vst3","format":"vst3","stamp":{"modifiedNs":1,"size":1},
            "plugins":[{"key":"vst3:565354507439717069616E6F74657120","name":"Pianoteq 9","vendor":"Modartt",
            "version":"9.3.1","kind":{"role":"effect","category":"other"},"editor":"x11","audioInputs":1,
            "audioOutputs":2}],"stopped":[]}]}"#;
        std::fs::write(dir.join("scan.json"), old).unwrap();
        assert_eq!(ScanCache::load(&dir), ScanCache::default());
        // One record with a key this meloet cannot read spoils the file: scan again.
        let bad = r#"{"version":1,"bundles":[{"path":"/x.lv2","format":"lv2","stamp":{"modifiedNs":1,"size":1},
            "plugins":[{"key":"clap:x","name":"","vendor":"","version":"",
            "kind":{"role":"effect","category":"other"},"editor":"none","audioInputs":2,"audioOutputs":2}],
            "stopped":[]}]}"#;
        std::fs::write(dir.join("scan.json"), bad).unwrap();
        assert_eq!(ScanCache::load(&dir), ScanCache::default());
        // A window kind this meloet does not know spoils the whole file too.
        let later = bad
            .replace(r#""/x.lv2","format":"lv2""#, r#""/x.vst3","format":"vst3""#)
            .replace("clap:x", "vst3:565354507439717069616E6F74657120")
            .replace(
                r#""version":1"#,
                &format!(r#""version":{SCAN_CACHE_VERSION}"#),
            );
        std::fs::write(dir.join("scan.json"), later.replace("none", "sideways")).unwrap();
        assert_eq!(ScanCache::load(&dir), ScanCache::default());
        std::fs::write(dir.join("scan.json"), later.replace("none", "unknown")).unwrap();
        assert_eq!(ScanCache::load(&dir).plugins().count(), 1);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_host_kind_is_written_only_for_wine() {
        let cache = sample();
        let native = serde_json::to_value(&cache.bundles[1]).unwrap();
        assert!(native.get("host").is_none(), "{native}");

        // A record from before there was a host kind reads as native.
        let mut old = native.clone();
        old.as_object_mut().unwrap().remove("host");
        let back: BundleRecord = serde_json::from_value(old).unwrap();
        assert_eq!(back.host, HostKind::Native);
        assert_eq!(back, cache.bundles[1]);

        let wine = BundleRecord {
            path:
                "/home/me/.local/share/meloet/wine/drive_c/Program Files/Common Files/VST3/Zam.vst3"
                    .into(),
            host: HostKind::Wine,
            ..cache.bundles[1].clone()
        };
        let json = serde_json::to_value(&wine).unwrap();
        assert_eq!(json["host"], "wine");
        assert_eq!(serde_json::from_value::<BundleRecord>(json).unwrap(), wine);
        let said_native = serde_json::json!("native");
        assert_eq!(
            serde_json::from_value::<HostKind>(said_native).unwrap(),
            HostKind::Native
        );

        let dir = temp_dir("cache-wine");
        let mut both = sample();
        both.put(wine.clone());
        both.save(&dir).unwrap();
        assert_eq!(ScanCache::load(&dir), both);
        assert_eq!(
            ScanCache::load(&dir).get(&wine.path).unwrap().host,
            HostKind::Wine
        );
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn put_replaces_the_record_of_the_same_bundle() {
        let mut cache = sample();
        let mut again = cache.bundles[2].clone();
        again.stopped.clear();
        cache.put(again.clone());
        assert_eq!(cache.bundles.len(), 5);
        assert_eq!(cache.get(&again.path), Some(&again));
        assert_eq!(cache.stopped().count(), 1);
        assert!(cache.remove(&again.path).is_some());
        assert!(cache.get(&again.path).is_none());
    }

    #[test]
    fn a_stopped_plugin_is_named_by_probing_then_the_scan_before_then_the_file() {
        let cache = sample();
        let lsp_bundle = &cache.bundles[3];
        let path = lsp_bundle.path.as_path();
        let comp = Some("http://lsp-plug.in/plugins/lv2/comp");
        let gate = Some("http://lsp-plug.in/plugins/lv2/gate");
        assert_eq!(
            stopped_name(path, comp, Some("LSP Compressor"), Some(lsp_bundle)),
            "LSP Compressor"
        );
        assert_eq!(stopped_name(path, comp, None, Some(lsp_bundle)), "LSP comp");
        assert_eq!(
            stopped_name(path, gate, Some(""), Some(lsp_bundle)),
            "LSP Gate"
        );
        assert_eq!(stopped_name(path, comp, None, None), "lsp-plugins");
        assert_eq!(
            stopped_name(path, Some("urn:other"), None, Some(lsp_bundle)),
            "lsp-plugins"
        );
        assert_eq!(
            stopped_name(path, None, None, Some(lsp_bundle)),
            "lsp-plugins"
        );
    }

    #[test]
    fn the_stamp_changes_when_a_file_in_the_bundle_changes() {
        let dir = temp_dir("stamp");
        let bundle = dir.join("Thing.vst3");
        std::fs::create_dir_all(bundle.join("Contents/x86_64-linux")).unwrap();
        std::fs::write(bundle.join("Contents/x86_64-linux/Thing.so"), [0u8; 100]).unwrap();
        let first = BundleStamp::read(&bundle).unwrap();
        assert_eq!(first.size, 100);
        assert!(first.modified_ns > 0);
        assert_eq!(BundleStamp::read(&bundle).unwrap(), first);
        std::fs::write(bundle.join("Contents/x86_64-linux/Thing.so"), [0u8; 101]).unwrap();
        assert_ne!(BundleStamp::read(&bundle).unwrap(), first);
        assert!(BundleStamp::read(&dir.join("Missing.vst3")).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Windows' two forms of a VST3: the library inside a bundle folder, and the single file.
    #[test]
    fn the_stamp_follows_the_library_of_either_form_and_moduleinfo() {
        let dir = temp_dir("stamp-forms");
        let bundle = dir.join("Thing.vst3");
        let library = bundle.join("Contents/x86_64-win/Thing.vst3");
        std::fs::create_dir_all(library.parent().unwrap()).unwrap();
        std::fs::write(&library, [0u8; 100]).unwrap();
        let first = BundleStamp::read(&bundle).unwrap();
        std::fs::write(&library, [0u8; 101]).unwrap();
        let grown = BundleStamp::read(&bundle).unwrap();
        assert_ne!(grown, first);
        std::fs::create_dir_all(bundle.join("Contents/Resources")).unwrap();
        std::fs::write(bundle.join("Contents/Resources/moduleinfo.json"), "{}").unwrap();
        assert_ne!(BundleStamp::read(&bundle).unwrap(), grown);

        let single = dir.join("Single.vst3");
        std::fs::write(&single, [0u8; 100]).unwrap();
        let first = BundleStamp::read(&single).unwrap();
        assert_eq!(first.size, 100);
        std::fs::write(&single, [0u8; 101]).unwrap();
        assert_ne!(BundleStamp::read(&single).unwrap(), first);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn bundle_format_is_read_from_the_ending() {
        assert_eq!(
            bundle_format(Path::new("/usr/lib/vst3/Surge XT.vst3")),
            Some(PluginFormat::Vst3)
        );
        assert_eq!(
            bundle_format(Path::new("/usr/lib/lv2/ZamComp.lv2")),
            Some(PluginFormat::Lv2)
        );
        assert_eq!(
            bundle_format(Path::new("/usr/lib/clap/Surge XT.clap")),
            None
        );
        assert_eq!(bundle_format(Path::new("/usr/lib/lv2")), None);
    }
}
