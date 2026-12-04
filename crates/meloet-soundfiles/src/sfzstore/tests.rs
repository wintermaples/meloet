//! SFZ files made in a folder of their own, copied into a store of their own.

use std::path::{Path, PathBuf};

use super::*;

/// Writes a wav of plain samples: 16 or 24 bits, or 32-bit float.
use meloet_testkit::write_wav;

struct Place(PathBuf);

impl Place {
    fn new(name: &str) -> Place {
        let dir =
            std::env::temp_dir().join(format!("meloet-sfzstore-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Place(dir)
    }

    fn write(&self, name: &str, text: &str) -> PathBuf {
        let path = self.0.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, text).unwrap();
        path
    }

    fn tone(&self, name: &str, hz: f32) {
        let path = self.0.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        write_wav(&path, 48_000, 1, 16, 4_800, |i, _| {
            0.5 * (std::f32::consts::TAU * hz * i as f32 / 48_000.0).sin()
        });
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The places of the files under `dir`, with `/`.
fn names(dir: &Path) -> Vec<String> {
    let place = |p: &PathBuf| {
        let parts: Vec<String> = (p.strip_prefix(dir).unwrap().components())
            .map(|c| c.as_os_str().to_string_lossy().into_owned())
            .collect();
        parts.join("/")
    };
    let mut all: Vec<String> = walk(dir).iter().map(place).collect();
    all.sort();
    all
}

fn walk(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() {
            out.extend(walk(&p));
        } else {
            out.push(p);
        }
    }
    out
}

/// A library laid out as many are: the SFZ file in a folder of programs, the samples
/// beside it, a file of shared regions included, and a file nothing names.
fn library(p: &Place) -> PathBuf {
    p.tone("lib/Samples/c4.wav", 262.0);
    p.tone("lib/Samples/e4.wav", 330.0);
    p.tone("lib/Samples/unused.wav", 400.0);
    p.write("lib/Programs/shared.sfzh", "<region> sample=e4.wav key=64");
    p.write(
        "lib/Programs/Soft Keys.sfz",
        "<control> default_path=..\\Samples\\\n<group> cutoff=900\n\
         <region> sample=C4.wav key=60\n#include \"shared.sfzh\"\n<region> sample=gone.wav key=62",
    )
}

#[test]
fn a_file_is_copied_with_what_it_names_and_reads_from_the_copy() {
    let p = Place::new("copy");
    let source = library(&p);
    let store = p.0.join("store");
    let info = add(&store, &source).unwrap();
    assert_eq!(info.file, "Soft Keys.sfz");
    assert_eq!(info.name, "Soft Keys");
    assert_eq!(info.regions, 2);
    assert_eq!(info.left_out, 1, "the region of gone.wav");
    assert_eq!(info.skipped, [("cutoff".to_string(), 3)]);
    assert_eq!(info.keys, [60, 64]);
    assert!(!info.kit);
    assert_eq!(info.sha256.len(), 64);
    let folder = store.join("Soft Keys.sfz");
    assert_eq!(
        names(&folder),
        [
            "Programs/Soft Keys.sfz",
            "Programs/shared.sfzh",
            "Samples/c4.wav",
            "Samples/e4.wav",
            NOTE
        ]
    );
    assert_eq!(
        info.bytes,
        walk(&folder)
            .iter()
            .filter(|f| !f.ends_with(NOTE))
            .map(|f| f.metadata().unwrap().len())
            .sum::<u64>()
    );
    // The originals can go: the copy is what is read.
    std::fs::remove_dir_all(p.0.join("lib")).unwrap();
    assert_eq!(list(&store), std::slice::from_ref(&info));
    let bank = load(&store, "Soft Keys.sfz", 2).unwrap();
    assert_eq!(bank.keys(), [60, 64]);
    assert_eq!(bank.kind(), "Soft Keys");
}

#[test]
fn a_file_of_the_same_name_takes_the_place_of_the_one_before() {
    let p = Place::new("again");
    let source = library(&p);
    let store = p.0.join("store");
    add(&store, &source).unwrap();
    std::fs::write(
        &source,
        "<region> sample=../Samples/e4.wav key=40 pitch_keytrack=0",
    )
    .unwrap();
    let info = add(&store, &source).unwrap();
    assert_eq!(info.regions, 1);
    assert_eq!(info.keys, [40]);
    assert!(info.skipped.is_empty());
    let folder = store.join("Soft Keys.sfz");
    assert_eq!(
        names(&folder),
        ["Programs/Soft Keys.sfz", "Samples/e4.wav", NOTE]
    );
    assert_eq!(list(&store).len(), 1);
    assert_eq!(
        names(&store).iter().filter(|n| n.starts_with('.')).count(),
        0
    );
}

#[test]
fn what_is_not_added() {
    let p = Place::new("refused");
    let store = p.0.join("store");
    let none = p.write("none.sfz", "<region> sample=nowhere.wav");
    assert_eq!(add(&store, &none), Err(SfzProblem::NoSamples));
    let text = p.write("text.sfz", "just words");
    assert_eq!(add(&store, &text), Err(SfzProblem::NotSfz));
    assert_eq!(add(&store, &p.0.join("away.sfz")), Err(SfzProblem::NotSfz));
    let source = library(&p);
    let full = add_with(&store, &source, Some(1000));
    let Err(SfzProblem::DiskFull { needed_bytes }) = full else {
        panic!("{full:?}");
    };
    assert!(needed_bytes > DISK_MARGIN - 1000, "{needed_bytes}");
    assert!(list(&store).is_empty());
    assert!(!store.join("Soft Keys.sfz").exists());
}

#[test]
fn a_copy_left_half_way_is_cleared_and_one_put_aside_comes_back() {
    let p = Place::new("halfway");
    let source = library(&p);
    let store = p.0.join("store");
    add(&store, &source).unwrap();
    let folder = store.join("Soft Keys.sfz");
    let aside = store.join(".Soft Keys.sfz.old");
    std::fs::rename(&folder, &aside).unwrap();
    std::fs::create_dir_all(store.join(".Other.sfz.tmp/Samples")).unwrap();
    let listed = list(&store);
    assert_eq!(listed.len(), 1);
    assert!(folder.exists() && !aside.exists());
    assert!(!store.join(".Other.sfz.tmp").exists());
}

#[test]
fn remove_deletes_the_copy_and_never_the_original_or_anything_outside() {
    let p = Place::new("remove");
    let source = library(&p);
    let store = p.0.join("store");
    add(&store, &source).unwrap();
    let folder = store.join("Soft Keys.sfz");
    let aside = store.join(".Soft Keys.sfz.old");
    std::fs::create_dir_all(&aside).unwrap();
    let originals = names(&p.0.join("lib"));

    for bad in [
        "../lib",
        "../store/Soft Keys.sfz",
        "Soft Keys",
        ".Soft Keys.sfz.old",
        "",
    ] {
        assert!(remove(&store, bad).is_err(), "{bad}");
    }
    assert!(folder.is_dir() && aside.is_dir());
    remove(&store, "Soft Keys.sfz").unwrap();
    assert!(!folder.exists() && !aside.exists());
    assert!(list(&store).is_empty());
    assert_eq!(names(&p.0.join("lib")), originals, "the PC's files stay");
    // Gone already: nothing to do.
    remove(&store, "Soft Keys.sfz").unwrap();
}

/// The samples copied into `folder` and the bytes it says it holds.
fn copied(folder: &Path) -> u64 {
    (walk(folder).iter())
        .filter(|f| !f.ends_with(NOTE))
        .map(|f| f.metadata().unwrap().len())
        .sum()
}

#[test]
fn the_copy_holds_only_what_is_inside_and_reads_as_sound_each_file_once() {
    let p = Place::new("inside");
    p.tone("secret.wav", 500.0);
    p.tone("home/Downloads/kit/Samples/c4.wav", 262.0);
    p.write("home/Downloads/kit/Samples/readme.txt", "words");
    p.tone("home/Downloads/kit/.hidden.wav", 300.0);
    p.write(
        "home/Downloads/kit/notes.txt",
        "<region> sample=..\\Samples\\c4.wav key=70",
    );
    p.write(
        "home/Downloads/kit/Programs/both.sfzh",
        "<region> sample=..\\Samples\\c4.wav key=61",
    );
    #[cfg(target_os = "linux")]
    std::os::unix::fs::symlink(
        p.0.join("secret.wav"),
        p.0.join("home/Downloads/kit/Samples/link.wav"),
    )
    .unwrap();
    let source = p.write(
        "home/Downloads/kit/Programs/kit.sfz",
        "<region> sample=../Samples/c4.wav key=60\n\
         <region> sample=../../../../secret.wav key=62\n\
         <region> sample=../Samples/readme.txt key=63\n\
         <region> sample=../.hidden.wav key=64\n\
         <region> sample=../Samples/link.wav key=66\n\
         #include \"both.sfzh\"\n<region> sample=both.sfzh key=65\n\
         #include \"../notes.txt\"\n",
    );
    let store = p.0.join("store");
    let info = add(&store, &source).unwrap();
    let folder = store.join("kit.sfz");
    assert_eq!(
        names(&folder),
        [
            "Programs/both.sfzh",
            "Programs/kit.sfz",
            "Samples/c4.wav",
            NOTE
        ]
    );
    assert_eq!(info.bytes, copied(&folder));
    // c4.wav twice and both.sfzh, which is there as a file; the rest is not in the copy.
    assert_eq!(info.regions, 3);
    assert_eq!(info.left_out, 4);
    assert_eq!(info.skipped, [("#include \"../notes.txt\"".to_string(), 1)]);
}

/// Every file under `dir`, with its bytes.
fn contents(dir: &Path) -> Vec<(String, Vec<u8>)> {
    (names(dir).into_iter())
        .map(|n| {
            let bytes = std::fs::read(dir.join(&n)).unwrap();
            (n, bytes)
        })
        .collect()
}

#[test]
fn a_box_whose_note_names_another_sound_changes_nothing() {
    let p = Place::new("othername");
    let source = library(&p);
    let store = p.0.join("store");
    add(&store, &source).unwrap();
    let before = contents(&store);
    p.tone("box/SFZ/New.sfz/x.wav", 500.0);
    p.write("box/SFZ/New.sfz/Soft Keys.sfz", "<region> sample=x.wav");
    p.write(
        "box/SFZ/New.sfz/meloet-sfz.json",
        r#"{"sfz":"Soft Keys.sfz","sha256":"","bytes":0}"#,
    );
    // As a song opened from a box adds what its folder holds: by the note.
    let boxed = sfz_of_copy(&p.0.join("box/SFZ/New.sfz"));
    if let Some(sfz) = &boxed {
        let _ = add(&store, sfz);
    }
    assert_eq!(boxed, None);
    assert_eq!(contents(&store), before);
}

#[test]
fn an_mp3_sample_is_copied_and_played() {
    let p = Place::new("mp3");
    let fixture =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../meloet-core/tests/fixtures/click.mp3");
    std::fs::create_dir_all(p.0.join("lib")).unwrap();
    std::fs::copy(fixture, p.0.join("lib/click.mp3")).unwrap();
    let source = p.write("lib/click.sfz", "<region> sample=click.mp3 key=38");
    let store = p.0.join("store");
    let info = add(&store, &source).unwrap();
    assert_eq!(
        names(&store.join("click.sfz")),
        ["click.mp3", "click.sfz", NOTE]
    );
    assert_eq!(info.regions, 1);
    assert_eq!(load(&store, "click.sfz", 1).unwrap().keys(), [38]);
}

#[test]
fn an_sfz_inside_a_copy_reads_nothing_above_the_copys_folder() {
    let p = Place::new("packed");
    p.tone("Downloads/mine.wav", 500.0);
    p.tone("Downloads/pack/SFZ/near.wav", 300.0);
    p.tone("Downloads/pack/SFZ/Kit.sfz/k.wav", 262.0);
    p.write(
        "Downloads/pack/SFZ/Kit.sfz/meloet-sfz.json",
        r#"{"sfz":"Kit.sfz","sha256":"","bytes":0}"#,
    );
    let source = p.write(
        "Downloads/pack/SFZ/Kit.sfz/Kit.sfz",
        "<region> sample=k.wav key=36\n<region> sample=../../../mine.wav key=37\n\
         <region> sample=../near.wav key=38\n",
    );
    assert_eq!(sfz_of_copy(source.parent().unwrap()), Some(source.clone()));
    let store = p.0.join("store");
    let info = add(&store, &source).unwrap();
    let folder = store.join("Kit.sfz");
    assert_eq!(names(&folder), ["Kit.sfz", "k.wav", NOTE]);
    assert_eq!(info.bytes, copied(&folder));
    assert_eq!((info.regions, info.left_out), (1, 2));
    // meloet's own copy reads nothing beside it either.
    p.tone("store/near.wav", 300.0);
    assert_eq!(list(&store), [info]);
}

#[test]
fn a_box_takes_only_what_the_copys_sfz_uses() {
    let p = Place::new("boxfiles");
    let source = library(&p);
    let store = p.0.join("store");
    add(&store, &source).unwrap();
    let copy = store.join("Soft Keys.sfz");
    // What a copy made before this meloet may hold beside what it uses.
    p.write("store/Soft Keys.sfz/secret.txt", "private");
    p.write("store/Soft Keys.sfz/.hidden/key", "private");
    p.tone("store/Soft Keys.sfz/Samples/unused.wav", 400.0);
    let places: Vec<String> = (files_of_copy(&copy).into_iter())
        .map(|(place, _)| place)
        .collect();
    assert_eq!(
        places,
        [
            "Programs/Soft Keys.sfz",
            "Programs/shared.sfzh",
            "Samples/c4.wav",
            "Samples/e4.wav",
            NOTE
        ]
    );
}

#[test]
fn names_and_keys() {
    assert!(looks_like_sfz(Path::new("/a/Kit.SFZ")));
    assert!(!looks_like_sfz(Path::new("/a/Kit.sf2")));
    let key = Sf2Key::sfz("Kit.sfz");
    assert!(key.is_sfz());
    assert_eq!((key.bank, key.program), (0, 0));
    assert!(
        !Sf2Key {
            file: "FluidR3_GM.sf2".into(),
            bank: 0,
            program: 0
        }
        .is_sfz()
    );
}
