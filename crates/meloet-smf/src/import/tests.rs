use meloet_model::{
    BuiltinInstrument, Doc, InstrumentRef, Language, Meter, StepKind, Tempo, Timeline,
};

use super::*;
use crate::smf::{Smf, SmfNote, SmfTrack};

const BAR: u64 = 7_680;

fn note(start: u64, end: u64, channel: u8, key: u8) -> SmfNote {
    SmfNote {
        start,
        end,
        channel,
        key,
        velocity: 100,
    }
}

/// Format 1, 480 a quarter note: a conductor track (100 bpm, 3/4, 4/4 at bar 3), a piano
/// (program 0), a finger bass (program 33, said before its notes) and drums on channel 10.
fn band() -> Smf {
    let q = 480;
    let conductor = SmfTrack {
        name: Some("Conductor".into()),
        tempos: vec![(0, 600_000)],
        meters: vec![(0, 3, 2), (6 * q, 4, 2)],
        ..SmfTrack::default()
    };
    let piano = SmfTrack {
        name: Some("Piano".into()),
        notes: vec![note(0, q, 0, 60), note(q, 2 * q, 0, 64)],
        programs: vec![(0, 0, 0)],
        ..SmfTrack::default()
    };
    let bass = SmfTrack {
        name: Some("Bass".into()),
        notes: vec![note(0, 4 * q, 1, 36)],
        programs: vec![(0, 1, 33)],
        ..SmfTrack::default()
    };
    let drums = SmfTrack {
        name: None,
        notes: vec![note(0, 10, 9, 36), note(q, q + 10, 9, 38)],
        ..SmfTrack::default()
    };
    Smf {
        format: 1,
        division: q as u16,
        tracks: vec![conductor, piano, bass, drums],
    }
}

#[test]
fn a_note_is_placed_in_meloets_ticks_from_the_origin() {
    let n = note(240, 480, 0, 60);
    assert_eq!(placed(&n, 480, BAR), (BAR + 960, 960));
    // A note of no length is one tick long.
    assert_eq!(placed(&note(5, 5, 0, 60), 96, 0), (100, 1));
}

#[test]
fn each_track_and_channel_is_a_part_with_its_program() {
    let parts = parts(&band());
    let seen: Vec<_> = (parts.iter())
        .map(|p| {
            (
                p.track,
                p.channel,
                p.name.as_deref(),
                p.program,
                p.notes.len(),
            )
        })
        .collect();
    assert_eq!(
        seen,
        [
            (1, 0, Some("Piano"), Some(0), 2),
            (2, 1, Some("Bass"), Some(33), 1),
            (3, 9, None, None, 2),
        ]
    );
    let sounds: Vec<_> = parts.iter().map(instrument_of).collect();
    assert_eq!(
        sounds,
        [
            InstrumentRef::Builtin(BuiltinInstrument::GrandPiano),
            InstrumentRef::Builtin(BuiltinInstrument::FingerBass),
            InstrumentRef::Builtin(BuiltinInstrument::StudioKit),
        ]
    );
}

#[test]
fn a_format_0_file_is_split_by_channel_in_the_order_of_their_first_note() {
    let track = SmfTrack {
        notes: vec![note(0, 10, 9, 36), note(5, 20, 2, 60), note(8, 9, 9, 42)],
        programs: vec![(0, 2, 48), (100, 2, 0)],
        ..SmfTrack::default()
    };
    let file = Smf {
        format: 0,
        division: 96,
        tracks: vec![track],
    };
    let parts = parts(&file);
    assert_eq!(
        (parts.iter())
            .map(|p| (p.channel, p.program))
            .collect::<Vec<_>>(),
        [(9, None), (2, Some(48))]
    );
    assert_eq!(
        instrument_of(&parts[1]),
        InstrumentRef::Builtin(BuiltinInstrument::Strings)
    );
}

#[test]
fn every_program_has_a_sound_or_the_piano_and_kits_follow_gm2() {
    let none: Vec<u8> = (0..=127).filter(|&p| gm_instrument(p).is_none()).collect();
    assert_eq!(
        none,
        [
            47, 113, 115, 116, 117, 118, 119, 120, 121, 122, 123, 124, 125, 126, 127
        ]
    );
    assert_eq!(gm_instrument(29), Some(BuiltinInstrument::GuitarDistortion));
    assert_eq!(gm_instrument(56), Some(BuiltinInstrument::Trumpet));
    assert_eq!(gm_instrument(81), Some(BuiltinInstrument::SynthLead));
    let piano = MidiPart {
        track: 0,
        channel: 3,
        name: None,
        program: Some(120),
        notes: Vec::new(),
    };
    assert_eq!(instrument_of(&piano), InstrumentRef::GRAND_PIANO);
    assert_eq!(gm_kit(Some(25)), BuiltinInstrument::ElectroKit);
    assert_eq!(gm_kit(Some(40)), BuiltinInstrument::BrushKit);
    assert_eq!(gm_kit(Some(0)), BuiltinInstrument::StudioKit);
}

fn song_timeline(bpm: u32, num: u8, den: u8) -> Timeline {
    Timeline::new(
        Tempo::from_centi(bpm * 100).unwrap(),
        Meter::new(num, den).unwrap(),
    )
}

#[test]
fn a_file_with_no_tempo_is_120_in_4_4_and_like_such_a_song_changes_nothing() {
    let file = Smf {
        format: 0,
        division: 96,
        tracks: vec![SmfTrack::default()],
    };
    let theirs = file_timeline(&file);
    assert_eq!(theirs.first_tempo().bpm(), 120.0);
    assert_eq!(theirs.first_meter(), Meter::FOUR_FOUR);
    assert_eq!(theirs.changes(), 0);
    let song = song_timeline(120, 4, 4);
    assert_eq!(timeline_taken(&song, &theirs, 0, 96), song);
    assert_eq!(timeline_taken(&song, &theirs, 3 * BAR, 96), song);
    assert_ne!(
        timeline_taken(&song_timeline(96, 4, 4), &theirs, 0, 96),
        song_timeline(96, 4, 4)
    );
}

#[test]
fn the_files_tempo_and_meters_go_in_from_the_bar_it_goes_to() {
    let file = band();
    let theirs = file_timeline(&file);
    assert_eq!(theirs.changes(), 1);
    let song = song_timeline(96, 4, 4);
    // At the head the head takes them; the 4/4 of the file's bar 3 is the song's bar 3.
    let at_head = timeline_taken(&song, &theirs, 0, file.division);
    assert_eq!(at_head.tempo.bpm(), 100.0);
    assert_eq!(at_head.meter, Meter::new(3, 4).unwrap());
    assert_eq!(
        at_head.meter_changes,
        [MeterChange {
            bar: 2,
            meter: Meter::FOUR_FOUR
        }]
    );
    assert!(at_head.tempo_points.is_empty());
    // From bar 3 of the song (bar index 2): a point and two meter changes there.
    let later = timeline_taken(&song, &theirs, 2 * BAR, file.division);
    assert_eq!(later.tempo.bpm(), 96.0);
    assert_eq!(
        (later.tempo_points.iter())
            .map(|p| (p.tick, p.tempo.bpm()))
            .collect::<Vec<_>>(),
        [(2 * BAR, 100.0)]
    );
    assert_eq!(
        (later.meter_changes.iter())
            .map(|c| (c.bar, c.meter.num()))
            .collect::<Vec<_>>(),
        [(2, 3), (4, 4)]
    );
    assert_eq!(later.check(), Ok(()));
}

#[test]
fn a_meter_meloet_has_not_and_one_off_a_bar_are_dealt_with() {
    let track = SmfTrack {
        // 13/8 is passed by; the 3/4 a beat into the second bar goes to the third.
        meters: vec![(0, 13, 3), (480 * 4 + 480, 3, 2)],
        ..SmfTrack::default()
    };
    let file = Smf {
        format: 0,
        division: 480,
        tracks: vec![track],
    };
    let taken = timeline_taken(&song_timeline(120, 4, 4), &file_timeline(&file), 0, 480);
    assert_eq!(taken.meter, Meter::FOUR_FOUR);
    assert_eq!(
        taken.meter_changes,
        [MeterChange {
            bar: 2,
            meter: Meter::new(3, 4).unwrap()
        }]
    );
}

#[test]
fn the_file_becomes_keys_tracks_with_one_clip_each_as_one_step() {
    let doc = Doc::new_default();
    let file = band();
    let made = import_edit(&doc, &file, BAR, false, Language::En, 1024).unwrap();
    assert_eq!(
        made.edit.step,
        StepKind::ImportMidi {
            tracks: 3,
            notes: 5
        }
    );
    assert_eq!(made.notes, 5);
    let new = &made.edit.doc;
    assert_eq!(new.tracks.len(), 4);
    assert_eq!(new.timeline, doc.timeline);
    let names: Vec<&str> = new.tracks[1..].iter().map(|t| t.name.as_str()).collect();
    // The track the file does not name keeps its sound's name.
    assert_eq!(names[..2], ["Piano", "Bass"]);
    assert_eq!(names[2], new.tracks[3].instrument.track_name(Language::En));
    for (track, clip) in made.tracks.iter().zip(&made.clips) {
        let (t, c) = new.clip(*clip).unwrap();
        assert_eq!(t.id, *track);
        assert_eq!(c.start, BAR);
        assert_eq!(c.end, 2 * BAR);
        assert_eq!(c.name, t.name);
    }
    let (_, piano) = new.clip(made.clips[0]).unwrap();
    let take = &piano.active_take().take;
    let starts: Vec<(u64, u64, u8)> = (take.notes.iter())
        .map(|n| (n.start, n.length, n.key))
        .collect();
    assert_eq!(starts, [(0, 1920, 60), (1920, 1920, 64)]);

    // With the file's tempo and meter, in the same step.
    let made = import_edit(&doc, &file, 0, true, Language::En, 1024).unwrap();
    assert_eq!(made.edit.doc.timeline.tempo.bpm(), 100.0);
    assert_eq!(made.edit.doc.timeline.meter, Meter::new(3, 4).unwrap());
    // A 3/4 bar is 5760: the bass of 4 quarters ends in the second bar.
    let (_, bass) = made.edit.doc.clip(made.clips[1]).unwrap();
    assert_eq!(bass.end, 2 * 5_760);
}

#[test]
fn every_note_of_the_file_goes_into_one_clip_of_a_keys_track_as_one_step() {
    let doc = Doc::new_default();
    let track = doc.tracks[0].id;
    let made = import_into(&doc, &band(), track, BAR).unwrap();
    assert_eq!(
        made.edit.step,
        StepKind::ImportMidi {
            tracks: 0,
            notes: 5
        }
    );
    assert!(made.tracks.is_empty());
    let new = &made.edit.doc;
    assert_eq!(new.tracks.len(), 1);
    // The file's 100 bpm and 3/4 are not looked at.
    assert_eq!(new.timeline, doc.timeline);
    let (t, clip) = new.clip(made.clips[0]).unwrap();
    assert_eq!(t.id, track);
    assert_eq!((clip.start, clip.end), (BAR, 2 * BAR));
    let mut notes: Vec<(u64, u64, u8)> = (clip.active_take().take.notes.iter())
        .map(|n| (n.start, n.length, n.key))
        .collect();
    notes.sort_unstable();
    // The piano, the bass and the drums together, 480 a quarter note made 1920.
    let quarter = 1_920;
    let piano = [(0, quarter, 60), (quarter, quarter, 64)];
    let drums = [(0, 40, 36), (quarter, 40, 38)];
    let mut all = vec![(0, 4 * quarter, 36)];
    all.extend(piano.iter().chain(&drums));
    all.sort_unstable();
    assert_eq!(notes, all);
}

#[test]
fn a_clip_in_the_way_or_a_vocal_track_take_nothing_in() {
    let doc = Doc::new_default();
    let track = doc.tracks[0].id;
    let (e, _) = notes::create_clip_to(&doc, track, BAR + 1_920, 3 * BAR).unwrap();
    assert_eq!(
        import_into(&e.doc, &band(), track, BAR).err(),
        Some(ImportRefused::Edit(EditError::Overlap))
    );
    // From the bar after it, it fits.
    assert!(import_into(&e.doc, &band(), track, 3 * BAR).is_ok());
    let (e, vocals) = edit::add_vocal_track(&doc, None, Language::Ja).unwrap();
    assert_eq!(
        import_into(&e.doc, &band(), vocals, 0).err(),
        Some(ImportRefused::Edit(EditError::NotKeys))
    );
    let empty = Smf {
        format: 0,
        division: 960,
        tracks: vec![SmfTrack::default()],
    };
    assert_eq!(
        import_into(&doc, &empty, track, 0).err(),
        Some(ImportRefused::NoNotes)
    );
}

#[test]
fn nothing_goes_in_past_the_track_limit_with_no_notes_or_too_many() {
    let doc = Doc::new_default();
    let file = band();
    assert_eq!(
        import_edit(&doc, &file, 0, false, Language::Ja, 3).err(),
        Some(ImportRefused::TooManyTracks)
    );
    assert!(import_edit(&doc, &file, 0, false, Language::Ja, 4).is_ok());
    let empty = Smf {
        format: 1,
        division: 96,
        tracks: vec![SmfTrack::default()],
    };
    assert_eq!(
        import_edit(&doc, &empty, 0, false, Language::Ja, 1024).err(),
        Some(ImportRefused::NoNotes)
    );
    let many = Smf {
        format: 0,
        division: 96,
        tracks: vec![SmfTrack {
            notes: (0..=MAX_IMPORT_NOTES as u64)
                .map(|i| note(i, i + 1, 0, 60))
                .collect(),
            ..SmfTrack::default()
        }],
    };
    assert_eq!(
        import_edit(&doc, &many, 0, false, Language::Ja, 1024).err(),
        Some(ImportRefused::TooManyNotes)
    );
}

#[test]
fn a_file_of_as_many_tracks_as_notes_is_refused_for_its_tracks() {
    let doc = Doc::new_default();
    let file = Smf {
        format: 1,
        division: 96,
        tracks: (0..MAX_IMPORT_NOTES as u64)
            .map(|i| SmfTrack {
                notes: vec![note(i, i + 1, 0, 60)],
                ..SmfTrack::default()
            })
            .collect(),
    };
    assert_eq!(
        import_edit(&doc, &file, 0, false, Language::Ja, 1024).err(),
        Some(ImportRefused::TooManyTracks)
    );
}

#[test]
fn a_name_the_song_has_gets_a_number() {
    let doc = Doc::new_default();
    let mut file = band();
    let piano = doc.tracks[0].name.clone();
    file.tracks[1].name = Some(piano.clone());
    let made = import_edit(&doc, &file, 0, false, Language::Ja, 1024).unwrap();
    assert_eq!(made.edit.doc.tracks[1].name, format!("{piano} 2"));
}

#[test]
fn a_file_on_disk_is_read_and_one_that_is_not_midi_says_why() {
    let dir = std::env::temp_dir().join(format!("r14midiin-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let good = dir.join("song.MID");
    let out = smf::OutFile {
        division: 480,
        name: "x".into(),
        tempos: vec![(0, 500_000)],
        meters: vec![(0, 4, 2)],
        length: 480,
        tracks: vec![smf::OutTrack {
            name: "Lead".into(),
            channel: 0,
            notes: vec![smf::OutNote {
                start: 0,
                length: 480,
                key: 72,
                velocity: 90,
            }],
        }],
    };
    std::fs::write(&good, smf::write(&out)).unwrap();
    assert!(looks_like_midi(&good));
    assert_eq!(file_name(&good), "song.MID");
    let read = read_path(&good).unwrap();
    assert_eq!(parts(&read).len(), 1);
    let bad = dir.join("notes.mid");
    std::fs::write(&bad, b"not a midi file").unwrap();
    let not_midi = read_path(&bad).unwrap_err();
    assert!(matches!(not_midi, ReadError::Other(_)), "{not_midi:?}");
    assert_eq!(
        not_midi.to_string(),
        format!(
            "{} cannot be read: it is not a standard MIDI file (no MThd header)",
            bad.display()
        )
    );
    let large = dir.join("large.mid");
    std::fs::write(&large, vec![0u8; (MAX_FILE + 1) as usize]).unwrap();
    assert!(matches!(read_path(&large), Err(ReadError::Other(_))));
    let full = dir.join("full.mid");
    let notes = (0..=MAX_READ_NOTES as u64)
        .map(|i| smf::OutNote {
            start: i,
            length: 1,
            key: 60,
            velocity: 90,
        })
        .collect();
    let many = smf::OutFile {
        tracks: vec![smf::OutTrack {
            notes,
            ..out.tracks[0].clone()
        }],
        ..out
    };
    std::fs::write(&full, smf::write(&many)).unwrap();
    let why = read_path(&full).unwrap_err();
    assert_eq!(
        why,
        ReadError::TooManyNotes {
            path: full.clone(),
            max: MAX_READ_NOTES
        }
    );
    assert_eq!(
        why.to_string(),
        format!(
            "{} cannot be read: it holds more than {MAX_READ_NOTES} notes",
            full.display()
        )
    );
    assert!(!looks_like_midi(&dir.join("a.wav")));
    std::fs::remove_dir_all(&dir).unwrap();
}
