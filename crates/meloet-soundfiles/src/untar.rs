//! Unpacks the tar files of the sound pack: plain ustar with files and folders only, as
//! `tools/sounds/split.py` writes them. Anything else (links, devices, pax headers, names that
//! leave the folder or that this OS would read as another name, two entries of one name)
//! refuses the whole file.

use std::fs::{self, File};
use std::io::{self, ErrorKind, Read, Write};
use std::path::{Path, PathBuf};

const BLOCK: usize = 512;

fn bad(what: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, what.into())
}

fn field(header: &[u8], at: usize, len: usize) -> &[u8] {
    let f = &header[at..at + len];
    let end = f.iter().position(|&b| b == 0).unwrap_or(len);
    &f[..end]
}

fn octal(header: &[u8], at: usize, len: usize) -> io::Result<u64> {
    let text = std::str::from_utf8(field(header, at, len)).map_err(|_| bad("number"))?;
    let text = text.trim_matches(' ');
    if text.is_empty() {
        return Ok(0);
    }
    u64::from_str_radix(text, 8).map_err(|_| bad(format!("number {text:?}")))
}

/// The name of an entry as a path inside the folder: every part of it a plain name
/// ([`meloet_os::fs::is_plain_name`]), so no root, no drive, no `..`, nothing odd.
fn inside(header: &[u8]) -> io::Result<PathBuf> {
    let name = field(header, 0, 100);
    let prefix = field(header, 345, 155);
    let mut full = Vec::with_capacity(prefix.len() + 1 + name.len());
    if !prefix.is_empty() {
        full.extend_from_slice(prefix);
        full.push(b'/');
    }
    full.extend_from_slice(name);
    let text = std::str::from_utf8(&full).map_err(|_| bad("name"))?;
    let text = text.strip_suffix('/').unwrap_or(text);
    if !text.split('/').all(meloet_os::fs::is_plain_name) {
        return Err(bad(format!("name {text:?}")));
    }
    Ok(PathBuf::from(text))
}

/// An entry that cannot be made under its name in the fresh folder because of an earlier entry
/// (two entries of one name, or of names this OS holds as one: `A.flac` and `a.flac` on
/// Windows; a file where a folder is) is a bad file, as a bad name is. Any other error (a full
/// disk, a folder another process holds for a moment) is not the file's fault and stays what
/// it is.
fn made<T>(into: &Path, name: &Path, result: io::Result<T>) -> io::Result<T> {
    result.map_err(|e| match e.kind() {
        ErrorKind::AlreadyExists | ErrorKind::NotADirectory | ErrorKind::IsADirectory => {
            bad(format!("entry {name:?}: {e}"))
        }
        _ if clashes(into, name) => bad(format!("entry {name:?}: {e}")),
        _ => e,
    })
}

/// Whether something is at `into/name` already, or a folder on the way to it is a file:
/// Windows says so with other errors than Linux (a path not found, access denied).
fn clashes(into: &Path, name: &Path) -> bool {
    let mut at = into.to_path_buf();
    let mut parts = name.components().peekable();
    while let Some(part) = parts.next() {
        at.push(part);
        match fs::symlink_metadata(&at) {
            Ok(_) if parts.peek().is_none() => return true,
            Ok(meta) if !meta.is_dir() => return true,
            Ok(_) => {}
            Err(_) => return false,
        }
    }
    false
}

/// Unpacks `tar` into the folder `into`, which must be empty or not there yet. A file that is
/// not as said above (cut short included) is `InvalidData`.
pub fn unpack(tar: &Path, into: &Path) -> io::Result<()> {
    unpack_entries(tar, into).map_err(|e| match e.kind() {
        ErrorKind::UnexpectedEof => bad("cut short"),
        _ => e,
    })
}

fn unpack_entries(tar: &Path, into: &Path) -> io::Result<()> {
    fs::create_dir_all(into)?;
    let mut file = io::BufReader::with_capacity(1 << 16, File::open(tar)?);
    let mut header = [0u8; BLOCK];
    let mut buffer = vec![0u8; 1 << 16];
    loop {
        file.read_exact(&mut header)?;
        if header.iter().all(|&b| b == 0) {
            return Ok(());
        }
        let sum = octal(&header, 148, 8)?;
        let counted: u64 = (header.iter().enumerate())
            .map(|(i, &b)| u64::from(if (148..156).contains(&i) { b' ' } else { b }))
            .sum();
        if sum != counted {
            return Err(bad("header checksum"));
        }
        if &header[257..263] != b"ustar\0" {
            return Err(bad("not ustar"));
        }
        let name = inside(&header)?;
        let path = into.join(&name);
        let size = octal(&header, 124, 12)?;
        match header[156] {
            b'5' if size == 0 => made(into, &name, fs::create_dir_all(&path))?,
            b'0' | 0 => {
                if let Some(parent) = path.parent() {
                    made(into, &name, fs::create_dir_all(parent))?;
                }
                let mut out = made(into, &name, File::create_new(&path))?;
                let mut left = size;
                while left > 0 {
                    let n = left.min(buffer.len() as u64) as usize;
                    file.read_exact(&mut buffer[..n])?;
                    out.write_all(&buffer[..n])?;
                    left -= n as u64;
                }
                out.sync_all()?;
                let pad = (BLOCK as u64 - size % BLOCK as u64) % BLOCK as u64;
                file.read_exact(&mut buffer[..pad as usize])?;
            }
            other => return Err(bad(format!("entry of type {:?}", other as char))),
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A ustar file with these entries (`None`: a folder), as split.py writes one.
    pub(crate) fn tar_of(entries: &[(&str, Option<&[u8]>)]) -> Vec<u8> {
        let mut out = Vec::new();
        for (name, data) in entries {
            let mut h = [0u8; BLOCK];
            h[..name.len()].copy_from_slice(name.as_bytes());
            let size = data.map_or(0, <[u8]>::len);
            h[100..107].copy_from_slice(b"0000644");
            h[108..115].copy_from_slice(b"0000000");
            h[116..123].copy_from_slice(b"0000000");
            h[124..135].copy_from_slice(format!("{size:011o}").as_bytes());
            h[136..147].copy_from_slice(b"00000000000");
            h[156] = if data.is_some() { b'0' } else { b'5' };
            h[257..263].copy_from_slice(b"ustar\0");
            h[263..265].copy_from_slice(b"00");
            h[148..156].copy_from_slice(b"        ");
            let sum: u32 = h.iter().map(|&b| u32::from(b)).sum();
            h[148..155].copy_from_slice(format!("{sum:06o}\0").as_bytes());
            out.extend_from_slice(&h);
            if let Some(data) = data {
                out.extend_from_slice(data);
                out.resize(out.len().div_ceil(BLOCK) * BLOCK, 0);
            }
        }
        out.resize(out.len() + 2 * BLOCK, 0);
        out
    }

    #[test]
    fn a_tar_of_files_and_folders_unpacks() {
        let dir = crate::test_help::temp_dir("untar");
        let tar = dir.join("a.tar");
        fs::write(
            &tar,
            tar_of(&[
                ("samples", None),
                ("instrument.json", Some(b"{}")),
                ("samples/a.flac", Some(&[7u8; 1000])),
            ]),
        )
        .unwrap();
        unpack(&tar, &dir.join("out")).unwrap();
        assert_eq!(fs::read(dir.join("out/instrument.json")).unwrap(), b"{}");
        assert_eq!(
            fs::read(dir.join("out/samples/a.flac")).unwrap(),
            [7u8; 1000]
        );
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn a_name_that_leaves_the_folder_or_a_link_refuses_the_file() {
        let dir = crate::test_help::temp_dir("untar-bad");
        for (i, name) in ["../x", "/etc/x", "a/../../x", "a\\b"].iter().enumerate() {
            let tar = dir.join(format!("{i}.tar"));
            fs::write(&tar, tar_of(&[(name, Some(b"x"))])).unwrap();
            assert!(
                unpack(&tar, &dir.join(format!("out{i}"))).is_err(),
                "{name}"
            );
        }
        assert!(!dir.join("x").exists());
        let mut link = tar_of(&[("l", Some(b""))]);
        link[156] = b'2';
        link[148..156].copy_from_slice(b"        ");
        let sum: u32 = link[..BLOCK].iter().map(|&b| u32::from(b)).sum();
        link[148..155].copy_from_slice(format!("{sum:06o}\0").as_bytes());
        fs::write(dir.join("link.tar"), &link).unwrap();
        assert!(unpack(&dir.join("link.tar"), &dir.join("outl")).is_err());
        // A changed byte in a header.
        let mut broken = tar_of(&[("a", Some(b"x"))]);
        broken[0] = b'b';
        fs::write(dir.join("sum.tar"), &broken).unwrap();
        assert!(unpack(&dir.join("sum.tar"), &dir.join("outs")).is_err());
        // Cut short.
        let whole = tar_of(&[("a", Some(&[1u8; 2000]))]);
        fs::write(dir.join("short.tar"), &whole[..1000]).unwrap();
        assert!(unpack(&dir.join("short.tar"), &dir.join("outc")).is_err());
        let _ = fs::remove_dir_all(dir);
    }

    fn refused(dir: &Path, label: &str, entries: &[(&str, Option<&[u8]>)]) -> bool {
        let tar = dir.join(format!("{label}.tar"));
        fs::write(&tar, tar_of(entries)).unwrap();
        match unpack(&tar, &dir.join(label)) {
            Ok(()) => false,
            Err(e) => {
                assert_eq!(e.kind(), ErrorKind::InvalidData, "{label}: {e}");
                true
            }
        }
    }

    #[test]
    fn a_name_this_os_cannot_hold_as_it_is_refuses_the_file() {
        let dir = crate::test_help::temp_dir("untar-names");
        let everywhere = ["", "./a", "a//b", "a/./b", "a/..", "samples/\\x"];
        for (i, name) in everywhere.iter().enumerate() {
            assert!(
                refused(&dir, &format!("e{i}"), &[(name, Some(b"x"))]),
                "{name:?}"
            );
        }
        // A drive, a stream, a name Windows cuts, a device.
        let windows = [
            "C:x",
            "C:/x",
            "ab:c",
            "a.",
            "a ",
            "samples/a. ",
            "CON",
            "nul.wav",
            "samples/aux.flac",
            "a*b",
        ];
        for (i, name) in windows.iter().enumerate() {
            let label = format!("w{i}");
            assert_eq!(
                refused(&dir, &label, &[(name, Some(b"x"))]),
                cfg!(windows),
                "{name:?}"
            );
            if cfg!(windows) {
                assert_eq!(fs::read_dir(dir.join(&label)).unwrap().count(), 0);
            }
        }
        // Two entries of one name, and a file where a folder is: never written over.
        assert!(refused(
            &dir,
            "twice",
            &[("a", Some(b"1")), ("a", Some(b"2"))]
        ));
        assert_eq!(fs::read(dir.join("twice/a")).unwrap(), b"1");
        let folder = [("s", None), ("s", Some(&b"2"[..]))];
        assert!(refused(&dir, "folder", &folder));
        let file = [("s", Some(&b"1"[..])), ("s/x", Some(&b"2"[..]))];
        assert!(refused(&dir, "file", &file));
        let deep = [("s", Some(&b"1"[..])), ("s/y/x", Some(&b"2"[..]))];
        assert!(refused(&dir, "deep", &deep));
        let folder_in_file = [("s", Some(&b"1"[..])), ("s/y", None)];
        assert!(refused(&dir, "folder-in-file", &folder_in_file));
        // Names that differ only in case are one file on Windows (NTFS), two on Linux.
        let cases = [("A.flac", Some(&b"1"[..])), ("a.flac", Some(&b"2"[..]))];
        assert_eq!(refused(&dir, "case", &cases), cfg!(windows));
        assert_eq!(fs::read(dir.join("case/A.flac")).unwrap(), b"1");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn an_error_of_the_disk_that_is_no_clash_keeps_its_kind() {
        let dir = crate::test_help::temp_dir("untar-kinds");
        let held = |kind| Err::<(), _>(io::Error::from(kind));
        let name = Path::new("samples/a.flac");
        for kind in [
            ErrorKind::PermissionDenied,
            ErrorKind::NotFound,
            ErrorKind::StorageFull,
            ErrorKind::ResourceBusy,
        ] {
            assert_eq!(made(&dir, name, held(kind)).unwrap_err().kind(), kind);
        }
        // The same error where an earlier entry is in the way is the file's fault.
        fs::write(dir.join("samples"), b"1").unwrap();
        let in_the_way = made(&dir, name, held(ErrorKind::NotFound)).unwrap_err();
        assert_eq!(in_the_way.kind(), ErrorKind::InvalidData);
        fs::remove_file(dir.join("samples")).unwrap();
        fs::create_dir(dir.join("samples")).unwrap();
        fs::write(dir.join(name), b"1").unwrap();
        let there = made(&dir, name, held(ErrorKind::PermissionDenied)).unwrap_err();
        assert_eq!(there.kind(), ErrorKind::InvalidData);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn a_deep_folder_of_japanese_names_takes_the_files() {
        let base = crate::test_help::temp_dir("untar-deep");
        let chars = |p: &Path| p.to_string_lossy().chars().count();
        let mut into = base.clone();
        while chars(&into) < 300 {
            into.push("音色の フォルダ");
        }
        let tar = base.join("a.tar");
        let entries = [
            ("samples", None),
            ("instrument.json", Some(&b"{}"[..])),
            ("samples/ピアノ C4.flac", Some(&[3u8; 700][..])),
        ];
        fs::write(&tar, tar_of(&entries)).unwrap();
        unpack(&tar, &into).unwrap();
        let file = into.join("samples/ピアノ C4.flac");
        assert!(chars(&file) > 260);
        assert_eq!(fs::read(file).unwrap(), [3u8; 700]);
        let _ = fs::remove_dir_all(base);
    }
}
