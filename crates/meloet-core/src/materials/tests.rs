//! Names, folders and trials of the shelf's materials, with files the test
//! writes.

use std::f32::consts::TAU;

use super::*;
use crate::audiofiles::wav::CacheWav;
use crate::settings::temp_dir;

fn never() -> bool {
    false
}

fn tempo(bpm: f64) -> Option<Tempo> {
    Tempo::from_bpm(bpm)
}

/// `seconds` of a hit every beat at `bpm` (a 1 kHz burst that dies away in 30 ms).
fn clicks(path: &Path, rate: u32, channels: u8, seconds: f32, bpm: f32) {
    let mut wav = CacheWav::create(path, rate, channels).unwrap();
    let frames = (seconds * rate as f32) as usize;
    let beat = (60.0 / bpm * rate as f32) as usize;
    let samples: Vec<f32> = (0..frames)
        .flat_map(|i| {
            let k = i % beat;
            let t = k as f32 / rate as f32;
            let s = 0.8 * (TAU * 1_000.0 * t).sin() * (-t / 0.006).exp();
            std::iter::repeat_n(s, usize::from(channels))
        })
        .collect();
    wav.write(&samples).unwrap();
    wav.finish().unwrap();
}

#[test]
fn a_tempo_is_read_from_a_name_marked_with_bpm() {
    for (name, want) in [
        ("kickloop_120bpm", 120.0),
        ("Drums 92.5 BPM", 92.5),
        ("BPM_140_Loop", 140.0),
        ("loop-bpm87", 87.0),
        ("Pad (128BPM) Am", 128.0),
    ] {
        assert_eq!(name_tempo(name, None), tempo(want), "{name}");
    }
    assert_eq!(name_tempo("kick_tight_01", Some(0.4)), None);
    assert_eq!(name_tempo("noise_900bpm", None), None);
}

#[test]
fn a_plain_number_is_a_tempo_only_when_the_file_is_whole_beats_long_at_it() {
    // 16 beats at 96 are 10 s.
    assert_eq!(name_tempo("loop_96_Am", Some(10.0)), tempo(96.0));
    assert_eq!(name_tempo("loop_96_Am", Some(10.1)), tempo(96.0));
    assert_eq!(name_tempo("loop_96_Am", Some(9.75)), None);
    assert_eq!(name_tempo("loop_96_Am", None), None);
    // Half a second at 120 is one beat: a hit with a number, not a loop.
    assert_eq!(name_tempo("snare_120", Some(0.5)), None);
    assert_eq!(name_tempo("riser_128", Some(7.5)), tempo(128.0));
    assert_eq!(name_tempo("take_1000", Some(60.0)), None);
}

#[test]
fn a_key_is_read_from_a_part_of_the_name() {
    let key = |root, minor| Some(MaterialKey { root, minor });
    assert_eq!(name_key("Bass_Am_120"), key(9, true));
    assert_eq!(name_key("Pad F# maj"), key(6, false));
    assert_eq!(name_key("Lead_Bbm"), key(10, true));
    assert_eq!(name_key("Keys_C_Ebmin"), key(3, true));
    assert_eq!(name_key("gtr_E♭"), key(3, false));
    assert_eq!(name_key("Gtr_C"), key(0, false));
    assert_eq!(name_key("kick_808_long"), None);
    assert_eq!(name_key("Amazing_am_cm"), None);
}

#[test]
fn a_tempo_is_folded_to_the_one_nearest_the_song() {
    assert_eq!(fold_tempo(174.0, 87.0), 87.0);
    assert_eq!(fold_tempo(120.0, 96.0), 120.0);
    assert_eq!(fold_tempo(60.0, 130.0), 120.0);
    assert_eq!(fold_tempo(70.0, 140.0), 140.0);
}

#[test]
fn a_folder_is_looked_through_in_the_order_of_names_without_hidden_ones() {
    let dir = temp_dir("r14x3-materials");
    std::fs::create_dir_all(dir.join("ドラム/キック")).unwrap();
    std::fs::create_dir_all(dir.join(".trash")).unwrap();
    clicks(&dir.join("b loop 120bpm.wav"), 48_000, 2, 2.0, 120.0);
    clicks(&dir.join("a.wav"), 44_100, 1, 0.5, 120.0);
    clicks(&dir.join("ドラム/キック/kick.WAV"), 48_000, 1, 0.25, 120.0);
    clicks(&dir.join(".trash/old.wav"), 48_000, 1, 0.25, 120.0);
    std::fs::write(dir.join("notes.txt"), "not audio").unwrap();
    std::fs::write(dir.join("broken.wav"), "not audio either").unwrap();
    let mut found = Vec::new();
    let (missing, cut) = scan_folder(&dir, 100, &never, &mut |b| found.extend(b));
    assert_eq!((missing, cut), (false, false));
    let rels: Vec<&str> = found.iter().map(|f| f.rel.as_str()).collect();
    assert_eq!(
        rels,
        ["a.wav", "b loop 120bpm.wav", "ドラム/キック/kick.WAV"]
    );
    assert_eq!((found[0].frames, found[0].rate), (Some(22_050), 44_100));
    assert_eq!((found[1].frames, found[1].rate), (Some(96_000), 48_000));

    let mut few = Vec::new();
    let (_, cut) = scan_folder(&dir, 2, &never, &mut |b| few.extend(b));
    assert!(cut);
    assert_eq!(few.len(), 2);

    let (missing, _) = scan_folder(&dir.join("nothing here"), 10, &never, &mut |_| {});
    assert!(missing);
    assert!(found.iter().all(|f| !f.online_only));
}

#[test]
fn a_file_whose_bytes_are_elsewhere_is_listed_without_being_opened() {
    let dir = temp_dir("r14x3-materials");
    clicks(&dir.join("here 120bpm.wav"), 48_000, 1, 2.0, 120.0);
    // Opened, neither would read as audio: listed only when nothing opened them.
    std::fs::write(dir.join("cloud pad_Am_90bpm.wav"), "not audio").unwrap();
    std::fs::write(dir.join("broken.wav"), "not audio").unwrap();
    std::fs::write(dir.join("cloud notes.txt"), "not audio").unwrap();
    let asked = std::cell::RefCell::new(Vec::new());
    let elsewhere = |path: &Path, meta: &std::fs::Metadata| {
        assert!(meta.is_file());
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        asked.borrow_mut().push(name.clone());
        name.starts_with("cloud")
    };
    let mut found = Vec::new();
    let (missing, cut) = scan_folder_with(&dir, 100, &never, &elsewhere, &mut |b| found.extend(b));
    assert_eq!((missing, cut), (false, false));
    let listed: Vec<(&str, Option<u64>, u32, bool)> = (found.iter())
        .map(|f| (f.rel.as_str(), f.frames, f.rate, f.online_only))
        .collect();
    assert_eq!(
        listed,
        [
            ("cloud pad_Am_90bpm.wav", None, 0, true),
            ("here 120bpm.wav", Some(96_000), 48_000, false),
        ]
    );
    // Only audio files are asked about.
    let mut asked = asked.into_inner();
    asked.sort();
    assert_eq!(
        asked,
        ["broken.wav", "cloud pad_Am_90bpm.wav", "here 120bpm.wav"]
    );
}

/// A file marked offline (as OneDrive's "online only" files are; `SetFileAttributesW` takes
/// the two `RECALL_*` attributes without setting them) is listed while it is held open with
/// no sharing: nothing opened it. A file held so that is not marked cannot be read, and is
/// not listed.
#[cfg(windows)]
#[test]
fn a_file_marked_offline_on_windows_is_listed_and_never_opened() {
    use std::os::windows::fs::OpenOptionsExt;
    let attrib = |sign: &str, path: &Path| {
        let out = std::process::Command::new("attrib")
            .arg(sign)
            .arg(path)
            .output()
            .unwrap();
        assert!(out.status.success(), "attrib {sign}: {out:?}");
    };
    let hold = |path: &Path| {
        std::fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(path)
            .unwrap()
    };
    let dir = temp_dir("r14x3-materials");
    let (cloud, held, here) = (
        dir.join("雲 120bpm.wav"),
        dir.join("held.wav"),
        dir.join("here.wav"),
    );
    for path in [&cloud, &held, &here] {
        clicks(path, 48_000, 1, 1.0, 120.0);
    }
    attrib("+O", &cloud);
    let holds = (hold(&cloud), hold(&held));
    assert!(
        std::fs::File::open(&held).is_err(),
        "a file held so cannot be opened"
    );
    let mut found = Vec::new();
    scan_folder(&dir, 100, &never, &mut |b| found.extend(b));
    drop(holds);
    attrib("-O", &cloud);
    let listed: Vec<(&str, Option<u64>, bool)> = (found.iter())
        .map(|f| (f.rel.as_str(), f.frames, f.online_only))
        .collect();
    assert_eq!(
        listed,
        [
            ("here.wav", Some(48_000), false),
            ("雲 120bpm.wav", None, true)
        ]
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_loop_with_a_tempo_is_brought_to_the_song_s_tempo_and_rate() {
    let dir = temp_dir("r14x3-materials");
    let file = dir.join("loop 120bpm.wav");
    clicks(&file, 44_100, 2, 8.0, 120.0);
    let ask = TrialAsk {
        path: file.clone(),
        rate: 48_000,
        song_bpm: 96.0,
        meter: Meter::FOUR_FOUR,
        tempo: Some(120.0),
        guess: false,
        play: true,
    };
    let trial = prepare_trial(&ask, &never).unwrap();
    assert_eq!((trial.frames, trial.file_rate), (Some(352_800), 44_100));
    assert_eq!(trial.guessed, None);
    let sound = trial.sound.unwrap();
    // 8 s at 120 heard at 96 are 10 s.
    assert!(
        (sound.frames() as i64 - 480_000).abs() <= 2,
        "{}",
        sound.frames()
    );
    assert_eq!(sound.left.len(), sound.right.len());

    // A one-shot keeps its speed, and only changes its rate.
    let hit = TrialAsk {
        tempo: None,
        ..ask.clone()
    };
    let sound = prepare_trial(&hit, &never).unwrap().sound.unwrap();
    assert!(
        (sound.frames() as i64 - 384_000).abs() <= 2,
        "{}",
        sound.frames()
    );
}

#[test]
fn the_onsets_say_the_tempo_of_a_loop_with_none_in_its_name() {
    let dir = temp_dir("r14x3-materials");
    let file = dir.join("groove.wav");
    clicks(&file, 48_000, 1, 8.0, 120.0);
    let ask = TrialAsk {
        path: file,
        rate: 48_000,
        song_bpm: 96.0,
        meter: Meter::FOUR_FOUR,
        tempo: None,
        guess: true,
        play: false,
    };
    let trial = prepare_trial(&ask, &never).unwrap();
    assert_eq!(trial.guessed, Some(tempo(120.0)));
    assert!(trial.sound.is_none());

    let one = dir.join("one.wav");
    clicks(&one, 48_000, 1, 0.4, 120.0);
    let trial = prepare_trial(&TrialAsk { path: one, ..ask }, &never).unwrap();
    assert_eq!(trial.guessed, Some(None), "a single hit keeps no beat");
}

#[test]
fn a_file_that_is_not_there_or_does_not_read_says_so() {
    let dir = temp_dir("r14x3-materials");
    let ask = TrialAsk {
        path: dir.join("gone.wav"),
        rate: 48_000,
        song_bpm: 120.0,
        meter: Meter::FOUR_FOUR,
        tempo: None,
        guess: false,
        play: true,
    };
    assert_eq!(prepare_trial(&ask, &never).unwrap_err(), Problem::Missing);
    std::fs::write(dir.join("bad.wav"), "nothing").unwrap();
    let bad = TrialAsk {
        path: dir.join("bad.wav"),
        ..ask.clone()
    };
    assert_eq!(
        prepare_trial(&bad, &never).unwrap_err(),
        Problem::Unreadable
    );
    let file = dir.join("long.wav");
    clicks(&file, 48_000, 1, 4.0, 120.0);
    let given_up = TrialAsk { path: file, ..ask };
    assert_eq!(
        prepare_trial(&given_up, &|| true).unwrap_err(),
        Problem::Stopped
    );
}
