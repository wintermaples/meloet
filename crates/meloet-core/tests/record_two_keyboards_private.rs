//! Two keyboards recorded to two keys tracks in one pass, through the real ALSA
//! sequencer and a PipeWire of the test's own (the PipeWire of the person using the PC is
//! never touched). Each track takes one of two virtual keyboards; both play on every beat, a
//! known time apart. Every key must be on its own track, where it was heard, and the pass must
//! be one step. Run with `-- --ignored --nocapture`; needs `pipewire`, `wireplumber`, `pw-link`
//! and the ALSA sequencer. `MELOET_TIMING_BEATS=16` changes how long it plays.

#[path = "../../meloet-engine/tests/private_pw/mod.rs"]
mod private_pw;
mod record_timing;

use std::time::{Duration, Instant};

use meloet_core::{Core, CoreOptions};
use meloet_midi::vkeys::VirtualKeyboard;
use meloet_midi::{MidiEvent, MidiOptions, monotonic_us};
use meloet_protocol::{
    AppState, Command, KeysCommand, SongCommand, TakeNotes, TimelineCommand, TracksCommand,
    TransportCommand, TransportState,
};
use record_timing::{reading, wait_for, wait_until};

const BPM: f64 = 120.0;
const Q: f64 = meloet_model::TICKS_PER_QUARTER as f64;
/// The first beat pressed; the beats before it let the recording settle.
const FIRST_BEAT: u32 = 4;
/// The second keyboard plays this long after the first.
const APART_US: f64 = 7_000.0;
const NOTES: [u8; 2] = [60, 72];

/// The notes of the first clip of `track`, as (key, song tick).
fn notes_of(core: &Core, state: &AppState, track: u32) -> Vec<(u8, u64)> {
    let t = (state.song.tracks.iter())
        .find(|t| t.id == track)
        .expect("the track");
    let Some(clip) = t.clips.first() else {
        return Vec::new();
    };
    let bytes = core.take_notes(clip.take_id).expect("the take's notes");
    let take = TakeNotes::decode(&bytes).expect("a take binary");
    let base = clip
        .start
        .checked_add_signed(clip.take_offset)
        .expect("the take starts in the song");
    (take.notes.iter())
        .map(|n| (n.key, base + u64::from(n.start)))
        .collect()
}

#[test]
#[ignore = "starts a PipeWire daemon of its own and plays for half a minute"]
fn two_keyboards_land_on_their_own_tracks_where_they_were_heard() {
    let Some(pw) = private_pw::PrivatePipeWire::start() else {
        eprintln!("no pipewire program; skipped");
        return;
    };
    let names = ["a", "b"].map(|k| format!("meloet-vkeys-two-{k}-{}", std::process::id()));
    let Ok(keys) = names
        .iter()
        .map(|n| VirtualKeyboard::open(n))
        .collect::<Result<Vec<_>, _>>()
    else {
        eprintln!("skipped: the ALSA sequencer cannot be opened here");
        return;
    };
    let beats: u32 = std::env::var("MELOET_TIMING_BEATS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(32);
    let config = pw.dir().join("config-meloet");
    record_timing::write_settings(&config, private_pw::SINK);
    let core = Core::start(CoreOptions {
        pc_language: meloet_protocol::Language::Ja,
        config_dir: Some(config),
        measure_dir: None,
        midi: Some(MidiOptions {
            accept_virtual: true,
            only_virtual: true,
            virtual_names: names.to_vec(),
            fail_after_events: None,
        }),
        devices: true,
        audio: true,
        songs_dir: None,
        state_dir: None,
        sounds_dir: None,
        pack: None,
        updates: None,
        plugins: None,
        sf2_dir: None,
        cache_dir: None,
    });
    let latest = record_timing::listen(&core);
    wait_for(&core, "the output runs", Duration::from_secs(10), |s| {
        s.audio.running && s.audio.actual_frames.is_some()
    });
    wait_for(
        &core,
        "both keyboards are seen",
        Duration::from_secs(3),
        |s| {
            names
                .iter()
                .all(|n| s.keyboards.list.iter().any(|k| &k.name == n))
        },
    );

    // Two keys tracks, each with its ● and its own keyboard.
    core.send(Command::Tracks(TracksCommand::DuplicateTrack { track: 1 }));
    let state = core.snapshot().state;
    let tracks: Vec<u32> = state.song.tracks.iter().map(|t| t.id).collect();
    assert_eq!(tracks.len(), 2, "{tracks:?}");
    let ids: Vec<String> = (names.iter())
        .map(|n| {
            let k = state.keyboards.list.iter().find(|k| &k.name == n);
            k.expect("seen").id.clone()
        })
        .collect();
    core.send(Command::Tracks(TracksCommand::SelectTrack {
        track: tracks[0],
        from_arm: false,
    }));
    core.send(Command::Keys(KeysCommand::ToggleKeysArm {
        track: tracks[1],
    }));
    for (track, keyboard) in tracks.iter().zip(&ids) {
        core.send(Command::Keys(KeysCommand::SetKeysFrom {
            track: *track,
            keyboard: Some(keyboard.clone()),
        }));
    }
    let state = core.snapshot().state;
    for (t, id) in state.song.tracks.iter().zip(&ids) {
        let keys_in = t.keys_in.as_ref().expect("a keys track");
        assert!(keys_in.armed && keys_in.from_ready, "{keys_in:?}");
        assert_eq!(keys_in.from.as_ref(), Some(id));
    }
    core.send(Command::Transport(TransportCommand::GoToStart));
    core.send(Command::Timeline(TimelineCommand::SetTempo { bpm: BPM }));
    let map = record_timing::map_of(&core.snapshot().state.timeline);
    let steps = core.snapshot().state.song.undo_count;

    let asked = monotonic_us() as f64;
    core.send(Command::Transport(TransportCommand::Record));
    let deadline = Instant::now() + Duration::from_secs(3);
    while !reading(&latest).is_some_and(|r| {
        r.sent_us > asked && r.transport.state == TransportState::Recording && r.transport.tick < Q
    }) {
        assert!(Instant::now() < deadline, "recording did not start");
        std::thread::sleep(Duration::from_millis(2));
    }
    let recording = core.snapshot().state.transport;
    assert_eq!(recording.recording.map(|r| r.track), Some(tracks[0]));
    let also: Vec<u32> = recording.recording_keys.iter().map(|k| k.track).collect();
    assert_eq!(also, [tracks[1]]);

    // Where the listener was when each key was sent, by keyboard.
    let mut heard: [Vec<f64>; 2] = [Vec::new(), Vec::new()];
    // How long each send took, in ms: the key was in meloet's queue when it returned.
    let mut took_ms: [Vec<f64>; 2] = [Vec::new(), Vec::new()];
    let beat_s = 60.0 / BPM;
    for i in 0..beats {
        let beat = f64::from(FIRST_BEAT + i) * Q;
        let r = reading(&latest).expect("a reading");
        let target_us = r.sent_us + (map.seconds_at(beat) - map.seconds_at(r.transport.tick)) * 1e6;
        assert!(
            target_us > monotonic_us() as f64 + 1_000.0,
            "beat {i} is past"
        );
        // The keyboards take turns to be the first.
        let order = if i % 2 == 0 { [0, 1] } else { [1, 0] };
        let mut sent = [0u64; 2];
        for (n, &k) in order.iter().enumerate() {
            wait_until(target_us + n as f64 * APART_US);
            let event = MidiEvent::NoteOn {
                note: NOTES[k],
                velocity: 1,
            };
            let (before, after) = keys[k].send_timed(event).expect("send the key");
            sent[k] = before;
            took_ms[k].push((after - before) as f64 / 1000.0);
        }
        std::thread::sleep(Duration::from_secs_f64(beat_s * 0.4));
        for k in 0..2 {
            let event = MidiEvent::NoteOff {
                note: NOTES[k],
                velocity: 0,
            };
            keys[k].send(event).expect("send the release");
        }
        let after = reading(&latest).expect("a reading");
        for k in 0..2 {
            assert!(after.sent_us > sent[k] as f64, "no reading since the key");
            let s = map.seconds_at(after.transport.tick) + (sent[k] as f64 - after.sent_us) / 1e6;
            heard[k].push(map.tick_at(s));
        }
        std::thread::sleep(Duration::from_secs_f64(beat_s * 0.2));
    }
    std::thread::sleep(Duration::from_millis(300));
    core.send(Command::Transport(TransportCommand::Record));
    wait_for(
        &core,
        "the takes are in the song",
        Duration::from_secs(3),
        |s| {
            s.transport.state == TransportState::Stopped
                && s.transport.recording.is_none()
                && s.transport.recording_keys.is_empty()
                && s.song.undo_count > steps
        },
    );

    let state = core.snapshot().state;
    assert_eq!(state.song.undo_count, steps + 1, "one pass is one step");
    let ticks_per_ms = map.tick_at(1.0005) - map.tick_at(0.9995);
    let mut landed: [Vec<u64>; 2] = [Vec::new(), Vec::new()];
    let mut receiver_late_ms: Vec<f64> = Vec::new();
    for k in 0..2 {
        let notes = notes_of(&core, &state, tracks[k]);
        assert!(
            notes.iter().all(|n| n.0 == NOTES[k]),
            "track {} holds only its own keyboard's keys: {notes:?}",
            k + 1
        );
        assert_eq!(
            notes.len(),
            beats as usize,
            "track {}: a key went missing",
            k + 1
        );
        for (i, ((_, tick), heard)) in notes.iter().zip(&heard[k]).enumerate() {
            // Half a tick from the rounding to whole ticks, plus one millisecond.
            let off = *tick as f64 - heard;
            receiver_late_ms.push(off / ticks_per_ms - took_ms[k][i]);
            assert!(
                off.abs() < 0.5 + ticks_per_ms,
                "track {}: the key of beat {i} is {off} ticks off",
                k + 1
            );
        }
        landed[k] = notes.into_iter().map(|n| n.1).collect();
    }
    eprintln!(
        "two keyboards, {beats} beats: stamped by the receiver more than 0.5 ms after the send returned: {} keys; the latest {:.3} ms",
        receiver_late_ms.iter().filter(|l| **l > 0.5).count(),
        receiver_late_ms.iter().copied().fold(f64::MIN, f64::max)
    );
    // Two keys a known time apart are that far apart in the song, on two tracks.
    let mut worst = 0.0f64;
    for i in 0..beats as usize {
        let apart = landed[1][i] as f64 - landed[0][i] as f64;
        let want = heard[1][i] - heard[0][i];
        worst = worst.max((apart - want).abs());
    }
    eprintln!(
        "two keyboards, {beats} beats: the distance between the tracks is off by at most {:.3} ms",
        worst / ticks_per_ms
    );
    assert!(worst < 1.0 + ticks_per_ms, "{worst} ticks");

    core.send(Command::Song(SongCommand::Undo));
    let state = core.snapshot().state;
    assert!(state.song.tracks.iter().all(|t| t.clips.is_empty()));
    core.stop();
}
