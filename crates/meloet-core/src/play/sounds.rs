//! The samples the song and the shelf need in memory, and the sample (▶) of the shelf.
//!
//! An instrument whose samples are not read yet is on its seat all the same, silent; when
//! they are read, every seat with that instrument gets one made anew, which sounds. The
//! sounds of meloet and the presets of SF2 files go the same way.

use std::sync::Arc;

use meloet_model::mixer::new_track_sends;
use meloet_model::{BuiltinInstrument, InstrumentGroup, InstrumentRef, Song};
use meloet_protocol::{InstrumentKind, StatusMessage};

use super::plugs::Spot;
use super::seats::{AUDITION_SEAT, Seats};
use super::shelf::Mode;
use super::{EngineOp, Play};
use crate::added::sound_name;
use crate::instruments;
use crate::samplerstore::PieceKey;
use crate::sf2store::Sf2Key;
use crate::state::Effect;

/// The two bars of a sample phrase at tempo 120: what "0:02 / 0:04" counts to.
pub(super) const SAMPLE_US: u64 = (meloet_sound::phrases::PHRASE_S * 1e6) as u64;
/// What the last notes are given to die away in before the sample counts as over.
const SAMPLE_TAIL_US: u64 = (meloet_sound::phrases::TAIL_S * 1e6) as u64;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Sample {
    pub(super) instrument: InstrumentRef,
    /// When its first sound reaches the ear.
    pub(super) started_us: u64,
    /// P4: it plays this drum pattern, not the phrase of its group.
    pub(super) pattern: Option<PatternSample>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct PatternSample {
    pub(super) id: String,
    /// How long the pattern is at the song's tempo.
    pub(super) length_us: u64,
}

impl Sample {
    fn length_us(&self) -> u64 {
        self.pattern.as_ref().map_or(SAMPLE_US, |p| p.length_us)
    }
}

/// ▶ on an instrument that is still being read: it plays once it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct SampleWaiting {
    pub(super) instrument: InstrumentRef,
    pub(super) latency_us: u64,
    /// P4: the drum pattern it is to play.
    pub(super) pattern: Option<String>,
}

fn builtin(instrument: &InstrumentRef) -> Option<BuiltinInstrument> {
    match instrument {
        InstrumentRef::Builtin(b) => Some(*b),
        InstrumentRef::Plugin(_)
        | InstrumentRef::Sf2(_)
        | InstrumentRef::Sampler(_)
        | InstrumentRef::Sfz(_)
        | InstrumentRef::Outside(_) => None,
    }
}

/// The key the samples of an SF2 preset, or of an SFZ file, are read and kept by.
fn sf2_key(instrument: &InstrumentRef) -> Option<Sf2Key> {
    match instrument {
        InstrumentRef::Sf2(s) => Some(Sf2Key::of(s)),
        InstrumentRef::Sfz(s) => Some(Sf2Key::sfz(&s.file)),
        InstrumentRef::Builtin(_)
        | InstrumentRef::Plugin(_)
        | InstrumentRef::Sampler(_)
        | InstrumentRef::Outside(_) => None,
    }
}

/// The piece of audio a sound of the song's audio is made of (round 14, E4).
pub(super) fn piece_key(instrument: &InstrumentRef) -> Option<PieceKey> {
    match instrument {
        InstrumentRef::Sampler(s) => Some(PieceKey::of(s)),
        InstrumentRef::Builtin(_)
        | InstrumentRef::Plugin(_)
        | InstrumentRef::Sf2(_)
        | InstrumentRef::Sfz(_)
        | InstrumentRef::Outside(_) => None,
    }
}

impl Play {
    /// The sampled instruments the sound pack of this PC has. Told once, at the start.
    pub fn set_installed_sounds(&mut self, installed: Vec<BuiltinInstrument>) {
        self.sounds.installed = installed;
        // The song is still the one `new` made, and the engine was told nothing of it yet.
        if self.song == Song::new_in(self.names) {
            self.song = self.new_song();
            self.seats = Seats::for_song(&self.song.doc);
        }
    }

    /// The catalog of the sound pack, at the start: a new song that nobody touched yet is
    /// made again with it (its first track is the grand piano when the pack can bring it).
    pub fn start_pack(&mut self, fetchable: Vec<BuiltinInstrument>) {
        let untouched = self.song == self.new_song();
        self.sounds.fetchable = fetchable;
        if untouched {
            self.song = self.new_song();
            self.seats = Seats::for_song(&self.song.doc);
        }
    }

    /// The instruments a newer catalog has.
    pub fn set_fetchable(&mut self, fetchable: Vec<BuiltinInstrument>) {
        self.sounds.fetchable = fetchable;
    }

    pub fn set_pack_broken(&mut self, broken: bool) {
        self.sounds.broken = broken;
    }

    /// An instrument of the pack was fetched and is in its place. True when it is new here;
    /// a newer version of one that was here is read again, and its seats get it once read.
    pub fn sound_installed(
        &mut self,
        instrument: BuiltinInstrument,
        effects: &mut Vec<Effect>,
    ) -> bool {
        let sounds = &mut self.sounds;
        if !sounds.installed.contains(&instrument) {
            sounds.installed.push(instrument);
            sounds.broken = false;
            return true;
        }
        for list in [&mut sounds.loaded, &mut sounds.loading] {
            if list.contains(&instrument) {
                list.retain(|b| *b != instrument);
                effects.push(Effect::DropSound(instrument));
            }
        }
        false
    }

    /// The song a person starts from. Its first track is the grand piano, also before the
    /// sound pack is fetched (spec 3, 45-A: it sounds as the sine wave until then). Only when
    /// the pack is not here and cannot be fetched (none to fetch, or it came broken) is the
    /// first track the sine wave under the name of its group (spec 3, 85).
    pub fn new_song(&self) -> Song {
        let mut song = Song::new_in(self.names);
        let piano = BuiltinInstrument::GrandPiano;
        let can_come = self.sounds.fetchable.contains(&piano) && !self.sounds.broken;
        if self.pack_missing()
            && !can_come
            && let Some(first) = song.doc.tracks.first_mut()
        {
            let track = Arc::make_mut(first);
            track.instrument = InstrumentRef::SINE;
            track.name = InstrumentRef::SINE.track_name(self.names).to_owned();
            track.sends = new_track_sends(&InstrumentRef::SINE);
        }
        song
    }

    /// The sounds of meloet that can sound on this PC.
    pub fn available_sounds(&self) -> Vec<BuiltinInstrument> {
        self.sounds.available()
    }

    /// None of the sounds that need the sound pack can sound: the pack is not found.
    pub fn pack_missing(&self) -> bool {
        !(self.sounds.available().into_iter()).any(instruments::sampled)
    }

    /// The presets the added SF2 files have. Told at the start.
    pub fn set_sf2_presets(&mut self, listed: Vec<Sf2Key>) {
        self.sounds.sf2_listed = listed;
    }

    /// An SF2 file was added, maybe in place of one of the same name: what was read from
    /// that one is let go, and the tracks that name the file sound with the new one.
    pub fn sf2_added(&mut self, file: &str, presets: Vec<Sf2Key>, effects: &mut Vec<Effect>) {
        let sounds = &mut self.sounds;
        sounds.sf2_listed.retain(|k| &*k.file != file);
        sounds.sf2_listed.extend(presets);
        for list in [&mut sounds.sf2_loaded, &mut sounds.sf2_loading] {
            list.retain(|k| {
                let keep = &*k.file != file;
                if !keep {
                    effects.push(Effect::DropSf2(k.clone()));
                }
                keep
            });
        }
        self.remake(
            |i| matches!(i, InstrumentRef::Sf2(s) if &*s.file == file),
            effects,
        );
    }

    // round 14: removing sounds added later
    /// A preset of the SF2 file (or the SFZ file, by its key) is being read.
    pub fn sf2_reading(&self, file: &str) -> bool {
        (self.sounds.sf2_loading.iter()).any(|k| &*k.file == file)
    }

    /// The SF2 file was removed: its presets leave the shelf, and the seats that hold one
    /// get the sine wave in its place. The song is not changed.
    pub fn sf2_removed(&mut self, file: &str, effects: &mut Vec<Effect>) {
        self.added_removed(file, effects);
        (self.shelf.unreadable)
            .take_if(|s| matches!(s, meloet_protocol::SoundRef::Sf2 { file: f, .. } if f == file));
        self.gone_from_shelf(
            |i| matches!(i, InstrumentRef::Sf2(s) if &*s.file == file),
            effects,
        );
    }

    /// The SFZ file was removed (round 14): as [`Play::sf2_removed`].
    pub fn sfz_removed(&mut self, file: &str, effects: &mut Vec<Effect>) {
        self.added_removed(file, effects);
        (self.shelf.unreadable)
            .take_if(|s| matches!(s, meloet_protocol::SoundRef::Sfz { file: f } if f == file));
        self.gone_from_shelf(
            |i| matches!(i, InstrumentRef::Sfz(s) if &*s.file == file),
            effects,
        );
    }

    /// The samples kept by the keys of the file are listed, kept and read no more.
    fn added_removed(&mut self, file: &str, effects: &mut Vec<Effect>) {
        let sounds = &mut self.sounds;
        sounds.sf2_listed.retain(|k| &*k.file != file);
        for list in [&mut sounds.sf2_loaded, &mut sounds.sf2_loading] {
            list.retain(|k| {
                let keep = &*k.file != file;
                if !keep {
                    effects.push(Effect::DropSf2(k.clone()));
                }
                keep
            });
        }
    }

    /// The SFZ files that were added (round 14, X6), by the keys their samples are kept by.
    /// Told at the start.
    pub fn set_sfz_files(&mut self, listed: Vec<Sf2Key>) {
        self.sounds.sf2_listed.extend(listed);
    }

    /// An SFZ file was added, maybe in place of one of the same name: as [`Play::sf2_added`].
    pub fn sfz_added(&mut self, file: &str, effects: &mut Vec<Effect>) {
        self.sf2_added(file, vec![Sf2Key::sfz(file)], effects);
        self.remake(
            |i| matches!(i, InstrumentRef::Sfz(s) if &*s.file == file),
            effects,
        );
    }

    /// What `tools/measure/memory.py` waits on and counts.
    #[cfg(feature = "dev-hooks")]
    pub(crate) fn memory_counts(&self) -> serde_json::Value {
        serde_json::json!({
            "loading": self.sounds.loading.len() + self.sounds.sf2_loading.len(),
            "tracks": self.doc().tracks.len(),
            "historySteps": self.history.steps().count(),
        })
    }

    /// The instruments whose samples are to be in memory: the ones of the song's tracks, the
    /// row that is auditioned and the one before it, and the sample that plays.
    fn wanted_instruments(&self) -> impl Iterator<Item = &InstrumentRef> {
        let shelf = &self.shelf;
        let tracks = self.doc().tracks.iter().map(|t| &t.instrument);
        let rows = shelf.trial.iter().chain(&shelf.before);
        let samples = (shelf.sample.iter().map(|s| &s.instrument))
            .chain(shelf.sample_waiting.iter().map(|w| &w.instrument));
        tracks.chain(rows).chain(samples)
    }

    fn wanted_sounds(&self) -> Vec<BuiltinInstrument> {
        let mut wanted = Vec::new();
        for b in self.wanted_instruments().filter_map(builtin) {
            if self.sounds.installed.contains(&b) && !wanted.contains(&b) {
                wanted.push(b);
            }
        }
        wanted
    }

    /// The pieces of the song's audio to have in memory: those of the sounds the song, the
    /// shelf and the sample want, and those of the sounds being made.
    fn wanted_pieces(&self) -> Vec<PieceKey> {
        let mut wanted = Vec::new();
        let making = self.sampler.making.iter().map(|m| m.key.clone());
        for key in (self.wanted_instruments().filter_map(piece_key)).chain(making) {
            if !wanted.contains(&key) && !self.sounds.piece_unreadable.contains(&key) {
                wanted.push(key);
            }
        }
        wanted
    }

    fn wanted_sf2(&self) -> Vec<Sf2Key> {
        let mut wanted = Vec::new();
        for key in self.wanted_instruments().filter_map(sf2_key) {
            if self.sounds.sf2_listed.contains(&key) && !wanted.contains(&key) {
                wanted.push(key);
            }
        }
        wanted
    }

    /// Whether an instrument made now for a seat sounds. A plugin does when the one at
    /// `spot` is loaded; one this PC does not have counts as sounding (as the sine wave).
    pub(super) fn sounds_now(&self, instrument: &InstrumentRef, spot: Spot) -> bool {
        match instrument {
            InstrumentRef::Builtin(b) => self.sounds.ready(*b),
            InstrumentRef::Sf2(s) => self.sounds.sf2_ready(&Sf2Key::of(s)),
            InstrumentRef::Plugin(_) => !self.plug_loading(spot),
            InstrumentRef::Sampler(s) => self.sounds.piece_ready(&PieceKey::of(s)),
            InstrumentRef::Sfz(s) => self.sounds.sf2_ready(&Sf2Key::sfz(&s.file)),
            InstrumentRef::Outside(_) => true,
        }
    }

    /// The instrument of the track the keys play, while it is still being read: a key played
    /// now is silent. Not while a row is auditioned; the shelf says it then.
    pub fn target_loading(&self) -> Option<InstrumentRef> {
        if self.auditioning() {
            return None;
        }
        let track = self.doc().track(self.song.session.play_target?)?;
        let seat = self.seats.of(track.id)?;
        Some(track.instrument.clone()).filter(|i| !self.sounds_now(i, Spot::Seat(seat)))
    }

    /// Asks for the samples that are wanted and not there, and lets go of the ones nothing
    /// wants any more. After every input.
    pub fn sync_sounds(&mut self, effects: &mut Vec<Effect>) {
        let wanted = self.wanted_sounds();
        let wanted_sf2 = self.wanted_sf2();
        let sounds = &mut self.sounds;
        for list in [&mut sounds.loaded, &mut sounds.loading] {
            list.retain(|b| {
                let keep = wanted.contains(b);
                if !keep {
                    effects.push(Effect::DropSound(*b));
                }
                keep
            });
        }
        for b in wanted {
            if !sounds.loaded.contains(&b) && !sounds.loading.contains(&b) {
                sounds.loading.push(b);
                effects.push(Effect::LoadSound(b));
            }
        }
        for list in [&mut sounds.sf2_loaded, &mut sounds.sf2_loading] {
            list.retain(|key| {
                let keep = wanted_sf2.contains(key);
                if !keep {
                    effects.push(Effect::DropSf2(key.clone()));
                }
                keep
            });
        }
        for key in wanted_sf2 {
            if !sounds.sf2_loaded.contains(&key) && !sounds.sf2_loading.contains(&key) {
                sounds.sf2_loading.push(key.clone());
                effects.push(Effect::LoadSf2(key));
            }
        }
        self.sync_pieces(effects);
    }

    /// The pieces part of [`Play::sync_sounds`]; also after a file brought in for a sound.
    pub fn sync_pieces(&mut self, effects: &mut Vec<Effect>) {
        let wanted_pieces = self.wanted_pieces();
        let sounds = &mut self.sounds;
        sounds.pieces_loaded.retain(|(key, _)| {
            let keep = wanted_pieces.contains(key);
            if !keep {
                effects.push(Effect::DropPiece(key.clone()));
            }
            keep
        });
        sounds.pieces_loading.retain(|key| {
            let keep = wanted_pieces.contains(key);
            if !keep {
                effects.push(Effect::DropPiece(key.clone()));
            }
            keep
        });
        for key in wanted_pieces {
            let loaded = sounds.pieces_loaded.iter().any(|(k, _)| *k == key);
            if !loaded && !sounds.pieces_loading.contains(&key) {
                sounds.pieces_loading.push(key.clone());
                effects.push(Effect::LoadPiece(key));
            }
        }
    }

    /// The answer to [`Effect::LoadPiece`]: the piece is in memory. The seats of its sounds
    /// get them made anew, and the sounds waiting for it are made (round 14, E4). Returns
    /// the notice to show and the last track made.
    pub fn piece_loaded(
        &mut self,
        key: &PieceKey,
        facts: crate::samplerstore::PieceFacts,
        effects: &mut Vec<Effect>,
    ) -> (Option<StatusMessage>, Option<meloet_model::TrackId>) {
        let sounds = &mut self.sounds;
        if sounds.pieces_loaded.iter().any(|(k, _)| k == key) {
            return (None, None);
        }
        if !sounds.pieces_loading.contains(key) {
            effects.push(Effect::DropPiece(key.clone()));
            return (None, None);
        }
        sounds.pieces_loading.retain(|k| k != key);
        sounds.pieces_loaded.push((key.clone(), facts));
        let is = |i: &InstrumentRef| piece_key(i).as_ref() == Some(key);
        self.remake(is, effects);
        self.start_waiting_sample(is, effects);
        self.made_when_read(key, effects)
    }

    /// The other answer to [`Effect::LoadPiece`]: the file is not there or does not read.
    /// Its sounds are the sine wave; it is read again when the file is found.
    pub fn piece_unreadable(
        &mut self,
        key: &PieceKey,
        effects: &mut Vec<Effect>,
    ) -> Option<StatusMessage> {
        let sounds = &mut self.sounds;
        if !sounds.pieces_loading.contains(key) {
            return None;
        }
        sounds.pieces_loading.retain(|k| k != key);
        sounds.piece_unreadable.push(key.clone());
        self.remake(|i| piece_key(i).as_ref() == Some(key), effects);
        self.unmade_unreadable(key)
    }

    /// The file of the audio table with this id was found (「さがす…」): the pieces of it that
    /// did not read are read again.
    pub(crate) fn pieces_found(&mut self, audio: u32) {
        if let Some(source) = self.doc().audio(meloet_model::AudioId(audio)) {
            let uid = source.uid;
            self.sounds.piece_unreadable.retain(|k| k.uid != uid);
        }
    }

    /// The answer to [`Effect::LoadSound`]: the samples are in memory.
    pub fn sound_loaded(&mut self, instrument: BuiltinInstrument, effects: &mut Vec<Effect>) {
        let sounds = &mut self.sounds;
        if sounds.loaded.contains(&instrument) {
            return;
        }
        if !sounds.loading.contains(&instrument) {
            // Nothing wants them any more: they were let go of while they were read.
            effects.push(Effect::DropSound(instrument));
            return;
        }
        sounds.loading.retain(|b| *b != instrument);
        sounds.loaded.push(instrument);
        let made = InstrumentRef::Builtin(instrument);
        self.remake(|i| *i == made, effects);
        self.start_waiting_sample(|i| *i == made, effects);
    }

    /// The other answer to [`Effect::LoadSound`]: the pack counts as not having the
    /// instrument from now on. It leaves the shelf, and tracks with it sound as the sine wave.
    pub fn sound_unreadable(&mut self, instrument: BuiltinInstrument, effects: &mut Vec<Effect>) {
        let sounds = &mut self.sounds;
        if !sounds.installed.contains(&instrument) {
            return;
        }
        for list in [
            &mut sounds.installed,
            &mut sounds.loaded,
            &mut sounds.loading,
        ] {
            list.retain(|b| *b != instrument);
        }
        let gone = InstrumentRef::Builtin(instrument);
        self.gone_from_shelf(|i| *i == gone, effects);
    }

    /// The answer to [`Effect::LoadSf2`]: the samples of the preset are in memory.
    pub fn sf2_loaded(&mut self, key: &Sf2Key, effects: &mut Vec<Effect>) {
        let sounds = &mut self.sounds;
        if sounds.sf2_loaded.contains(key) {
            return;
        }
        if !sounds.sf2_loading.contains(key) {
            effects.push(Effect::DropSf2(key.clone()));
            return;
        }
        sounds.sf2_loading.retain(|k| k != key);
        sounds.sf2_loaded.push(key.clone());
        let is = |i: &InstrumentRef| sf2_key(i).as_ref() == Some(key);
        self.remake(is, effects);
        self.start_waiting_sample(is, effects);
    }

    /// The other answer to [`Effect::LoadSf2`]: the file counts as not having the preset
    /// from now on.
    pub fn sf2_unreadable(&mut self, key: &Sf2Key, effects: &mut Vec<Effect>) {
        let sounds = &mut self.sounds;
        if !sounds.sf2_listed.contains(key) {
            return;
        }
        for list in [
            &mut sounds.sf2_listed,
            &mut sounds.sf2_loaded,
            &mut sounds.sf2_loading,
        ] {
            list.retain(|k| k != key);
        }
        self.gone_from_shelf(|i| sf2_key(i).as_ref() == Some(key), effects);
    }

    /// An instrument turned out not to read: the shelf lets go of it, and the seats that
    /// hold it get the sine wave in its place.
    fn gone_from_shelf(&mut self, is: impl Fn(&InstrumentRef) -> bool, effects: &mut Vec<Effect>) {
        let shelf = &mut self.shelf;
        shelf.before.take_if(|b| is(b));
        shelf.sample_waiting.take_if(|w| is(&w.instrument));
        if shelf.trial.as_ref().is_some_and(&is) {
            self.end_audition(effects);
        }
        self.remake(is, effects);
    }

    fn start_waiting_sample(
        &mut self,
        is: impl Fn(&InstrumentRef) -> bool,
        effects: &mut Vec<Effect>,
    ) {
        if let Some(waiting) = self.shelf.sample_waiting.take_if(|w| is(&w.instrument)) {
            let SampleWaiting {
                instrument,
                latency_us,
                pattern,
            } = waiting;
            self.start_sample(instrument, latency_us, pattern, effects);
        }
    }

    /// Every seat that holds an instrument `is` says yes to gets one made now, in place of
    /// the one made before its samples were there (or before they turned out not to read).
    fn remake(&mut self, is: impl Fn(&InstrumentRef) -> bool, effects: &mut Vec<Effect>) {
        let trial = self.shelf.trial.clone();
        let trial_seat = match (self.shelf.mode, &trial) {
            (Mode::Replace(track), Some(_)) => self.seats.of(track),
            _ => None,
        };
        let plugin_tried = matches!(trial, Some(InstrumentRef::Plugin(_)));
        let mut ops = Vec::new();
        for (seat, _, own) in self.seats.taken() {
            if !is(own) {
                continue;
            }
            let made = EngineOp::Instrument {
                seat,
                instrument: own.clone(),
            };
            match &trial {
                // A plugin that is tried cannot step off and on again: the track's own
                // instrument is made anew when the trial ends.
                Some(_) if trial_seat == Some(seat) && plugin_tried => {}
                // The track's own one is set aside under a trial: the trial steps off for
                // the new one and on again.
                Some(tried) if trial_seat == Some(seat) => ops.extend([
                    EngineOp::EndTrial { seat, keep: false },
                    made,
                    EngineOp::TryInstrument {
                        seat,
                        instrument: tried.clone(),
                    },
                ]),
                _ => ops.push(made),
            }
        }
        if let Some(tried) = trial.filter(|t| is(t)) {
            match (self.shelf.mode, trial_seat) {
                (Mode::NewTrack, _) => ops.push(EngineOp::Instrument {
                    seat: AUDITION_SEAT,
                    instrument: tried,
                }),
                // When it is the track's own too, it was made anew just above.
                (Mode::Replace(_), Some(seat)) if self.seats.instrument(seat) != Some(&tried) => {
                    ops.push(EngineOp::TryInstrument {
                        seat,
                        instrument: tried,
                    });
                }
                (Mode::Replace(_) | Mode::InsertEffect(..) | Mode::ReplaceEffect(..), _) => {}
            }
        }
        effects.extend(ops.into_iter().map(Effect::Engine));
    }

    /// `PlaySample`. `open`: an output is open; nothing plays without one. `latency_us`: how
    /// long a sound takes from the engine to the ear.
    pub fn play_sample(
        &mut self,
        instrument: InstrumentKind,
        open: bool,
        latency_us: u64,
        effects: &mut Vec<Effect>,
    ) {
        let instrument = instruments::builtin_of(instrument);
        if self.sounds.available().contains(&instrument) {
            let group = instrument.group();
            let instrument = InstrumentRef::Builtin(instrument);
            self.play_sample_of(instrument, group, open, latency_us, effects);
        }
    }

    /// `PlaySampleOf`: the sample of any sound the shelf has. `group`: the phrase a plugin
    /// plays; the others play the phrase of their own group.
    pub fn play_sample_of(
        &mut self,
        instrument: InstrumentRef,
        group: InstrumentGroup,
        open: bool,
        latency_us: u64,
        effects: &mut Vec<Effect>,
    ) {
        if !open {
            return;
        }
        if let InstrumentRef::Plugin(plugin) = &instrument {
            // An instance of its own: it is loaded first.
            self.stop_sample(effects);
            self.sample_plugin(plugin, group, effects);
            if self.plug_loading(Spot::Sample) {
                self.shelf.sample_waiting = Some(SampleWaiting {
                    instrument,
                    latency_us,
                    pattern: None,
                });
            }
        } else {
            self.sample_when_read(instrument, latency_us, None, effects);
        }
    }

    /// A sample of a sound of meloet or of an SF2 file: now, or once its samples are read.
    pub(super) fn sample_when_read(
        &mut self,
        instrument: InstrumentRef,
        latency_us: u64,
        pattern: Option<String>,
        effects: &mut Vec<Effect>,
    ) {
        if self.sounds_now(&instrument, Spot::Sample) {
            self.shelf.sample_waiting = None;
            self.start_sample(instrument, latency_us, pattern, effects);
        } else {
            self.stop_sample(effects);
            self.shelf.sample_waiting = Some(SampleWaiting {
                instrument,
                latency_us,
                pattern,
            });
        }
    }

    /// The engine lets a sample that is playing fade out under the new one.
    fn start_sample(
        &mut self,
        instrument: InstrumentRef,
        latency_us: u64,
        pattern: Option<String>,
        effects: &mut Vec<Effect>,
    ) {
        self.drop_plug(Spot::Sample, effects);
        let pattern = pattern.and_then(|id| crate::patterns::find(&id));
        let pattern = match pattern {
            None => {
                effects.push(Effect::Engine(EngineOp::PlaySample {
                    instrument: instrument.clone(),
                }));
                None
            }
            Some(p) => {
                let (hits, length_us) = self.pattern_hits(p);
                effects.push(Effect::Engine(EngineOp::PlayPattern {
                    instrument: instrument.clone(),
                    hits,
                }));
                Some(PatternSample {
                    id: p.id.clone(),
                    length_us,
                })
            }
        };
        self.shelf.sample = Some(Sample {
            instrument,
            started_us: self.now_us + latency_us,
            pattern,
        });
    }

    /// `StopSample`, and whatever else ends a sample: the shelf closes, the output goes away.
    pub fn stop_sample(&mut self, effects: &mut Vec<Effect>) {
        self.shelf.sample_waiting = None;
        self.drop_plug(Spot::Sample, effects);
        if self.shelf.sample.take().is_some() {
            effects.push(Effect::Engine(EngineOp::StopSample));
        }
    }

    /// Ends the sample when its two bars and its tail are over. After every input.
    pub fn sync_sample(&mut self, effects: &mut Vec<Effect>) {
        let over = |s: &Sample| self.now_us >= s.started_us + s.length_us() + SAMPLE_TAIL_US;
        if self.shelf.sample.as_ref().is_some_and(over) {
            self.stop_sample(effects);
        }
    }

    /// A sample plays: its end needs the time to be told ([`crate::state::Input::Tick`]).
    pub fn sample_playing(&self) -> bool {
        self.shelf.sample.is_some()
    }

    /// The status line while a sample plays and no row is auditioned.
    /// A drum pattern has none: its row shows that it plays.
    pub fn sample_status(&self) -> Option<StatusMessage> {
        let playing = &self
            .shelf
            .sample
            .as_ref()
            .filter(|s| s.pattern.is_none())?
            .instrument;
        Some(match builtin(playing) {
            Some(b) => StatusMessage::SamplePlaying {
                instrument: instruments::kind_of(b),
            },
            None => StatusMessage::SamplePlayingSound {
                sound: sound_name(playing),
            },
        })
    }
}

#[cfg(test)]
mod tests;
