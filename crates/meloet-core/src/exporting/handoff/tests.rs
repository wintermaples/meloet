use meloet_model::{Meter, Tempo, TempoMap, edit, lyrics, timeline};
use meloet_smf::smf;

use super::*;
use crate::export::fixture::{BAR, song};

fn ask(doc: &Doc, language: Language) -> Ask<'_> {
    Ask {
        doc,
        kits: &[],
        language,
        through_master: false,
        sample_rate: 48_000,
        bits: RecordFormat::Bits24,
        tail: ExportTail::UntilSilent,
    }
}

fn file<'a>(package: &'a Package, path: &str) -> &'a [u8] {
    let found = package.files.iter().find(|f| f.path() == path);
    match found {
        Some(FolderFile::Bytes { bytes, .. }) => bytes,
        _ => panic!("no {path} in {:?}", paths(package)),
    }
}

fn text(package: &Package, path: &str) -> String {
    String::from_utf8(file(package, path).to_vec()).unwrap()
}

fn paths(package: &Package) -> Vec<&str> {
    package.files.iter().map(FolderFile::path).collect()
}

/// The rows of a CSV file as written here: no cell holds a comma, a quote or a line end.
fn rows(package: &Package, path: &str) -> Vec<Vec<String>> {
    let text = text(package, path);
    let text = text.strip_prefix('\u{FEFF}').expect("a byte order mark");
    (text.split_terminator("\r\n"))
        .map(|line| line.split(',').map(str::to_owned).collect())
        .collect()
}

/// The seconds a tick of a MIDI file sounds at, from its tempos.
fn midi_seconds(tempos: &[(u64, u32)], division: u16, tick: u64) -> f64 {
    let mut seconds = 0.0;
    for (i, &(at, us)) in tempos.iter().enumerate() {
        let next = tempos.get(i + 1).map_or(u64::MAX, |t| t.0).min(tick);
        if next > at {
            seconds += (next - at) as f64 / f64::from(division) * f64::from(us) / 1e6;
        }
    }
    seconds
}

fn tempo(centi: u32) -> Tempo {
    Tempo::from_centi(centi).unwrap()
}

/// The song of the export's tests, with markers, lyrics and a meter change.
fn marked() -> Doc {
    let (doc, _) = song();
    let doc = timeline::add_meter_change(&doc, 3, Meter::new(3, 4).unwrap())
        .unwrap()
        .doc;
    let doc = timeline::add_marker(&doc, 0, "イントロ").unwrap().0.doc;
    let doc = timeline::add_marker(&doc, 4 * BAR, "サビ, 1")
        .unwrap()
        .0
        .doc;
    let doc = lyrics::add_lyric(&doc, BAR, "ああ　夢を").unwrap().0.doc;
    lyrics::add_lyric(&doc, 2 * BAR, "見てた").unwrap().0.doc
}

#[test]
fn the_package_holds_the_midi_the_tempo_map_the_lyrics_and_the_tracks() {
    let doc = marked();
    let package = package(&ask(&doc, Language::Ja));
    assert_eq!(package.audio_dir, "トラックの音");
    let names: Vec<String> = (doc.tracks.iter().enumerate())
        .map(|(i, t)| format!("{:02} {}.wav", i + 1, t.name))
        .collect();
    assert_eq!(package.audio_names, names);
    assert_eq!(
        paths(&package),
        [
            "はじめての曲.mid",
            "テンポマップ.mid",
            "テンポマップ.csv",
            "歌詞.txt",
            "トラックの一覧.csv",
            "はじめに読んでください.txt",
        ]
    );

    // The MIDI: the conductor, then the two keys tracks (the vocal track has no notes).
    let song_mid = smf::read(file(&package, "はじめての曲.mid")).unwrap();
    assert_eq!((song_mid.format, song_mid.division), (1, 1920));
    let names: Vec<Option<&str>> = song_mid.tracks.iter().map(|t| t.name.as_deref()).collect();
    let keys = (doc.tracks.iter()).filter(|t| !t.kind.is_vocal());
    let wanted: Vec<Option<&str>> = std::iter::once(Some("はじめての曲"))
        .chain(keys.map(|t| Some(t.name.as_str())))
        .collect();
    assert_eq!(names, wanted);
    assert!(song_mid.tracks[1].notes.len() > 10);
    let tempo_mid = smf::read(file(&package, "テンポマップ.mid")).unwrap();
    assert_eq!(tempo_mid.tracks.len(), 1);
    assert_eq!(tempo_mid.tracks[0].tempos, song_mid.tracks[0].tempos);
    assert_eq!(tempo_mid.tracks[0].meters, song_mid.tracks[0].meters);
    // The markers, as marker events of the first track.
    for name in ["イントロ", "サビ, 1"] {
        let mut event = vec![0xFF, 0x06, name.len() as u8];
        event.extend(name.as_bytes());
        let bytes = file(&package, "テンポマップ.mid");
        assert!(bytes.windows(event.len()).any(|w| w == event), "{name}");
    }

    // The tempo map, read back as a table.
    let map = TempoMap::new(&doc.timeline);
    let table = rows(&package, "テンポマップ.csv");
    assert_eq!(
        table[0],
        [
            "種類",
            "位置",
            "時間",
            "テンポ",
            "変わり方",
            "拍子",
            "マーカー"
        ]
    );
    let kinds: Vec<(&str, &str)> = table[1..].iter().map(|r| (&*r[0], &*r[1])).collect();
    assert_eq!(
        kinds,
        [
            ("拍子", "1. 1. 0000"),
            ("テンポ", "1. 1. 0000"),
            ("マーカー", "1. 1. 0000"),
            ("テンポ", "3. 1. 0000"),
            ("拍子", "4. 1. 0000"),
            ("テンポ", "5. 2. 0000"),
            ("マーカー", "5. 2. 0000"),
            ("テンポ", "7. 2. 0000"),
        ]
    );
    let ramp = &table[4];
    assert_eq!(&ramp[3..6], ["96.00", "次のテンポまでだんだん", ""]);
    assert_eq!(table[5][5], "3/4");
    // A cell with a comma is quoted.
    assert!(text(&package, "テンポマップ.csv").contains(",\"サビ, 1\"\r\n"));
    // Times are those of the song's tempo map.
    let at = |tick: u64| map.seconds_at(tick as f64);
    let clock_of = |s: f64| {
        let ms = (s * 1000.0 + 1e-6).floor() as u64;
        format!(
            "00:{:02}:{:02}.{:03}",
            ms / 60_000,
            ms / 1000 % 60,
            ms % 1000
        )
    };
    assert_eq!(table[4][2], clock_of(at(2 * BAR)));

    // The lyrics, a line each.
    let lyrics = text(&package, "歌詞.txt");
    let lines: Vec<&str> = lyrics.lines().collect();
    assert_eq!(lines[0], "位置\t時間\t歌詞");
    assert_eq!(
        lines[1],
        format!("2. 1. 0000\t{}\tああ　夢を", clock_of(at(BAR)))
    );
    assert_eq!(lines.len(), 3);

    // The tracks.
    let tracks = rows(&package, "トラックの一覧.csv");
    assert_eq!(tracks.len(), 1 + doc.tracks.len());
    let lead = &tracks[1];
    assert_eq!(lead[0..3], ["1", &*doc.tracks[0].name, "鍵盤"]);
    assert_eq!(lead[3], "meloet の音 (synthLead)");
    assert_eq!(lead[4], "meloet delay");
    assert_eq!(lead[8], "1 #09E0DB");
    assert_eq!(lead[9], format!("トラックの音/{}", package.audio_names[0]));
    assert_eq!(lead[10], "2");
    let drums = &tracks[2];
    assert_eq!((&*drums[6], &*drums[10]), ("L 30", "3"));
    let vocals = &tracks[3];
    assert_eq!((&*vocals[2], &*vocals[3], &*vocals[10]), ("歌", "", ""));

    let readme = text(&package, "はじめに読んでください.txt");
    assert!(readme.contains("トラックごとの音 3 本（wav、48000 Hz、24 ビット、ステレオ）"));
    assert!(readme.contains("マスターのエフェクトと音量は通していません"));
}

#[test]
fn the_midi_tempo_map_is_the_songs() {
    // Steps only: every tempo and meter is a point of the file.
    let doc = Doc::new_default();
    let doc = timeline::set_tempo(&doc, tempo(9_600)).map_or(doc, |e| e.doc);
    let doc = timeline::add_tempo_point(&doc, 2 * BAR, tempo(12_000))
        .unwrap()
        .doc;
    let doc = timeline::add_tempo_point(&doc, 5 * BAR + BAR / 2, tempo(10_400))
        .unwrap()
        .doc;
    let doc = timeline::add_meter_change(&doc, 4, Meter::new(6, 8).unwrap())
        .unwrap()
        .doc;
    let first = doc.tracks[0].id;
    let take = meloet_model::NewTake {
        origin: 0,
        length: 8 * BAR,
        notes: vec![meloet_model::song::Note {
            start: 7 * BAR,
            length: BAR,
            key: 60,
            velocity: 90,
            from: None,
            made: meloet_model::Made::Person,
        }],
        controls: Vec::new(),
    };
    let doc = edit::add_recording(&doc, first, vec![take], 0)
        .unwrap()
        .0
        .doc;
    let map = TempoMap::new(&doc.timeline);
    let package = package(&ask(&doc, Language::En));
    let read = smf::read(file(&package, "Tempo map.mid")).unwrap();
    let conductor = &read.tracks[0];
    assert_eq!(
        conductor.tempos,
        [
            (0, 625_000),
            (2 * BAR, 500_000),
            (5 * BAR + BAR / 2, 576_923)
        ]
    );
    let six_eight = map.tick_of_bar(4);
    assert_eq!(conductor.meters, [(0, 4, 2), (six_eight, 6, 3)]);
    for tick in (0..=8 * BAR).step_by(BAR as usize / 4) {
        let song = map.seconds_at(tick as f64);
        let file = midi_seconds(&conductor.tempos, read.division, tick);
        assert!((song - file).abs() < 1e-5, "at {tick}: {song} and {file}");
    }

    // A ramp is steps of a sixteenth note, close to the song's times.
    let (doc, _) = song();
    let map = TempoMap::new(&doc.timeline);
    let package = super::package(&ask(&doc, Language::En));
    let read = smf::read(file(&package, "はじめての曲.mid")).unwrap();
    let tempos = &read.tracks[0].tempos;
    assert!(tempos.len() > 20);
    for bar in 0..=6 {
        let tick = bar * BAR;
        let song = map.seconds_at(tick as f64);
        let file = midi_seconds(tempos, read.division, tick);
        assert!((song - file).abs() < 0.002, "bar {bar}: {song} and {file}");
    }
}

#[test]
fn names_in_english_and_names_that_clash() {
    let doc = marked();
    let doc = edit::rename_track(&doc, doc.tracks[1].id, "a/b")
        .unwrap()
        .doc;
    let mut doc = doc;
    doc.name = "Tempo map".into();
    let package = package(&ask(&doc, Language::En));
    assert_eq!(package.audio_dir, "Track audio");
    assert_eq!(package.audio_names[1], "02 a_b.wav");
    assert_eq!(
        paths(&package),
        [
            "Tempo map 2.mid",
            "Tempo map.mid",
            "Tempo map.csv",
            "Lyrics.txt",
            "Tracks.csv",
            "Read me first.txt",
        ]
    );
    let tracks = rows(&package, "Tracks.csv");
    assert_eq!(tracks[0][0..3], ["No.", "Name", "Kind"]);
    assert_eq!(tracks[3][2], "Vocal");
    assert_eq!(folder_name("Song", Language::En), "Song (handoff)");
    assert_eq!(folder_name("曲", Language::Ja), "曲（渡す用）");
    assert_eq!(folder_name("a/b.", Language::Ja), "a_b.（渡す用）");
}

#[test]
fn a_song_of_vocal_tracks_has_no_midi_of_tracks_nor_lyrics_file() {
    let doc = Doc::new_default();
    let (e, _) = edit::add_vocal_track(&doc, None, Language::Ja).unwrap();
    let doc = edit::delete_track(&e.doc, doc.tracks[0].id).unwrap().doc;
    let package = package(&ask(&doc, Language::Ja));
    assert_eq!(
        paths(&package),
        [
            "テンポマップ.mid",
            "テンポマップ.csv",
            "トラックの一覧.csv",
            "はじめに読んでください.txt",
        ]
    );
    let readme = text(&package, "はじめに読んでください.txt");
    assert!(!readme.contains("鍵盤のトラックの MIDI"));
    assert!(!readme.contains("歌詞"));
}
