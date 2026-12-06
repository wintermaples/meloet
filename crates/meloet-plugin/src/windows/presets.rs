use std::fs::{File, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};

use meloet_os::dirs::{documents_dir, program_data_dir, roaming_app_data_dir};

use crate::presets::PresetDirs;

const VST3_PRESETS: &str = "VST3 Presets";
const SURGE: &str = "Surge XT";

/// A new file to write, made as the OS makes files. An error when anything is at `path`.
pub(crate) fn create_shared(path: &Path) -> io::Result<File> {
    OpenOptions::new().write(true).create_new(true).open(path)
}

/// Where VST3 presets are on Windows, as "Preset Locations" of Steinberg's VST3 documentation
/// names them: the person's in `VST3 Presets` of the documents folder (written there), then
/// `VST3 Presets` of roaming app data and of program data. LV2 is not read on Windows: no LV2
/// folders.
pub(crate) fn preset_dirs() -> PresetDirs {
    preset_dirs_in(documents_dir(), roaming_app_data_dir(), program_data_dir())
}

fn preset_dirs_in(
    documents: Option<PathBuf>,
    roaming: Option<PathBuf>,
    every_user: Option<PathBuf>,
) -> PresetDirs {
    let place = |root: PathBuf| Some(root.join(VST3_PRESETS)).filter(|p| p.is_absolute());
    let mut vst3_shared: Vec<PathBuf> = Vec::new();
    for shared in [roaming, every_user]
        .into_iter()
        .flatten()
        .filter_map(place)
    {
        if !vst3_shared.contains(&shared) {
            vst3_shared.push(shared);
        }
    }
    PresetDirs {
        vst3_user: documents.and_then(place),
        vst3_shared,
        lv2_user: None,
        lv2_shared: Vec::new(),
    }
}

/// The folder of a VST3 bundle that holds the library for this processor.
#[cfg(target_arch = "x86_64")]
const LIBRARY_FOLDER: &str = "x86_64-win";
#[cfg(target_arch = "aarch64")]
const LIBRARY_FOLDER: &str = "arm64-win";

/// Surge XT's data, and its folder for the person before its settings may name another, for
/// the plugin at `plugin` (its bundle; empty when not known). The data is the first folder
/// named `SurgeXTData` in the folder of the plugin's library or a folder above it, as Surge XT
/// looks for it (its installer puts one beside the maker's folder, a link to the one in
/// program data), else `Surge XT` in program data; the person's folder is `Surge XT` in the
/// documents folder. What Surge XT itself also follows and this does not: a folder named
/// `SurgeXTUserData` found the same way (seen taken by Surge XT 1.3.4 two folders above its
/// bundle), the `SURGE_DATA_HOME` variable, and the file in local app data that names another
/// folder for the person (`surgeUserDirectoryLocation.xml`).
pub(crate) fn surge(plugin: &Path) -> Option<(PathBuf, PathBuf)> {
    surge_in(plugin, program_data_dir(), documents_dir())
}

fn surge_in(
    plugin: &Path,
    program_data: Option<PathBuf>,
    documents: Option<PathBuf>,
) -> Option<(PathBuf, PathBuf)> {
    let user = documents?.join(SURGE);
    let data = beside(plugin).or_else(|| Some(program_data?.join(SURGE)))?;
    (data.is_absolute() && user.is_absolute()).then_some((data, user))
}

/// The first `SurgeXTData` folder in the folder of the library of the plugin at `plugin`, or
/// in a folder above it.
fn beside(plugin: &Path) -> Option<PathBuf> {
    if !plugin.is_absolute() {
        return None;
    }
    let library = match plugin.is_dir() {
        true => plugin.join("Contents").join(LIBRARY_FOLDER),
        false => plugin.to_path_buf(),
    };
    (library.ancestors())
        .map(|folder| folder.join("SurgeXTData"))
        .find(|data| data.is_dir())
}

#[cfg(test)]
mod tests {
    use std::process::Command;

    use meloet_model::PluginRef;

    use super::*;
    use crate::presets::vst3;

    fn some(path: &str) -> Option<PathBuf> {
        Some(PathBuf::from(path))
    }

    #[test]
    fn vst3_presets_are_in_the_documents_then_roaming_app_data_then_program_data() {
        let dirs = preset_dirs_in(
            some(r"C:\Users\me\OneDrive\Documents"),
            some(r"C:\Users\me\AppData\Roaming"),
            some(r"C:\ProgramData"),
        );
        assert_eq!(
            dirs,
            PresetDirs {
                vst3_user: some(r"C:\Users\me\OneDrive\Documents\VST3 Presets"),
                vst3_shared: vec![
                    PathBuf::from(r"C:\Users\me\AppData\Roaming\VST3 Presets"),
                    PathBuf::from(r"C:\ProgramData\VST3 Presets"),
                ],
                lv2_user: None,
                lv2_shared: Vec::new(),
            }
        );
        let none = preset_dirs_in(None, some("relative"), some(r"C:\ProgramData"));
        assert_eq!(none.vst3_user, None, "nowhere to write");
        assert_eq!(
            none.vst3_shared,
            [PathBuf::from(r"C:\ProgramData\VST3 Presets")]
        );
        let twice = preset_dirs_in(None, some(r"C:\Data"), some(r"C:\Data"));
        assert_eq!(twice.vst3_shared.len(), 1);
    }

    #[test]
    fn surge_xts_data_is_in_program_data_and_the_persons_in_the_documents() {
        let nowhere = Path::new("");
        assert_eq!(
            surge_in(nowhere, some(r"C:\ProgramData"), some(r"D:\Docs")),
            Some((
                PathBuf::from(r"C:\ProgramData\Surge XT"),
                PathBuf::from(r"D:\Docs\Surge XT")
            ))
        );
        assert_eq!(surge_in(nowhere, None, some(r"D:\Docs")), None);
        assert_eq!(surge_in(nowhere, some(r"C:\ProgramData"), None), None);
        assert_eq!(surge_in(nowhere, some("relative"), some(r"D:\Docs")), None);
    }

    /// As Surge XT's installer leaves it: `SurgeXTData` beside the maker's folder of the
    /// bundle. Also beside the bundle, in the bundle, beside a single-file plugin; the nearest
    /// one first.
    #[test]
    fn surge_xts_data_is_the_first_surgextdata_folder_up_from_its_library() {
        let dir = meloet_testkit::temp_dir("surge-data");
        let vendor = dir.join(r"VST3\Surge Synth Team");
        let bundle = vendor.join(r"Surge XT.vst3");
        std::fs::create_dir_all(bundle.join("Contents").join(LIBRARY_FOLDER)).unwrap();
        let data = |at: &Path| {
            surge_in(at, some(r"C:\ProgramData"), some(r"D:\Docs"))
                .unwrap()
                .0
        };
        let program_data = PathBuf::from(r"C:\ProgramData\Surge XT");
        assert_eq!(data(&bundle), program_data);

        let installed = vendor.join("SurgeXTData");
        std::fs::create_dir_all(&installed).unwrap();
        assert_eq!(data(&bundle), installed);
        std::fs::create_dir_all(dir.join("SurgeXTData")).unwrap();
        assert_eq!(data(&bundle), installed, "the nearest");
        let inside = bundle.join(r"Contents\SurgeXTData");
        std::fs::create_dir_all(&inside).unwrap();
        assert_eq!(data(&bundle), inside);
        // A file of that name is no folder.
        let single = dir.join(r"Single\Surge XT.vst3");
        std::fs::create_dir_all(single.parent().unwrap()).unwrap();
        std::fs::write(&single, b"a library").unwrap();
        std::fs::write(single.with_file_name("SurgeXTData"), b"").unwrap();
        assert_eq!(data(&single), dir.join("SurgeXTData"));
        // Not known, or not a whole path.
        assert_eq!(data(Path::new("")), program_data);
        assert_eq!(data(Path::new(r"VST3\Surge XT.vst3")), program_data);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// The folders of this PC, as its session names them.
    #[test]
    fn the_folders_of_this_pc_are_the_ones_windows_names() {
        let dirs = preset_dirs();
        assert_eq!(dirs.vst3_shared.len(), 2, "{dirs:?}");
        let real = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
        if let Some(app_data) = std::env::var_os("APPDATA") {
            let roaming = Path::new(&app_data).join(VST3_PRESETS);
            assert_eq!(real(&dirs.vst3_shared[0]), real(&roaming));
        }
        assert_eq!(
            dirs.vst3_user,
            documents_dir().map(|d| d.join(VST3_PRESETS))
        );
        let both = documents_dir().is_some() && program_data_dir().is_some();
        assert_eq!(surge(Path::new("")).is_some(), both);
    }

    /// A file whose bytes are elsewhere (OneDrive's "online only"; here the older offline
    /// mark) is listed by its name without being read, and read when it is loaded.
    #[test]
    fn a_preset_online_only_is_listed_unread_and_read_when_loaded() {
        let dir = meloet_testkit::temp_dir("presets-online");
        let dirs = PresetDirs {
            vst3_shared: vec![dir.join("shared")],
            ..PresetDirs::default()
        };
        let cid = "5A616D436F6D70000000000000000000";
        let plugin = PluginRef::new(&format!("vst3:{cid}"), "ZamComp", "Damien Zammit", "");
        let folder = dir.join(r"shared\Damien Zammit\ZamComp\Dynamics\Soft");
        std::fs::create_dir_all(&folder).unwrap();
        let away = folder.join("Away.vstpreset");
        std::fs::write(&away, b"not read while listing").unwrap();
        std::fs::write(folder.join("Here.vstpreset"), b"read: not a preset").unwrap();
        let mark = |sign: &str| {
            let out = Command::new("attrib")
                .arg(sign)
                .arg(&away)
                .output()
                .unwrap();
            assert!(out.status.success(), "{out:?}");
        };
        mark("+O");
        let listed = vst3::list(&dirs, &plugin);
        mark("-O");
        assert_eq!(listed.unreadable, 1, "only the file here was read");
        let [preset] = &listed.presets[..] else {
            panic!("{:?}", listed.presets);
        };
        assert_eq!(preset.name, "Away");
        assert_eq!(preset.category.as_deref(), Some("Dynamics/Soft"));
        assert!(preset.factory);
        let loaded = vst3::load(&dirs, &plugin, &preset.id);
        assert!(matches!(loaded, Err(crate::presets::PresetError::Other(_))));
        let _ = std::fs::remove_dir_all(dir);
    }
}
