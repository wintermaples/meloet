use std::sync::Arc;

use meloet_model::song::{Clip, ClipTake, ClipTakes, Track};
use meloet_model::{
    AudioId, AudioShape, AudioSource, AudioTake, BlobFix, ClipId, CompPiece, TakeId, TrackColor,
    TrackId, TrackKind,
};
use meloet_protocol::{
    ArrangeCommand, AudioCommand, ChordName, ChordQuality, Command, HarmonyKind, NotesCommand,
    PitchFix, ScaleMode, SongCommand, StatusMessage, StepName, StepWhat, TimelineCommand,
    TransportCommand,
};
use meloet_stretch::PitchTrack;

use super::super::MAX_TRACKS;
use super::super::tests::{cmd, ready, status};
use crate::state::{Input, Model};
use crate::voice::{Voice, VoiceDone, VoiceKey};

const BAR: u64 = 4 * meloet_model::TICKS_PER_QUARTER;
const TRACK: u32 = 3;
const CLIP: u32 = 31;
const TAKE: u32 = 33;
const RATE: u32 = 48_000;

fn key(frames: u64) -> VoiceKey {
    VoiceKey {
        uid: [3; 16],
        first_frame: 0,
        frames,
    }
}

/// The new song with a vocal track (3) under its keys track: one clip (31, take 33) over
/// bars 1 to 4 that plays a file of `frames` frames at 48 kHz at its own speed.
fn song(frames: u64) -> Model {
    let mut m = ready();
    let mut song = m.play().song().clone();
    let keys = Track::clone(&song.doc.tracks[0]);
    let source = Arc::new(AudioSource {
        id: AudioId(103),
        uid: [3; 16],
        file: "歌.wav".into(),
        frames,
        sample_rate: RATE,
        channels: 1,
        bits: Some(24),
        sha256: None,
    });
    let track = Track {
        id: TrackId(TRACK),
        name: "歌".into(),
        color: TrackColor::for_index(2),
        kind: TrackKind::Vocal {
            input: meloet_model::VocalInput::Mono1,
        },
        clips: vec![Arc::new(Clip {
            level: meloet_model::ClipLevel::NONE,
            id: ClipId(CLIP),
            name: "サビ".into(),
            start: 0,
            end: 4 * BAR,
            takes: ClipTakes::Vocal {
                takes: vec![ClipTake {
                    take: Arc::new(AudioTake {
                        id: TakeId(TAKE),
                        source: source.clone(),
                        first_frame: 0,
                        frames,
                        sync: None,
                        fixes: Vec::new(),
                        warp: Vec::new(),
                    }),
                    offset: 0,
                }],
                shape: AudioShape {
                    follow: false,
                    ..AudioShape::RECORDED
                },
            },
            active: 0,
            comp: Vec::new(),
        })],
        ..keys
    };
    song.doc.tracks.push(Arc::new(track));
    song.doc.audio = Arc::new(vec![source]);
    song.doc.next_id = 200;
    m.play_mut().replace_song(song, false, &mut Vec::new());
    m
}

const FRAMES: u64 = 400_000;
/// The blobs of [`voice`]: the frames `A..A_END` and `B..B_END`, with silence between.
const A: u64 = 9_360;
const A_END: u64 = 38_160;
const B: u64 = 47_760;
const B_END: u64 = 76_560;

/// 0.6 s a little under C4 from 0.2 s, 0.6 s a little over D4 from 1 s.
fn voice() -> Voice {
    let mut notes = vec![f32::NAN; 20];
    notes.extend(vec![59.9f32; 60]);
    notes.resize(100, f32::NAN);
    notes.extend(vec![62.15f32; 60]);
    notes.extend(vec![f32::NAN; 20]);
    let track = PitchTrack {
        first: 0,
        hop: 480,
        notes,
    };
    Voice::new(RATE, RATE, track)
}

/// The song with the clip in the piano roll and its voice found.
fn shown() -> Model {
    let mut m = song(FRAMES);
    cmd(
        &mut m,
        Command::Arrange(ArrangeCommand::SelectClip { clip: Some(CLIP) }),
    );
    let done = VoiceDone::Found(voice());
    m.handle(Input::VoiceListened {
        key: key(FRAMES),
        done,
    });
    m
}

fn harmony(m: &mut Model, take: u32, kind: HarmonyKind) {
    let clip = CLIP;
    cmd(
        m,
        Command::Audio(AudioCommand::MakeHarmony { clip, take, kind }),
    );
}

fn steps(m: &Model) -> u32 {
    m.view().song.undo_count
}

fn track_names(m: &Model) -> Vec<String> {
    let doc = &m.play().song().doc;
    doc.tracks.iter().map(|t| t.name.clone()).collect()
}

/// The clip of the track right below the lead's.
fn made(m: &Model) -> Arc<Clip> {
    let doc = &m.play().song().doc;
    let at = doc.tracks.iter().position(|t| t.id == TrackId(TRACK));
    doc.tracks[at.unwrap() + 1].clips[0].clone()
}

fn fixes(m: &Model) -> Vec<BlobFix> {
    made(m).active_audio().unwrap().take.fixes.clone()
}

fn fix(from: u64, to: u64, cents: i16) -> BlobFix {
    BlobFix {
        from,
        to,
        cents,
        flatten: 0,
    }
}

#[test]
fn a_harmony_is_one_step_that_makes_a_track_below() {
    let mut m = shown();
    let before = track_names(&m);
    harmony(&mut m, TAKE, HarmonyKind::ThirdAbove);
    assert_eq!(steps(&m), 1);
    let row = &m.history_rows(1, 1)[0];
    assert_eq!(row.name, StepName::MakeHarmony);
    assert!(matches!(&row.what, StepWhat::Track { track } if track.name == "ハモリ"));
    assert_eq!(track_names(&m), ["ピアノ", "歌", "ハモリ"]);
    // In the piano roll's scale (C major): C → E and D → F, each onto its key exactly.
    assert_eq!(fixes(&m), [fix(A, A_END, 410), fix(B, B_END, 285)]);
    let c = made(&m);
    assert_eq!((c.start, c.end, &*c.name), (0, 4 * BAR, "サビ"));
    // The lead stays in the piano roll, as it was, and stays the selected track.
    let view = m.view();
    assert_eq!(view.piano_roll.voice.unwrap().take, TAKE);
    let lead = m.play().song().doc.clip(ClipId(CLIP)).unwrap().1.clone();
    assert!(lead.active_audio().unwrap().take.fixes.is_empty());
    // The harmony's take is over the same audio: its voice is here without listening again.
    let take = c.active_audio().unwrap().take.id.0;
    assert!(m.voice_pitch(take).is_some());

    cmd(&mut m, Command::Song(SongCommand::Undo));
    assert_eq!(track_names(&m), before);
    cmd(&mut m, Command::Song(SongCommand::Redo));
    assert_eq!(track_names(&m), ["ピアノ", "歌", "ハモリ"]);
    assert_eq!(fixes(&m).len(), 2);

    // Another one, below: 「ハモリ 2」 right under the lead.
    harmony(&mut m, TAKE, HarmonyKind::ThirdBelow);
    assert_eq!(steps(&m), 2);
    assert_eq!(track_names(&m), ["ピアノ", "歌", "ハモリ 2", "ハモリ"]);
    assert_eq!(fixes(&m), [fix(A, A_END, -290), fix(B, B_END, -315)]);
}

#[test]
fn the_fixes_of_the_lead_and_the_chords_count() {
    let mut m = shown();
    // The first blob is moved up a whole tone by hand (to a D a little flat); the lane has
    // G from the song's head on.
    cmd(
        &mut m,
        Command::Audio(AudioCommand::FixPitch {
            clip: CLIP,
            take: TAKE,
            blobs: vec![A],
            change: PitchFix::Move { cents: 200 },
        }),
    );
    let take = m.view().piano_roll.voice.unwrap().take;
    assert_ne!(take, TAKE);
    let chord = ChordName {
        root: 7,
        quality: ChordQuality::Major,
    };
    cmd(
        &mut m,
        Command::Timeline(TimelineCommand::AddChord { tick: 0, chord }),
    );
    let before = steps(&m);
    // The take the screen knew is not shown any more: nothing.
    harmony(&mut m, TAKE, HarmonyKind::ThirdAbove);
    assert_eq!(steps(&m), before);
    harmony(&mut m, take, HarmonyKind::ThirdAbove);
    assert_eq!(steps(&m), before + 1);
    // Both sound as D: over G the third F is no note of the chord, the fourth G is. From
    // the file's 59.9 that is 710, from 62.15 it is 485.
    assert_eq!(fixes(&m), [fix(A, A_END, 710), fix(B, B_END, 485)]);

    // In another scale of the piano roll, with no chord: D major has F♯ over D.
    let mut m = shown();
    cmd(
        &mut m,
        Command::Notes(NotesCommand::SetMusicalScale {
            root: 2,
            mode: ScaleMode::Major,
            lock: false,
            highlight: true,
        }),
    );
    harmony(&mut m, TAKE, HarmonyKind::ThirdAbove);
    // The C (59.9) is nearest to C, no note of D major: the note a minor third up, E? No:
    // E♭ is not in the scale and E is, 4 above. The D gets F♯.
    assert_eq!(fixes(&m), [fix(A, A_END, 410), fix(B, B_END, 385)]);
}

#[test]
fn an_octave_moves_the_clip() {
    let mut m = shown();
    harmony(&mut m, TAKE, HarmonyKind::OctaveBelow);
    let shape = *made(&m).takes.shape().unwrap();
    assert_eq!((shape.semitones, shape.keep_formant), (-12, true));
    assert!(fixes(&m).is_empty());
    harmony(&mut m, TAKE, HarmonyKind::OctaveAbove);
    assert_eq!(made(&m).takes.shape().unwrap().semitones, 12);
    assert_eq!(track_names(&m), ["ピアノ", "歌", "ハモリ 2", "ハモリ"]);
}

#[test]
fn what_makes_no_harmony() {
    // The voice is not found yet.
    let mut m = song(FRAMES);
    cmd(
        &mut m,
        Command::Arrange(ArrangeCommand::SelectClip { clip: Some(CLIP) }),
    );
    harmony(&mut m, TAKE, HarmonyKind::ThirdAbove);
    assert_eq!((steps(&m), track_names(&m).len()), (0, 2));

    // A clip that is none, a keys clip's id, a clip of 「いいとこ取り」.
    let mut m = shown();
    let take = TAKE;
    let kind = HarmonyKind::ThirdAbove;
    cmd(
        &mut m,
        Command::Audio(AudioCommand::MakeHarmony {
            clip: 999,
            take,
            kind,
        }),
    );
    assert_eq!(steps(&m), 0);
    let mut song = m.play().song().clone();
    let mut track = Track::clone(&song.doc.tracks[1]);
    let mut clip = Clip::clone(&track.clips[0]);
    clip.comp = vec![CompPiece { from: 0, take: 0 }];
    track.clips[0] = Arc::new(clip);
    song.doc.tracks[1] = Arc::new(track);
    m.play_mut().replace_song(song, false, &mut Vec::new());
    cmd(
        &mut m,
        Command::Arrange(ArrangeCommand::SelectClip { clip: Some(CLIP) }),
    );
    harmony(&mut m, TAKE, HarmonyKind::ThirdAbove);
    assert_eq!((steps(&m), track_names(&m).len()), (0, 2));
    assert_eq!(status(&m), None);

    // While recording.
    let mut m = shown();
    cmd(
        &mut m,
        Command::Transport(TransportCommand::SetCountIn { bars: 0 }),
    );
    cmd(&mut m, Command::Transport(TransportCommand::Record));
    harmony(&mut m, TAKE, HarmonyKind::ThirdAbove);
    assert_eq!(track_names(&m).len(), 2);
}

#[test]
fn a_full_song_says_so() {
    let mut m = shown();
    let mut song = m.play().song().clone();
    let keys = Track::clone(&song.doc.tracks[0]);
    for id in 1000..1000 + (MAX_TRACKS as u32 - 2) {
        song.doc.tracks.push(Arc::new(Track {
            id: TrackId(id),
            ..keys.clone()
        }));
    }
    song.doc.next_id = 5000;
    m.play_mut().replace_song(song, false, &mut Vec::new());
    cmd(
        &mut m,
        Command::Arrange(ArrangeCommand::SelectClip { clip: Some(CLIP) }),
    );
    harmony(&mut m, TAKE, HarmonyKind::ThirdAbove);
    assert_eq!(status(&m), Some(StatusMessage::TooManyTracks));
    assert_eq!(m.play().song().doc.tracks.len(), MAX_TRACKS);
    assert_eq!(steps(&m), 0);
}

/// A sung line as a signal of `seconds`: a tone with ten harmonics for each `(start, note)`
/// (a MIDI note number with its fraction), 0.45 s long with 20 ms of fade at both ends.
fn sung(seconds: f64, notes: &[(f64, f64)]) -> Vec<f32> {
    use std::f64::consts::TAU;
    let rate = f64::from(RATE);
    let mut out = vec![0.0f32; (seconds * rate) as usize];
    for &(start, note) in notes {
        let hz = 440.0 * 2f64.powf((note - 69.0) / 12.0);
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

fn read_from(
    signal: &[f32],
) -> impl FnMut(i64, &mut [&mut [f32]]) -> Result<(), std::convert::Infallible> + '_ {
    move |start, into| {
        for (i, v) in into[0].iter_mut().enumerate() {
            let at = usize::try_from(start + i as i64).ok();
            *v = at.and_then(|at| signal.get(at)).copied().unwrap_or(0.0);
        }
        Ok(())
    }
}

/// The voice the detector finds in `signal`.
fn heard(signal: &[f32]) -> Voice {
    use std::sync::atomic::AtomicBool;
    let track = meloet_stretch::track_pitch(
        RATE,
        1,
        0,
        signal.len() as i64,
        read_from(signal),
        |_| {},
        &AtomicBool::new(false),
    )
    .unwrap();
    Voice::new(RATE, RATE, track)
}

/// 「ハモリを作る」 on made signals, from the detector to the sound: five notes sung a little
/// off their keys over two chords; the harmony's take is made by the voice's own engine with
/// its fixes, and the detector hears each note on the key the rules give it, where the lead
/// has it.
#[test]
fn a_harmony_made_as_a_signal_is_heard_on_its_keys_at_the_moments_of_the_lead() {
    use std::convert::Infallible;
    use std::sync::atomic::AtomicBool;

    use meloet_stretch::{Fix, render_voice};

    // The new song is at 96: bar 2 starts at 2.5 s. C over bar 1, G from bar 2.
    let line = [
        (0.5, 63.88),
        (1.2, 62.08),
        (2.7, 66.9),
        (3.4, 60.15),
        (4.1, 69.0),
    ];
    // E and D over C: G and G (a fourth; F is no note of C). G, C and A over G: B, E (the
    // chord has nothing a third or a fourth over C) and D.
    let keys = [67.0, 67.0, 71.0, 64.0, 74.0];
    let signal = sung(5.5, &line);
    let lead = heard(&signal);
    let lead_blobs = lead.shown(&[]);
    assert_eq!(lead_blobs.len(), 5);

    let frames = signal.len() as u64;
    let mut m = song(frames);
    cmd(
        &mut m,
        Command::Arrange(ArrangeCommand::SelectClip { clip: Some(CLIP) }),
    );
    let done = VoiceDone::Found(lead);
    m.handle(Input::VoiceListened {
        key: key(frames),
        done,
    });
    for (tick, root) in [(0, 0), (BAR, 7)] {
        let quality = ChordQuality::Major;
        let chord = ChordName { root, quality };
        cmd(
            &mut m,
            Command::Timeline(TimelineCommand::AddChord { tick, chord }),
        );
    }
    harmony(&mut m, TAKE, HarmonyKind::ThirdAbove);
    let take = made(&m).active_audio().unwrap().take.clone();
    assert_eq!(take.fixes.len(), 5);
    assert_eq!(made(&m).takes.shape().unwrap().semitones, 0);

    // As `made::plan_take` gives the fixes to the voice's engine for a clip at 48 kHz.
    let fixes: Vec<Fix> = (take.fixes.iter())
        .map(|f| Fix {
            from: f.from as f64,
            to: f.to as f64,
            semitones: f32::from(f.cents) / 100.0,
            flatten: f32::from(f.flatten) / 100.0,
        })
        .collect();
    let mut out: Vec<f32> = Vec::new();
    render_voice(
        1,
        frames,
        0,
        RATE,
        &fixes,
        None,
        0.0,
        read_from(&signal),
        |piece: &[&[f32]]| -> Result<(), Infallible> {
            out.extend_from_slice(piece[0]);
            Ok(())
        },
        |_| {},
        &AtomicBool::new(false),
    )
    .unwrap();
    assert_eq!(out.len(), signal.len());

    let got = heard(&out).shown(&[]);
    assert_eq!(got.len(), 5);
    let cents: Vec<f64> = (got.iter().zip(keys))
        .map(|(b, key)| (f64::from(b.note) - key) * 100.0)
        .collect();
    let ms: Vec<f64> = (got.iter().zip(&lead_blobs))
        .flat_map(|(b, l)| [b.from as f64 - l.from as f64, b.to as f64 - l.to as f64])
        .map(|d| d * 1000.0 / f64::from(RATE))
        .collect();
    eprintln!("harmony: off the key by {cents:.1?} cents; heads and ends off by {ms:.0?} ms");
    assert!(cents.iter().all(|c| c.abs() <= 5.0), "{cents:?}");
    // The detector's grid is 10 ms.
    assert!(ms.iter().all(|d| d.abs() <= 10.0), "{ms:?}");
}
