use std::sync::Arc;

use meloet_model::song::{Clip, ClipTake, ClipTakes, Track};
use meloet_model::{
    AudioId, AudioShape, AudioSource, AudioTake, ClipId, FileClock, TakeId, TrackColor, TrackId,
    TrackKind, WarpMarker,
};
use meloet_protocol::{
    ArrangeCommand, AudioCommand, BlobPart, Command, NotesCommand, SongCommand, StepName,
    TimelineCommand, VoiceLeadView, VoiceState,
};
use meloet_stretch::PitchTrack;

use super::super::tests::{cmd, ready};
use crate::state::{Effect, Input, Model};
use crate::voice::{Voice, VoiceAsk, VoiceDone, VoiceKey};

const Q: u64 = meloet_model::TICKS_PER_QUARTER;
const BAR: u64 = 4 * Q;
const CLIP: u32 = 31;
const TAKE: u32 = 33;
const LEAD_TRACK: u32 = 4;
const LEAD_CLIP: u32 = 41;
const KEY: VoiceKey = VoiceKey {
    uid: [3; 16],
    first_frame: 0,
    frames: 400_000,
};
const LEAD_KEY: VoiceKey = VoiceKey {
    uid: [4; 16],
    first_frame: 0,
    frames: 400_000,
};
/// The blobs of [`voice`]: the frames `A..A_END` and `B..B_END`, with silence between.
const A: u64 = 9_360;
const A_END: u64 = 38_160;
const B: u64 = 47_760;
const B_END: u64 = 76_560;

fn vocal_track(
    id: u32,
    clip: u32,
    take: u32,
    key: VoiceKey,
    keys: &Track,
) -> (Track, Arc<AudioSource>) {
    let source = Arc::new(AudioSource {
        id: AudioId(id + 100),
        uid: key.uid,
        file: format!("歌{id}.wav"),
        frames: 4_800_000,
        sample_rate: 48_000,
        channels: 1,
        bits: Some(24),
        sha256: None,
    });
    let track = Track {
        id: TrackId(id),
        name: format!("歌{id}"),
        color: TrackColor::for_index(2),
        kind: TrackKind::Vocal {
            input: meloet_model::VocalInput::Mono1,
        },
        clips: vec![Arc::new(Clip {
            level: meloet_model::ClipLevel::NONE,
            id: ClipId(clip),
            name: "歌".into(),
            start: 0,
            end: 4 * BAR,
            takes: ClipTakes::Vocal {
                takes: vec![ClipTake {
                    take: Arc::new(AudioTake {
                        id: TakeId(take),
                        source: source.clone(),
                        first_frame: key.first_frame,
                        frames: key.frames,
                        sync: None,
                        fixes: Vec::new(),
                        warp: Vec::new(),
                    }),
                    offset: 0,
                }],
                shape: AudioShape::RECORDED,
            },
            active: 0,
            comp: Vec::new(),
        })],
        ..Track::clone(keys)
    };
    (track, source)
}

/// The new song with two vocal tracks: the double (track 3, clip 31, take 33) and the lead
/// (track 4, clip 41, take 43), each over bars 1 to 4, files of 48 kHz.
fn song() -> Model {
    let mut m = ready();
    let mut song = m.play().song().clone();
    let keys = Track::clone(&song.doc.tracks[0]);
    let (double, a) = vocal_track(3, CLIP, TAKE, KEY, &keys);
    let (lead, b) = vocal_track(LEAD_TRACK, LEAD_CLIP, 43, LEAD_KEY, &keys);
    song.doc.tracks.push(Arc::new(double));
    song.doc.tracks.push(Arc::new(lead));
    song.doc.audio = Arc::new(vec![a, b]);
    song.doc.next_id = 200;
    m.play_mut().replace_song(song, false, &mut Vec::new());
    m
}

/// Silence up to point `a`, 0.6 s of one note, silence up to point `b`, 0.6 s of another.
fn voice_at(a: usize, b: usize) -> Voice {
    let mut notes = vec![f32::NAN; a];
    notes.extend(vec![59.7f32; 60]);
    notes.resize(b, f32::NAN);
    notes.extend(vec![62.4f32; 60]);
    notes.extend(vec![f32::NAN; 20]);
    let track = PitchTrack {
        first: 0,
        hop: 480,
        notes,
    };
    Voice::new(48_000, 48_000, track)
}

fn voice() -> Voice {
    voice_at(20, 100)
}

fn asks(effects: &[Effect]) -> Vec<VoiceAsk> {
    (effects.iter())
        .filter_map(|e| match e {
            Effect::ListenVoice(ask) => Some(*ask),
            _ => None,
        })
        .collect()
}

/// The song with the double's clip in the piano roll and its voice found.
fn shown() -> Model {
    let mut m = song();
    cmd(
        &mut m,
        Command::Arrange(ArrangeCommand::SelectClip { clip: Some(CLIP) }),
    );
    let done = VoiceDone::Found(voice());
    m.handle(Input::VoiceListened { key: KEY, done });
    m
}

fn take(m: &Model) -> u32 {
    m.view().piano_roll.voice.unwrap().take
}

fn lead(m: &Model) -> Option<VoiceLeadView> {
    m.view().piano_roll.voice.unwrap().lead
}

fn warp(m: &Model) -> Vec<(u64, u64)> {
    let (_, clip) = m.play().song().doc.clip(ClipId(CLIP)).unwrap();
    let warp: &[WarpMarker] = &clip.active_audio().unwrap().take.warp;
    warp.iter().map(|w| (w.src, w.at)).collect()
}

fn steps(m: &Model) -> u32 {
    m.view().song.undo_count
}

fn last_step(m: &Model) -> StepName {
    let n = steps(m);
    m.history_rows(n, n)[0].name.clone()
}

/// The tick of the song at which frame `frame` of the double's file sounds with no warp.
fn tick_of(m: &Model, frame: u64) -> f64 {
    let (_, clip) = m.play().song().doc.clip(ClipId(CLIP)).unwrap();
    let clock = FileClock::of_clip(clip).unwrap();
    clock.tick_at(&m.play().map(), frame as f64)
}

fn drag(m: &mut Model, take: u32, blobs: &[u64], part: BlobPart, anchor: u64, tick: f64) {
    cmd(
        m,
        Command::Audio(AudioCommand::MoveVoiceBlobs {
            clip: CLIP,
            take,
            blobs: blobs.to_vec(),
            part,
            anchor,
            tick,
        }),
    );
}

#[test]
fn the_blobs_are_where_the_tests_say() {
    let spans: Vec<(u64, u64)> = (voice().shown(&[]).iter())
        .map(|b| (b.from, b.to))
        .collect();
    assert_eq!(spans, [(A, A_END), (B, B_END)]);
}

#[test]
fn a_dragged_blob_is_one_step_with_a_new_take_and_undo_brings_the_old_one_back() {
    let mut m = shown();
    let to = tick_of(&m, A + 2640);
    drag(&mut m, TAKE, &[A], BlobPart::Whole, A, to);
    assert_eq!(steps(&m), 1);
    assert_eq!(last_step(&m), StepName::MoveVoiceTime);
    let new = take(&m);
    assert_ne!(new, TAKE);
    // The blob kept its length (up to its end the audio runs at its own speed, so its head
    // needs no marker), and the head of the next one holds.
    assert_eq!(warp(&m), [(A_END, A_END + 2640), (B, B)]);
    // The same audio: its voice is here for the new take.
    assert!(m.voice_pitch(new).is_some());
    assert_eq!(m.view().piano_roll.voice.unwrap().state, VoiceState::Ready);

    // The old id does nothing.
    drag(&mut m, TAKE, &[A], BlobPart::Whole, A, 0.0);
    assert_eq!((steps(&m), take(&m)), (1, new));

    cmd(&mut m, Command::Song(SongCommand::Undo));
    assert_eq!((take(&m), warp(&m)), (TAKE, vec![]));
    cmd(&mut m, Command::Song(SongCommand::Redo));
    assert_eq!(take(&m), new);
    assert_eq!(warp(&m).len(), 2);

    // Back where it was sung: one more step, and no warp is left.
    let back = tick_of(&m, A);
    drag(&mut m, new, &[A], BlobPart::Whole, A, back);
    assert_eq!(steps(&m), 2);
    assert_eq!(warp(&m), []);
}

#[test]
fn the_end_of_a_blob_alone_and_its_head_alone() {
    let mut m = shown();
    let to = tick_of(&m, A_END + 2400);
    drag(&mut m, TAKE, &[A], BlobPart::End, A, to);
    assert_eq!(warp(&m), [(A, A), (A_END, A_END + 2400), (B, B)]);
    assert_eq!(last_step(&m), StepName::MoveVoiceTime);

    let mut m = shown();
    let to = tick_of(&m, B - 1200);
    drag(&mut m, TAKE, &[B], BlobPart::Head, B, to);
    // The head before holds; after the last blob nothing does.
    assert_eq!(warp(&m), [(A, A), (B, B - 1200)]);
}

#[test]
fn a_drag_goes_as_far_as_it_fits() {
    let mut m = shown();
    // The silence up to the next head is 9 600 frames: at twice the speed 4 800 are left.
    let to = tick_of(&m, 300_000);
    drag(&mut m, TAKE, &[A], BlobPart::Whole, A, to);
    assert_eq!(warp(&m), [(A_END, A_END + 4800), (B, B)]);
}

#[test]
fn what_is_no_drag() {
    let mut m = shown();
    let to = tick_of(&m, A + 2640);
    // The held blob is not among the chosen, a blob that is none, no number, no distance.
    drag(&mut m, TAKE, &[A], BlobPart::Whole, B, to);
    drag(&mut m, TAKE, &[A, 5], BlobPart::Whole, A, to);
    drag(&mut m, TAKE, &[A], BlobPart::Whole, A, f64::NAN);
    let same = tick_of(&m, A);
    drag(&mut m, TAKE, &[A], BlobPart::Whole, A, same);
    assert_eq!((steps(&m), take(&m)), (0, TAKE));
    // A voice that is not found yet.
    let mut m = song();
    cmd(
        &mut m,
        Command::Arrange(ArrangeCommand::SelectClip { clip: Some(CLIP) }),
    );
    drag(&mut m, TAKE, &[A], BlobPart::Whole, A, to);
    assert_eq!(steps(&m), 0);
}

#[test]
fn the_heads_of_the_chosen_blobs_go_to_the_beat_in_one_step() {
    let mut m = shown();
    // A sixteenth is 7 500 frames at the song's 96: the nearest lines are at 7 500 and
    // 45 000.
    assert_eq!(tick_of(&m, 7500), (Q / 4) as f64);
    cmd(
        &mut m,
        Command::Audio(AudioCommand::SnapVoiceBlobs {
            clip: CLIP,
            take: TAKE,
            blobs: vec![A, B],
            grid: Q / 4,
        }),
    );
    assert_eq!(steps(&m), 1);
    assert_eq!(last_step(&m), StepName::SnapVoice);
    // Each blob went as a whole, by 1 860 and by 2 760 frames: the silence took it up.
    assert_eq!(warp(&m), [(A_END, A_END - 1860), (B, 45_000)]);
    // On the beat already: nothing more.
    let now = take(&m);
    cmd(
        &mut m,
        Command::Audio(AudioCommand::SnapVoiceBlobs {
            clip: CLIP,
            take: now,
            blobs: vec![A, B],
            grid: Q / 4,
        }),
    );
    assert_eq!(steps(&m), 1);
    // No grid, and one that is too wide.
    for grid in [0, 17 * Q] {
        cmd(
            &mut m,
            Command::Audio(AudioCommand::SnapVoiceBlobs {
                clip: CLIP,
                take: now,
                blobs: vec![A],
                grid,
            }),
        );
    }
    assert_eq!(steps(&m), 1);
}

#[test]
fn the_beat_a_head_goes_to_is_a_line_of_the_grid_the_roll_draws() {
    // One bar of 2/4, then 4/4: the bar lines are at 2, 6 and 10 quarters.
    let mut m = song();
    for command in [
        Command::Timeline(TimelineCommand::SetMeter { num: 2, den: 4 }),
        Command::Timeline(TimelineCommand::AddMeterChange {
            bar: 1,
            num: 4,
            den: 4,
        }),
        Command::Notes(NotesCommand::SetGrid {
            division: 0,
            triplet: false,
        }),
        Command::Arrange(ArrangeCommand::SelectClip { clip: Some(CLIP) }),
    ] {
        cmd(&mut m, command);
    }
    // The second blob starts 240 frames before the line of bar 3, and nearer to it than to
    // any multiple of a 4/4 bar counted from the head of the song.
    let head = 180_000 - 240;
    let done = VoiceDone::Found(voice_at(20, 375));
    m.handle(Input::VoiceListened { key: KEY, done });
    assert_eq!(tick_of(&m, 180_000), (6 * Q) as f64);
    let before = steps(&m);
    cmd(
        &mut m,
        Command::Audio(AudioCommand::SnapVoiceBlobs {
            clip: CLIP,
            take: TAKE,
            blobs: vec![head],
            grid: BAR,
        }),
    );
    assert_eq!(steps(&m), before + 1);
    let now = warp(&m);
    assert!(now.contains(&(head, 180_000)), "{now:?}");
    // On the line: nothing more.
    let take = take(&m);
    cmd(
        &mut m,
        Command::Audio(AudioCommand::SnapVoiceBlobs {
            clip: CLIP,
            take,
            blobs: vec![head],
            grid: BAR,
        }),
    );
    assert_eq!(steps(&m), before + 1);
}

#[test]
fn the_lead_is_a_vocal_track_and_its_voice_is_asked_for_after_the_shown_one() {
    let mut m = song();
    let effects = cmd(
        &mut m,
        Command::Arrange(ArrangeCommand::SelectClip { clip: Some(CLIP) }),
    );
    assert_eq!(asks(&effects).len(), 1);
    assert_eq!(lead(&m), None);
    // A keys track is no lead.
    let keys = m.view().song.tracks[0].id;
    cmd(
        &mut m,
        Command::Audio(AudioCommand::SetVoiceLead { track: Some(keys) }),
    );
    assert_eq!(lead(&m), None);

    // The shown clip's own voice is still being looked for: the lead waits.
    let effects = cmd(
        &mut m,
        Command::Audio(AudioCommand::SetVoiceLead {
            track: Some(LEAD_TRACK),
        }),
    );
    assert_eq!(asks(&effects), []);
    let listening = VoiceLeadView {
        track: LEAD_TRACK,
        state: VoiceState::Listening,
    };
    assert_eq!(lead(&m), Some(listening));
    assert_eq!(steps(&m), 0);

    let done = VoiceDone::Found(voice());
    let effects = m.handle(Input::VoiceListened { key: KEY, done });
    assert_eq!(asks(&effects).len(), 1);
    assert_eq!(asks(&effects)[0].key, LEAD_KEY);
    assert_eq!(lead(&m), Some(listening));

    let done = VoiceDone::Found(voice_at(26, 105));
    let effects = m.handle(Input::VoiceListened {
        key: LEAD_KEY,
        done,
    });
    assert_eq!(asks(&effects), []);
    assert_eq!(lead(&m).unwrap().state, VoiceState::Ready);
    // Both are kept.
    assert_eq!(m.view().piano_roll.voice.unwrap().state, VoiceState::Ready);

    // The clip's own track is no lead for it; none takes it away.
    cmd(
        &mut m,
        Command::Audio(AudioCommand::SetVoiceLead { track: Some(3) }),
    );
    assert_eq!(lead(&m), None);
    cmd(
        &mut m,
        Command::Audio(AudioCommand::SetVoiceLead { track: None }),
    );
    assert_eq!(lead(&m), None);
}

#[test]
fn a_lead_whose_audio_does_not_read_is_unreadable() {
    let mut m = shown();
    let effects = cmd(
        &mut m,
        Command::Audio(AudioCommand::SetVoiceLead {
            track: Some(LEAD_TRACK),
        }),
    );
    assert_eq!(asks(&effects).len(), 1);
    let done = VoiceDone::Unreadable;
    let effects = m.handle(Input::VoiceListened {
        key: LEAD_KEY,
        done,
    });
    assert_eq!(asks(&effects), []);
    assert_eq!(lead(&m).unwrap().state, VoiceState::Unreadable);
    cmd(
        &mut m,
        Command::Audio(AudioCommand::AlignVoiceBlobs {
            clip: CLIP,
            take: TAKE,
            blobs: vec![A, B],
        }),
    );
    assert_eq!(steps(&m), 0);
}

/// The double shown, the lead chosen, and the lead's voice found.
fn with_lead(lead: Voice) -> Model {
    let mut m = shown();
    cmd(
        &mut m,
        Command::Audio(AudioCommand::SetVoiceLead {
            track: Some(LEAD_TRACK),
        }),
    );
    let done = VoiceDone::Found(lead);
    m.handle(Input::VoiceListened {
        key: LEAD_KEY,
        done,
    });
    m
}

#[test]
fn the_chosen_heads_go_to_the_heads_of_the_lead_in_one_step() {
    // The lead starts its notes 60 ms and 50 ms later than the double.
    let mut m = with_lead(voice_at(26, 105));
    let align = |m: &mut Model, take: u32, blobs: &[u64]| {
        cmd(
            m,
            Command::Audio(AudioCommand::AlignVoiceBlobs {
                clip: CLIP,
                take,
                blobs: blobs.to_vec(),
            }),
        );
    };
    align(&mut m, TAKE, &[A, B]);
    assert_eq!(steps(&m), 1);
    assert_eq!(last_step(&m), StepName::AlignVoice);
    assert_eq!(warp(&m), [(A_END, A_END + 2880), (B, B + 2400)]);
    // Aligned already: nothing more. Undo is one step back.
    let now = take(&m);
    align(&mut m, now, &[A, B]);
    assert_eq!(steps(&m), 1);
    cmd(&mut m, Command::Song(SongCommand::Undo));
    assert_eq!((take(&m), warp(&m)), (TAKE, vec![]));

    // Only the chosen one moves.
    align(&mut m, TAKE, &[B]);
    assert_eq!(warp(&m), [(A, A), (B, B + 2400)]);
}

#[test]
fn a_head_with_no_head_of_the_lead_near_it_stays() {
    // The lead's second note starts 0.3 s after the double's: past the reach.
    let mut m = with_lead(voice_at(26, 130));
    cmd(
        &mut m,
        Command::Audio(AudioCommand::AlignVoiceBlobs {
            clip: CLIP,
            take: TAKE,
            blobs: vec![A, B],
        }),
    );
    assert_eq!(steps(&m), 1);
    assert_eq!(warp(&m), [(A_END, A_END + 2880), (B, B)]);
}

#[test]
fn the_lead_is_heard_where_its_own_warp_puts_it() {
    let mut m = with_lead(voice_at(20, 100));
    // The same notes at the same places: nothing to align.
    cmd(
        &mut m,
        Command::Audio(AudioCommand::AlignVoiceBlobs {
            clip: CLIP,
            take: TAKE,
            blobs: vec![A, B],
        }),
    );
    assert_eq!(steps(&m), 0);
    // The lead's first note is moved 1 200 frames later (as a step of its own).
    cmd(
        &mut m,
        Command::Arrange(ArrangeCommand::SelectClip {
            clip: Some(LEAD_CLIP),
        }),
    );
    let lead_take = take(&m);
    let to = tick_of(&m, A + 1200);
    cmd(
        &mut m,
        Command::Audio(AudioCommand::MoveVoiceBlobs {
            clip: LEAD_CLIP,
            take: lead_take,
            blobs: vec![A],
            part: BlobPart::Whole,
            anchor: A,
            tick: to,
        }),
    );
    assert_eq!(steps(&m), 1);
    cmd(
        &mut m,
        Command::Arrange(ArrangeCommand::SelectClip { clip: Some(CLIP) }),
    );
    cmd(
        &mut m,
        Command::Audio(AudioCommand::AlignVoiceBlobs {
            clip: CLIP,
            take: TAKE,
            blobs: vec![A, B],
        }),
    );
    assert_eq!(steps(&m), 2);
    assert_eq!(warp(&m), [(A_END, A_END + 1200), (B, B)]);
}

/// A sung line as a signal: a tone with ten harmonics for each `(start, hz)`, 0.45 s long
/// with 20 ms of fade at both ends, silence between, 3.4 s in all.
fn sung(notes: &[(f64, f64)]) -> Vec<f32> {
    use std::f64::consts::TAU;
    let rate = 48_000.0;
    let mut out = vec![0.0f32; (3.4 * rate) as usize];
    for &(start, hz) in notes {
        let first = (start * rate) as usize;
        let len = (0.45 * rate) as usize;
        for i in 0..len {
            let t = i as f64 / rate;
            let fade = (i.min(len - i) as f64 / (0.02 * rate)).min(1.0);
            let v: f64 = (1..=10)
                .map(|h| (TAU * hz * f64::from(h) * t).sin() / f64::from(h))
                .sum();
            out[first + i] = (0.25 * fade * v) as f32;
        }
    }
    out
}

/// The voice the detector finds in `signal`.
fn heard(signal: &[f32]) -> Voice {
    use std::convert::Infallible;
    use std::sync::atomic::AtomicBool;
    let read = |start: i64, into: &mut [&mut [f32]]| -> Result<(), Infallible> {
        for (i, v) in into[0].iter_mut().enumerate() {
            let at = usize::try_from(start + i as i64).ok();
            *v = at.and_then(|at| signal.get(at)).copied().unwrap_or(0.0);
        }
        Ok(())
    };
    let track = meloet_stretch::track_pitch(
        48_000,
        1,
        0,
        signal.len() as i64,
        read,
        |_| {},
        &AtomicBool::new(false),
    )
    .unwrap();
    Voice::new(48_000, 48_000, track)
}

/// 「主旋律にそろえる」 on made signals, from the detector to the sound: the heads of a double
/// sung 30 to 80 ms off are matched to the lead's, the markers are made, the double is
/// rendered with them, and the detector hears its heads on the lead's.
#[test]
fn a_double_made_as_a_signal_is_heard_on_the_heads_of_the_lead_after_it_is_aligned() {
    use std::convert::Infallible;
    use std::sync::atomic::AtomicBool;

    use meloet_model::{WarpMap, heads_placed, match_heads, warp_is_valid, warp_tidied};
    use meloet_protocol::ALIGN_REACH_MS;
    use meloet_stretch::{Preset, Stretcher, render};

    let pitches = [220.0, 247.0, 262.0, 294.0];
    let lead_at = [0.50, 1.20, 1.90, 2.60];
    let double_at = [0.56, 1.15, 1.98, 2.57];
    let line = |at: &[f64; 4]| -> Vec<(f64, f64)> { at.iter().copied().zip(pitches).collect() };
    let lead = heard(&sung(&line(&lead_at)));
    let signal = sung(&line(&double_at));
    let double = heard(&signal);

    let heads = |v: &Voice| -> Vec<f64> {
        (v.shown(&[]).iter())
            .map(|b| b.from as f64 / 48_000.0)
            .collect()
    };
    let (lead_heads, double_heads) = (heads(&lead), heads(&double));
    assert_eq!((lead_heads.len(), double_heads.len()), (4, 4));
    let off = |a: &[f64], b: &[f64]| -> Vec<f64> {
        a.iter().zip(b).map(|(a, b)| (a - b) * 1000.0).collect()
    };
    let before = off(&double_heads, &lead_heads);
    // The detector hears what was sung: 60, −50, 80 and −30 ms off, to a point of its grid.
    for (heard, sung) in before.iter().zip([60.0, -50.0, 80.0, -30.0]) {
        assert!((heard - sung).abs() <= 10.0, "{before:?}");
    }

    let pairs = match_heads(
        &double_heads,
        &lead_heads,
        f64::from(ALIGN_REACH_MS) / 1000.0,
    );
    assert_eq!(pairs, [Some(0), Some(1), Some(2), Some(3)]);
    let spans: Vec<(u64, u64)> = (double.shown(&[]).iter()).map(|b| (b.from, b.to)).collect();
    let targets: Vec<(usize, u64)> = (pairs.iter().enumerate())
        .map(|(i, p)| (i, (lead_heads[p.unwrap()] * 48_000.0).round() as u64))
        .collect();
    let markers = warp_tidied(&heads_placed(&[], &spans, &targets).unwrap());
    assert!(warp_is_valid(&markers) && !markers.is_empty());

    let map = WarpMap::new(&markers, 1.0);
    let mut made: Vec<f32> = Vec::new();
    let mut stretcher = Stretcher::new(1, 48_000.0, Preset::Cheaper).unwrap();
    render(
        &mut stretcher,
        signal.len() as u64,
        |j| map.src_at(j as f64),
        |start: i64, into: &mut [&mut [f32]]| -> Result<(), Infallible> {
            for (i, v) in into[0].iter_mut().enumerate() {
                let at = usize::try_from(start + i as i64).ok();
                *v = at.and_then(|at| signal.get(at)).copied().unwrap_or(0.0);
            }
            Ok(())
        },
        |piece: &[&[f32]]| -> Result<(), Infallible> {
            made.extend_from_slice(piece[0]);
            Ok(())
        },
        |_| {},
        &AtomicBool::new(false),
    )
    .unwrap();
    assert_eq!(made.len(), signal.len());

    let after_heads = heads(&heard(&made));
    assert_eq!(after_heads.len(), 4);
    let after = off(&after_heads, &lead_heads);
    eprintln!("align: heads off by {before:.0?} ms before, {after:.0?} ms after");
    assert!(after.iter().all(|ms| ms.abs() <= 20.0), "{after:?}");
}
