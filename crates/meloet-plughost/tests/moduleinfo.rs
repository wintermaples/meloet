//! A VST3 bundle with `moduleinfo.json`, read by the scan process: a plugin the file tells
//! all of is not loaded, one it does not is. The bundles' libraries are not libraries, so
//! loading one fails, and a plugin found tells it was not loaded.

mod common;

use std::path::{Path, PathBuf};
use std::time::Duration;

use common::{FAKE, Killed, exe};
use meloet_plugin::launch::{self, Channel};
use meloet_plugin::wire::{ScanOutput, read_frame};
use meloet_plugin::{
    EditorKind, EffectCategory, InstrumentCategory, PluginFormat, PluginInfo, PluginKey, PluginKind,
};
use meloet_testkit::temp_dir;

const WAIT: Duration = Duration::from_secs(30);
const A: &str = "6D656C6F65742D746573742D61616161";
const B: &str = "6D656C6F65742D746573742D62626262";

/// The library of a bundle folder as the scan process looks for it on this OS.
fn library_of(bundle: &Path) -> PathBuf {
    let contents = bundle.join("Contents");
    let name = bundle.file_name().unwrap().to_str().unwrap();
    match std::env::consts::OS {
        "windows" => match std::env::consts::ARCH {
            "aarch64" => contents.join("arm64-win").join(name),
            _ => contents.join("x86_64-win").join(name),
        },
        _ => {
            let stem = bundle.file_stem().unwrap().to_str().unwrap();
            let arch = format!("{}-linux", std::env::consts::ARCH);
            contents.join(arch).join(format!("{stem}.so"))
        }
    }
}

/// A bundle folder `<name>.vst3` with `moduleinfo` and, with `library`, a library that is
/// not one.
fn bundle(dir: &Path, name: &str, moduleinfo: &str, library: bool) -> PathBuf {
    let bundle = dir.join(format!("{name}.vst3"));
    let resources = bundle.join("Contents").join("Resources");
    std::fs::create_dir_all(&resources).unwrap();
    std::fs::write(resources.join("moduleinfo.json"), moduleinfo).unwrap();
    if library {
        let library = library_of(&bundle);
        std::fs::create_dir_all(library.parent().unwrap()).unwrap();
        std::fs::write(library, b"not a library").unwrap();
    }
    bundle
}

/// The frames of a scan of `bundle`, to its end.
fn scan(bundle: &Path) -> Vec<ScanOutput> {
    let (mut ours, theirs) = Channel::pair().unwrap();
    let mut command = launch::scan_command(
        Path::new(exe()),
        PluginFormat::Vst3,
        bundle,
        &[],
        &theirs,
        None,
    )
    .unwrap();
    command.env_remove(FAKE);
    let mut child = Killed(launch::spawn(&mut command).unwrap());
    drop((command, theirs));
    ours.set_read_timeout(Some(WAIT)).unwrap();
    common::hello(&mut ours);
    let mut frames = Vec::new();
    while !matches!(
        frames.last(),
        Some(ScanOutput::Done | ScanOutput::Broken { .. })
    ) {
        match read_frame::<ScanOutput>(&mut ours) {
            Ok((frame, _)) => frames.push(frame),
            Err(e) => panic!("{e} after {frames:?}"),
        }
    }
    assert!(child.wait_for_exit(WAIT).is_some());
    frames
}

/// Two plugins, as the SDK writes the file (a comma after every last item); `b` is what is
/// said of the second.
fn moduleinfo(b: &str) -> String {
    format!(
        r#"{{
  "Name": "Täst",
  "Version": "1.0.0",
  "Factory Info": {{
    "Vendor": "meloet tests",
    "URL": "",
    "E-Mail": "",
    "Flags": {{ "Unicode": true, }},
  }},
  "Classes": [
    {{
      "CID": "{A}",
      "Category": "Audio Module Class",
      "Name": "Täst A",
      "Vendor": "",
      "Version": "1.0.0",
      "Sub Categories": [ "Fx", "Reverb", ],
    }},
    {{
      "CID": "{B}",
      "Category": "Audio Module Class",
      "Name": "Täst B",
      {b}
    }},
  ],
}}"#
    )
}

fn probing(id: &str, name: &str) -> ScanOutput {
    ScanOutput::Probing {
        id: id.into(),
        name: Some(name.into()),
    }
}

fn described(id: &str, name: &str, vendor: &str, version: &str, kind: PluginKind) -> ScanOutput {
    ScanOutput::Found {
        plugin: PluginInfo {
            key: PluginKey::vst3(id).unwrap(),
            name: name.into(),
            vendor: vendor.into(),
            version: version.into(),
            kind,
            editor: EditorKind::Unknown,
            audio_inputs: 0,
            audio_outputs: 0,
        },
    }
}

#[test]
fn a_plugin_moduleinfo_tells_all_of_is_found_without_loading_the_library() {
    let dir = temp_dir("moduleinfo");
    let b = r#""Vendor": "Someone", "Sub Categories": "Instrument|Synth","#;
    let frames = scan(&bundle(&dir, "Both", &moduleinfo(b), true));
    let reverb = PluginKind::Effect(EffectCategory::Reverb);
    let synth = PluginKind::Instrument(InstrumentCategory::Synth);
    assert_eq!(
        frames,
        [
            probing(A, "Täst A"),
            described(A, "Täst A", "meloet tests", "1.0.0", reverb),
            probing(B, "Täst B"),
            described(B, "Täst B", "Someone", "", synth),
            ScanOutput::Done,
        ]
    );
}

#[test]
fn a_plugin_moduleinfo_says_too_little_of_is_loaded() {
    let dir = temp_dir("moduleinfo-little");
    // No sub-categories: the second plugin is loaded, and its library is not one.
    let frames = scan(&bundle(&dir, "Little", &moduleinfo(""), true));
    assert_eq!(frames.len(), 5, "{frames:?}");
    assert!(
        matches!(&frames[1], ScanOutput::Found { plugin } if plugin.editor == EditorKind::Unknown)
    );
    assert_eq!(frames[2], probing(B, "Täst B"));
    assert!(
        matches!(&frames[3], ScanOutput::PluginBroken { id, .. } if id == B),
        "{frames:?}"
    );
}

#[test]
fn without_the_library_of_this_os_the_plugin_is_loaded_and_broken() {
    let dir = temp_dir("moduleinfo-other-os");
    let b = r#""Sub Categories": [ "Fx" ],"#;
    let frames = scan(&bundle(&dir, "Elsewhere", &moduleinfo(b), false));
    assert_eq!(frames.len(), 5, "{frames:?}");
    for (at, id) in [(1, A), (3, B)] {
        assert!(
            matches!(&frames[at], ScanOutput::PluginBroken { id: of, .. } if of == id),
            "{frames:?}"
        );
    }
}

/// `name` and then what no Unicode text has: a byte that is not UTF-8 on Linux, a surrogate
/// without its pair on Windows. Both make a name of a folder.
fn not_unicode(name: &str) -> std::ffi::OsString {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStringExt;
        let mut bytes = name.as_bytes().to_vec();
        bytes.push(0xFF);
        std::ffi::OsString::from_vec(bytes)
    }
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStringExt;
        let mut units: Vec<u16> = name.encode_utf16().collect();
        units.push(0xD800);
        std::ffi::OsString::from_wide(&units)
    }
}

#[test]
fn a_bundle_in_a_folder_whose_name_is_not_unicode_is_read() {
    let dir = temp_dir("moduleinfo-not-unicode").join(not_unicode("曲"));
    std::fs::create_dir_all(&dir).unwrap();
    let b = r#""Vendor": "Someone", "Sub Categories": "Instrument|Synth","#;
    let frames = scan(&bundle(&dir, "Both", &moduleinfo(b), true));
    let reverb = PluginKind::Effect(EffectCategory::Reverb);
    let synth = PluginKind::Instrument(InstrumentCategory::Synth);
    assert_eq!(
        frames,
        [
            probing(A, "Täst A"),
            described(A, "Täst A", "meloet tests", "1.0.0", reverb),
            probing(B, "Täst B"),
            described(B, "Täst B", "Someone", "", synth),
            ScanOutput::Done,
        ]
    );
}

#[test]
fn a_moduleinfo_that_does_not_read_is_passed_over_and_the_library_is_loaded() {
    let dir = temp_dir("moduleinfo-unread");
    // JSON5 without quotes around the names, which this reading does not take.
    let frames = scan(&bundle(&dir, "Unread", "{ Classes: [] }", true));
    assert!(
        matches!(&frames[..], [ScanOutput::Broken { .. }]),
        "{frames:?}"
    );
}
