use std::fs::{File, OpenOptions};
use std::io;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

use crate::presets::PresetDirs;

/// A new file to write, which others may read but not change (0644). An error when anything
/// is at `path`.
pub(crate) fn create_shared(path: &Path) -> io::Result<File> {
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o644)
        .open(path)
}

/// Where the VST3 SDK and lilv look (`LV2_PATH` as meloet's scan reads it).
pub(crate) fn preset_dirs() -> PresetDirs {
    let home = (std::env::var_os("HOME"))
        .filter(|h| !h.is_empty())
        .map(PathBuf::from)
        .filter(|h| h.is_absolute());
    let mut lv2_shared: Vec<PathBuf> = ["/usr/lib/lv2", "/usr/local/lib/lv2"]
        .map(PathBuf::from)
        .to_vec();
    let lv2_user = home.as_ref().map(|h| h.join(".lv2"));
    if let Some(paths) = std::env::var_os("LV2_PATH") {
        for path in std::env::split_paths(&paths) {
            if path.is_absolute() && !lv2_shared.contains(&path) && Some(&path) != lv2_user.as_ref()
            {
                lv2_shared.push(path);
            }
        }
    }
    PresetDirs {
        vst3_user: home.as_ref().map(|h| h.join(".vst3/presets")),
        vst3_shared: ["/usr/share/vst3/presets", "/usr/local/share/vst3/presets"]
            .map(PathBuf::from)
            .to_vec(),
        lv2_user,
        lv2_shared,
    }
}

/// Surge XT's data, and its folder for the person before its settings may name another, as
/// Surge XT 1.3.4 finds them on Linux (as its sources and sst-plugininfra's say): its data in
/// `$SURGE_DATA_HOME` (or `$PIPELINE_OVERRIDE_DATA_HOME`), else the first folder of
/// `<data home>/Surge XT`, `<data home>/surge-xt`, `/usr/share/surge-xt`; the person's folder
/// in `<documents>/Surge XT` ([`user_data`]). Surge XT's own search beside its binary
/// (`SurgeXTData`) is not followed, so `_plugin` is not read.
pub(crate) fn surge(_plugin: &Path) -> Option<(PathBuf, PathBuf)> {
    let var = |name: &str| {
        std::env::var_os(name)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    let home = var("HOME").unwrap_or_else(|| PathBuf::from("/"));
    let data = var("SURGE_DATA_HOME")
        .or_else(|| var("PIPELINE_OVERRIDE_DATA_HOME"))
        .or_else(|| {
            let share = var("XDG_DATA_HOME").unwrap_or_else(|| home.join(".local/share"));
            [share.join("Surge XT"), share.join("surge-xt")]
                .into_iter()
                .find(|d| d.is_dir())
        })
        .unwrap_or_else(|| PathBuf::from("/usr/share/surge-xt"));
    let config = var("XDG_CONFIG_HOME").unwrap_or_else(|| home.join(".config"));
    let dirs = std::fs::read_to_string(config.join("user-dirs.dirs")).ok();
    Some((data, user_data(&home, dirs.as_deref())))
}

/// Surge XT's own folder for the person, before its settings may name another: in the
/// documents folder of `user-dirs.dirs`, else `~/.Surge XT` or `~/Documents/Surge XT` when
/// there, else in `~/Documents` when that is there, else `~/.Surge XT`.
fn user_data(home: &Path, dirs: Option<&str>) -> PathBuf {
    const NAME: &str = "Surge XT";
    if let Some(docs) = dirs.and_then(|text| documents_of(text, home)) {
        return docs.join(NAME);
    }
    let hidden = home.join(format!(".{NAME}"));
    let documents = home.join("Documents");
    if hidden.is_dir() {
        hidden
    } else if documents.join(NAME).is_dir() || documents.is_dir() {
        documents.join(NAME)
    } else {
        hidden
    }
}

/// `XDG_DOCUMENTS_DIR="…"` of a `user-dirs.dirs` file, `$HOME` at its start replaced.
fn documents_of(text: &str, home: &Path) -> Option<PathBuf> {
    let line = text
        .lines()
        .map(|l| l.trim_start_matches([' ', '\t']))
        .find_map(|l| l.strip_prefix("XDG_DOCUMENTS_DIR"))?;
    let value = line.trim_start_matches([' ', '\t']).strip_prefix('=')?;
    let value = value.trim_start_matches([' ', '\t']).strip_prefix('"')?;
    let value = &value[..value.find('"')?];
    let path = match value.strip_prefix("$HOME") {
        Some(rest) => PathBuf::from(format!("{}{rest}", home.display())),
        None => PathBuf::from(value),
    };
    (!value.is_empty() && path.is_absolute()).then_some(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("k11surge-presets-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn the_persons_folder_is_found_as_surge_xt_finds_it() {
        let home = Path::new("/home/x");
        let text =
            "# c\nXDG_DESKTOP_DIR=\"$HOME/Desktop\"\n  XDG_DOCUMENTS_DIR=\"$HOME/ドキュメント\"\n";
        assert_eq!(
            documents_of(text, home),
            Some(PathBuf::from("/home/x/ドキュメント"))
        );
        assert_eq!(
            user_data(home, Some(text)),
            PathBuf::from("/home/x/ドキュメント/Surge XT")
        );
        assert_eq!(
            documents_of("XDG_DOCUMENTS_DIR=\"/data/docs\"", home),
            Some(PathBuf::from("/data/docs"))
        );
        for bad in [
            "XDG_DOCUMENTS_DIR=docs",
            "XDG_DOCUMENTS_DIR=\"docs\"",
            "XDG_DOCUMENTS_DIR=\"\"",
            "",
        ] {
            assert_eq!(documents_of(bad, home), None, "{bad}");
        }
        let dir = temp("home");
        std::fs::create_dir_all(dir.join("Documents")).unwrap();
        assert_eq!(user_data(&dir, None), dir.join("Documents/Surge XT"));
        std::fs::create_dir_all(dir.join(".Surge XT")).unwrap();
        assert_eq!(user_data(&dir, None), dir.join(".Surge XT"));
    }
}
