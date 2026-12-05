//! The materials of the shelf, as the rules see them (docs/architecture.md
//! 27-13): the folders and the stars (settings of the PC), what the looks through the
//! folders found, the row chosen and its trial, and a material placed in the song. Only
//! placing is a step.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use meloet_model::{Tempo, TempoMap};
use meloet_protocol::{
    MATERIAL_FOLDERS_MAX, MATERIALS_MAX, MaterialFolderView, MaterialKey, MaterialPickView,
    MaterialPlace, MaterialTrial, MaterialView, MaterialsView, StatusMessage,
};
use meloet_sound::material::MaterialSound;

use super::{Effect, Model};
use crate::materials::{
    Found, Problem, ScanNews, Trial, TrialAsk, fold_tempo, name_key, name_tempo,
};
use crate::settings::MaterialSettings;

/// What the thread that makes a trial ready answers ([`Effect::PrepareMaterial`]).
#[derive(Debug, Clone, PartialEq)]
pub struct MaterialTrialNews {
    pub ticket: u64,
    pub result: Result<Trial, Problem>,
}

/// The time a trial is taken to sound longer than its audio: the engine's way to the ear,
/// and what the end of the sound may still ring with.
const TAIL_US: u64 = 300_000;

#[derive(Debug, Clone)]
struct Item {
    id: u32,
    folder: PathBuf,
    path: PathBuf,
    rel: String,
    frames: Option<u64>,
    rate: u32,
    name_tempo: Option<Tempo>,
    key: Option<MaterialKey>,
    /// What its onsets said once they were asked: `Some(None)`, no beat.
    guessed: Option<Option<Tempo>>,
    /// Its bytes are not on this PC, as far as the look and what was read since know.
    online_only: bool,
}

impl Item {
    fn new(id: u32, folder: &Path, found: Found) -> Item {
        let stem =
            (found.path.file_stem()).map_or_else(String::new, |s| s.to_string_lossy().into_owned());
        let seconds = found
            .frames
            .filter(|_| found.rate > 0)
            .map(|f| f as f64 / f64::from(found.rate));
        Item {
            id,
            folder: folder.to_path_buf(),
            name_tempo: name_tempo(&stem, seconds),
            key: name_key(&stem),
            path: found.path,
            rel: found.rel,
            frames: found.frames,
            rate: found.rate,
            guessed: None,
            online_only: found.online_only,
        }
    }

    /// Its length once all of it was read: a plain number in its name may be its tempo now.
    fn length_known(&mut self, frames: u64, rate: u32) {
        self.frames = Some(frames);
        self.rate = rate;
        if self.name_tempo.is_none() && rate > 0 {
            let stem = (self.path.file_stem()).map(|s| s.to_string_lossy().into_owned());
            let seconds = frames as f64 / f64::from(rate);
            self.name_tempo = stem.and_then(|s| name_tempo(&s, Some(seconds)));
        }
    }

    /// The tempo it has, from its name or its onsets.
    fn tempo(&self) -> Option<Tempo> {
        self.name_tempo.or(self.guessed.flatten())
    }

    /// Its tempo is still to be looked for.
    fn needs_guess(&self) -> bool {
        self.name_tempo.is_none() && self.guessed.is_none()
    }

    fn file_name(&self) -> String {
        (self.path.file_name())
            .map_or_else(|| self.rel.clone(), |n| n.to_string_lossy().into_owned())
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum TrialState {
    Idle,
    /// The thread works on `ticket` for the material `id`; `play`: a sound was asked for.
    Loading {
        ticket: u64,
        id: u32,
        play: bool,
    },
    /// It sounds until about `until_us`.
    Playing {
        until_us: u64,
    },
    Stopped,
    Unreadable,
}

/// A material that goes into the song once its tempo is known.
#[derive(Debug, Clone, Copy)]
struct WaitingPlace {
    material: u32,
    at: Option<MaterialPlace>,
    /// Where the play line was when it was asked for at the line.
    line: u64,
    /// `Play::serial` of the song it was asked for.
    serial: u32,
}

#[derive(Debug, Clone, Copy)]
struct Learned {
    guessed: Option<Option<Tempo>>,
    length: Option<(u64, u32)>,
}

#[derive(Debug)]
pub(super) struct MaterialSide {
    folders: Vec<PathBuf>,
    stars: Vec<PathBuf>,
    folder_ids: HashMap<PathBuf, u32>,
    ids: HashMap<PathBuf, u32>,
    next_id: u32,
    /// In the order of `folders`, then of `Item::rel`.
    items: Vec<Item>,
    /// The folders the last looks found missing.
    missing: HashSet<PathBuf>,
    /// The look going on, and the folders it already told of.
    scanning: Option<u64>,
    fresh: HashSet<PathBuf>,
    last_scan: u64,
    cut: bool,
    /// The look at the start was asked for.
    started: bool,
    chosen: Option<u32>,
    trial: TrialState,
    last_trial: u64,
    picking: bool,
    /// Enter or a drop asked for a material whose tempo is still being looked for.
    waiting_place: Option<WaitingPlace>,
    /// What was learned of the files of a folder that is being looked through again, by
    /// path: the guessed tempo and a length read later.
    learned: HashMap<PathBuf, Learned>,
    /// The sound made last, for the material, the song's tempo (hundredths) and the rate it
    /// was made for: chosen again, it sounds at once.
    made: Option<(u32, u32, u32, Arc<MaterialSound>)>,
    /// Files whose bytes were not on this PC being brought into the song, by the ticket of
    /// the bringing: once one is in, it is on this PC.
    fetching: Vec<(u64, PathBuf)>,
    view: MaterialsView,
    view_stale: bool,
}

impl MaterialSide {
    pub(super) fn new(settings: MaterialSettings) -> MaterialSide {
        let mut side = MaterialSide {
            folders: Vec::new(),
            stars: settings.stars,
            folder_ids: HashMap::new(),
            ids: HashMap::new(),
            next_id: 1,
            items: Vec::new(),
            missing: HashSet::new(),
            scanning: None,
            fresh: HashSet::new(),
            last_scan: 0,
            cut: false,
            started: false,
            chosen: None,
            trial: TrialState::Idle,
            last_trial: 0,
            picking: false,
            waiting_place: None,
            learned: HashMap::new(),
            made: None,
            fetching: Vec::new(),
            view: MaterialsView::default(),
            view_stale: true,
        };
        for folder in settings.folders {
            side.add_folder(folder);
        }
        side
    }

    fn add_folder(&mut self, folder: PathBuf) -> bool {
        if self.folders.contains(&folder) || self.folders.len() >= MATERIAL_FOLDERS_MAX as usize {
            return false;
        }
        let next = self.folder_ids.len() as u32 + 1;
        self.folder_ids.entry(folder.clone()).or_insert(next);
        self.folders.push(folder);
        self.view_stale = true;
        true
    }

    fn id_of(&mut self, path: &Path) -> u32 {
        if let Some(&id) = self.ids.get(path) {
            return id;
        }
        let id = self.next_id;
        self.next_id += 1;
        self.ids.insert(path.to_path_buf(), id);
        id
    }

    fn item(&self, id: u32) -> Option<&Item> {
        self.items.iter().find(|i| i.id == id)
    }

    fn item_mut(&mut self, id: u32) -> Option<&mut Item> {
        self.items.iter_mut().find(|i| i.id == id)
    }

    fn settings(&self) -> MaterialSettings {
        MaterialSettings {
            folders: self.folders.clone(),
            stars: self.stars.clone(),
        }
    }

    /// The items in the order of the folders, then of their places.
    fn sort(&mut self) {
        let order: HashMap<&PathBuf, usize> = self
            .folders
            .iter()
            .enumerate()
            .map(|(i, f)| (f, i))
            .collect();
        let mut items = std::mem::take(&mut self.items);
        items.retain(|i| order.contains_key(&i.folder));
        items.sort_by(|a, b| {
            (order[&a.folder], a.rel.as_str()).cmp(&(order[&b.folder], b.rel.as_str()))
        });
        self.items = items;
    }

    fn build_view(&self, home: Option<&Path>) -> MaterialsView {
        let folder_id = |f: &PathBuf| self.folder_ids.get(f).copied().unwrap_or(0);
        MaterialsView {
            folders: (self.folders.iter())
                .map(|f| MaterialFolderView {
                    id: folder_id(f),
                    shown_path: crate::plugins::shown_path(f, home),
                    missing: self.missing.contains(f),
                })
                .collect(),
            items: (self.items.iter())
                .map(|i| MaterialView {
                    id: i.id,
                    folder: folder_id(&i.folder),
                    path: i.rel.clone(),
                    length_ms: (i.frames).filter(|_| i.rate > 0).map(|f| {
                        (f.saturating_mul(1000) / u64::from(i.rate)).min(u64::from(u32::MAX)) as u32
                    }),
                    tempo_centi: i.tempo().map(Tempo::centi),
                    tempo_guessed: i.name_tempo.is_none() && i.tempo().is_some(),
                    key: i.key,
                    star: self.stars.contains(&i.path),
                    online_only: i.online_only,
                })
                .collect(),
            scanning: self.scanning.is_some(),
            cut: self.cut,
        }
    }
}

impl Model {
    fn song_tempo_here(&self) -> (f64, meloet_model::Meter) {
        let map = TempoMap::new(&self.play.song().doc.timeline);
        let tick = self.play.play_line_tick();
        (map.tempo_at(tick as f64), map.meter_at(tick).meter)
    }

    pub(super) fn material_settings(&self) -> MaterialSettings {
        self.materials.settings()
    }

    /// After the screen's greeting: the folders kept in the settings are looked through.
    pub(super) fn materials_screen_up(&mut self, effects: &mut Vec<Effect>) {
        if !self.materials.started {
            self.materials.started = true;
            if !self.materials.folders.is_empty() {
                self.rescan_materials(effects);
            }
        }
    }

    pub(super) fn add_material_folder(&mut self, effects: &mut Vec<Effect>) {
        if self.materials.picking {
            return;
        }
        if self.materials.folders.len() >= MATERIAL_FOLDERS_MAX as usize {
            self.notice = Some(StatusMessage::TooManyMaterialFolders {
                max: MATERIAL_FOLDERS_MAX,
            });
            return;
        }
        self.materials.picking = true;
        effects.push(Effect::PickMaterialFolder);
    }

    pub(super) fn material_folder_picked(
        &mut self,
        path: Option<PathBuf>,
        effects: &mut Vec<Effect>,
    ) {
        self.materials.picking = false;
        // A path that is not UTF-8 could not be kept in the settings.
        let Some(path) = path.filter(|p| p.is_absolute() && p.to_str().is_some()) else {
            return;
        };
        if self.materials.add_folder(path) {
            effects.push(Effect::SaveSettings(self.settings()));
            self.rescan_materials(effects);
        }
    }

    pub(super) fn remove_material_folder(&mut self, folder: u32, effects: &mut Vec<Effect>) {
        let side = &mut self.materials;
        let Some(at) = (side.folders.iter()).position(|f| side.folder_ids.get(f) == Some(&folder))
        else {
            return;
        };
        let gone = side.folders.remove(at);
        side.items.retain(|i| i.folder != gone);
        side.missing.remove(&gone);
        side.view_stale = true;
        if side.chosen.is_some_and(|id| side.item(id).is_none()) {
            self.choose_material(None, effects);
        }
        effects.push(Effect::SaveSettings(self.settings()));
    }

    /// Every folder is looked through again; what was found stays until each folder is told
    /// of anew.
    pub(super) fn rescan_materials(&mut self, effects: &mut Vec<Effect>) {
        let side = &mut self.materials;
        side.started = true;
        side.last_scan += 1;
        side.scanning = Some(side.last_scan);
        side.fresh.clear();
        side.view_stale = true;
        effects.push(Effect::ScanMaterials {
            ticket: side.last_scan,
            folders: side.folders.clone(),
            room: MATERIALS_MAX as usize,
        });
    }

    pub(super) fn materials_scan_news(&mut self, news: ScanNews) {
        let side = &mut self.materials;
        match news {
            ScanNews::Found {
                ticket,
                folder,
                files,
                done,
                missing,
            } => {
                if side.scanning != Some(ticket) || !side.folders.contains(&folder) {
                    return;
                }
                if side.fresh.insert(folder.clone()) {
                    let (gone, kept) = std::mem::take(&mut side.items)
                        .into_iter()
                        .partition(|i| i.folder == folder);
                    side.items = kept;
                    for item in gone {
                        let learned = Learned {
                            guessed: item.guessed,
                            length: item.frames.map(|frames| (frames, item.rate)),
                        };
                        side.learned.insert(item.path, learned);
                    }
                }
                if done {
                    if missing {
                        side.missing.insert(folder.clone());
                    } else {
                        side.missing.remove(&folder);
                    }
                }
                for found in files {
                    if side.items.len() >= MATERIALS_MAX as usize {
                        break;
                    }
                    let id = side.id_of(&found.path);
                    let learned = side.learned.remove(&found.path);
                    let mut item = Item::new(id, &folder, found);
                    if let Some(learned) = learned {
                        item.guessed = learned.guessed;
                        if let (None, Some((frames, rate))) = (item.frames, learned.length) {
                            item.length_known(frames, rate);
                        }
                    }
                    side.items.push(item);
                }
                side.sort();
                side.view_stale = true;
            }
            ScanNews::Over { ticket, cut } => {
                if side.scanning != Some(ticket) {
                    return;
                }
                side.scanning = None;
                side.learned.clear();
                side.cut = cut;
                side.sort();
                side.view_stale = true;
                if side.chosen.is_some_and(|id| side.item(id).is_none()) {
                    side.chosen = None;
                    side.trial = TrialState::Idle;
                }
            }
        }
    }

    pub(super) fn toggle_material_star(&mut self, material: u32, effects: &mut Vec<Effect>) {
        let Some(path) = self.materials.item(material).map(|i| i.path.clone()) else {
            return;
        };
        let stars = &mut self.materials.stars;
        match stars.iter().position(|s| *s == path) {
            Some(at) => {
                stars.remove(at);
            }
            None if path.to_str().is_none() => return,
            None => stars.push(path),
        }
        self.materials.view_stale = true;
        effects.push(Effect::SaveSettings(self.settings()));
    }

    /// `SelectMaterial`.
    pub(super) fn choose_material(&mut self, material: Option<u32>, effects: &mut Vec<Effect>) {
        if self.play.busy() && material.is_some() {
            return;
        }
        let Some(id) = material.filter(|&id| self.materials.item(id).is_some()) else {
            self.end_material_trial(effects);
            self.materials.chosen = None;
            self.materials.trial = TrialState::Idle;
            return;
        };
        if self.materials.chosen != Some(id) && !self.play.is_moving() {
            // A trial waits for nothing while the song stands still: the one before ends now.
            self.end_material_trial(effects);
        }
        self.materials.chosen = Some(id);
        self.play.stop_sample(effects);
        self.ask_trial(id, true, effects);
    }

    /// A sound for `id`, now when it was made for this tempo and rate already.
    fn ask_trial(&mut self, id: u32, play: bool, effects: &mut Vec<Effect>) {
        let Some(item) = self.materials.item(id).cloned() else {
            return;
        };
        let rate = self.open.as_ref().map(|o| o.sample_rate);
        let (song_bpm, meter) = self.song_tempo_here();
        let song_centi = Tempo::from_bpm(song_bpm).map_or(0, Tempo::centi);
        if play && rate.is_none() {
            self.materials.trial = TrialState::Stopped;
            return;
        }
        if play
            && let Some((made_id, centi, made_rate, sound)) = &self.materials.made
            && (*made_id, *centi, Some(*made_rate)) == (id, song_centi, rate)
        {
            let sound = sound.clone();
            self.play_material_sound(sound, effects);
            return;
        }
        if item.online_only {
            self.notice = Some(StatusMessage::MaterialOnlineOnly);
        }
        self.materials.last_trial += 1;
        let ticket = self.materials.last_trial;
        self.materials.trial = TrialState::Loading { ticket, id, play };
        effects.push(Effect::PrepareMaterial {
            ticket,
            ask: TrialAsk {
                path: item.path.clone(),
                rate: rate.unwrap_or(48_000),
                song_bpm,
                meter,
                tempo: item.name_tempo.or(item.guessed.flatten()).map(Tempo::bpm),
                guess: item.needs_guess(),
                play,
            },
        });
    }

    fn play_material_sound(&mut self, sound: Arc<MaterialSound>, effects: &mut Vec<Effect>) {
        let rate = self.open.as_ref().map_or(48_000, |o| o.sample_rate).max(1);
        let length_us = sound.frames() as u64 * 1_000_000 / u64::from(rate);
        let ms = self.audio_view().latency_ms.unwrap_or(0.0);
        let mut until_us = self.now_us + (ms * 1000.0) as u64 + length_us + TAIL_US;
        if self.play.is_moving() {
            // It waits for the next beat: a beat at the slowest tempo there is at most.
            until_us += 2_000_000;
        }
        self.materials.trial = TrialState::Playing { until_us };
        effects.push(Effect::PlayMaterial(sound));
    }

    /// The trial that sounds stops.
    fn end_material_trial(&mut self, effects: &mut Vec<Effect>) {
        if matches!(self.materials.trial, TrialState::Playing { .. }) {
            effects.push(Effect::Engine(crate::feed::EngineOp::StopSample));
        }
        if !matches!(
            self.materials.trial,
            TrialState::Idle | TrialState::Unreadable
        ) {
            self.materials.trial = TrialState::Stopped;
        }
    }

    /// `StopMaterial`.
    pub(super) fn stop_material(&mut self, effects: &mut Vec<Effect>) {
        self.end_material_trial(effects);
    }

    pub(super) fn material_trial_news(
        &mut self,
        news: MaterialTrialNews,
        effects: &mut Vec<Effect>,
    ) {
        let TrialState::Loading { ticket, id, play } = self.materials.trial else {
            return;
        };
        if ticket != news.ticket {
            return;
        }
        let play = play && self.materials.chosen == Some(id);
        match news.result {
            Ok(trial) => {
                if let Some(item) = self.materials.item_mut(id) {
                    // Read, so on this PC now.
                    item.online_only = false;
                    if let Some(frames) = trial.frames {
                        item.length_known(frames, trial.file_rate);
                    }
                    if let Some(guessed) = trial.guessed {
                        item.guessed = Some(guessed);
                    }
                }
                self.materials.view_stale = true;
                self.materials.trial = TrialState::Stopped;
                if let Some(sound) = trial.sound.filter(|_| play && !self.play.busy()) {
                    let rate = self.open.as_ref().map(|o| o.sample_rate);
                    let centi = Tempo::from_bpm(self.song_tempo_here().0).map_or(0, Tempo::centi);
                    if let Some(rate) = rate {
                        self.materials.made = Some((id, centi, rate, sound.clone()));
                        self.play_material_sound(sound, effects);
                    }
                }
            }
            Err(_) => {
                self.materials.trial = TrialState::Unreadable;
                if let Some(item) = self.materials.item(id) {
                    self.notice = Some(StatusMessage::MaterialUnreadable {
                        file: item.file_name(),
                    });
                }
                if (self.materials.waiting_place).is_some_and(|w| w.material == id) {
                    self.materials.waiting_place = None;
                }
            }
        }
        self.place_waiting(effects);
    }

    /// The material that waited for its tempo goes in where it was asked for, once the tempo
    /// is known and the song may change. In another song it goes nowhere.
    fn place_waiting(&mut self, effects: &mut Vec<Effect>) {
        let Some(waiting) = self.materials.waiting_place else {
            return;
        };
        let item = self.materials.item(waiting.material);
        if waiting.serial != self.play.serial() || item.is_none() {
            self.materials.waiting_place = None;
        } else if !item.is_some_and(Item::needs_guess) && !self.play.busy() {
            self.materials.waiting_place = None;
            self.place_known(waiting.material, waiting.at, waiting.line, effects);
        }
    }

    /// `PlaceMaterial`: the step is made when the file is in the song's folder (as a file
    /// let go of over the arrange). A material whose tempo is still to be found waits for it.
    pub(super) fn place_material(
        &mut self,
        material: u32,
        at: Option<MaterialPlace>,
        effects: &mut Vec<Effect>,
    ) {
        if self.play.busy() {
            return;
        }
        let Some(item) = self.materials.item(material).cloned() else {
            return;
        };
        let line = self.play.play_line_tick();
        if item.needs_guess() {
            self.materials.waiting_place = Some(WaitingPlace {
                material,
                at,
                line,
                serial: self.play.serial(),
            });
            let looking =
                matches!(self.materials.trial, TrialState::Loading { id, .. } if id == material);
            if !looking {
                // The trial's state is not taken from a sound that plays.
                self.end_material_trial(effects);
                self.ask_trial(material, false, effects);
            }
            return;
        }
        self.place_known(material, at, line, effects);
    }

    /// [`Model::place_material`] of a material whose tempo is known; `line`: where the play
    /// line was when it was asked for.
    fn place_known(
        &mut self,
        material: u32,
        at: Option<MaterialPlace>,
        line: u64,
        effects: &mut Vec<Effect>,
    ) {
        let Some(item) = self.materials.item(material).cloned() else {
            return;
        };
        let (track, tick, at_line) = match at {
            Some(MaterialPlace { track, tick }) => (track, tick, false),
            None => (None, line, true),
        };
        let map = TempoMap::new(&self.play.song().doc.timeline);
        let song = map.tempo_at(tick as f64);
        let tempo = (item.tempo()).and_then(|t| Tempo::from_bpm(fold_tempo(t.bpm(), song)));
        let ticket = self.bring_material(item.path.clone(), track, tick, tempo, at_line, effects);
        if item.online_only {
            self.notice = Some(StatusMessage::MaterialOnlineOnly);
            self.materials.fetching.push((ticket, item.path));
        }
    }

    /// The bringing `ticket` is over; `taken`: a file of it is in the work place.
    pub(super) fn materials_brought(&mut self, ticket: u64, taken: bool) {
        let side = &mut self.materials;
        let Some(at) = side.fetching.iter().position(|(t, _)| *t == ticket) else {
            return;
        };
        let (_, path) = side.fetching.remove(at);
        if taken && let Some(item) = side.items.iter_mut().find(|i| i.path == path) {
            item.online_only = false;
            side.view_stale = true;
        }
    }

    /// After every input: a closed shelf ends the trial and the choice, a trial over its
    /// length is over, another sample or no output ends it, and the list is made again when
    /// it changed.
    pub(super) fn materials_follow(&mut self, shelf_open: bool, effects: &mut Vec<Effect>) {
        if !shelf_open && self.materials.chosen.is_some() {
            self.end_material_trial(effects);
            self.materials.chosen = None;
            self.materials.trial = TrialState::Idle;
        }
        self.place_waiting(effects);
        if let TrialState::Playing { until_us } = self.materials.trial
            && (self.now_us >= until_us || self.play.sample_playing() || self.open.is_none())
        {
            self.materials.trial = TrialState::Stopped;
        }
        if self.materials.view_stale {
            self.materials.view_stale = false;
            self.materials.view = self.materials.build_view(self.plugins.home());
        }
    }

    pub(super) fn materials_view(&self) -> MaterialsView {
        self.materials.view.clone()
    }

    pub(super) fn material_pick_view(&self) -> Option<MaterialPickView> {
        let material = self.materials.chosen?;
        Some(MaterialPickView {
            material,
            state: match self.materials.trial {
                TrialState::Loading { play: true, .. } => MaterialTrial::Loading,
                TrialState::Playing { .. } => MaterialTrial::Playing,
                TrialState::Unreadable => MaterialTrial::Unreadable,
                TrialState::Idle | TrialState::Loading { .. } | TrialState::Stopped => {
                    MaterialTrial::Stopped
                }
            },
        })
    }

    /// When the trial that sounds is over.
    pub(super) fn material_wake_us(&self) -> Option<u64> {
        match self.materials.trial {
            TrialState::Playing { until_us } => Some(until_us),
            _ => None,
        }
    }

    /// A settings file read: its folders and stars in place of these, the folders looked
    /// through again.
    pub(super) fn take_material_settings(
        &mut self,
        settings: MaterialSettings,
        effects: &mut Vec<Effect>,
    ) {
        if settings == self.materials.settings() {
            return;
        }
        let gone: Vec<u32> = (self.materials.folders.iter())
            .filter(|f| !settings.folders.contains(f))
            .filter_map(|f| self.materials.folder_ids.get(f).copied())
            .collect();
        for folder in gone {
            self.remove_material_folder(folder, effects);
        }
        for folder in settings.folders {
            self.materials.add_folder(folder);
        }
        self.materials.stars = settings.stars;
        self.materials.view_stale = true;
        if !self.materials.folders.is_empty() {
            self.rescan_materials(effects);
        }
    }
}

#[cfg(test)]
mod tests;
