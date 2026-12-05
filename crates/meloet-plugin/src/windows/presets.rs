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

/// Surge XT's data, and its folder for the person before its settings may name another, where
/// Surge XT's manual says they are on Windows: `Surge XT` in program data and in the documents
/// folder. Not tried with a real Surge XT. What Surge XT itself also follows and this does
/// not: folders named `SurgeXTData` and `SurgeXTUserData` beside its plugin (a portable
/// install), the `SURGE_DATA_HOME` variable, and the file in local app data that names
/// another folder for the person (`surgeUserDirectoryLocation.xml`).
pub(crate) fn surge() -> Option<(PathBuf, PathBuf)> {
    surge_in(program_data_dir(), documents_dir())
}

fn surge_in(
    program_data: Option<PathBuf>,
    documents: Option<PathBuf>,
) -> Option<(PathBuf, PathBuf)> {
    let (data, user) = (program_data?.join(SURGE), documents?.join(SURGE));
    (data.is_absolute() && user.is_absolute()).then_some((data, user))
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
        assert_eq!(
            surge_in(some(r"C:\ProgramData"), some(r"D:\Docs")),
            Some((
                PathBuf::from(r"C:\ProgramData\Surge XT"),
                PathBuf::from(r"D:\Docs\Surge XT")
            ))
        );
        assert_eq!(surge_in(None, some(r"D:\Docs")), None);
        assert_eq!(surge_in(some(r"C:\ProgramData"), None), None);
        assert_eq!(surge_in(some("relative"), some(r"D:\Docs")), None);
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
        assert_eq!(surge().is_some(), both);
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
