//! Round 14 X3, the materials of the shelf, on the core thread's side: the thread that looks
//! through the folders, the thread that makes a trial ready, and the trial put on the
//! engine's sample seat. An export's engine is never told of it.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

use meloet_sound::material::{MaterialPlayer, MaterialSound};

use super::{Audio, Msg, Worker};
use crate::materials::{Problem, ScanNews, TrialAsk, prepare_trial, scan_folder};
use crate::state::{Input, MaterialTrialNews};

/// The tickets of the work given out last: a thread of an older one gives up.
#[derive(Debug, Default)]
pub(super) struct MaterialTickets {
    scan: Arc<AtomicU64>,
    trial: Arc<AtomicU64>,
}

impl Worker {
    /// [`crate::state::Effect::ScanMaterials`]: the folders one after the other, on a thread
    /// of its own, at most `room` files in all.
    pub(super) fn scan_materials(&self, ticket: u64, folders: Vec<PathBuf>, room: usize) {
        let current = self.material_tickets.scan.clone();
        current.store(ticket, Relaxed);
        let tx = self.links.tx.clone();
        let spawned = std::thread::Builder::new()
            .name("meloet-materials".into())
            .spawn(move || {
                let stop = || current.load(Relaxed) != ticket;
                let mut left = room;
                let mut cut = false;
                for folder in folders {
                    let room = left;
                    let mut each = |files: Vec<crate::materials::Found>| {
                        left = left.saturating_sub(files.len());
                        let news = ScanNews::Found {
                            ticket,
                            folder: folder.clone(),
                            files,
                            done: false,
                            missing: false,
                        };
                        let _ = tx.send(Msg::Input(Input::MaterialsScan(news), None));
                    };
                    let (missing, folder_cut) = scan_folder(&folder, room, &stop, &mut each);
                    if stop() {
                        return;
                    }
                    cut |= folder_cut;
                    let news = ScanNews::Found {
                        ticket,
                        folder,
                        files: Vec::new(),
                        done: true,
                        missing,
                    };
                    let _ = tx.send(Msg::Input(Input::MaterialsScan(news), None));
                }
                let news = ScanNews::Over { ticket, cut };
                let _ = tx.send(Msg::Input(Input::MaterialsScan(news), None));
            });
        if let Err(e) = spawned {
            eprintln!("meloet: cannot start looking through the materials: {e}");
            let news = ScanNews::Over { ticket, cut: false };
            let _ = self
                .links
                .tx
                .send(Msg::Input(Input::MaterialsScan(news), None));
        }
    }

    /// [`crate::state::Effect::PrepareMaterial`]: on a thread of its own; a later ticket
    /// gives up the one before.
    pub(super) fn prepare_material(&self, ticket: u64, ask: TrialAsk) {
        let current = self.material_tickets.trial.clone();
        current.store(ticket, Relaxed);
        let tx = self.links.tx.clone();
        let spawned = std::thread::Builder::new()
            .name("meloet-material".into())
            .spawn(move || {
                let stop = || current.load(Relaxed) != ticket;
                let result = prepare_trial(&ask, &stop);
                if matches!(result, Err(Problem::Stopped)) {
                    return;
                }
                let news = MaterialTrialNews { ticket, result };
                let _ = tx.send(Msg::Input(Input::MaterialTrial(news), None));
            });
        if let Err(e) = spawned {
            eprintln!("meloet: cannot start making the trial ready: {e}");
            let news = MaterialTrialNews {
                ticket,
                result: Err(Problem::Unreadable),
            };
            let _ = self
                .links
                .tx
                .send(Msg::Input(Input::MaterialTrial(news), None));
        }
    }
}

impl Audio {
    /// [`crate::state::Effect::PlayMaterial`]: the trial on the sample seat, at the next
    /// beat while the song moves. Only while a stream runs.
    pub(super) fn play_material(&mut self, sound: Arc<MaterialSound>) {
        if self.running().is_none() {
            return;
        }
        let player = Box::new(MaterialPlayer::new(sound));
        if self.handle.play_sample_on_beat(player).is_err() {
            eprintln!("meloet: the engine did not take the trial");
        }
    }
}
