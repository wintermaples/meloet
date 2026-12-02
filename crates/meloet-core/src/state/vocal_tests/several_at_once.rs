//! Two inputs on two vocal tracks and two keyboards on two keys tracks, in one
//! pass and one step. At 96 a bar is 2.5 s, 120000 frames (`record_vocals`).

use meloet_engine::ROUTE_TARGET;

use super::*;
use meloet_protocol::KeysCommand;
use meloet_protocol::SongCommand;
use meloet_protocol::TracksCommand;
use meloet_protocol::TransportCommand;

fn key(m: &mut Model, key: u8, down: bool, tick: f64, routes: u16) {
    use meloet_model::record::RecEventKind;
    let kind = match down {
        true => RecEventKind::NoteOn { key, velocity: 90 },
        false => RecEventKind::NoteOff { key },
    };
    m.handle(Input::Record(RecordReport::Event {
        kind,
        t_us: tick as u64,
        tick,
        lap: 0,
        routes,
    }));
}

#[test]
fn two_inputs_and_two_keyboards_are_recorded_to_four_tracks_as_one_step() {
    // Track 1 keys, the vocal track on input 1.
    let (mut m, sung) = with_vocal(2);
    // A second vocal track on input 2; it is selected, so both ● are on.
    cmd(&mut m, Command::Tracks(TracksCommand::AddVocalTrack));
    let sung_2 = m.view().song.tracks[2].id;
    cmd(
        &mut m,
        Command::Tracks(TracksCommand::SetVocalInput {
            track: sung_2,
            input: meloet_protocol::VocalInput::Mono2,
        }),
    );
    // A second keys track with its ● set by hand; each takes its own keyboard.
    cmd(
        &mut m,
        Command::Tracks(TracksCommand::DuplicateTrack { track: 1 }),
    );
    let keys_2 = (m.view().song.tracks.iter())
        .find(|t| t.keys_in.is_some() && t.id != 1)
        .expect("the copy")
        .id;
    cmd(
        &mut m,
        Command::Tracks(TracksCommand::SelectTrack {
            track: 1,
            from_arm: false,
        }),
    );
    cmd(
        &mut m,
        Command::Keys(KeysCommand::ToggleKeysArm { track: keys_2 }),
    );
    for (track, keyboard) in [(1, "kb a"), (keys_2, "kb b")] {
        let keyboard = Some(keyboard.to_owned());
        cmd(
            &mut m,
            Command::Keys(KeysCommand::SetKeysFrom { track, keyboard }),
        );
    }
    let undo = m.view().song.undo_count;

    let effects = record_vocals(&mut m);
    let files = (effects.iter())
        .find_map(|e| match e {
            Effect::StartVocalRecording { files, .. } => Some(files.clone()),
            _ => None,
        })
        .expect("the files are asked for");
    let channels: Vec<_> = files.iter().map(|f| f.channels.clone()).collect();
    assert_eq!(channels, [vec![0], vec![1]], "each input into its own file");
    let view = m.view();
    assert_eq!(view.transport.recording.as_ref().map(|r| r.track), Some(1));
    let tracks = |v: &[meloet_protocol::KeysRecordingView]| -> Vec<u32> {
        v.iter().map(|k| k.track).collect()
    };
    assert_eq!(tracks(&view.transport.recording_keys), [keys_2]);
    let vocals: Vec<u32> = (view.transport.recording_vocals.iter())
        .map(|v| v.track)
        .collect();
    assert_eq!(vocals, [sung, sung_2]);
    assert_eq!(
        view.status.message,
        Some(StatusMessage::RecordingTracks { count: 4 })
    );

    let also = ROUTE_TARGET << 1;
    key(&mut m, 60, true, 100.0, ROUTE_TARGET);
    key(&mut m, 72, true, 100.0, also);
    key(&mut m, 60, false, 500.0, ROUTE_TARGET);
    key(&mut m, 72, false, 900.0, also);
    cmd(&mut m, Command::Transport(TransportCommand::PlayStop));
    m.handle(Input::Record(RecordReport::Stopped {
        t_us: 5_000_000,
        tick: 4.0 * Q as f64,
        lap: 0,
    }));
    assert_eq!(m.view().song.undo_count, undo, "waits for the disk");
    m.handle(written(140_000));

    let view = m.view();
    assert_eq!(view.song.undo_count, undo + 1, "one pass is one step");
    let doc = &m.play.song().doc;
    assert_eq!(doc.audio.len(), 2);
    for (track, file) in [(sung, 0), (sung_2, 1)] {
        let clip = &doc.track(TrackId(track)).unwrap().clips[0];
        assert_eq!((clip.start, clip.end), (0, 4 * Q));
        let ClipTakes::Vocal { takes, .. } = &clip.takes else {
            panic!("a vocal clip");
        };
        let take = &takes[0].take;
        assert_eq!(take.source.id, doc.audio[file].id);
        // Both from the same place of the same pass.
        assert_eq!((take.first_frame, take.frames), (12_000, 120_000));
    }
    for (track, key, length) in [(1, 60, 400), (keys_2, 72, 800)] {
        let clips = &doc.track(TrackId(track)).unwrap().clips;
        assert_eq!(clips.len(), 1);
        let take = &clips[0].keys()[0].take;
        let notes: Vec<_> = (take.notes.iter())
            .map(|n| (n.key, clips[0].start + n.start, n.length))
            .collect();
        assert_eq!(notes, [(key, 100, length)]);
    }

    // Undo takes all four away, redo brings them back.
    cmd(&mut m, Command::Song(SongCommand::Undo));
    let doc = &m.play.song().doc;
    assert!(doc.audio.is_empty());
    assert!(doc.tracks.iter().all(|t| t.clips.is_empty()));
    cmd(&mut m, Command::Song(SongCommand::Redo));
    let doc = &m.play.song().doc;
    assert_eq!(doc.audio.len(), 2);
    assert!(doc.tracks.iter().all(|t| t.clips.len() == 1));
}
