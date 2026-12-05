use std::sync::Arc;

use meloet_model::freeze::{baked_audio_id, freeze_track, sound_track};
use meloet_model::{
    AudioSource, AutoTarget, BakeKey, Baked, Doc, Gain, InstrumentRef, Language, NewTake,
    OutputSetting, PluginOutputs, PluginRef, Song, StripId, TICKS_PER_QUARTER, TickRange, TrackId,
    automation, edit, mixer,
};
use meloet_songfile::{decode, encode};

use super::*;
use crate::exporting::pack::{PackPlan, PackRender, folder_name, render_doc, render_names};

const BAR: u64 = 4 * TICKS_PER_QUARTER;

fn surge() -> PluginRef {
    let outputs = PluginOutputs::new(
        1,
        [OutputSetting {
            gain: Gain::from_db(-3.0),
            ..OutputSetting::new("b")
        }],
    );
    PluginRef::new(
        "vst3:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA",
        "Surge XT",
        "Surge Synth Team",
        "/old/Surge XT.vst3",
    )
    .with_state(Arc::from([1u8, 2, 3, 250]))
    .with_outputs(outputs)
}

fn comp() -> PluginRef {
    PluginRef::new(
        "lv2:urn:zam:ZamComp",
        "ZamComp",
        "Damien Zammit",
        "/old/ZamComp.lv2",
    )
    .with_state(Arc::from([9u8; 40]))
}

fn notes(doc: &Doc, track: TrackId, at: u64) -> Doc {
    let take = NewTake {
        origin: at,
        length: BAR,
        notes: Vec::new(),
        controls: Vec::new(),
    };
    (edit::add_recording(doc, track, vec![take], 0).unwrap().0).doc
}

/// Track 1 with notes in bar 2 and the built-in sound; track 2 playing Surge XT through
/// ZamComp, with notes in bars 3 and 5.
fn song() -> (Song, TrackId, TrackId) {
    let mut song = Song::new_default();
    let first = song.doc.tracks[0].id;
    song.doc = notes(&song.doc, first, BAR);
    let instrument = InstrumentRef::Plugin(Arc::new(surge()));
    let (e, second) = edit::add_track(&song.doc, None, instrument, Language::Ja).unwrap();
    song.doc = notes(&e.doc, second, 2 * BAR);
    song.doc = notes(&song.doc, second, 4 * BAR);
    let strip = StripId::Track(second);
    song.doc = (mixer::add_plugin_effect(&song.doc, strip, 1, Arc::new(comp())).unwrap()).doc;
    // A lane of the instrument's: in the baked sound.
    let target = AutoTarget::Instrument { param: 7 };
    let (e, lane) = automation::add_lane(&song.doc, second, target, false).unwrap();
    let (e, _, _) = automation::add_point(&e.doc, lane, BAR, Some(0.25), 0.5).unwrap();
    song.doc = e.doc;
    (song, first, second)
}

fn baked(track: TrackId, file: &str) -> Baked {
    Baked {
        track,
        key: BakeKey([7; 16]),
        source: Arc::new(AudioSource {
            id: baked_audio_id(track),
            uid: [track.0 as u8; 16],
            file: file.to_owned(),
            frames: 48_000,
            sample_rate: 48_000,
            channels: 2,
            bits: Some(32),
            sha256: None,
        }),
        start: 0,
        insured: false,
    }
}

#[test]
fn the_key_of_a_track_with_plugins_is_the_same_after_the_song_file() {
    let (song, first, second) = song();
    let back = decode(&encode(&song)).unwrap();
    for track in [first, second] {
        assert_eq!(
            bake_key(&back.doc, track),
            bake_key(&song.doc, track),
            "{track:?}"
        );
    }
    // And the state is in it: another state, another key.
    let place = PluginPlace::Instrument(second);
    let mut other = song.clone();
    meloet_model::mixer::with_plugin_state(&mut other, place, vec![4, 5, 6]);
    assert_ne!(bake_key(&other.doc, second), bake_key(&song.doc, second));
}

#[test]
fn the_plan_keeps_the_baked_sounds_of_frozen_tracks_it_does_not_render_and_marks_the_copies() {
    let (mut song, first, second) = song();
    song.doc = freeze_track(&song.doc, first).unwrap().doc;
    song.session.baked = vec![
        baked(first, "ピアノ（フリーズ）.wav"),
        baked(second, "old.wav"),
    ];

    // Track 2 is rendered: its old baked sound is not kept.
    let plan = PackPlan::new(&song, vec![second], Vec::new(), 0);
    assert_eq!(
        plan.song.session.baked,
        vec![baked(first, "ピアノ（フリーズ）.wav")]
    );
    assert_eq!(plan.song.doc, song.doc, "the song itself is as it is");
    assert_eq!(plan.span(), TickRange::new(2 * BAR, 5 * BAR));
    let view = plan.view();
    assert_eq!((view.audio, view.baked, view.unbaked), (1, 1, 0));

    // Track 2 cannot render here: the baked sound the song has is copied, as one of a pack.
    let plan = PackPlan::new(&song, Vec::new(), vec![baked(second, "old.wav")], 1);
    let insured: Vec<(TrackId, bool)> = (plan.song.session.baked.iter())
        .map(|b| (b.track, b.insured))
        .collect();
    assert_eq!(insured, [(first, false), (second, true)]);
    assert_eq!(plan.span(), None);
    let view = plan.view();
    assert_eq!((view.audio, view.baked, view.unbaked), (1, 1, 1));
}

#[test]
fn what_is_rendered_is_the_sound_of_each_track_alone() {
    let (song, first, second) = song();
    let doc = render_doc(&song.doc, &[second]).unwrap();
    assert_eq!(doc.tracks.len(), 1);
    assert_eq!(*doc.tracks[0], sound_track(song.doc.track(second).unwrap()));
    assert!(doc.returns.iter().all(|r| r.muted));
    assert!(doc.master.inserts.iter().all(Option::is_none));
    assert_eq!(doc.timeline, song.doc.timeline);
    // Nothing to render: no track, and no plugin of the song is loaded.
    let none = render_doc(&song.doc, &[]).unwrap();
    assert!(none.tracks.is_empty());
    assert!(
        none.returns
            .iter()
            .all(|r| r.channel.inserts.iter().all(Option::is_none))
    );
    let _ = first;
}

#[test]
fn names_never_take_the_name_of_a_file_the_song_keeps() {
    let (mut song, first, second) = song();
    song.doc = freeze_track(&song.doc, first).unwrap().doc;
    let surge = song.doc.track(second).unwrap().name.clone();
    let taken = format!("{surge}（箱詰め）.wav");
    song.session.baked = vec![baked(first, &taken)];
    let names = render_names(&song, &[second, first], Language::Ja);
    let first_name = song.doc.track(first).unwrap().name.clone();
    assert_eq!(
        names,
        [
            format!("{surge}（箱詰め） 2.wav"),
            format!("{first_name}（箱詰め）.wav")
        ]
    );
    assert_eq!(
        folder_name("はじめての曲", Language::Ja),
        "はじめての曲（箱詰め）"
    );
    assert_eq!(folder_name("My song", Language::En), "My song (packed)");
    assert_eq!(folder_name("a/b", Language::Ja), "a_b（箱詰め）");
}

#[test]
fn the_song_file_names_each_rendering_as_a_sound_that_came_in_a_pack() {
    let (song, _, second) = song();
    let pack = PackSong {
        song: song.clone(),
        file: "はじめての曲.meloet".to_owned(),
        renders: vec![PackRender {
            track: second,
            file: "Surge XT（箱詰め）.wav".to_owned(),
        }],
        start: 2 * BAR,
    };
    let file = RenderedFile {
        frames: 96_000,
        sample_rate: 44_100,
        channels: 2,
        bits: 32,
    };
    // The states the plugins said are the song's in the file, and its key is of them.
    let live = vec![(PluginPlace::Instrument(second), vec![4u8, 5, 6])];
    let back = decode(&song_bytes(&pack, &[file], &live)).unwrap();
    let [b] = &back.session.baked[..] else {
        panic!("{:?}", back.session.baked);
    };
    assert!(b.insured);
    assert_eq!(b.track, second);
    assert_eq!(b.start, 2 * BAR);
    assert_eq!(
        (b.source.frames, b.source.sample_rate, b.source.bits),
        (96_000, 44_100, Some(32))
    );
    assert_eq!(b.source.file, "Surge XT（箱詰め）.wav");
    assert_eq!(Some(b.key), bake_key(&back.doc, second));
    let state = back
        .doc
        .plugin(PluginPlace::Instrument(second))
        .unwrap()
        .state
        .clone();
    assert_eq!(&*state, &[4, 5, 6]);
    // Not frozen: it stands in only when it is needed.
    assert!(!back.doc.is_frozen(second));
}

#[test]
fn a_pack_takes_only_the_files_an_sfz_uses_and_it_plays_from_them() {
    let root = meloet_testkit::temp_dir("pack-sfz");
    // This PC's copy, holding beside what it uses what a copy made before may hold.
    let copy = root.join("sf2/sfz/Kit.sfz");
    std::fs::create_dir_all(copy.join("samples")).unwrap();
    std::fs::create_dir_all(copy.join(".hidden")).unwrap();
    std::fs::write(
        copy.join("Kit.sfz"),
        "<region> sample=samples/kick.wav key=36",
    )
    .unwrap();
    meloet_testkit::write_wav(
        &copy.join("samples/kick.wav"),
        48_000,
        1,
        16,
        4_800,
        |i, _| 0.5 * (i as f32 * 0.05).sin(),
    );
    std::fs::write(
        copy.join("meloet-sfz.json"),
        r#"{"sfz":"Kit.sfz","sha256":"","bytes":0}"#,
    )
    .unwrap();
    std::fs::write(copy.join("secret.txt"), "private").unwrap();
    std::fs::write(copy.join(".hidden/key"), "private").unwrap();

    let mut song = Song::new_default();
    let kit = InstrumentRef::Sfz(Arc::new(meloet_model::SfzRef {
        file: "Kit.sfz".into(),
        sha256: "".into(),
        name: "Kit".into(),
        kit: true,
        kept: meloet_model::Kept::NONE,
    }));
    song.doc = edit::add_track(&song.doc, None, kit, Language::Ja)
        .unwrap()
        .0
        .doc;
    let none = |_: &str| None;
    let sfz = |file: &str| (file == "Kit.sfz").then(|| copy.clone());
    let find = Finding {
        audio: &none,
        sf2: &none,
        sfz: &sfz,
    };
    let ask = PackAsk {
        song,
        renders: Vec::new(),
        start: 0,
        language: Language::Ja,
        into_files: false,
    };
    let packed: Vec<(String, PathBuf)> = (folder_out(ask, &find).files.into_iter())
        .filter_map(|f| match f {
            FolderFile::Copy { path, from } if path.starts_with(SFZ_DIR) => Some((path, from)),
            _ => None,
        })
        .collect();
    let paths: Vec<&str> = packed.iter().map(|(p, _)| p.as_str()).collect();
    assert_eq!(
        paths,
        [
            "SFZ/Kit.sfz/Kit.sfz",
            "SFZ/Kit.sfz/meloet-sfz.json",
            "SFZ/Kit.sfz/samples/kick.wav"
        ]
    );
    // Put in a folder as the box is, and read as the PC that opens the box reads it.
    let boxed = root.join("box");
    for (path, from) in &packed {
        let to = boxed.join(path);
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        std::fs::copy(from, &to).unwrap();
    }
    let folder = boxed.join("SFZ/Kit.sfz");
    let opened = meloet_sound::sfz::SfzFile::open_copy(&folder.join("Kit.sfz"), &folder).unwrap();
    assert_eq!(opened.load(1).unwrap().keys(), [36]);
    let _ = std::fs::remove_dir_all(&root);
}

fn readme_of(ask: PackAsk) -> String {
    let none = |_: &str| None;
    let find = Finding {
        audio: &none,
        sf2: &none,
        sfz: &none,
    };
    let out = folder_out(ask, &find);
    let name = readme_name(Language::Ja);
    let Some(FolderFile::Bytes { bytes, .. }) = out.files.iter().find(|f| f.path() == name) else {
        panic!("no readme");
    };
    String::from_utf8(bytes.clone()).unwrap()
}

#[test]
fn the_readme_names_only_the_folders_the_pack_has() {
    let (song, _, second) = song();
    let ask = |renders: Vec<PackRender>| PackAsk {
        song: song.clone(),
        renders,
        start: 0,
        language: Language::Ja,
        into_files: false,
    };
    // No audio file is found and nothing is rendered: no 「音/」.
    let text = readme_of(ask(Vec::new()));
    assert!(!text.contains("音/"), "{text}");
    assert!(!text.contains("箱詰め）.wav"), "{text}");
    assert!(!text.contains("SF2/") && !text.contains("SFZ/"), "{text}");
    assert!(text.contains(".meloet : 曲のファイル。"), "{text}");
    // A rendering goes into 「音/」.
    let text = readme_of(ask(vec![PackRender {
        track: second,
        file: "Surge XT（箱詰め）.wav".to_owned(),
    }]));
    assert!(text.contains("- 音/ : 曲の音のファイル。"), "{text}");
    assert!(text.contains("箱詰め）.wav"), "{text}");
}
