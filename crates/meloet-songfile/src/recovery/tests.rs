use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

use meloet_model::{Clip, ClipId, ClipTake, Doc, Note, Take, TakeId};

use super::*;
use crate::test_help::temp_dir;

const Q: u64 = meloet_model::TICKS_PER_QUARTER;

/// A song named `name` with one clip of one take of `notes` notes.
pub(crate) fn song_with_notes(name: &str, notes: u64) -> Song {
    let mut song = Song::new_default();
    let length = (notes * (Q / 4)).max(4 * Q);
    let take = Arc::new(Take {
        origin: None,
        id: TakeId(1),
        length,
        notes: (0..notes)
            .map(|i| Note {
                from: None,
                start: i * (Q / 4),
                length: 100,
                key: 36 + (i % 60) as u8,
                velocity: 1 + (i % 127) as u8,
                made: meloet_model::Made::Person,
            })
            .collect(),
        controls: Vec::new().into(),
    });
    let mut track = (*song.doc.tracks[0]).clone();
    track.clips = vec![Arc::new(Clip {
        id: ClipId(2),
        name: "ピアノ".into(),
        start: 0,
        end: length,
        takes: meloet_model::ClipTakes::Keys(vec![ClipTake { take, offset: 0 }]),
        active: 0,
        comp: Vec::new(),
        level: meloet_model::ClipLevel::NONE,
    })];
    song.doc = Doc {
        name: name.into(),
        tracks: vec![Arc::new(track)],
        next_id: 3,
        ..song.doc
    };
    crate::test_help::renumber_inserts(&mut song.doc);
    song
}

#[test]
fn a_song_comes_back_with_its_path_cause_and_time() {
    let song = song_with_notes("はじめての曲", 30);
    let path = Path::new("/home/x/ミュージック/はじめての曲/はじめての曲.meloet");
    let bytes = encode(&song, Some(path), Cause::PcEnding, 1_794_750_060_000);
    let back = decode(&bytes).unwrap();
    assert_eq!(back.song, song);
    assert_eq!(back.path.as_deref(), Some(path));
    assert_eq!(back.cause, Cause::PcEnding);
    assert_eq!(back.written_ms, 1_794_750_060_000);

    let never = decode(&encode(&song, None, Cause::Sudden, 1)).unwrap();
    assert_eq!((never.path, never.cause), (None, Cause::Sudden));
}

#[test]
fn the_shape_on_disk_wraps_a_song_file() {
    let song = song_with_notes("x", 2);
    let bytes = encode(&song, None, Cause::Sudden, 5);
    assert_eq!(bytes.last(), Some(&b'\n'));
    let v: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(v["format"], "meloet-recovery");
    assert_eq!(v["version"], 3);
    assert_eq!(v["writtenMs"], 5);
    assert_eq!(v["cause"], "sudden");
    assert_eq!(v["path"], serde_json::Value::Null);
    let file: serde_json::Value = serde_json::from_slice(&crate::encode(&song)).unwrap();
    assert_eq!(v["song"], file);
}

#[test]
fn a_file_of_version_2_with_a_song_of_version_6_still_reads() {
    let song = song_with_notes("x", 2);
    let mut v: serde_json::Value =
        serde_json::from_slice(&encode(&song, None, Cause::Sudden, 5)).unwrap();
    v["version"] = 2.into();
    v["song"]["version"] = 6.into();
    let back = decode(&serde_json::to_vec(&v).unwrap()).unwrap();
    assert_eq!(back.song, song);
    assert_eq!(back.written_ms, 5);
}

#[test]
fn a_file_that_does_not_read_still_tells_the_song_file_when_its_head_reads() {
    let song = song_with_notes("x", 2);
    let path = Path::new("/m/x/x.meloet");
    let good = encode(&song, Some(path), Cause::Sudden, 1);
    let mut v: serde_json::Value = serde_json::from_slice(&good).unwrap();

    v["song"]["song"]["tempo"] = 1.into();
    let rule_broken = serde_json::to_vec(&v).unwrap();
    assert_eq!(
        decode(&rule_broken).unwrap_err().path.as_deref(),
        Some(path)
    );

    // A newer one, and the one from before the ticks and tempos of song file 6.
    for version in [4, 1] {
        v["version"] = version.into();
        let other = serde_json::to_vec(&v).unwrap();
        assert_eq!(decode(&other).unwrap_err().path.as_deref(), Some(path));
    }

    assert_eq!(decode(&good[..good.len() / 2]).unwrap_err().path, None);
    assert_eq!(decode(b"").unwrap_err().path, None);
    let other = br#"{"format": "meloet-song", "version": 1, "path": "/a"}"#;
    assert_eq!(decode(other).unwrap_err().path, None);
}

#[test]
fn an_unreadable_file_is_kept_under_a_name_with_the_time() {
    let dir = temp_dir("recovery-keep");
    assert_eq!(find(&dir), None);
    fs::write(dir.join(FILE_NAME), b"{\"format\": \"meloet-rec").unwrap();
    let Some(Found::Unreadable { kept, unread }) = find(&dir) else {
        panic!("expected an unreadable file");
    };
    assert_eq!(unread.path, None);
    assert!(!dir.join(FILE_NAME).exists());
    let name = kept.file_name().unwrap().to_string_lossy().into_owned();
    assert!(name.starts_with("recovery-unreadable-"), "{name}");
    assert_eq!(fs::read(&kept).unwrap(), b"{\"format\": \"meloet-rec");
    assert_eq!(find(&dir), None, "not found again");
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn the_time_in_a_kept_name_is_utc() {
    assert_eq!(utc_stamp(0), "19700101-000000");
    // 2026-11-15 13:41:00 UTC (22:41 in Japan).
    assert_eq!(utc_stamp(1_794_750_060), "20261115-134100");
    assert_eq!(utc_stamp(951_782_400), "20000229-000000");
    let dir = temp_dir("recovery-keep-twice");
    for _ in 0..2 {
        fs::write(dir.join(FILE_NAME), b"x").unwrap();
        keep_unreadable(&dir, &dir.join(FILE_NAME), 1_794_750_060_000).unwrap();
    }
    let mut names: Vec<String> = fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert_eq!(
        names,
        [
            "recovery-unreadable-20261115-134100 2.json",
            "recovery-unreadable-20261115-134100.json"
        ]
    );
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn the_writer_does_the_jobs_in_order_and_tells_when_done() {
    let dir = temp_dir("recovery-writer");
    let writer = Writer::start(dir.clone());
    let (tx, rx) = mpsc::channel();
    writer.write(
        Box::new(song_with_notes("1", 3)),
        None,
        Cause::Sudden,
        Vec::new(),
        Vec::new(),
    );
    writer.write(
        Box::new(song_with_notes("2", 3)),
        None,
        Cause::PcEnding,
        vec![tx.clone()],
        Vec::new(),
    );
    rx.recv_timeout(Duration::from_secs(5)).unwrap();
    let back = decode(&fs::read(dir.join(FILE_NAME)).unwrap()).unwrap();
    assert_eq!(
        (back.song.doc.name.as_str(), back.cause),
        ("2", Cause::PcEnding)
    );

    writer.write(
        Box::new(song_with_notes("3", 3)),
        None,
        Cause::Sudden,
        Vec::new(),
        Vec::new(),
    );
    writer.remove();
    drop(writer);
    assert!(!dir.join(FILE_NAME).exists(), "the remove came last");
    assert!(
        fs::read_dir(&dir).unwrap().next().is_none(),
        "no temporary file left"
    );
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn the_writer_says_written_only_when_the_file_is_written() {
    let dir = temp_dir("recovery-not-written");
    // Where the file goes, a folder: the write fails.
    let blocker = dir.join(FILE_NAME);
    fs::create_dir(&blocker).unwrap();
    fs::write(blocker.join("x"), b"x").unwrap();
    let writer = Writer::start(dir.clone());
    let write = |name: &str| {
        let (done, done_rx) = mpsc::channel();
        let (written, written_rx) = mpsc::channel();
        writer.write(
            Box::new(song_with_notes(name, 3)),
            None,
            Cause::Sudden,
            vec![done],
            vec![written],
        );
        done_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        // Told, or let go of untold: `done` comes in no order with these.
        written_rx.recv_timeout(Duration::from_secs(5))
    };
    assert_eq!(write("1"), Err(mpsc::RecvTimeoutError::Disconnected));
    assert!(dir.join(FILE_NAME).is_dir());
    assert_eq!(names(&dir), [FILE_NAME], "no temporary file left");
    fs::remove_dir_all(&blocker).unwrap();
    assert_eq!(write("2"), Ok(()));
    assert_eq!(
        decode(&fs::read(dir.join(FILE_NAME)).unwrap())
            .unwrap()
            .song
            .doc
            .name,
        "2"
    );
    drop(writer);
    let _ = fs::remove_dir_all(dir);
}

/// Prints how long a song of 10 000 notes takes to be written (encoded, synced, renamed).
#[test]
fn time_to_write_ten_thousand_notes() {
    let dir = temp_dir("recovery-time");
    let song = song_with_notes("1万", 10_000);
    let mut times = Vec::new();
    for _ in 0..5 {
        let started = Instant::now();
        write(&dir, &encode(&song, None, Cause::PcEnding, now_ms())).unwrap();
        times.push(started.elapsed());
    }
    let size = fs::metadata(dir.join(FILE_NAME)).unwrap().len();
    eprintln!("10 000 notes: {size} bytes, written in {times:?}");
    assert_eq!(
        decode(&fs::read(dir.join(FILE_NAME)).unwrap())
            .unwrap()
            .song,
        song
    );
    let _ = fs::remove_dir_all(dir);
}

const CRASH_CHILD: &str = "MELOET_RECOVERY_CRASH_CHILD";
const CRASH_READY: &str = "MELOET-RECOVERY-CRASH-CHILD-READY";
const CRASH_NOTES: u64 = 4_000;
const CRASH_SONGS: u32 = 40;

/// The child of `a_write_killed_at_any_moment_leaves_a_whole_file`: writes songs "0", "1", …,
/// round and round, as the recovery file until it is killed. Does nothing in a plain test run.
#[test]
fn crash_child() {
    let Some(dir) = std::env::var_os(CRASH_CHILD).map(PathBuf::from) else {
        return;
    };
    let songs: Vec<Vec<u8>> = (0..CRASH_SONGS)
        .map(|n| {
            encode(
                &song_with_notes(&n.to_string(), CRASH_NOTES),
                None,
                Cause::Sudden,
                u64::from(n),
            )
        })
        .collect();
    for (n, bytes) in songs.iter().enumerate().cycle() {
        write(&dir, bytes).unwrap();
        if n == 1 {
            println!("\n{CRASH_READY}");
        }
    }
}

/// Kills a process in the middle of writing the recovery file, at many moments: each time the
/// file reads, and is one of the songs written.
#[test]
fn a_write_killed_at_any_moment_leaves_a_whole_file() {
    const ROUNDS: u32 = 60;
    let exe = std::env::current_exe().unwrap();
    let base = temp_dir("recovery-crash");
    let mut seed = u64::from(std::process::id()) | 1;
    let mut landed = std::collections::HashSet::new();
    let mut mid_write = 0;
    for round in 0..ROUNDS {
        let dir = base.join(round.to_string());
        fs::create_dir_all(&dir).unwrap();
        let mut child = Command::new(&exe)
            .args(["--exact", "recovery::tests::crash_child", "--nocapture"])
            .args(["--test-threads", "1"])
            .env(CRASH_CHILD, &dir)
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let mut out = BufReader::new(child.stdout.take().unwrap());
        let mut line = String::new();
        while line.trim() != CRASH_READY {
            line.clear();
            assert!(out.read_line(&mut line).unwrap() > 0, "the child ended");
        }
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        std::thread::sleep(Duration::from_micros(seed % 60_000));
        child.kill().unwrap();
        child.wait().unwrap();

        let back = decode(&fs::read(dir.join(FILE_NAME)).unwrap())
            .unwrap_or_else(|e| panic!("round {round}: {e:?}"));
        let n: u32 = back.song.doc.name.parse().unwrap();
        assert_eq!(
            back.song,
            song_with_notes(&n.to_string(), CRASH_NOTES),
            "round {round}"
        );
        assert_eq!(back.written_ms, u64::from(n), "round {round}");
        landed.insert(n);
        let left: Vec<String> = (names(&dir).into_iter())
            .filter(|name| name != FILE_NAME)
            .collect();
        for name in &left {
            assert_eq!(
                meloet_os::fs::is_left_new_file(name),
                Some(true),
                "round {round}: {name}"
            );
        }
        if !left.is_empty() {
            mid_write += 1;
            // The next write takes away what the killed one left.
            write(
                &dir,
                &encode(&song_with_notes("next", 3), None, Cause::Sudden, 0),
            )
            .unwrap();
            assert_eq!(names(&dir), [FILE_NAME], "round {round}");
        }
    }
    eprintln!("{ROUNDS} kills, {mid_write} with a temporary file left, songs {landed:?}");
    assert!(landed.len() > 1, "{landed:?}");
    assert!(
        mid_write >= ROUNDS / 10,
        "only {mid_write} kills inside a write"
    );
    let _ = fs::remove_dir_all(base);
}

/// Puts a recovery file of a song named `song` under `name`, written at `ms`.
fn put(dir: &Path, name: &str, song: &str, ms: u64) {
    let bytes = encode(&song_with_notes(song, 3), None, Cause::Sudden, ms);
    fs::write(dir.join(name), bytes).unwrap();
}

/// The song's name and the time of a recovery file.
type Held = Option<(String, u64)>;

/// What the file under `name` holds; `None` when it is not there.
fn held(dir: &Path, name: &str) -> Held {
    let bytes = fs::read(dir.join(name)).ok()?;
    let back = decode(&bytes).expect("a whole recovery file");
    Some((back.song.doc.name, back.written_ms))
}

/// What the folder holds: the recovery file and the kept one.
fn both(dir: &Path) -> (Held, Held) {
    (held(dir, FILE_NAME), held(dir, KEPT_NAME))
}

fn is(song: &str, ms: u64) -> Held {
    Some((song.into(), ms))
}

fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

#[test]
fn setting_aside_keeps_the_file_under_the_kept_name() {
    let dir = temp_dir("recovery-aside");
    set_aside(&dir).unwrap();
    assert_eq!(both(&dir), (None, None), "nothing to set aside");

    put(&dir, FILE_NAME, "1", 1);
    set_aside(&dir).unwrap();
    assert_eq!(both(&dir), (None, is("1", 1)));
    // Without a recovery file the kept one stays as it is.
    set_aside(&dir).unwrap();
    assert_eq!(both(&dir), (None, is("1", 1)));
    // A newer one takes the place of the kept one.
    put(&dir, FILE_NAME, "2", 2);
    set_aside(&dir).unwrap();
    assert_eq!(both(&dir), (None, is("2", 2)));
    assert_eq!(names(&dir), [KEPT_NAME]);
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn a_write_never_touches_the_kept_file() {
    let dir = temp_dir("recovery-kept-write");
    put(&dir, KEPT_NAME, "kept", 1);
    write(
        &dir,
        &encode(&song_with_notes("new", 3), None, Cause::Sudden, 2),
    )
    .unwrap();
    assert_eq!(both(&dir), (is("new", 2), is("kept", 1)));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn removing_the_kept_file_leaves_the_other_and_removing_takes_both() {
    let dir = temp_dir("recovery-remove-both");
    remove_kept(&dir).unwrap();
    remove(&dir).unwrap();
    put(&dir, FILE_NAME, "new", 2);
    put(&dir, KEPT_NAME, "kept", 1);
    remove_kept(&dir).unwrap();
    assert_eq!(both(&dir), (is("new", 2), None));
    put(&dir, KEPT_NAME, "kept", 1);
    put(&dir, BETWEEN_NAME, "between", 3);
    remove(&dir).unwrap();
    assert!(names(&dir).is_empty(), "{:?}", names(&dir));
    put(&dir, KEPT_NAME, "kept", 1);
    remove(&dir).unwrap();
    assert!(names(&dir).is_empty(), "the kept one alone goes too");
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn the_start_reads_both_files() {
    let dir = temp_dir("recovery-find-both");
    assert_eq!((find(&dir), find_kept(&dir)), (None, None));
    put(&dir, KEPT_NAME, "kept", 1);
    assert_eq!(find(&dir), None);
    let Some(Found::Read(kept)) = find_kept(&dir) else {
        panic!("the kept file reads");
    };
    assert_eq!((kept.song.doc.name.as_str(), kept.written_ms), ("kept", 1));
    put(&dir, FILE_NAME, "new", 2);
    let Some(Found::Read(new)) = find(&dir) else {
        panic!("the recovery file reads");
    };
    assert_eq!((new.song.doc.name.as_str(), new.written_ms), ("new", 2));
    assert_eq!(
        both(&dir),
        (is("new", 2), is("kept", 1)),
        "reading moves nothing"
    );
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn the_start_clears_the_temporary_file_an_older_meloet_left() {
    let dir = temp_dir("recovery-old-new");
    put(&dir, FILE_NAME, "new", 2);
    fs::write(dir.join(".recovery.json.new"), b"{\"format\": \"meloet-rec").unwrap();
    assert!(matches!(find(&dir), Some(Found::Read(_))));
    assert_eq!(names(&dir), [FILE_NAME]);
    let _ = fs::remove_dir_all(dir);
}

#[cfg(target_os = "linux")]
#[test]
fn a_link_under_the_old_temporary_name_is_left_alone() {
    let dir = temp_dir("recovery-old-new-link");
    fs::write(dir.join("elsewhere"), b"x").unwrap();
    std::os::unix::fs::symlink(dir.join("elsewhere"), dir.join(".recovery.json.new")).unwrap();
    assert_eq!(find(&dir), None);
    assert_eq!(names(&dir), [".recovery.json.new", "elsewhere"]);
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn the_kept_file_alone_becomes_the_recovery_file_when_brought() {
    let dir = temp_dir("recovery-bring");
    bring_kept(&dir).unwrap();
    put(&dir, KEPT_NAME, "kept", 1);
    bring_kept(&dir).unwrap();
    assert_eq!(both(&dir), (is("kept", 1), None));
    assert_eq!(names(&dir), [FILE_NAME]);
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn an_unreadable_kept_file_is_put_aside_and_the_recovery_file_still_reads() {
    let dir = temp_dir("recovery-kept-unread");
    put(&dir, FILE_NAME, "new", 2);
    fs::write(dir.join(KEPT_NAME), b"{\"format\": \"meloet-rec").unwrap();
    let Some(Found::Unreadable { kept, .. }) = find_kept(&dir) else {
        panic!("expected an unreadable kept file");
    };
    let name = kept.file_name().unwrap().to_string_lossy().into_owned();
    assert!(name.starts_with("recovery-unreadable-"), "{name}");
    assert_eq!(fs::read(&kept).unwrap(), b"{\"format\": \"meloet-rec");
    assert_eq!(find_kept(&dir), None, "not found again");
    assert!(matches!(find(&dir), Some(Found::Read(_))));
    assert_eq!(both(&dir), (is("new", 2), None));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn the_two_files_change_places() {
    let dir = temp_dir("recovery-swap");
    swap(&dir).unwrap();
    assert!(names(&dir).is_empty());

    put(&dir, FILE_NAME, "new", 2);
    put(&dir, KEPT_NAME, "kept", 1);
    swap(&dir).unwrap();
    assert_eq!(both(&dir), (is("kept", 1), is("new", 2)));
    assert_eq!(names(&dir), [KEPT_NAME, FILE_NAME]);

    // One alone takes the other's name.
    fs::remove_file(dir.join(KEPT_NAME)).unwrap();
    swap(&dir).unwrap();
    assert_eq!(both(&dir), (None, is("kept", 1)));
    swap(&dir).unwrap();
    assert_eq!(both(&dir), (is("kept", 1), None));
    let _ = fs::remove_dir_all(dir);
}

/// The folder as a swap leaves it when meloet ends after each of its renames.
#[test]
fn a_swap_stopped_at_any_rename_loses_neither_file() {
    let dir = temp_dir("recovery-swap-stopped");
    // After the first rename: the kept file is on its way, the recovery file in place.
    put(&dir, FILE_NAME, "new", 2);
    put(&dir, BETWEEN_NAME, "kept", 1);
    let Some(Found::Read(new)) = find(&dir) else {
        panic!("the recovery file reads");
    };
    assert_eq!(new.song.doc.name, "new");
    assert_eq!(
        both(&dir),
        (is("new", 2), is("kept", 1)),
        "as before the swap"
    );
    assert_eq!(names(&dir), [KEPT_NAME, FILE_NAME]);

    // After the second: the recovery file is the kept one, the kept file still on its way.
    fs::remove_dir_all(&dir).unwrap();
    fs::create_dir_all(&dir).unwrap();
    put(&dir, KEPT_NAME, "new", 2);
    put(&dir, BETWEEN_NAME, "kept", 1);
    let Some(Found::Read(kept)) = find_kept(&dir) else {
        panic!("the kept file reads");
    };
    assert_eq!(kept.song.doc.name, "new");
    assert_eq!(
        both(&dir),
        (is("kept", 1), is("new", 2)),
        "as after the swap"
    );
    assert_eq!(names(&dir), [KEPT_NAME, FILE_NAME]);

    // Both names taken (no swap leaves this): nothing is written over.
    put(&dir, BETWEEN_NAME, "third", 3);
    assert!(find(&dir).is_some());
    assert_eq!(both(&dir), (is("kept", 1), is("new", 2)));
    assert_eq!(held(&dir, BETWEEN_NAME), is("third", 3));
    let _ = fs::remove_dir_all(dir);
}

fn ask_write(writer: &Writer, name: &str) {
    writer.write(
        Box::new(song_with_notes(name, 3)),
        None,
        Cause::Sudden,
        Vec::new(),
        Vec::new(),
    );
}

#[test]
fn the_writer_sets_aside_what_was_written_before_and_writes_after_beside_it() {
    let dir = temp_dir("recovery-writer-aside");
    let writer = Writer::start(dir.clone());
    ask_write(&writer, "1");
    ask_write(&writer, "2");
    writer.set_aside();
    ask_write(&writer, "3");
    ask_write(&writer, "4");
    drop(writer);
    let (file, kept) = both(&dir);
    assert_eq!(file.map(|f| f.0).as_deref(), Some("4"));
    assert_eq!(
        kept.map(|k| k.0).as_deref(),
        Some("2"),
        "the write before the setting aside was done first"
    );

    let writer = Writer::start(dir.clone());
    writer.swap();
    ask_write(&writer, "5");
    drop(writer);
    let (file, kept) = both(&dir);
    assert_eq!(file.map(|f| f.0).as_deref(), Some("5"));
    assert_eq!(kept.map(|k| k.0).as_deref(), Some("4"));

    let writer = Writer::start(dir.clone());
    writer.remove_kept();
    drop(writer);
    assert_eq!(names(&dir), [FILE_NAME]);
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn a_remove_is_done_though_a_write_comes_right_after() {
    let dir = temp_dir("recovery-writer-remove");
    put(&dir, FILE_NAME, "old", 1);
    put(&dir, KEPT_NAME, "kept", 1);
    let writer = Writer::start(dir.clone());
    writer.remove();
    ask_write(&writer, "next");
    drop(writer);
    let (file, kept) = both(&dir);
    assert_eq!(file.map(|f| f.0).as_deref(), Some("next"));
    assert_eq!(kept, None, "the kept file of the song before is gone");
    let _ = fs::remove_dir_all(dir);
}
