//! The pieces of audio the song's own sounds are made of (round 14, E4; docs/architecture.md
//! 27-12): read from the song's audio files on a thread of their own, with their onsets, and
//! kept while a sound wants them; and the banks made of them.
//!
//! A piece is kept by [`PieceKey`] (a range of a file, which never changes), so a change of a
//! sound's form makes a new bank from the piece in memory at once, and the seat does not go
//! silent while it is read again. A sound whose file is not there or does not read sounds as
//! the sine wave, as an SF2 preset whose file is not found.

use std::cell::RefCell;
use std::path::Path;
use std::sync::Arc;
use std::sync::mpsc::{self, Sender};
use std::thread::JoinHandle;

use meloet_model::SamplerRef;
use meloet_sound::sampler::{OwnAudio, SampleBank};

use crate::audiofiles::AudioStore;
use crate::audiofiles::decode::Decoder;
use crate::instruments::Samples;

/// A piece of a file: frames `first_frame..first_frame + frames` of the file at its own rate.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PieceKey {
    pub uid: [u8; 16],
    /// The file's name in the song's audio folder (or the work place).
    pub file: Arc<str>,
    pub first_frame: u64,
    pub frames: u64,
}

impl PieceKey {
    pub fn of(sampler: &SamplerRef) -> PieceKey {
        PieceKey {
            uid: sampler.audio.uid,
            file: sampler.audio.file.as_str().into(),
            first_frame: sampler.first_frame,
            frames: sampler.frames,
        }
    }
}

/// A piece in memory.
#[derive(Debug, Clone, PartialEq)]
pub struct Piece {
    pub audio: OwnAudio,
    /// Frames from the piece's start, in order, with how strong each is.
    pub onsets: Vec<(u64, f32)>,
    /// The tempo the onsets suggest (`meloet_stretch::guess_tempo`).
    pub tempo: Option<f64>,
}

/// What the rules keep of a piece in memory: what its slices are cut at.
#[derive(Debug, Clone, PartialEq)]
pub struct PieceFacts {
    /// The piece's own rate and length.
    pub sample_rate: u32,
    pub frames: u64,
    pub onsets: Arc<[(u64, f32)]>,
    pub tempo: Option<f64>,
}

impl Piece {
    pub fn facts(&self) -> PieceFacts {
        PieceFacts {
            sample_rate: self.audio.sample_rate,
            frames: self.audio.frames() as u64,
            onsets: self.onsets.as_slice().into(),
            tempo: self.tempo,
        }
    }
}

/// Reads the piece from the file at `path`: decoded at its own rate, both channels kept.
pub fn read_piece(path: &Path, key: &PieceKey) -> Result<Piece, String> {
    let mut decoder = Decoder::open(path).map_err(|e| e.detail)?;
    let rate = decoder.sample_rate();
    let (from, to) = (key.first_frame, key.first_frame.saturating_add(key.frames));
    let mut data: Vec<i16> = Vec::new();
    let mut channels = 0u8;
    let mut at = 0u64;
    while at < to {
        let Some((n, block)) = decoder.next_block().map_err(|e| e.detail)? else {
            break;
        };
        channels = n;
        let n = usize::from(n);
        let frames = (block.len() / n) as u64;
        let (a, b) = (from.max(at), to.min(at + frames));
        if a < b {
            let wanted = &block[(a - at) as usize * n..(b - at) as usize * n];
            data.extend(
                wanted
                    .iter()
                    .map(|x| (x.clamp(-1.0, 1.0) * 32767.0).round() as i16),
            );
        }
        at += frames;
    }
    let n = usize::from(channels.max(1));
    if data.len() / n < key.frames as usize {
        return Err(format!(
            "the file has {} frames of the {} asked for",
            data.len() / n,
            key.frames
        ));
    }
    let mono: Vec<f32> = (data.chunks_exact(n))
        .map(|f| f.iter().map(|&x| f32::from(x)).sum::<f32>() / (n as f32 * 32768.0))
        .collect();
    let found = meloet_stretch::onsets_of(&mono, rate);
    let tempo = meloet_stretch::guess_tempo(&found, rate);
    let onsets = (found.iter())
        .filter(|o| o.frame >= 0)
        .map(|o| (o.frame as u64, o.strength))
        .collect();
    Ok(Piece {
        audio: OwnAudio {
            sample_rate: rate,
            channels: channels.max(1),
            data,
        },
        onsets,
        tempo,
    })
}

pub(crate) type Done = Box<dyn Fn(PieceKey, Result<Arc<Piece>, String>) + Send>;

/// The pieces as the core thread keeps them, the banks made of them, and the thread that
/// reads them. The thread starts with its first piece.
pub(crate) struct SamplerStore {
    store: Arc<AudioStore>,
    pieces: Vec<(PieceKey, Arc<Piece>)>,
    /// Pieces whose file is not there or does not read: their sounds are the sine wave, as
    /// an SF2 preset whose file is not found.
    unreadable: Vec<PieceKey>,
    /// The banks made for the sounds on seats: a sound of many tracks has one.
    banks: RefCell<Vec<(Arc<SamplerRef>, Arc<SampleBank>)>>,
    done: Option<Done>,
    jobs: Option<Sender<(PieceKey, Option<std::path::PathBuf>)>>,
    reader: Option<JoinHandle<()>>,
}

impl SamplerStore {
    pub fn new(store: Arc<AudioStore>, done: Done) -> SamplerStore {
        SamplerStore {
            store,
            pieces: Vec::new(),
            unreadable: Vec::new(),
            banks: RefCell::default(),
            done: Some(done),
            jobs: None,
            reader: None,
        }
    }

    /// Reads the piece, off this thread; answered by the `Done` given to [`SamplerStore::new`].
    pub fn load(&mut self, key: PieceKey) {
        self.unreadable.retain(|k| *k != key);
        let path = self.store.find(&key.file);
        if self.jobs.is_none()
            && let Some(done) = self.done.take()
        {
            let (tx, rx) = mpsc::channel::<(PieceKey, Option<std::path::PathBuf>)>();
            self.jobs = Some(tx);
            self.reader = std::thread::Builder::new()
                .name("meloet-sampler".into())
                .spawn(move || {
                    for (key, path) in rx {
                        let read = match &path {
                            Some(path) => read_piece(path, &key).map(Arc::new),
                            None => Err("the file is not there".to_owned()),
                        };
                        done(key, read);
                    }
                })
                .ok();
        }
        if let Some(jobs) = &self.jobs {
            let _ = jobs.send((key, path));
        }
    }

    pub fn keep(&mut self, key: PieceKey, piece: Arc<Piece>) {
        if !self.pieces.iter().any(|(k, _)| *k == key) {
            self.pieces.push((key, piece));
        }
    }

    pub fn unreadable(&mut self, key: PieceKey) {
        if !self.unreadable.contains(&key) {
            self.unreadable.push(key);
        }
    }

    pub fn piece(&self, key: &PieceKey) -> Option<&Arc<Piece>> {
        self.pieces.iter().find(|(k, _)| k == key).map(|(_, p)| p)
    }

    /// The piece and every bank made of it are let go (a seat keeps the bank it plays).
    pub fn let_go(&mut self, key: &PieceKey) {
        self.pieces.retain(|(k, _)| k != key);
        self.banks
            .borrow_mut()
            .retain(|(s, _)| PieceKey::of(s) != *key);
    }

    /// As [`crate::sounds::Library::held`].
    #[cfg(feature = "dev-hooks")]
    pub fn held(&self) -> Vec<(String, usize, usize)> {
        (self.banks.borrow().iter())
            .map(|(s, bank)| {
                let name = format!("sampler:{}:{}", s.name, s.id.0);
                (name, bank.sample_bytes(), Arc::strong_count(bank))
            })
            .collect()
    }

    /// The bank of a sound, made now from its piece when it was not made before. A bank no
    /// seat plays any more is let go then.
    pub fn samples(&self, sampler: &Arc<SamplerRef>) -> Samples {
        let mut banks = self.banks.borrow_mut();
        if let Some((_, bank)) = banks.iter().find(|(s, _)| **s == **sampler) {
            return Samples::Ready(bank.clone());
        }
        let key = PieceKey::of(sampler);
        let Some(piece) = self.piece(&key) else {
            return if self.unreadable.contains(&key) {
                Samples::NotInstalled
            } else {
                Samples::NotRead
            };
        };
        banks.retain(|(_, bank)| Arc::strong_count(bank) > 1);
        let bank = Arc::new(SampleBank::from_own(
            &sampler.name,
            &piece.audio,
            &sampler.form,
        ));
        banks.push((sampler.clone(), bank.clone()));
        Samples::Ready(bank)
    }
}

impl Drop for SamplerStore {
    fn drop(&mut self) {
        drop(self.jobs.take());
        if let Some(reader) = self.reader.take() {
            let _ = reader.join();
        }
    }
}

#[cfg(test)]
mod tests;
