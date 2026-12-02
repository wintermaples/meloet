//! Through the core thread's side: a clip made into a sound is read on its
//! thread, put on its seat and sounds when a key is played; a change of its form sounds at
//! once, from the piece in memory.

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use meloet_engine::BlockTiming;
use meloet_model::song::{Clip, ClipTake, ClipTakes, Track};
use meloet_model::{
    AudioId, AudioShape, AudioSource, AudioTake, ClipId, TakeId, TrackColor, TrackId, TrackKind,
};
use meloet_protocol::{Command, SamplerLayout, ShelfCommand};

use super::*;
use crate::audiofiles::wav::CacheWav;
use crate::samplerstore::{Piece, PieceKey};

const RATE: u32 = 48_000;

struct Rig {
    model: Model,
    audio: Audio,
    midi: MidiFeed,
    meters: Arc<EngineMeters>,
    read: Receiver<(PieceKey, Result<Arc<Piece>, String>)>,
    dir: PathBuf,
}

impl Rig {
    /// A song whose vocal track (id 3) has a clip of a second of a 440 Hz tone, kept in the
    /// song's audio folder.
    fn new() -> Rig {
        let dir =
            std::env::temp_dir().join(format!("meloet-r14sampler-rig-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let audio_dir = dir.join(crate::audiofiles::SONG_AUDIO);
        std::fs::create_dir_all(&audio_dir).unwrap();
        let frames = RATE as usize;
        let tone: Vec<f32> = (0..frames)
            .flat_map(|i| {
                let x = (std::f32::consts::TAU * 440.0 * i as f32 / RATE as f32).sin() * 0.5;
                [x, x]
            })
            .collect();
        let mut wav = CacheWav::create(&audio_dir.join("音.wav"), RATE, 2).unwrap();
        wav.write(&tone).unwrap();
        wav.finish().unwrap();

        let store = Arc::new(AudioStore::new(None));
        store.set_song_dir(Some(dir.clone()));
        let (tx, read) = channel();
        let tx = Mutex::new(tx);
        let samplers = SamplerStore::new(
            store.clone(),
            Box::new(move |key, piece| {
                let _ = lock(&tx).send((key, piece));
            }),
        );
        let mut model = Model::new(Settings::default());
        let mut song = model.play().song().clone();
        let source = Arc::new(AudioSource {
            id: AudioId(30),
            uid: [6; 16],
            file: "音.wav".into(),
            frames: frames as u64,
            sample_rate: RATE,
            channels: 2,
            bits: Some(32),
            sha256: None,
        });
        let keys = Track::clone(&song.doc.tracks[0]);
        song.doc.tracks.push(Arc::new(Track {
            id: TrackId(3),
            name: "歌".into(),
            color: TrackColor::for_index(1),
            kind: TrackKind::Vocal {
                input: meloet_model::VocalInput::Mono1,
            },
            clips: vec![Arc::new(Clip {
                level: meloet_model::ClipLevel::NONE,
                id: ClipId(31),
                name: "ラ".into(),
                start: 0,
                end: 4 * meloet_model::TICKS_PER_QUARTER,
                takes: ClipTakes::Vocal {
                    takes: vec![ClipTake {
                        take: Arc::new(AudioTake {
                            id: TakeId(33),
                            source: source.clone(),
                            first_frame: 0,
                            frames: frames as u64,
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
        }));
        song.doc.audio = Arc::new(vec![source]);
        song.doc.next_id = 40;
        let parts = Engine::new(EngineConfig {
            max_tracks: crate::play::MAX_TRACKS,
            ..EngineConfig::default()
        });
        let meters = parts.handle.meters().clone();
        let audio = Audio::new(
            parts.engine,
            parts.handle,
            false,
            Library::open(Vec::new(), Box::new(|_, _| {})),
            Sf2Store::open(None, Box::new(|_| {})),
            model.engine_seats(),
            (256, RATE),
        )
        .with_store(store)
        .with_samplers(samplers);
        let mut effects = Vec::new();
        model.play_mut().replace_song(song, false, &mut effects);
        let mut rig = Rig {
            model,
            audio,
            midi: parts.midi_in,
            meters,
            read,
            dir,
        };
        rig.apply(effects);
        rig.handle(Input::Tick);
        rig
    }

    fn apply(&mut self, effects: Vec<Effect>) {
        for effect in effects {
            match effect {
                Effect::Engine(op) => self.audio.op(op),
                Effect::LoadPiece(key) => self.audio.samplers.as_mut().unwrap().load(key),
                Effect::DropPiece(key) => self.audio.samplers.as_mut().unwrap().let_go(&key),
                _ => {}
            }
        }
    }

    fn handle(&mut self, input: Input) {
        let effects = self.model.handle(input);
        self.apply(effects);
    }

    /// Waits for the reading thread and takes its answer in, as the core thread does.
    fn read_one(&mut self) {
        let (key, read) = self.read.recv_timeout(Duration::from_secs(10)).unwrap();
        let piece = read.unwrap();
        let facts = piece.facts();
        self.audio
            .samplers
            .as_mut()
            .unwrap()
            .keep(key.clone(), piece);
        self.handle(Input::PieceLoaded(key, facts));
    }

    /// Plays `note` and returns the tracks that sounded and how loud the loudest was.
    fn play(&mut self, note: u8) -> (Vec<usize>, f32) {
        let engine = self.audio.engine.as_mut().expect("no stream has it");
        let mut out = [0.0f32; 512];
        self.midi
            .push(MidiIn {
                event: InstrumentEvent::NoteOn {
                    note,
                    velocity: 127,
                },
                t_us: 0,
                source: 0,
            })
            .unwrap();
        let mut loudest = 0.0_f32;
        for _ in 0..40 {
            engine.process(&mut out, BlockTiming::default());
            loudest = out.iter().fold(loudest, |m, x| m.max(x.abs()));
        }
        self.midi
            .push(MidiIn {
                event: InstrumentEvent::NoteOff { note },
                t_us: 0,
                source: 0,
            })
            .unwrap();
        for _ in 0..200 {
            engine.process(&mut out, BlockTiming::default());
        }
        let sounded = (0..=crate::play::AUDITION_SEAT)
            .filter(|&seat| self.meters.take_track_peak(seat)[0] > 0.01)
            .collect();
        (sounded, loudest)
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

#[test]
fn a_clip_made_into_a_sound_sounds_on_its_track() {
    let mut rig = Rig::new();
    rig.handle(Input::Command(Command::Shelf(ShelfCommand::MakeSampler {
        clip: 31,
        layout: SamplerLayout::Keys,
    })));
    rig.read_one();
    let seats = rig.model.track_seats();
    assert_eq!(seats.len(), 3);
    let seat = seats[2].unwrap();
    let (sounded, loudest) = rig.play(69);
    assert_eq!(sounded, [seat], "the keys play the new track");
    assert!(loudest > 0.05, "{loudest}");
    // Into slices: one slice on key 36, none on 69; at once, from the piece in memory.
    let track = rig.model.view().song.tracks[2].id;
    rig.handle(Input::Command(Command::Shelf(
        ShelfCommand::SetSamplerLayout {
            track,
            layout: SamplerLayout::Onsets,
        },
    )));
    assert!(rig.read.try_recv().is_err(), "nothing is read again");
    assert_eq!(rig.play(69).0, [] as [usize; 0]);
    assert_eq!(rig.play(36).0, [seat]);
}
