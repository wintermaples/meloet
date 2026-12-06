//! Surge XT's patch files as presets: the factory and third-party patches, and the
//! person's own. All of these read and write files: call them on the blocking pool.
//!
//! A patch's category is its folder (Surge XT's browser shows folders, not the category the
//! patch names inside). Ids are `surge:factory/<path>`, `surge:3rdparty/<path>` and
//! `surge:user/<path>`, the path of the `.fxp` file under its root.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::RwLock;

use meloet_model::PluginRef;

use super::{Format, format_of, fxp, patch, state};
use crate::presets::{Preset, PresetError};

/// The largest patch file read.
const MOST_FILE: u64 = 32 << 20;
/// Files a listing looks at, at most, and folders it goes into.
const MOST_FILES: usize = 100_000;
const MOST_DEPTH: usize = 8;
/// Characters of a patch name or of one folder of a category.
const MOST_NAME: usize = 64;
const PREFIX: &str = "surge:";
const THIRD_PARTY: &str = "3rd party";

/// Where the patches are.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Roots {
    /// `patches_factory` of Surge XT's data.
    pub factory: PathBuf,
    /// `patches_3rdparty` of Surge XT's data.
    pub third_party: PathBuf,
    /// The person's patches (`Patches` of Surge XT's user folder).
    pub user: PathBuf,
}

impl Roots {
    /// As Surge XT finds them: its data and its folder for the person where this OS has them
    /// (`crate::os::presets::surge`); the person's patches in `Patches` of the folder
    /// `userDataPath` of Surge XT's own settings in that folder, else of that folder. `None`:
    /// where they are is not known on this OS. For a plugin whose bundle is not known.
    pub fn from_env() -> Option<Roots> {
        Roots::for_plugin(Path::new(""))
    }

    /// As [`Roots::from_env`], for the plugin whose bundle is at `plugin` (empty when not
    /// known): where Surge XT looks for its data beside its library, this one's.
    pub fn for_plugin(plugin: &Path) -> Option<Roots> {
        let (data, default) = crate::os::presets::surge(plugin)?;
        let settings = std::fs::read_to_string(default.join("SurgeXTUserDefaults.xml")).ok();
        let user = settings
            .as_deref()
            .and_then(user_data_path)
            .unwrap_or(default);
        Some(Roots {
            factory: data.join("patches_factory"),
            third_party: data.join("patches_3rdparty"),
            user: user.join("Patches"),
        })
    }
}

/// The folder `<default key="userDataPath" value="…" type="1"/>` of Surge XT's settings
/// (`<defaults version="1">`) names.
fn user_data_path(text: &str) -> Option<PathBuf> {
    let root = super::xml::parse(text).ok()?;
    if root.name(text) != "defaults" || root.value(text, "version").as_deref() != Some("1") {
        return None;
    }
    let entry = (root.children.iter()).find(|e| {
        e.name(text) == "default" && e.value(text, "key").as_deref() == Some("userDataPath")
    })?;
    if entry.value(text, "type").as_deref() != Some("1") {
        return None;
    }
    let path = PathBuf::from(&*entry.value(text, "value")?);
    path.is_absolute().then_some(path)
}

/// Roots that tests put in place of [`Roots::from_env`] for the whole process.
static ROOTS: RwLock<Option<Roots>> = RwLock::new(None);

/// Puts `roots` in place of the ones Surge XT would use (`None`: those again). For tests,
/// which must not touch the person's folders.
pub fn set_roots(roots: Option<Roots>) {
    *ROOTS.write().unwrap_or_else(|e| e.into_inner()) = roots;
}

fn roots(plugin: &PluginRef) -> Option<Roots> {
    (ROOTS.read().unwrap_or_else(|e| e.into_inner()).clone())
        .or_else(|| Roots::for_plugin(Path::new(&*plugin.path)))
}

/// The patches Surge XT would list, ids starting with `surge:`; none where they are is not
/// known. `None`: the plugin is not Surge XT.
pub fn list(plugin: &PluginRef) -> Option<Vec<Preset>> {
    match roots(plugin) {
        Some(roots) => list_in(&roots, plugin),
        None => format_of(plugin).ok().map(|_| Vec::new()),
    }
}

/// The state to put into the plugin to load the patch `id`: `state` is the plugin's state
/// now (meloet's container of its format), which the answer keeps but for the patch.
pub fn load(plugin: &PluginRef, id: &str, state: &[u8]) -> Result<Vec<u8>, PresetError> {
    let roots = roots(plugin).ok_or(PresetError::NoSuch)?;
    load_in(&roots, plugin, id, state)
}

/// Writes the patch inside `state` as a patch of the person, named `name` in the folder
/// `category` (`None`: Surge XT's folder for patches without one). An existing file only
/// with `overwrite`.
pub fn save(
    plugin: &PluginRef,
    state: &[u8],
    name: &str,
    category: Option<&str>,
    overwrite: bool,
) -> Result<Saved, PresetError> {
    let roots = roots(plugin).ok_or_else(|| {
        PresetError::Other("where Surge XT keeps the person's patches is not known here".into())
    })?;
    save_in(&roots, plugin, state, name, category, overwrite)
}

/// A patch written.
#[derive(Debug)]
pub struct Saved {
    pub preset: Preset,
    pub path: PathBuf,
    pub overwrote: bool,
    /// Characters of the name or the category that are not in the file's name.
    pub replaced: Vec<char>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Root {
    Factory,
    ThirdParty,
    User,
}

impl Root {
    const ALL: [Root; 3] = [Root::Factory, Root::ThirdParty, Root::User];

    fn tag(self) -> &'static str {
        match self {
            Root::Factory => "factory",
            Root::ThirdParty => "3rdparty",
            Root::User => "user",
        }
    }

    fn path(self, roots: &Roots) -> &Path {
        match self {
            Root::Factory => &roots.factory,
            Root::ThirdParty => &roots.third_party,
            Root::User => &roots.user,
        }
    }
}

fn is_fxp(name: &str) -> bool {
    name.len() > 4
        && (name.get(name.len() - 4..)).is_some_and(|end| end.eq_ignore_ascii_case(".fxp"))
}

pub fn list_in(roots: &Roots, plugin: &PluginRef) -> Option<Vec<Preset>> {
    format_of(plugin).ok()?;
    let mut found = Vec::new();
    for root in Root::ALL {
        let mut files = Vec::new();
        walk(root.path(roots), "", 0, &mut files);
        // Folder by folder, as paths are ordered.
        files.sort_by(|a, b| a.split('/').cmp(b.split('/')));
        for text in files {
            let (folder, name) = match text.rsplit_once('/') {
                Some((folder, name)) => (Some(folder), name),
                // Surge XT takes no loose files in its own folders.
                None if root != Root::User => continue,
                None => (None, text.as_str()),
            };
            let category = match root {
                Root::ThirdParty => folder.map(|f| format!("{THIRD_PARTY}/{f}")),
                _ => folder.map(str::to_owned),
            };
            found.push(Preset {
                id: format!("{PREFIX}{}/{text}", root.tag()),
                name: name[..name.len() - 4].to_owned(),
                category,
                factory: root != Root::User,
            });
        }
    }
    Some(found)
}

/// The `.fxp` files under `dir` (not following links), as paths under the root with `/`
/// between the folders on every OS.
fn walk(dir: &Path, rel: &str, depth: usize, out: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        if out.len() >= MOST_FILES {
            return;
        }
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        let name = entry.file_name();
        let Some(text) = name.to_str() else { continue };
        if text.starts_with('.') {
            continue;
        }
        let path = match rel {
            "" => text.to_owned(),
            _ => format!("{rel}/{text}"),
        };
        if kind.is_dir() && depth < MOST_DEPTH {
            walk(&entry.path(), &path, depth + 1, out);
        } else if kind.is_file() && is_fxp(text) {
            out.push(path);
        }
    }
}

/// The file of a patch id, inside its root (no links out of it), or why not.
fn file_of(roots: &Roots, id: &str) -> Result<(Root, PathBuf), PresetError> {
    let rest = id.strip_prefix(PREFIX).ok_or(PresetError::NoSuch)?;
    let (tag, text) = rest.split_once('/').ok_or(PresetError::NoSuch)?;
    let root = (Root::ALL.into_iter())
        .find(|r| r.tag() == tag)
        .ok_or(PresetError::NoSuch)?;
    let rel = Path::new(text);
    // `Path` passes over "." and doubled separators: the text itself must have none, nor a
    // separator of this OS other than `/`.
    let plain = text
        .split('/')
        .all(|c| !c.is_empty() && c != "." && c != ".." && !c.contains(std::path::is_separator));
    if !plain || text.contains('\0') || !is_fxp(text) {
        return Err(PresetError::NoSuch);
    }
    let base = root.path(roots);
    let (Ok(base), Ok(file)) = (base.canonicalize(), base.join(rel).canonicalize()) else {
        return Err(PresetError::NoSuch);
    };
    if !file.starts_with(&base) || !file.is_file() {
        return Err(PresetError::NoSuch);
    }
    Ok((root, file))
}

pub fn load_in(
    roots: &Roots,
    plugin: &PluginRef,
    id: &str,
    state: &[u8],
) -> Result<Vec<u8>, PresetError> {
    let format = format_of(plugin).map_err(PresetError::Other)?;
    let (_, file) = file_of(roots, id)?;
    let other = |e: String| PresetError::Other(format!("{}: {e}", file.display()));
    let size = std::fs::metadata(&file)
        .map_err(|e| other(e.to_string()))?
        .len();
    if size > MOST_FILE {
        return Err(other("too large for a patch".into()));
    }
    let bytes = std::fs::read(&file).map_err(|e| other(e.to_string()))?;
    let chunk = fxp::chunk_of(&bytes).map_err(other)?;
    // Surge XT reads its old patches whose XML is not UTF-8 as they are; only their shape is
    // checked here.
    let xml = String::from_utf8_lossy(super::chunk::parse(chunk).map_err(other)?.xml);
    patch::Patch::parse(&xml).map_err(other)?;
    state::with_chunk(format, state, chunk).map_err(PresetError::Other)
}

/// A name of a file or a folder the person may give: no separators, no control
/// characters, not hidden.
fn name_ok(what: &str, name: &str) -> Result<(), PresetError> {
    let count = name.chars().count();
    if count == 0
        || count > MOST_NAME
        || name.trim() != name
        || name.starts_with('.')
        || name.contains(['/', '\\'])
        || name.chars().any(char::is_control)
    {
        return Err(PresetError::Other(format!(
            "a {what} is 1 to {MOST_NAME} characters with no \"/\", \"\\\" or control \
             characters, no spaces at its ends, and does not start with \".\""
        )));
    }
    Ok(())
}

/// `name` (passed by [`name_ok`]) as a part of a file's path here: what a file name cannot
/// hold becomes `_` (on Windows `<>:"|?*`); a folder loses the dots at its end that Windows
/// takes off. The characters not in the result are added to `replaced`.
fn on_disk(name: &str, folder: bool, replaced: &mut Vec<char>) -> String {
    let mut not_in = |c: char| {
        if !replaced.contains(&c) {
            replaced.push(c);
        }
    };
    let mut text: String = (name.chars())
        .map(|c| match meloet_os::fs::may_hold(c) {
            true => c,
            false => {
                not_in(c);
                '_'
            }
        })
        .collect();
    if folder {
        let kept = text
            .trim_end_matches(|c| !meloet_os::fs::may_end_with(c))
            .len();
        text.drain(kept..).for_each(not_in);
    }
    text
}

pub fn save_in(
    roots: &Roots,
    plugin: &PluginRef,
    state: &[u8],
    name: &str,
    category: Option<&str>,
    overwrite: bool,
) -> Result<Saved, PresetError> {
    let format = format_of(plugin).map_err(PresetError::Other)?;
    let name = match name.len() > 4 && is_fxp(name) {
        true => &name[..name.len() - 4],
        false => name,
    };
    name_ok("patch name", name)?;
    let folders: Vec<&str> = match category {
        Some(c) => c.split('/').collect(),
        None => Vec::new(),
    };
    if folders.len() > MOST_DEPTH {
        return Err(PresetError::Other(format!(
            "a category is at most {MOST_DEPTH} folders"
        )));
    }
    for folder in &folders {
        name_ok("folder of a category", folder)?;
    }
    let bytes = patch_file(format, state, name)?;
    let mut replaced = Vec::new();
    let folders: Vec<String> = (folders.iter())
        .map(|f| on_disk(f, true, &mut replaced))
        .collect();
    let name = &on_disk(name, false, &mut replaced);
    let other = |e: std::io::Error| PresetError::Other(format!("the patch was not saved ({e})"));
    let leads_out =
        || PresetError::Other("that folder leads out of the folder of the person's patches".into());
    std::fs::create_dir_all(&roots.user).map_err(other)?;
    // One part at a time, so that nothing is made on the other side of a link.
    let mut folder = roots.user.clone();
    for part in &folders {
        folder.push(part);
        match std::fs::symlink_metadata(&folder) {
            Ok(meta) if meta.file_type().is_symlink() => return Err(leads_out()),
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                std::fs::create_dir(&folder).map_err(other)?;
            }
            Err(e) => return Err(other(e)),
        }
    }
    let base = roots.user.canonicalize().map_err(other)?;
    if !folder.canonicalize().map_err(other)?.starts_with(&base) {
        return Err(leads_out());
    }
    let file = folder.join(format!("{name}.fxp"));
    let overwrote = match std::fs::symlink_metadata(&file) {
        Ok(meta) if !meta.is_file() => {
            return Err(PresetError::Other(format!(
                "{} is there and is not a file",
                file.display()
            )));
        }
        Ok(_) if !overwrite => return Err(PresetError::Exists(file)),
        Ok(_) => true,
        Err(_) => false,
    };
    write_new(&folder, &file, &bytes, overwrite).map_err(|e| match e.kind() {
        std::io::ErrorKind::AlreadyExists => PresetError::Exists(file.clone()),
        _ => other(e),
    })?;
    let rel: Vec<&str> = folders
        .iter()
        .map(String::as_str)
        .chain([&**name])
        .collect();
    Ok(Saved {
        preset: Preset {
            id: format!("{PREFIX}{}/{}.fxp", Root::User.tag(), rel.join("/")),
            name: name.to_owned(),
            category: category.map(|_| folders.join("/")),
            factory: false,
        },
        path: file,
        overwrote,
        replaced,
    })
}

/// The `.fxp` file of the patch in `state`, named `name` inside too.
fn patch_file(format: Format, state: &[u8], name: &str) -> Result<Vec<u8>, PresetError> {
    let bytes = state::chunk_of(format, state).map_err(PresetError::Other)?;
    let chunk = super::chunk::parse(&bytes).map_err(PresetError::Other)?;
    let text = chunk.text().map_err(PresetError::Other)?;
    let xml = patch::set_name(text, name).map_err(PresetError::Other)?;
    let new = super::chunk::with_xml(&chunk, &xml).map_err(PresetError::Other)?;
    fxp::file_of(&new, name).map_err(PresetError::Other)
}

/// Writes `bytes` to a new file beside `file`, then puts it in `file`'s place: over it with
/// `overwrite`, else only when `file` is not there.
fn write_new(folder: &Path, file: &Path, bytes: &[u8], overwrite: bool) -> std::io::Result<()> {
    let temp = folder.join(format!(
        ".meloet-{}-{}.fxp.part",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos())
    ));
    let written = (|| {
        let mut out = crate::os::presets::create_shared(&temp)?;
        out.write_all(bytes)?;
        out.sync_all()?;
        match overwrite {
            true => std::fs::rename(&temp, file),
            false => std::fs::hard_link(&temp, file),
        }
    })();
    if written.is_err() || !overwrite {
        let _ = std::fs::remove_file(&temp);
    }
    written?;
    meloet_os::fs::sync_dir(folder)
}

#[cfg(test)]
mod tests {
    use super::super::chunk::tests::made;
    use super::super::state::tests::{lv2_state, vst3_state};
    use super::*;

    fn surge(format: &str) -> PluginRef {
        let key = match format {
            "vst3" => super::super::VST3_KEY.to_owned(),
            _ => format!("lv2:{}", super::super::LV2_URI),
        };
        PluginRef::new(&key, "Surge XT", "Surge Synth Team", "")
    }

    fn temp(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("k11surge-presets-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    const XML: &str = "<?xml version=\"1.0\" ?><patch revision=\"24\"><meta name=\"Init Saw\" \
        category=\"Templates\" /><parameters><a_pitch type=\"2\" value=\"0.0\" /></parameters></patch>";

    fn roots(dir: &Path) -> Roots {
        let roots = Roots {
            factory: dir.join("factory"),
            third_party: dir.join("third"),
            user: dir.join("user/Surge XT/Patches"),
        };
        for (at, xml) in [
            (
                "factory/Leads/Sine Lead.fxp",
                "<patch><meta name=\"Sinlead\"/><parameters/></patch>",
            ),
            ("factory/Loose.fxp", XML),
            ("factory/Leads/Notes.txt", XML),
            ("third/Vospi/Plucks/Popcorn.FXP", XML),
            ("factory/Pads/.hidden.fxp", XML),
        ] {
            let path = dir.join(at);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, fxp::file_of(&made(xml, true), "x").unwrap()).unwrap();
        }
        std::fs::write(dir.join("factory/Leads/Broken.fxp"), b"CcnK....").unwrap();
        std::fs::write(
            dir.join("outside.fxp"),
            fxp::file_of(&made(XML, false), "x").unwrap(),
        )
        .unwrap();
        #[cfg(target_os = "linux")]
        {
            let (outside, link) = (dir.join("outside.fxp"), dir.join("factory/Leads/Link.fxp"));
            std::os::unix::fs::symlink(outside, link).unwrap();
            std::os::unix::fs::symlink(dir, dir.join("factory/Loop")).unwrap();
        }
        roots
    }

    #[test]
    fn patches_are_listed_by_their_folders() {
        let dir = temp("list");
        let roots = roots(&dir);
        let list = list_in(&roots, &surge("vst3")).unwrap();
        let ids: Vec<&str> = list.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(
            ids,
            [
                "surge:factory/Leads/Broken.fxp",
                "surge:factory/Leads/Sine Lead.fxp",
                "surge:3rdparty/Vospi/Plucks/Popcorn.FXP",
            ]
        );
        assert_eq!(list[1].name, "Sine Lead");
        assert_eq!(list[1].category.as_deref(), Some("Leads"));
        assert!(list[1].factory);
        assert_eq!(list[2].category.as_deref(), Some("3rd party/Vospi/Plucks"));
        let fake = PluginRef::new("lv2:urn:meloet:fake:sine", "Sine", "meloet", "");
        assert_eq!(list_in(&roots, &fake), None);
    }

    #[test]
    fn a_patch_is_loaded_into_the_state_of_either_format() {
        let dir = temp("load");
        let roots = roots(&dir);
        let now = made(XML, false);
        for (format, state) in [("vst3", vst3_state(&now)), ("lv2", lv2_state(&now, 1))] {
            let plugin = surge(format);
            let id = "surge:factory/Leads/Sine Lead.fxp";
            let put = load_in(&roots, &plugin, id, &state).unwrap();
            let f = Format::of_key(&plugin.key).unwrap();
            let chunk = state::chunk_of(f, &put).unwrap();
            assert!(
                super::super::chunk::parse(&chunk)
                    .unwrap()
                    .text()
                    .unwrap()
                    .contains("Sinlead")
            );
            assert_eq!(
                chunk.len(),
                made("<patch><meta name=\"Sinlead\"/><parameters/></patch>", true).len()
            );
            for bad in [
                "surge:factory/Leads/Nope.fxp",
                "surge:factory/../outside.fxp",
                "surge:factory/Leads/Link.fxp",
                "surge:factory/Loop/outside.fxp",
                "surge:factory//Leads/Sine Lead.fxp",
                "surge:factory/Leads/Notes.txt",
                "surge:other/Leads/Sine Lead.fxp",
                "factory/Leads/Sine Lead.fxp",
                "surge:factory/",
                "surge:factory/Leads/./Sine Lead.fxp",
                r"surge:factory/Leads\Sine Lead.fxp",
                r"surge:factory/..\outside.fxp",
            ] {
                assert_eq!(
                    load_in(&roots, &plugin, bad, &state),
                    Err(PresetError::NoSuch),
                    "{bad}"
                );
            }
            let broken = load_in(&roots, &plugin, "surge:factory/Leads/Broken.fxp", &state);
            assert!(matches!(broken, Err(PresetError::Other(_))), "{broken:?}");
        }
    }

    #[test]
    fn a_patch_is_saved_as_the_persons_and_loads_back() {
        let dir = temp("save");
        let roots = roots(&dir);
        let plugin = surge("lv2");
        let state = lv2_state(&made(XML, true), 0);
        let saved = save_in(
            &roots,
            &plugin,
            &state,
            "My Vibrato",
            Some("Leads/Mine"),
            false,
        )
        .unwrap();
        assert_eq!(saved.preset.id, "surge:user/Leads/Mine/My Vibrato.fxp");
        let file = roots.user.join("Leads").join("Mine").join("My Vibrato.fxp");
        assert!(file.is_file());
        assert_eq!(saved.path, file);
        assert!(!saved.overwrote);
        let loose = save_in(&roots, &plugin, &state, "Loose.fxp", None, false).unwrap();
        assert_eq!(loose.preset.id, "surge:user/Loose.fxp");
        assert_eq!(loose.preset.category, None);
        assert_eq!(loose.path, roots.user.join("Loose.fxp"));
        assert!(!loose.overwrote);
        let again = save_in(
            &roots,
            &plugin,
            &state,
            "My Vibrato",
            Some("Leads/Mine"),
            false,
        );
        assert!(matches!(again, Err(PresetError::Exists(_))), "{again:?}");
        let over = save_in(
            &roots,
            &plugin,
            &state,
            "My Vibrato",
            Some("Leads/Mine"),
            true,
        )
        .unwrap();
        assert_eq!(over.path, file);
        assert!(over.overwrote);
        // With overwrite, a file that was not there is written new.
        let first = save_in(&roots, &plugin, &state, "Fresh", None, true).unwrap();
        assert!(!first.overwrote);
        std::fs::remove_file(&first.path).unwrap();
        let listed = list_in(&roots, &plugin).unwrap();
        let mine: Vec<&Preset> = listed.iter().filter(|p| !p.factory).collect();
        assert_eq!(mine.len(), 2);
        assert_eq!(mine[0].category.as_deref(), Some("Leads/Mine"));
        let put = load_in(&roots, &plugin, &saved.preset.id, &state).unwrap();
        let back = state::chunk_of(Format::Lv2, &put).unwrap();
        let xml = super::super::chunk::parse(&back)
            .unwrap()
            .text()
            .unwrap()
            .to_owned();
        assert_eq!(xml, XML.replace("Init Saw", "My Vibrato"));
        // No file is left half-written beside them.
        let names: Vec<_> = std::fs::read_dir(roots.user.join("Leads/Mine"))
            .unwrap()
            .flatten()
            .map(|e| e.file_name())
            .collect();
        assert_eq!(names.len(), 1, "{names:?}");
        for (name, category) in [
            ("a/b", None),
            ("", None),
            (".hidden", None),
            (" x", None),
            ("x\n", None),
            ("ok", Some("..")),
            ("ok", Some("a//b")),
            ("ok", Some("/abs")),
        ] {
            let refused = save_in(&roots, &plugin, &state, name, category, false);
            assert!(
                matches!(refused, Err(PresetError::Other(_))),
                "{name:?} {category:?}"
            );
        }
        // A folder that leads out through a link.
        #[cfg(target_os = "linux")]
        {
            std::os::unix::fs::symlink(&dir, roots.user.join("Out")).unwrap();
            let out = save_in(&roots, &plugin, &state, "x", Some("Out"), false);
            assert!(matches!(out, Err(PresetError::Other(_))), "{out:?}");
            // Nothing is made on the other side of the link either.
            let out = save_in(&roots, &plugin, &state, "x", Some("Out/New"), false);
            assert!(matches!(out, Err(PresetError::Other(_))), "{out:?}");
            assert!(!dir.join("New").exists());
        }
    }

    /// Characters Windows refuses in a file name are `_` in the file's name there (the patch
    /// keeps its name inside); Linux keeps them.
    #[test]
    fn a_patch_name_windows_refuses_is_saved_with_underscores_there() {
        let dir = temp("refused");
        let roots = roots(&dir);
        let plugin = surge("vst3");
        let state = vst3_state(&made(XML, true));
        let saved = save_in(
            &roots,
            &plugin,
            &state,
            "Lead \"Bright\" | 2",
            Some("Pads: Wide."),
            false,
        )
        .unwrap();
        #[cfg(target_os = "linux")]
        let (file, folder, replaced) = ("Lead \"Bright\" | 2", "Pads: Wide.", vec![]);
        #[cfg(windows)]
        let (file, folder, replaced) =
            ("Lead _Bright_ _ 2", "Pads_ Wide", vec![':', '.', '"', '|']);
        assert_eq!(saved.replaced, replaced);
        assert_eq!(
            saved.path,
            roots.user.join(folder).join(format!("{file}.fxp"))
        );
        assert!(saved.path.is_file());
        assert_eq!(saved.preset.id, format!("surge:user/{folder}/{file}.fxp"));
        assert_eq!(saved.preset.name, file);
        assert_eq!(saved.preset.category.as_deref(), Some(folder));
        let listed = list_in(&roots, &plugin).unwrap();
        let mine: Vec<&Preset> = listed.iter().filter(|p| !p.factory).collect();
        assert_eq!(mine.len(), 1);
        assert_eq!(mine[0].id, saved.preset.id);
        let put = load_in(&roots, &plugin, &saved.preset.id, &state).unwrap();
        let back = state::chunk_of(Format::Vst3, &put).unwrap();
        let back = super::super::chunk::parse(&back).unwrap();
        assert!(back.text().unwrap().contains("Lead &quot;Bright&quot; | 2"));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Surge XT's own patches of this PC: listed fast, and every one is read.
    /// `cargo test -p meloet-plugin --lib real_factory -- --ignored --nocapture`
    #[test]
    #[ignore = "needs Surge XT's patches where it puts them on this OS"]
    fn real_factory_patches_list_fast_and_all_read() {
        let dir = temp("real");
        let roots = Roots {
            user: dir.join("Patches"),
            ..Roots::from_env().expect("Surge XT's folders on this OS")
        };
        let plugin = surge("vst3");
        let started = std::time::Instant::now();
        let list = list_in(&roots, &plugin).unwrap();
        let listed = started.elapsed();
        let (factory, third) = list.iter().fold((0, 0), |(f, t), p| {
            match p.id.starts_with("surge:factory/") {
                true => (f + 1, t),
                false => (f, t + 1),
            }
        });
        eprintln!(
            "{} patches ({factory} factory, {third} third-party) listed in {listed:?}",
            list.len()
        );
        let state = vst3_state(&made(XML, false));
        let started = std::time::Instant::now();
        let mut revisions = std::collections::BTreeMap::new();
        for p in &list {
            let put = load_in(&roots, &plugin, &p.id, &state)
                .unwrap_or_else(|e| panic!("{}: {e:?}", p.id));
            let chunk = state::chunk_of(Format::Vst3, &put).unwrap();
            let xml = String::from_utf8_lossy(super::super::chunk::parse(&chunk).unwrap().xml)
                .into_owned();
            let patch = patch::Patch::parse(&xml).unwrap();
            *revisions.entry(patch.meta().revision).or_insert(0) += 1;
        }
        eprintln!(
            "all loaded and read in {:?}; revisions {revisions:?}",
            started.elapsed()
        );
        assert!(list.len() > 3000, "{}", list.len());
        assert!(listed < std::time::Duration::from_secs(1), "{listed:?}");
    }

    /// The Surge XT of this PC, put in for every user: its patches are the ones beside its
    /// bundle. `cargo test -p meloet-plugin --lib real_surge -- --ignored --nocapture`
    #[cfg(windows)]
    #[test]
    #[ignore = "needs Surge XT (VST3) where its installer puts it"]
    fn real_surge_xts_patches_are_beside_its_bundle() {
        let common = std::env::var_os("CommonProgramFiles").expect("%CommonProgramFiles%");
        let vendor = Path::new(&common).join(r"VST3\Surge Synth Team");
        let bundle = vendor.join("Surge XT.vst3");
        if !bundle.exists() {
            eprintln!("{} is not installed; nothing tested", bundle.display());
            return;
        }
        let roots = Roots::for_plugin(&bundle).unwrap();
        eprintln!("{roots:?}");
        assert_eq!(roots.factory, vendor.join(r"SurgeXTData\patches_factory"));
        assert!(roots.factory.is_dir());
    }

    /// The data of the Surge XT that is put in: the `SurgeXTData` its installer leaves beside
    /// the maker's folder of the bundle.
    #[cfg(windows)]
    #[test]
    fn the_patches_are_those_beside_the_plugins_own_bundle() {
        let dir = temp("beside");
        let vendor = dir.join(r"VST3\Surge Synth Team");
        let bundle = vendor.join("Surge XT.vst3");
        std::fs::create_dir_all(&bundle).unwrap();
        std::fs::create_dir_all(vendor.join("SurgeXTData")).unwrap();
        let mut plugin = surge("vst3");
        plugin.path = bundle.to_str().unwrap().into();
        let found = super::roots(&plugin).expect("Surge XT's folders on this OS");
        assert_eq!(found.factory, vendor.join(r"SurgeXTData\patches_factory"));
        assert_eq!(
            found.third_party,
            vendor.join(r"SurgeXTData\patches_3rdparty")
        );
        let unknown = Roots::from_env().unwrap();
        assert_ne!(unknown.factory, found.factory);
        assert_eq!(unknown.user, found.user);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn surge_xts_settings_may_name_the_persons_folder() {
        let (absolute, relative) = match cfg!(windows) {
            true => (r"D:\Surge Data", "Surge Data"),
            false => ("/mnt/Surge Data", "mnt/Surge Data"),
        };
        let settings = format!(
            "<?xml version=\"1.0\" ?><defaults version=\"1\"><default key=\"lastPatchPath\" \
             value=\"/a\" type=\"1\"/><default key=\"userDataPath\" value=\"{absolute}\" \
             type=\"1\"/></defaults>"
        );
        assert_eq!(user_data_path(&settings), Some(PathBuf::from(absolute)));
        assert_eq!(
            user_data_path(&settings.replace("version=\"1\"", "version=\"2\"")),
            None
        );
        assert_eq!(user_data_path(&settings.replace(absolute, relative)), None);
        assert_eq!(user_data_path("<defaults version=\"1\"/>"), None);
    }
}
