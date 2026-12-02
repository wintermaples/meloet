//! SFZ files made in a folder of their own, copied into a store of their own.

use std::path::{Path, PathBuf};

use super::*;

/// Writes a wav of plain samples: 16 or 24 bits, or 32-bit float.
fn write_wav(
    path: &Path,
    sample_rate: u32,
    channels: u16,
    bits: u16,
    frames: usize,
    sample: impl Fn(usize, usize) -> f32,
) {
    let bytes = usize::from(bits / 8);
    let data = frames * usize::from(channels) * bytes;
    let block = channels * bits / 8;
    let mut out = Vec::with_capacity(44 + data);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data as u32).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&(if bits == 32 { 3u16 } else { 1 }).to_le_bytes());
    out.extend_from_slice(&channels.to_le_bytes());
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&(sample_rate * u32::from(block)).to_le_bytes());
    out.extend_from_slice(&block.to_le_bytes());
    out.extend_from_slice(&bits.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(data as u32).to_le_bytes());
    for i in 0..frames {
        for c in 0..usize::from(channels) {
            let s = sample(i, c);
            match bits {
                16 => out.extend_from_slice(&((s * 32_767.0).round() as i16).to_le_bytes()),
                24 => out.extend_from_slice(&((s * 8_388_607.0).round() as i32).to_le_bytes()[..3]),
                _ => out.extend_from_slice(&s.to_le_bytes()),
            }
        }
    }
    std::fs::write(path, out).unwrap();
}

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

fn names(dir: &Path) -> Vec<String> {
    let mut all: Vec<String> = walk(dir)
        .iter()
        .map(|p| p.strip_prefix(dir).unwrap().to_string_lossy().into_owned())
        .collect();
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
