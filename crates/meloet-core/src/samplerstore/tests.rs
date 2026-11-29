use std::path::PathBuf;
use std::sync::mpsc;
use std::time::Duration;

use meloet_model::{
    AudioId, AudioSource, Kept, KeysForm, SamplerForm, SamplerId, SliceBy, SlicesForm,
};

use super::*;
use crate::audiofiles::wav::CacheWav;

const RATE: u32 = 44_100;

fn dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("meloet-r14sampler-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Two seconds of stereo: silence with a click every half second from 0.25 s, the left side
/// louder; and the frame count.
fn clicks(path: &std::path::Path) -> u64 {
    let frames = 2 * RATE as usize;
    let mut data = vec![0.0_f32; frames * 2];
    for n in 0..4 {
        let at = RATE as usize / 4 + n * RATE as usize / 2;
        for i in 0..200 {
            let x = (1.0 - i as f32 / 200.0) * if i % 2 == 0 { 0.8 } else { -0.8 };
            data[2 * (at + i)] = x;
            data[2 * (at + i) + 1] = x / 2.0;
        }
    }
    let mut wav = CacheWav::create(path, RATE, 2).unwrap();
    wav.write(&data).unwrap();
    wav.finish().unwrap();
    frames as u64
}

fn key(file: &str, first_frame: u64, frames: u64) -> PieceKey {
    PieceKey {
        uid: [1; 16],
        file: file.into(),
        first_frame,
        frames,
    }
}

#[test]
fn a_piece_is_its_frames_of_the_file_with_its_onsets() {
    let dir = dir("read");
    let path = dir.join("クリック.wav");
    let frames = clicks(&path);
    let whole = read_piece(&path, &key("クリック.wav", 0, frames)).unwrap();
    assert_eq!((whole.audio.sample_rate, whole.audio.channels), (RATE, 2));
    assert_eq!(whole.audio.frames() as u64, frames);
    let at = (RATE / 4) as usize;
    assert!(
        whole.audio.data[2 * at] > 20_000,
        "{}",
        whole.audio.data[2 * at]
    );
    assert!(whole.audio.data[2 * at + 1] < 14_000);
    assert_eq!(whole.onsets.len(), 4, "{:?}", whole.onsets);
    for (n, (frame, _)) in whole.onsets.iter().enumerate() {
        let click = (RATE / 4 + n as u32 * RATE / 2) as i64;
        assert!((*frame as i64 - click).abs() < 100, "{n}: {frame}");
    }
    // A piece from the second click on: frames of the piece.
    let from = u64::from(RATE / 2);
    let piece = read_piece(&path, &key("クリック.wav", from, u64::from(RATE))).unwrap();
    assert_eq!(piece.audio.frames() as u64, u64::from(RATE));
    assert_eq!(
        &piece.audio.data[..20],
        &whole.audio.data[2 * from as usize..2 * from as usize + 20]
    );
    let first = piece.onsets[0].0 as i64;
    assert!((first - i64::from(RATE / 4)).abs() < 100, "{first}");
    let facts = piece.facts();
    assert_eq!((facts.sample_rate, facts.frames), (RATE, u64::from(RATE)));
    // More than the file has.
    assert!(read_piece(&path, &key("クリック.wav", from, frames)).is_err());
    assert!(read_piece(&dir.join("none.wav"), &key("none.wav", 0, 10)).is_err());
    let _ = std::fs::remove_dir_all(&dir);
}

fn sound(audio: &Arc<AudioSource>, form: SamplerForm) -> Arc<SamplerRef> {
    Arc::new(SamplerRef {
        id: SamplerId(5),
        name: "クリック".into(),
        audio: audio.clone(),
        first_frame: 0,
        frames: audio.frames,
        form,
        kept: Kept::NONE,
    })
}

#[test]
fn the_store_reads_on_its_thread_and_makes_banks_of_what_it_keeps() {
    let dir = dir("store");
    let frames = clicks(&dir.join("クリック.wav"));
    let store = Arc::new(AudioStore::new(Some(dir.clone())));
    store.song_moved(dir.clone());
    // The song's audio folder is `音/` beside its file.
    std::fs::create_dir_all(dir.join(crate::audiofiles::SONG_AUDIO)).unwrap();
    std::fs::rename(
        dir.join("クリック.wav"),
        dir.join(crate::audiofiles::SONG_AUDIO).join("クリック.wav"),
    )
    .unwrap();
    let (tx, rx) = mpsc::channel();
    let tx = std::sync::Mutex::new(tx);
    let mut samplers = SamplerStore::new(
        store,
        Box::new(move |key, read| {
            let _ = tx.lock().unwrap().send((key, read));
        }),
    );
    let audio = Arc::new(AudioSource {
        id: AudioId(3),
        uid: [1; 16],
        file: "クリック.wav".into(),
        frames,
        sample_rate: RATE,
        channels: 2,
        bits: Some(32),
        sha256: None,
    });
    let keys = sound(&audio, SamplerForm::Keys(KeysForm::new(frames)));
    let piece = PieceKey::of(&keys);
    assert!(matches!(samplers.samples(&keys), Samples::NotRead));
    samplers.load(piece.clone());
    let (k, read) = rx.recv_timeout(Duration::from_secs(10)).unwrap();
    assert_eq!(k, piece);
    samplers.keep(k, read.unwrap());
    let Samples::Ready(a) = samplers.samples(&keys) else {
        panic!("made")
    };
    let Samples::Ready(b) = samplers.samples(&keys) else {
        panic!("made")
    };
    assert!(Arc::ptr_eq(&a, &b), "one bank for one sound");
    assert_eq!(a.keys().len(), 128);
    let sliced = sound(
        &audio,
        SamplerForm::Slices(SlicesForm {
            by: SliceBy::Onsets,
            cuts: Arc::from([0, 30_000]),
        }),
    );
    let Samples::Ready(c) = samplers.samples(&sliced) else {
        panic!("made")
    };
    assert_eq!(c.keys(), [36, 37]);
    // Let go: none is made of it any more.
    samplers.let_go(&piece);
    assert!(matches!(samplers.samples(&keys), Samples::NotRead));
    // A file that is not there answers, and its sounds are the sine wave.
    let gone = PieceKey {
        file: "どこにもない.wav".into(),
        ..piece.clone()
    };
    samplers.load(gone.clone());
    let (k, read) = rx.recv_timeout(Duration::from_secs(10)).unwrap();
    assert_eq!(k, gone);
    assert!(read.is_err());
    samplers.unreadable(gone);
    let missing = Arc::new(SamplerRef {
        audio: Arc::new(AudioSource {
            file: "どこにもない.wav".into(),
            ..(*audio).clone()
        }),
        ..(*keys).clone()
    });
    assert!(matches!(samplers.samples(&missing), Samples::NotInstalled));
    drop(samplers);
    let _ = std::fs::remove_dir_all(&dir);
}
